//! Routes for the day cycle: dawn/dusk transitions, overnight-death
//! announcements, nominations, live vote tallies, and executions.
//!
//! The intended day loop is: `POST /game/day/begin` → announce each death via
//! `POST /game/day/announce_death` → per nomination, either tally live
//! (`/game/vote/start` → `/game/vote/voters` → `/game/vote/confirm`) or post
//! the finished result to `/game/nominations` → `POST /game/day/end` (executes
//! the chopping block) → `POST /game/night/begin`.

use std::collections::HashSet;

use axum::extract::{Query, State};
use axum::Json;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::app::{AppError, AppJson, AppResult, AppState, ErrorCode};
use crate::events::EventPayload;
use crate::game_state::{ExecutionResult, GameState, JudgeRuling, NominationOutcome};
use crate::lighting::LightingScene;
use crate::routes::game::{build_game_state_response, maybe_phase_auto_effects, GameStateResponse};
use crate::routes::players::push_counts;
use crate::status_effect::Expiry;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(begin_day))
        .routes(routes!(announce_death))
        .routes(routes!(record_nomination))
        .routes(routes!(correct_nomination))
        .routes(routes!(start_vote))
        .routes(routes!(set_vote_voters))
        .routes(routes!(set_vote_voter))
        .routes(routes!(cancel_vote))
        .routes(routes!(confirm_vote))
        .routes(routes!(end_day))
        .routes(routes!(begin_night))
}

// --- Phase transitions ---

/// Begin the day: dawn breaks and the game enters day mode.
///
/// Deaths that happened overnight are waiting in `deaths_to_announce`;
/// announce them via `POST /game/day/announce_death`, run nominations via
/// the vote endpoints or `POST /game/nominations`, then close out with
/// `POST /game/day/end` and `POST /game/night/begin`. Reminders that last until
/// dawn are removed.
#[utoipa::path(
    post, path = "/game/day/begin", tag = "Game",
    responses(
        (status = 200, description = "Day begun; full game state returned", body = GameStateResponse),
        (status = 400, description = "It is already daytime")
    )
)]
async fn begin_day(State(state): State<AppState>) -> AppResult<Json<GameStateResponse>> {
    let change = state
        .manager
        .execute(|game| {
            if game.is_day() {
                return Err(
                    AppError::bad_request("It is already daytime").code(ErrorCode::WrongPhase)
                );
            }
            state.vote.clear_silent();
            Ok(Some(EventPayload::DayBegan {
                cleared_effects: game.expiring_effects(Expiry::Dawn),
            }))
        })
        .await?;
    maybe_phase_auto_effects(&state, &change).await;
    Ok(Json(build_game_state_response(&state).await?))
}

/// Begin the night: dusk falls and the game enters night mode.
///
/// Clears the day's nominations, any live vote tally, and anything left on
/// the chopping block (end the day first via `POST /game/day/end` if an
/// execution should happen). A night begun after any day is not the first night.
/// Reminders that last until dusk are removed.
#[utoipa::path(
    post, path = "/game/night/begin", tag = "Game",
    responses(
        (status = 200, description = "Night begun; full game state returned", body = GameStateResponse),
        (status = 400, description = "It is already night")
    )
)]
async fn begin_night(State(state): State<AppState>) -> AppResult<Json<GameStateResponse>> {
    let change = state
        .manager
        .execute(|game| {
            if !game.is_day() {
                return Err(
                    AppError::bad_request("It is already night").code(ErrorCode::WrongPhase)
                );
            }
            state.vote.clear_silent();
            Ok(Some(EventPayload::NightBegan {
                cleared_effects: game.expiring_effects(Expiry::Dusk),
            }))
        })
        .await?;
    maybe_phase_auto_effects(&state, &change).await;
    Ok(Json(build_game_state_response(&state).await?))
}

// --- Death announcements ---

#[derive(Deserialize, ToSchema)]
pub struct AnnounceDeathRequest {
    /// A player from `deaths_to_announce`.
    #[schema(example = "Alice")]
    pub player_name: String,
}

/// Announce an overnight death: checks the player off `deaths_to_announce`
/// and fires the death scene (sound + lights + overlay).
#[utoipa::path(
    post, path = "/game/day/announce_death", tag = "Game",
    request_body = AnnounceDeathRequest,
    responses(
        (status = 200, description = "Death announced; full game state returned", body = GameStateResponse),
        (status = 400, description = "It is not daytime"),
        (status = 404, description = "Player is not awaiting announcement")
    )
)]
async fn announce_death(
    State(state): State<AppState>,
    AppJson(req): AppJson<AnnounceDeathRequest>,
) -> AppResult<Json<GameStateResponse>> {
    state
        .manager
        .execute(|game| {
            if !game.is_day() {
                return Err(AppError::bad_request("Deaths are announced during the day")
                    .code(ErrorCode::WrongPhase));
            }
            if !game.deaths_to_announce().contains(&req.player_name) {
                return Err(AppError::not_found(format!(
                    "{} is not awaiting announcement",
                    req.player_name
                ))
                .code(ErrorCode::NotAwaitingAnnouncement));
            }
            Ok(Some(EventPayload::DeathAnnounced {
                player_name: req.player_name.clone(),
            }))
        })
        .await?;
    // The announcement is the dramatic beat the night death skipped.
    state.effects.trigger(LightingScene::Death, false).await;
    Ok(Json(build_game_state_response(&state).await?))
}

// --- Nominations ---

/// Check that a nomination is valid right now, returning whether it is a call
/// for exile (the nominee is a traveler). Dead players may be nominated, but
/// only living players may nominate, once per day each. Once hands are `counted`
/// the nominator may be dead: the Witch's curse kills them on the spot.
fn validate_nomination(
    game: &GameState,
    player_name: &str,
    nominator: Option<&str>,
    counted: bool,
) -> AppResult<bool> {
    if !game.is_day() {
        return Err(
            AppError::bad_request("Nominations happen during the day").code(ErrorCode::WrongPhase)
        );
    }
    let nominee = game
        .get_player(player_name)
        .ok_or_else(|| AppError::player_not_found(player_name))?;
    if let Some(name) = nominator {
        if game.get_player(name).is_none() {
            return Err(AppError::not_found(format!("Nominator not found: {name}"))
                .code(ErrorCode::PlayerNotFound));
        }
    }

    if game.is_traveler(nominee) {
        // Exiles sit outside the execution rules: any time of day, called by
        // anyone, once per traveler per day.
        if game
            .exiles_today()
            .iter()
            .any(|e| e.player_name == player_name)
        {
            return Err(AppError::bad_request(format!(
                "{player_name}'s exile has already been called for today"
            ))
            .code(ErrorCode::AlreadyNominated));
        }
        return Ok(true);
    }

    if let Some(block) = game.chopping_block().filter(|_| game.execution_forced()) {
        return Err(AppError::bad_request(format!(
            "Nominations are closed: the Judge forced {}'s execution",
            block.player_name
        ))
        .code(ErrorCode::NominationsClosed));
    }
    if game.nominations_closed() {
        return Err(AppError::bad_request(match game.executed_today() {
            Some(name) => format!("Nominations are closed: {name} was already executed today"),
            None => "Nominations are closed: the day has ended".to_string(),
        })
        .code(ErrorCode::NominationsClosed));
    }
    if game.was_nominated_today(player_name) {
        return Err(AppError::bad_request(format!(
            "{player_name} has already been nominated today"
        ))
        .code(ErrorCode::AlreadyNominated));
    }
    if let Some(name) = nominator {
        if game.storyteller_nominates() {
            return Err(AppError::bad_request(
                "Only the Storyteller can nominate while the Bishop is in play; leave the \
                 nominator out",
            )
            .code(ErrorCode::CannotNominate));
        }
        let may = match counted {
            true => !game.has_nominated_today(name),
            false => game.eligible_nominators().iter().any(|n| n == name),
        };
        if !may {
            return Err(AppError::bad_request(format!(
                "{name} can't nominate (dead, or already nominated today)"
            ))
            .code(ErrorCode::CannotNominate));
        }
    }
    Ok(false)
}

/// Everyone who may vote now. Everyone may support an exile.
fn who_can_vote(game: &GameState, is_exile: bool) -> Vec<String> {
    if is_exile {
        game.players.iter().map(|p| p.name.clone()).collect()
    } else {
        game.eligible_voters()
    }
}

/// Check that every voter exists, appears only once, and is `eligible`.
fn validate_voters(game: &GameState, voters: &[String], eligible: &[String]) -> AppResult<()> {
    let mut seen = HashSet::new();
    for voter in voters {
        game.get_player(voter).ok_or_else(|| {
            AppError::not_found(format!("Voter not found: {voter}")).code(ErrorCode::PlayerNotFound)
        })?;
        if !seen.insert(voter.as_str()) {
            return Err(AppError::bad_request(format!("Duplicate voter: {voter}")));
        }
        if !eligible.contains(voter) {
            return Err(AppError::bad_request(if game.voudon_votes() {
                format!("{voter} can't vote: only the Voudon and the dead can")
            } else {
                format!("{voter} has no vote (dead vote already spent)")
            })
            .code(ErrorCode::CannotVote));
        }
    }
    Ok(())
}

/// Check that the Judge can rule on this nomination.
fn validate_judge(game: &GameState, nominator: Option<&str>, is_exile: bool) -> AppResult<()> {
    let judge = game.available_judge().ok_or_else(|| {
        AppError::bad_request("No living Judge with an ability to use is in play")
            .code(ErrorCode::JudgeCannotRule)
    })?;
    if is_exile {
        return Err(AppError::bad_request("The Judge can't rule on an exile")
            .code(ErrorCode::JudgeCannotRule));
    }
    if nominator == Some(judge.name.as_str()) {
        return Err(
            AppError::bad_request("The Judge can't rule on their own nomination")
                .code(ErrorCode::JudgeCannotRule),
        );
    }
    Ok(())
}

/// A vote that has been counted, ready to record.
struct FinishedVote<'a> {
    player_name: &'a str,
    nominator: Option<&'a str>,
    voters: &'a [String],
    /// Counted total, if it differs from what the voters' reminders say.
    votes: Option<u32>,
    judge: Option<JudgeRuling>,
}

/// Validate and record a finished vote, returning its outcome. Shared by
/// `POST /game/nominations` and `POST /game/vote/confirm`, whose hands were `counted`
/// in an open vote, so the drama sting has played already. A traveler's
/// vote is recorded as a call for exile.
async fn resolve_nomination(
    state: &AppState,
    vote: FinishedVote<'_>,
    counted: bool,
) -> AppResult<NominationOutcome> {
    let FinishedVote {
        player_name,
        nominator,
        voters,
        votes,
        judge,
    } = vote;
    let mut outcome = NominationOutcome::BlockUnchanged;
    let change = state
        .manager
        .execute(|game| {
            let is_exile = validate_nomination(game, player_name, nominator, counted)?;
            validate_voters(game, voters, &who_can_vote(game, is_exile))?;
            if judge.is_some() {
                validate_judge(game, nominator, is_exile)?;
            }
            let votes = votes.unwrap_or_else(|| game.count_votes(voters, is_exile));
            let player_name = player_name.to_string();
            let nominator = nominator.map(str::to_string);
            if !is_exile {
                outcome = match judge {
                    Some(JudgeRuling::Pass) => NominationOutcome::OnTheBlock,
                    Some(JudgeRuling::Fail) => NominationOutcome::BlockUnchanged,
                    None => game.resolve_votes(votes),
                };
                return Ok::<_, AppError>(Some(EventPayload::NominationRecorded {
                    player_name,
                    voters: voters.to_vec(),
                    votes,
                    nominator,
                    outcome: Some(outcome),
                    judge,
                }));
            }
            let exiled = votes as usize >= game.exile_threshold();
            outcome = if exiled {
                NominationOutcome::Exiled
            } else {
                NominationOutcome::ExileFailed
            };
            Ok(Some(EventPayload::ExileRecorded {
                cleared_effects: if exiled {
                    game.effects_ended_by_death(&player_name)
                } else {
                    Vec::new()
                },
                player_name,
                nominator,
                supporters: voters.to_vec(),
                votes,
                exiled,
            }))
        })
        .await?;

    let auto = state.effects.auto_effects();
    let died = change.before.living_player_count() > change.after.living_player_count();
    if died {
        push_counts(state, &change.after).await;
    }
    if died && auto.death {
        state.effects.trigger(LightingScene::Death, false).await;
    } else if !counted && outcome == NominationOutcome::OnTheBlock && auto.nomination {
        state.effects.trigger(LightingScene::Drama, false).await;
    }
    Ok(outcome)
}

#[derive(Deserialize, ToSchema)]
pub struct NominationRequest {
    /// The nominated player. Must not have been nominated yet today.
    #[schema(example = "Alice")]
    pub player_name: String,
    /// Every player who voted. Each must be in `eligible_voters`; dead voters
    /// automatically spend their one dead vote.
    #[schema(example = json!(["Bob", "Carol"]))]
    pub voters: Vec<String>,
    /// Who made the nomination, if you want it recorded. Must be alive and not
    /// have nominated yet today (anyone may call for a traveler's exile).
    #[schema(example = "Bob")]
    pub nominator: Option<String>,
    /// Counted vote total. Defaults to one per voter, adjusted for the
    /// Bureaucrat's "3 Votes" and the Thief's "Negative Vote" reminders.
    pub votes: Option<u32>,
    /// The Judge forces the result: `pass` puts the nominee on the block for
    /// good, `fail` keeps them off it. Spends the Judge's ability.
    pub judge: Option<JudgeRuling>,
}

#[derive(Serialize, ToSchema)]
pub struct NominationResponse {
    /// What the vote did to the chopping block or, for a traveler, whether they
    /// were exiled.
    pub outcome: NominationOutcome,
    #[serde(flatten)]
    pub state: GameStateResponse,
}

/// Confirm a nomination's vote and resolve the chopping block in one call.
///
/// For a live tally shown on the overlay, use `POST /game/vote/start` +
/// `/game/vote/voters` + `/game/vote/confirm` instead. Meeting the execution
/// threshold AND beating the current block's votes puts the nominee on the
/// block; exactly tying the current block empties it (a tie means no one is
/// executed); fewer votes change nothing. Dead voters' dead votes are spent
/// automatically, and the nomination lands in `nominations_today` (each
/// player can be nominated once per day).
///
/// If the nominee is a traveler this is a call for exile instead: every player
/// may support it, no dead votes are spent, half of all players (dead or alive)
/// are needed, and the chopping block isn't involved.
#[utoipa::path(
    post, path = "/game/nominations", tag = "Game",
    request_body = NominationRequest,
    responses(
        (status = 200, description = "Vote resolved; outcome plus full game state", body = NominationResponse),
        (status = 400, description = "Not daytime, someone was already executed today, nominee already nominated, or a voter is ineligible/duplicated"),
        (status = 404, description = "Nominee or voter not found")
    )
)]
async fn record_nomination(
    State(state): State<AppState>,
    AppJson(req): AppJson<NominationRequest>,
) -> AppResult<Json<NominationResponse>> {
    let outcome = resolve_nomination(
        &state,
        FinishedVote {
            player_name: &req.player_name,
            nominator: req.nominator.as_deref(),
            voters: &req.voters,
            votes: req.votes,
            judge: req.judge,
        },
        false,
    )
    .await?;
    // A live tally for the same nominee is superseded by the direct result.
    if state
        .vote
        .current()
        .is_some_and(|v| v.player_name == req.player_name)
    {
        state.vote.clear_silent();
    }
    Ok(Json(NominationResponse {
        outcome,
        state: build_game_state_response(&state).await?,
    }))
}

#[derive(Deserialize, ToSchema)]
pub struct CorrectNominationRequest {
    /// Who was nominated, from `nominations_today`.
    #[schema(example = "Alice")]
    pub player_name: String,
    /// Everyone whose hand was up.
    #[schema(example = json!(["Bob", "Carol"]))]
    pub voters: Vec<String>,
    /// Counted total, if it differs from what the voters' reminders say.
    pub votes: Option<u32>,
}

/// Correct whose hands were up in one of today's nominations.
///
/// Works out the block again from all of the day's nominations, against the
/// number of votes each needed at the time. Dead votes are spent or given back
/// to match. Once the day has ended, use `POST /game/undo` first.
#[utoipa::path(
    post, path = "/game/nominations/correct", tag = "Game",
    request_body = CorrectNominationRequest,
    responses(
        (status = 200, description = "Vote corrected; outcome plus full game state", body = NominationResponse),
        (status = 400, description = "The day has ended, or a voter had no vote"),
        (status = 404, description = "The player wasn't nominated today, or a voter was not found")
    )
)]
async fn correct_nomination(
    State(state): State<AppState>,
    AppJson(req): AppJson<CorrectNominationRequest>,
) -> AppResult<Json<NominationResponse>> {
    let mut outcome = NominationOutcome::BlockUnchanged;
    state
        .manager
        .execute(|game| {
            if !game.is_day() || game.day.ended {
                return Err(
                    AppError::bad_request("The day has ended").code(ErrorCode::NominationsClosed)
                );
            }
            let player = game
                .player_id(&req.player_name)
                .ok_or_else(|| AppError::player_not_found(&req.player_name))?;
            let at = game.nominations.iter().position(|n| n.player == player);
            let at = at.ok_or_else(|| {
                AppError::not_found(format!("{} wasn't nominated today", req.player_name))
            })?;
            let could = game.could_vote_in(&game.nominations[at]);
            validate_voters(game, &req.voters, &could)?;
            let votes = req
                .votes
                .unwrap_or_else(|| game.count_votes(&req.voters, false));
            let outcomes = game.outcomes_with(player, votes);
            outcome = outcomes[at];
            Ok(Some(EventPayload::NominationCorrected {
                player_name: req.player_name.clone(),
                voters: req.voters.clone(),
                votes,
                outcomes,
            }))
        })
        .await?;
    Ok(Json(NominationResponse {
        outcome,
        state: build_game_state_response(&state).await?,
    }))
}

// --- Live vote tally ---

#[derive(Deserialize, ToSchema)]
pub struct StartVoteRequest {
    /// The nominated player. Must not have been nominated yet today.
    #[schema(example = "Alice")]
    pub player_name: String,
    /// Who made the nomination, if you want it recorded. Must be alive and not
    /// have nominated yet today (anyone may call for a traveler's exile).
    #[schema(example = "Bob")]
    pub nominator: Option<String>,
}

/// Start a live vote tally for a nominee.
///
/// The tally appears as `vote_in_progress` in `/game/state` and every SSE
/// frame, so the overlay can show the count climbing as hands go around the
/// circle. Replaces any tally already open. Fires the drama scene if the
/// nomination auto-effect is on (the confirm won't re-fire it).
#[utoipa::path(
    post, path = "/game/vote/start", tag = "Game",
    request_body = StartVoteRequest,
    responses(
        (status = 200, description = "Tally started; full game state returned", body = GameStateResponse),
        (status = 400, description = "Not daytime, someone was already executed today, or nominee already nominated"),
        (status = 404, description = "Nominee not found")
    )
)]
async fn start_vote(
    State(state): State<AppState>,
    AppJson(req): AppJson<StartVoteRequest>,
) -> AppResult<Json<GameStateResponse>> {
    let game = state.manager.get_state().await?;
    let is_exile = validate_nomination(&game, &req.player_name, req.nominator.as_deref(), false)?;
    state
        .vote
        .start(req.player_name, req.nominator, is_exile)
        .await;
    // The nomination announcement is the dramatic moment.
    if state.effects.auto_effects().nomination {
        state.effects.trigger(LightingScene::Drama, false).await;
    }
    Ok(Json(build_game_state_response(&state).await?))
}

#[derive(Deserialize, ToSchema)]
pub struct SetVotersRequest {
    /// The complete list of voters selected so far (send the full selection on
    /// every change — this replaces, not appends).
    #[schema(example = json!(["Bob", "Carol"]))]
    pub voters: Vec<String>,
}

/// Update the live tally's voter selection (replaces the whole list). To change
/// one voter, use `POST /game/vote/voter`.
#[utoipa::path(
    post, path = "/game/vote/voters", tag = "Game",
    request_body = SetVotersRequest,
    responses(
        (status = 200, description = "Tally updated; full game state returned", body = GameStateResponse),
        (status = 400, description = "No vote in progress, or a voter is ineligible/duplicated"),
        (status = 404, description = "A voter was not found")
    )
)]
async fn set_vote_voters(
    State(state): State<AppState>,
    AppJson(req): AppJson<SetVotersRequest>,
) -> AppResult<Json<GameStateResponse>> {
    let game = state.manager.get_state().await?;
    let is_exile = state.vote.current().is_some_and(|v| v.is_exile);
    validate_voters(&game, &req.voters, &who_can_vote(&game, is_exile))?;
    if !state.vote.update_voters(|v| *v = req.voters).await {
        return Err(no_vote_open());
    }
    Ok(Json(build_game_state_response(&state).await?))
}

fn no_vote_open() -> AppError {
    AppError::bad_request("No vote in progress").code(ErrorCode::NoVoteOpen)
}

#[derive(Deserialize, ToSchema)]
pub struct SetVoterRequest {
    #[schema(example = "Bob")]
    pub player_name: String,
    /// Whether their hand is up.
    pub voting: bool,
}

/// Raise or lower one player's hand in the live tally.
///
/// Leaves everyone else's alone, so two devices can count together. Safe to
/// repeat.
#[utoipa::path(
    post, path = "/game/vote/voter", tag = "Game",
    request_body = SetVoterRequest,
    responses(
        (status = 200, description = "Tally updated; full game state returned", body = GameStateResponse),
        (status = 400, description = "No vote in progress, or the player can't vote"),
        (status = 404, description = "Player not found")
    )
)]
async fn set_vote_voter(
    State(state): State<AppState>,
    AppJson(req): AppJson<SetVoterRequest>,
) -> AppResult<Json<GameStateResponse>> {
    let game = state.manager.get_state().await?;
    let tally = state.vote.current().ok_or_else(no_vote_open)?;
    if req.voting {
        validate_voters(
            &game,
            std::slice::from_ref(&req.player_name),
            &who_can_vote(&game, tally.is_exile),
        )?;
    } else if game.get_player(&req.player_name).is_none() {
        return Err(AppError::player_not_found(&req.player_name));
    }
    state
        .vote
        .update_voters(|voters| {
            voters.retain(|v| v != &req.player_name);
            if req.voting {
                voters.push(req.player_name);
            }
        })
        .await;
    Ok(Json(build_game_state_response(&state).await?))
}

/// Abandon the live tally without recording anything.
#[utoipa::path(
    post, path = "/game/vote/cancel", tag = "Game",
    responses((status = 200, description = "Tally cleared (safe when none is open)", body = GameStateResponse))
)]
async fn cancel_vote(State(state): State<AppState>) -> AppResult<Json<GameStateResponse>> {
    state.vote.cancel().await;
    Ok(Json(build_game_state_response(&state).await?))
}

#[derive(Deserialize, ToSchema)]
pub struct ConfirmVoteRequest {
    /// Everyone who voted, replacing the tally's selection. Send it to be sure
    /// that what is recorded is what's on your screen.
    pub voters: Option<Vec<String>>,
    /// Counted vote total, to override the tally's own `votes`.
    pub votes: Option<u32>,
    /// The Judge forces the result: `pass` puts the nominee on the block for
    /// good, `fail` keeps them off it. Spends the Judge's ability.
    pub judge: Option<JudgeRuling>,
}

/// Confirm the live tally: records the nomination and resolves the chopping
/// block exactly like `POST /game/nominations`, then clears the tally.
#[utoipa::path(
    post, path = "/game/vote/confirm", tag = "Game",
    request_body = ConfirmVoteRequest,
    responses(
        (status = 200, description = "Vote resolved; outcome plus full game state", body = NominationResponse),
        (status = 400, description = "No vote in progress, or the tally is no longer valid")
    )
)]
async fn confirm_vote(
    State(state): State<AppState>,
    AppJson(req): AppJson<ConfirmVoteRequest>,
) -> AppResult<Json<NominationResponse>> {
    let session = state.vote.clear_silent().ok_or_else(no_vote_open)?;
    // Drama already played at vote/start; don't re-fire on the block change.
    match resolve_nomination(
        &state,
        FinishedVote {
            player_name: &session.player_name,
            nominator: session.nominator.as_deref(),
            voters: req.voters.as_ref().unwrap_or(&session.voters),
            votes: req.votes,
            judge: req.judge,
        },
        true,
    )
    .await
    {
        Ok(outcome) => Ok(Json(NominationResponse {
            outcome,
            state: build_game_state_response(&state).await?,
        })),
        Err(err) => {
            // Leave the tally on screen so the storyteller can fix and retry.
            state.vote.restore(session);
            Err(err)
        }
    }
}

// --- End of day ---

#[derive(Serialize, ToSchema)]
pub struct EndDayResponse {
    /// The player who was executed, if any.
    pub executed: Option<String>,
    #[serde(flatten)]
    pub state: GameStateResponse,
}

#[derive(Deserialize, IntoParams)]
pub struct EndDayParams {
    /// What the execution does to the player: `died` (default), `survived`
    /// (Devil's Advocate, Pacifist, Fool, ...), or `appears_dead` (a Zombuul's
    /// first death: registers as dead but lives on).
    #[serde(default)]
    pub result: ExecutionResult,
    /// Execute this player, whoever is on the block: the votes were miscounted,
    /// or a Virgin's nominator dies at once.
    pub player: Option<String>,
    /// Execute nobody, even with someone on the block.
    #[serde(default)]
    pub nobody: bool,
}

/// End the day: whoever is on the chopping block is executed.
///
/// `player` or `nobody` overrules the block.
/// With an empty block the day is recorded as ending without an execution.
/// Either way nominations close, and ending the day again is a safe no-op. The
/// game stays in day mode for last words — press `POST /game/night/begin` to
/// move on.
#[utoipa::path(
    post, path = "/game/day/end", tag = "Game",
    params(EndDayParams),
    responses(
        (status = 200, description = "Day ended; executed player (if any) plus full game state", body = EndDayResponse),
        (status = 400, description = "It is not daytime, or the day already ended another way"),
        (status = 404, description = "Player not found")
    )
)]
async fn end_day(
    State(state): State<AppState>,
    Query(params): Query<EndDayParams>,
) -> AppResult<Json<EndDayResponse>> {
    let mut executed = None;
    let change = state
        .manager
        .execute(|game| {
            if !game.is_day() {
                return Err(
                    AppError::bad_request("The day has not begun").code(ErrorCode::WrongPhase)
                );
            }
            executed = match &params.player {
                Some(_) if params.nobody => {
                    return Err(AppError::bad_request("Send `player` or `nobody`, not both"));
                }
                Some(name) if game.get_player(name).is_none() => {
                    return Err(AppError::player_not_found(name));
                }
                Some(name) if game.executed_today().as_ref() == Some(name) => {
                    executed = Some(name.clone());
                    return Ok(None);
                }
                Some(_) if game.nominations_closed() && game.day.ended => {
                    return Err(AppError::bad_request("The day has already ended")
                        .code(ErrorCode::NominationsClosed));
                }
                Some(name) => Some(name.clone()),
                None if params.nobody => None,
                None => game.chopping_block().map(|b| b.player_name),
            };
            state.vote.clear_silent();
            Ok(match &executed {
                Some(name) => Some(EventPayload::PlayerExecuted {
                    player_name: name.clone(),
                    result: params.result,
                    cleared_effects: if params.result == ExecutionResult::Died {
                        game.effects_ended_by_death(name)
                    } else {
                        Vec::new()
                    },
                }),
                None if game.day.ended => None,
                None => Some(EventPayload::DayEnded),
            })
        })
        .await?;
    if change.before.living_player_count() > change.after.living_player_count() {
        push_counts(&state, &change.after).await;
        // An execution is a public daytime death.
        if state.effects.auto_effects().death {
            state.effects.trigger(LightingScene::Death, false).await;
        }
    }
    Ok(Json(EndDayResponse {
        executed,
        state: build_game_state_response(&state).await?,
    }))
}
