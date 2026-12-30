//! Routes for game management, night phases, and consolidated state.

use std::collections::{HashMap, HashSet};
use std::convert::Infallible;

use axum::extract::{Query, State};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::Json;
use chrono::{DateTime, Utc};
use futures_core::Stream;
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::alignment::Alignment;
use crate::app::{AppError, AppJson, AppResult, AppState, ErrorCode};
use crate::apply::apply;
use crate::character::CharacterOut;
use crate::effects::ActiveEffect;
use crate::events::{describe_event, EventPayload};
use crate::game_manager::{GameSummary, Snapshot, Transition};
use crate::game_state::{
    game_state_to_included_role_outs, ChoppingBlock, ExecutionResult, Exile, GameOver, GameState,
    Nomination, Phase,
};
use crate::lighting::LightingScene;
use crate::night_info::NightStepOut;
use crate::player::PlayerOut;
use crate::routes::players::push_counts;
use crate::routes::timer::TimerStateResponse;
use crate::script_name::ScriptName;
use crate::scripts::get_script_by_name;
use crate::status_effect::{Expiry, StatusEffectOut};
use crate::vote::VoteInProgress;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(new_game))
        .routes(routes!(deal))
        .routes(routes!(get_game_script))
        .routes(routes!(get_game_script_roles))
        .routes(routes!(get_first_night_steps))
        .routes(routes!(get_other_night_steps))
        .routes(routes!(get_night_steps))
        .routes(routes!(get_status_effects))
        .routes(routes!(get_game_state))
        .routes(routes!(get_night_phase))
        .routes(routes!(set_night_step))
        .routes(routes!(record_shown))
        .routes(routes!(set_first_night))
        .routes(routes!(set_demon_bluffs))
        .routes(routes!(set_chopping_block))
        .routes(routes!(clear_chopping_block))
        .routes(routes!(end_game))
        .routes(routes!(reveal_roles))
        .routes(routes!(get_game_journal))
        .routes(routes!(get_game_history))
        .routes(routes!(rewind_game))
        .routes(routes!(undo))
        .routes(routes!(redo))
        .routes(routes!(list_undone))
        .routes(routes!(fork_game))
        .routes(routes!(load_game))
        .routes(routes!(list_games))
        .routes(routes!(stream_game_state))
}

// --- Shared state serialization ---

/// The full game-state snapshot pushed over SSE and embedded in `/game/state`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct GameStateBase {
    pub game_id: Uuid,
    /// How many events the game has; also its position for rewind and fork.
    /// Goes down on a rewind, so use `revision` to tell which state is newer.
    pub version: i64,
    /// Identifies this exact state of the game. Send it as `If-Match` to have a
    /// change refused if the game has moved on.
    pub state_tag: Uuid,
    pub script_name: String,
    /// Players in seating order, clockwise.
    pub players: Vec<PlayerOut>,
    /// Current night-step bookmark, e.g. "Dusk" or "Imp".
    pub current_night_step: String,
    pub is_first_night: bool,
    pub should_reveal_roles: bool,
    pub status_effects: Vec<StatusEffectOut>,
    /// Roles in the pool not yet assigned to a player.
    pub included_roles: Vec<CharacterOut>,
    /// The Demon's bluffs (good characters shown as "not in play"), resolved to
    /// full character objects. Up to 3; empty if none set. Set via `POST /game/bluffs`.
    pub demon_bluffs: Vec<CharacterOut>,
    /// The player currently on the chopping block, if any. Set via
    /// `POST /game/chopping_block`; cleared automatically when that player dies
    /// or is removed, or when night begins.
    pub chopping_block: Option<ChoppingBlock>,
    /// Night steps for the current phase, filtered to roles in play, with who to
    /// wake and what to show them.
    pub night_steps: Vec<NightStepOut>,
    pub living_player_count: usize,
    /// Votes needed to execute (>= 50% of living players).
    pub execution_threshold: usize,
    /// False with a Voudon in play: `execution_threshold` is then one vote
    /// instead of half the living players.
    pub majority_required: bool,
    pub dead_players_with_vote: Vec<String>,
    /// Whether it is day or night — the app's day/night mode switch. Driven by
    /// `POST /game/day/begin` / `POST /game/night/begin` (and kept coherent
    /// with the night-step bookmark: "Dawn" = day).
    pub phase: Phase,
    /// How many days have begun (0 during setup and the first night).
    pub day_number: u32,
    /// Night deaths not yet announced. Announce each via
    /// `POST /game/day/announce_death` (which also fires the death scene).
    pub deaths_to_announce: Vec<String>,
    /// Nominations resolved today via `POST /game/nominations`. Cleared when
    /// night begins; players listed here can't be nominated again today.
    pub nominations_today: Vec<Nomination>,
    /// Everyone currently allowed to vote: living players plus dead players
    /// holding their one dead vote. During a live tally for a traveler's exile,
    /// everyone.
    pub eligible_voters: Vec<String>,
    /// The vote count at which nominations tied, emptying the chopping block.
    /// The tie stands for the rest of the day: matching it re-ties, only
    /// beating it takes the block. `null` unless a tie is standing.
    pub tied_votes: Option<u32>,
    /// Votes a new nomination needs to put its nominee on the block right
    /// now: the execution threshold, raised above any current block votes or
    /// standing tie. Matching the standing count exactly (re-)ties instead.
    pub votes_to_take_block: u32,
    /// The player executed today or, at night, during the day that just ended.
    pub executed_today: Option<String>,
    /// What that execution did to them.
    pub execution_result: Option<ExecutionResult>,
    /// Whether nominations are over for today (someone was executed, or the day
    /// was ended without an execution).
    pub nominations_closed: bool,
    /// Living players who haven't nominated yet today. Empty with a Bishop in
    /// play, when only the Storyteller nominates.
    pub eligible_nominators: Vec<String>,
    /// The nominations of the day that just ended, during the night after it.
    pub last_day_nominations: Vec<Nomination>,
    /// Calls for exile resolved today.
    pub exiles_today: Vec<Exile>,
    /// Support needed to exile a traveler (>= 50% of all players).
    pub exile_threshold: usize,
    /// Whether a Judge in play can still force a vote's result.
    pub judge_available: bool,
    /// Something the storyteller still has to do today (e.g. the Bishop's
    /// required nomination).
    pub storyteller_note: Option<String>,
    /// Which team won, once the storyteller ended the game via `POST /game/end`.
    pub winner: Option<Alignment>,
    /// A heads-up that the game may be over (demon dead, or two players left
    /// with the demon standing). The storyteller confirms via `POST /game/end`.
    pub game_over_hint: Option<String>,
    /// The same as `game_over_hint`: who would win, and why in a short line.
    /// Keep it off the screen while a death is still to be announced. Stays once
    /// the game has ended, to say why.
    pub game_over: Option<GameOver>,
    /// Whose characters the projector shows after the game, set via
    /// `POST /game/reveal`.
    pub revealed_players: Vec<String>,
}

pub fn game_state_base(state: &GameState) -> GameStateBase {
    GameStateBase {
        game_id: state.game_id,
        version: state.version,
        state_tag: state.last_event,
        script_name: state.script_name.clone(),
        players: state.players.iter().map(|p| state.player_out(p)).collect(),
        current_night_step: state.current_night_step.clone(),
        is_first_night: state.is_first_night,
        should_reveal_roles: state.should_reveal_roles,
        status_effects: state.get_status_effects(),
        included_roles: game_state_to_included_role_outs(state),
        demon_bluffs: state
            .get_demon_bluffs()
            .iter()
            .map(|c| c.to_out())
            .collect(),
        chopping_block: state.chopping_block(),
        night_steps: state.night_steps_out(),
        living_player_count: state.living_player_count(),
        execution_threshold: state.execution_threshold(),
        majority_required: !state.voudon_votes(),
        dead_players_with_vote: state.get_dead_players_with_vote(),
        phase: state.phase,
        day_number: state.day_number,
        deaths_to_announce: state.deaths_to_announce(),
        nominations_today: state.nominations_today(),
        eligible_voters: state.eligible_voters(),
        tied_votes: state.tied_votes,
        votes_to_take_block: state.votes_to_take_block(),
        executed_today: state.executed_today(),
        execution_result: state.day.executions.last().map(|e| e.result),
        nominations_closed: state.nominations_closed(),
        eligible_nominators: state.eligible_nominators(),
        last_day_nominations: state.last_day_nominations(),
        exiles_today: state.exiles_today(),
        exile_threshold: state.exile_threshold(),
        judge_available: state.available_judge().is_some(),
        storyteller_note: state.storyteller_note(),
        winner: state
            .winner
            .as_deref()
            .map(|w| Alignment::from_str(w).unwrap_or(Alignment::Unknown)),
        game_over_hint: state.game_over_hint(),
        game_over: state.game_over(),
        revealed_players: state.revealed_players(),
    }
}

/// Full `/game/state` response: the snapshot plus ephemeral live state (timer,
/// playing scene effect).
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct GameStateResponse {
    /// Goes up with every change to anything here, including the timer and an
    /// open vote. Ignore a state with a lower number than the last one shown.
    pub revision: u64,
    /// Whether `POST /game/redo` has something to restore.
    pub can_redo: bool,
    #[serde(flatten)]
    pub base: GameStateBase,
    pub timer: TimerStateResponse,
    /// Scene effect currently playing (lights/sound), if any. The overlay runs
    /// a matching visual whenever the effect's `id` changes.
    pub active_effect: Option<ActiveEffect>,
    /// The live vote tally, if one is being taken (`/game/vote/*`). The
    /// overlay shows the count climbing as voters are selected.
    pub vote_in_progress: Option<VoteInProgress>,
    /// Who has looked at their role on a phone, sent by `POST /players/saw_role`.
    /// Forgotten when another game starts or the server restarts.
    #[serde(default)]
    pub saw_role: Vec<String>,
}

pub async fn build_game_state_response(state: &AppState) -> AppResult<GameStateResponse> {
    let snapshot = state.manager.snapshot().await?;
    Ok(with_live_state(&snapshot, state).await)
}

/// Combine the game state with the ephemeral live state. The timer, active
/// effect, and live tally are read live, so broadcasts carry the current
/// countdown / scene / vote count. They are read after the revision, so a state
/// is never older than its number says.
async fn with_live_state(snapshot: &Snapshot, app: &AppState) -> GameStateResponse {
    let game = &snapshot.state;
    let mut base = game_state_base(game);
    let vote_in_progress = app.vote.current().map(|v| v.to_out(game));
    if vote_in_progress.as_ref().is_some_and(|v| v.is_exile) {
        base.eligible_voters = game.players.iter().map(|p| p.name.clone()).collect();
    }
    GameStateResponse {
        revision: snapshot.revision,
        can_redo: snapshot.can_redo,
        base,
        timer: TimerStateResponse {
            is_running: app.timer.get_is_running().await,
            seconds: app.timer.get_seconds().await,
        },
        active_effect: app.effects.active(),
        vote_in_progress,
        saw_role: app.looks.names(game),
    }
}

/// Build one SSE frame (same shape as `GET /game/state`).
async fn sse_frame(app: &AppState) -> Option<Result<Event, Infallible>> {
    let state = build_game_state_response(app).await.ok()?;
    let json = serde_json::to_string(&state).ok()?;
    Some(Ok(Event::default().data(json)))
}

// --- New game ---

#[derive(Deserialize, ToSchema)]
pub struct NewGameRequest {
    /// Script/edition id, e.g. `trouble_brewing`.
    #[schema(example = "trouble_brewing")]
    pub script_name: String,
}

#[derive(Serialize, ToSchema)]
pub struct NewGameResponse {
    pub status: String,
    pub script_name: String,
}

/// Start a new game with the given script.
///
/// The new game starts with **no roles** in the pool — add them via
/// `POST /characters/add/multi` before adding players.
#[utoipa::path(
    post, path = "/game/new", tag = "Game",
    request_body = NewGameRequest,
    responses(
        (status = 200, description = "Game created", body = NewGameResponse),
        (status = 404, description = "Unknown script")
    )
)]
async fn new_game(
    State(state): State<AppState>,
    AppJson(req): AppJson<NewGameRequest>,
) -> AppResult<Json<NewGameResponse>> {
    let script_name = ScriptName::from_str(&req.script_name)
        .ok_or_else(|| AppError::not_found("Script not found"))?;
    state.vote.clear_silent();
    state.manager.create_game(script_name.value()).await?;
    Ok(Json(NewGameResponse {
        status: "success".to_string(),
        script_name: script_name.value().to_string(),
    }))
}

#[derive(Deserialize, ToSchema)]
pub struct DealRequest {
    #[schema(example = "trouble_brewing")]
    pub script_name: String,
    /// Everyone playing, clockwise.
    #[schema(example = json!(["Alice", "Bob", "Carol", "Dan", "Erin"]))]
    pub players: Vec<String>,
    /// One character for each player, dealt at random.
    #[schema(example = json!(["Imp", "Baron", "Drunk", "Empath", "Monk"]))]
    pub characters: Vec<String>,
    /// Who the Drunk (or the Lunatic) believes they are, if they are among the
    /// characters.
    #[serde(default)]
    #[schema(example = json!({ "Drunk": "Chef" }))]
    pub believes: HashMap<String, String>,
    /// Up to three good characters for the Demon to claim.
    #[serde(default)]
    #[schema(example = json!(["Soldier", "Mayor", "Slayer"]))]
    pub bluffs: Vec<String>,
}

/// Start a new game with everyone seated and dealt a character, in one call.
///
/// Nothing changes unless all of it is right. The number of each type isn't
/// checked, as that is up to the storyteller. Add travelers afterwards.
#[utoipa::path(
    post, path = "/game/deal", tag = "Game",
    request_body = DealRequest,
    responses(
        (status = 200, description = "Game started; full game state returned", body = GameStateResponse),
        (status = 400, description = "As many characters as players are needed, and the Drunk needs one to believe in"),
        (status = 404, description = "Unknown script or character"),
        (status = 409, description = "Two players share a name")
    )
)]
async fn deal(
    State(state): State<AppState>,
    AppJson(req): AppJson<DealRequest>,
) -> AppResult<Json<GameStateResponse>> {
    let script_name = ScriptName::from_str(&req.script_name)
        .ok_or_else(|| AppError::not_found("Script not found"))?;
    let events = deal_events(script_name, &req)?;
    state.vote.clear_silent();
    let game = state
        .manager
        .create_game_with(script_name.value(), events)
        .await?;
    push_counts(&state, &game).await;
    Ok(Json(build_game_state_response(&state).await?))
}

/// What happens in a new game to seat and deal to everyone.
fn deal_events(script_name: ScriptName, req: &DealRequest) -> AppResult<Vec<EventPayload>> {
    let script = get_script_by_name(script_name.value())
        .ok_or_else(|| AppError::internal("The script isn't loaded"))?;
    let find = |name: &String| {
        script.get_character(name).ok_or_else(|| {
            AppError::not_found(format!("{name} isn't a character of this script"))
                .code(ErrorCode::CharacterNotFound)
        })
    };
    let mut names = HashSet::new();
    if let Some(name) = req.players.iter().find(|name| !names.insert(*name)) {
        return Err(
            AppError::conflict(format!("Two players are called {name}")).code(ErrorCode::NameTaken)
        );
    }
    if req.players.is_empty() || req.players.len() != req.characters.len() {
        return Err(AppError::bad_request(format!(
            "{} players need as many characters, not {}",
            req.players.len(),
            req.characters.len()
        )));
    }
    if req.bluffs.len() > 3 {
        return Err(AppError::bad_request("At most 3 demon bluffs allowed"));
    }

    // Each card with the character it says, and the reminder that says what it
    // really is.
    let mut cards = Vec::new();
    for name in &req.characters {
        let character = find(name)?;
        if character.is_dealt() {
            cards.push((character, None));
            continue;
        }
        let believed = req.believes.get(name).ok_or_else(|| {
            AppError::bad_request(format!("Choose who the {name} believes they are"))
        })?;
        let believed = find(believed)?;
        if !believed.is_dealt() {
            return Err(AppError::bad_request(format!(
                "The {name} can't believe they are the {}",
                believed.name
            )));
        }
        cards.push((believed, Some(character)));
    }
    let bluffs = req.bluffs.iter().map(|b| Ok(find(b)?.name.clone()));
    let bluffs = bluffs.collect::<AppResult<Vec<_>>>()?;

    let mut events = vec![EventPayload::RolesIncluded {
        names: cards.iter().map(|(card, _)| card.name.clone()).collect(),
    }];
    cards.shuffle(&mut rand::thread_rng());
    for (player, (card, really)) in req.players.iter().zip(cards) {
        events.push(EventPayload::PlayerAdded {
            player_name: player.clone(),
            character_name: card.name.clone(),
            alignment: really.unwrap_or(card).alignment.as_str().to_string(),
        });
        if let Some(really) = really {
            events.push(EventPayload::StatusEffectAdded {
                player_name: player.clone(),
                effect: format!("Is the {}", really.name),
                source: None,
                expires: None,
            });
        }
    }
    if !bluffs.is_empty() {
        events.push(EventPayload::DemonBluffsSet { bluffs });
    }
    Ok(events)
}

/// The current game's script id.
#[utoipa::path(get, path = "/game/script/name", tag = "Game", responses((status = 200, body = String)))]
async fn get_game_script(State(state): State<AppState>) -> AppResult<Json<String>> {
    let game = state.manager.get_state().await?;
    Ok(Json(game.script_name))
}

/// All character roles defined by the current script (the full catalog, not the
/// game's pool — for that, use `GET /characters/list`).
#[utoipa::path(get, path = "/game/script/roles", tag = "Game", responses((status = 200, body = [CharacterOut])))]
async fn get_game_script_roles(
    State(state): State<AppState>,
) -> AppResult<Json<Vec<CharacterOut>>> {
    let game = state.manager.get_state().await?;
    let roles = match game.get_script() {
        Some(script) => script.characters.iter().map(|c| c.to_out()).collect(),
        None => Vec::new(),
    };
    Ok(Json(roles))
}

/// First-night steps for the current game (filtered to roles in play).
#[utoipa::path(get, path = "/game/script/night/first", tag = "Game", responses((status = 200, body = [NightStepOut])))]
async fn get_first_night_steps(
    State(state): State<AppState>,
) -> AppResult<Json<Vec<NightStepOut>>> {
    let mut game = state.manager.get_state().await?;
    game.is_first_night = true;
    Ok(Json(game.night_steps_out()))
}

/// Subsequent-night steps for the current game (filtered to roles in play).
#[utoipa::path(get, path = "/game/script/night/other", tag = "Game", responses((status = 200, body = [NightStepOut])))]
async fn get_other_night_steps(
    State(state): State<AppState>,
) -> AppResult<Json<Vec<NightStepOut>>> {
    let mut game = state.manager.get_state().await?;
    game.is_first_night = false;
    Ok(Json(game.night_steps_out()))
}

/// Night steps for the current phase (first vs. other, based on game state).
#[utoipa::path(get, path = "/game/script/night/steps", tag = "Game", responses((status = 200, body = [NightStepOut])))]
async fn get_night_steps(State(state): State<AppState>) -> AppResult<Json<Vec<NightStepOut>>> {
    let game = state.manager.get_state().await?;
    Ok(Json(game.night_steps_out()))
}

/// All status effects currently introduced by characters in the game.
#[utoipa::path(get, path = "/game/status_effects", tag = "Game", responses((status = 200, body = [StatusEffectOut])))]
async fn get_status_effects(
    State(state): State<AppState>,
) -> AppResult<Json<Vec<StatusEffectOut>>> {
    let game = state.manager.get_state().await?;
    Ok(Json(game.get_status_effects()))
}

/// The complete game state in one request (players, night phase, vote info,
/// status effects, and timer). For live updates, prefer the SSE `/game/stream`.
#[utoipa::path(get, path = "/game/state", tag = "Game", responses((status = 200, body = GameStateResponse)))]
async fn get_game_state(State(state): State<AppState>) -> AppResult<Json<GameStateResponse>> {
    Ok(Json(build_game_state_response(&state).await?))
}

// --- Night phase ---

/// Fire the goodnight/morning auto-effects when the night-step bookmark
/// crosses a day/night boundary. Day is when the bookmark sits on "Dawn"
/// (mirroring the chopping-block auto-clear rule); moving between two night
/// steps re-fires nothing.
pub(crate) async fn maybe_phase_auto_effects(state: &AppState, change: &Transition) {
    let auto = state.effects.auto_effects();
    let was_day = change.before.current_night_step == "Dawn";
    let is_day = change.after.current_night_step == "Dawn";
    if was_day && !is_day && auto.goodnight {
        state.effects.trigger(LightingScene::Goodnight, false).await;
    } else if !was_day && is_day && auto.morning {
        state.effects.trigger(LightingScene::Morning, false).await;
    }
}

#[derive(Serialize, ToSchema)]
pub struct NightPhaseResponse {
    pub current_night_step: String,
    pub is_first_night: bool,
}

/// The current night phase (step bookmark + first-night flag).
#[utoipa::path(get, path = "/game/night/phase", tag = "Game", responses((status = 200, body = NightPhaseResponse)))]
async fn get_night_phase(State(state): State<AppState>) -> AppResult<Json<NightPhaseResponse>> {
    let game = state.manager.get_state().await?;
    Ok(Json(NightPhaseResponse {
        current_night_step: game.current_night_step,
        is_first_night: game.is_first_night,
    }))
}

#[derive(Deserialize, ToSchema)]
pub struct SetNightStepRequest {
    /// Night-step name to bookmark, e.g. "Poisoner".
    #[schema(example = "Poisoner")]
    pub step: String,
}

/// Set the current night-step bookmark.
#[utoipa::path(
    post, path = "/game/night/phase/step", tag = "Game",
    request_body = SetNightStepRequest,
    responses((status = 200, body = NightPhaseResponse))
)]
async fn set_night_step(
    State(state): State<AppState>,
    AppJson(req): AppJson<SetNightStepRequest>,
) -> AppResult<Json<NightPhaseResponse>> {
    let change = state
        .manager
        .execute(|game| {
            Ok::<_, AppError>(Some(EventPayload::NightStepSet {
                cleared_effects: game.effects_expiring_at_step(&req.step),
                step: req.step,
            }))
        })
        .await?;
    let new_state = &change.after;
    if !new_state.is_day() {
        state.vote.clear_silent();
    }
    maybe_phase_auto_effects(&state, &change).await;
    Ok(Json(NightPhaseResponse {
        current_night_step: new_state.current_night_step.clone(),
        is_first_night: new_state.is_first_night,
    }))
}

#[derive(Deserialize, ToSchema)]
pub struct SetFirstNightRequest {
    pub is_first_night: bool,
}

/// Toggle the first-night flag (resets the step bookmark to "Dusk").
#[utoipa::path(
    post, path = "/game/night/phase/first_night", tag = "Game",
    request_body = SetFirstNightRequest,
    responses((status = 200, body = NightPhaseResponse))
)]
async fn set_first_night(
    State(state): State<AppState>,
    AppJson(req): AppJson<SetFirstNightRequest>,
) -> AppResult<Json<NightPhaseResponse>> {
    let change = state
        .manager
        .execute(|game| {
            Ok::<_, AppError>(Some(EventPayload::FirstNightSet {
                is_first_night: req.is_first_night,
                // This moves to dusk, which only counts as nightfall from the day.
                cleared_effects: if game.is_day() {
                    game.expiring_effects(Expiry::Dusk)
                } else {
                    Vec::new()
                },
            }))
        })
        .await?;
    let new_state = &change.after;
    state.vote.clear_silent();
    // Toggling the flag resets the bookmark to Dusk, which can cross into night.
    maybe_phase_auto_effects(&state, &change).await;
    Ok(Json(NightPhaseResponse {
        current_night_step: new_state.current_night_step.clone(),
        is_first_night: new_state.is_first_night,
    }))
}

#[derive(Deserialize, ToSchema)]
pub struct InfoShownRequest {
    /// The night step, e.g. "Empath".
    #[schema(example = "Empath")]
    pub step: String,
    /// Who saw it.
    #[schema(example = json!(["Alice"]))]
    pub players: Vec<String>,
    /// What they were shown, in words for the journal.
    #[schema(example = "1")]
    pub shown: String,
}

/// Record what players were shown at a night step. Optional.
///
/// Nothing depends on it. It goes in the journal, and comes back as
/// `previously_shown` on that player's later cards, which helps to keep a drunk
/// or poisoned player's false information consistent.
#[utoipa::path(
    post, path = "/game/night/shown", tag = "Game",
    request_body = InfoShownRequest,
    responses(
        (status = 200, description = "Recorded; full game state returned", body = GameStateResponse),
        (status = 400, description = "No players given, or nothing was shown"),
        (status = 404, description = "Player or night step not found")
    )
)]
async fn record_shown(
    State(state): State<AppState>,
    AppJson(req): AppJson<InfoShownRequest>,
) -> AppResult<Json<GameStateResponse>> {
    if req.players.is_empty() || req.shown.trim().is_empty() {
        return Err(AppError::bad_request("Say who was shown what"));
    }
    state
        .manager
        .execute(|game| {
            if let Some(name) = req.players.iter().find(|n| game.get_player(n).is_none()) {
                return Err(AppError::player_not_found(name));
            }
            let known = game.get_script().is_some_and(|s| {
                s.first_night_steps
                    .iter()
                    .chain(&s.other_night_steps)
                    .any(|step| step.name == req.step)
            });
            if !known {
                return Err(AppError::not_found(format!(
                    "Night step not found: {}",
                    req.step
                )));
            }
            Ok(Some(EventPayload::InfoShown {
                step: req.step.clone(),
                players: req.players.clone(),
                shown: req.shown.trim().to_string(),
            }))
        })
        .await?;
    Ok(Json(build_game_state_response(&state).await?))
}

// --- Demon bluffs ---

#[derive(Deserialize, ToSchema)]
pub struct SetBluffsRequest {
    /// Up to 3 character names to record as the Demon's bluffs (good characters
    /// shown as "not in play"). Names are matched case-insensitively against the
    /// current script. Pass an empty list to clear the bluffs.
    #[schema(example = json!(["Mayor", "Slayer", "Empath"]))]
    pub bluffs: Vec<String>,
}

/// Record the Demon's bluffs (the up-to-3 characters shown as "not in play").
///
/// Each name must be a real character in the current script (matched
/// case-insensitively and stored canonically); unknown roles 404 and more than
/// 3 bluffs 400. The bluffs are persisted as an event and surface, resolved to
/// full character objects, in every state snapshot — including the SSE stream.
#[utoipa::path(
    post, path = "/game/bluffs", tag = "Game",
    request_body = SetBluffsRequest,
    responses(
        (status = 200, description = "Bluffs set; full game state returned", body = GameStateResponse),
        (status = 400, description = "More than 3 bluffs given"),
        (status = 404, description = "A named character is not in the current script")
    )
)]
async fn set_demon_bluffs(
    State(state): State<AppState>,
    AppJson(req): AppJson<SetBluffsRequest>,
) -> AppResult<Json<GameStateResponse>> {
    if req.bluffs.len() > 3 {
        return Err(AppError::bad_request(format!(
            "At most 3 demon bluffs allowed, got {}",
            req.bluffs.len()
        )));
    }
    state
        .manager
        .execute(|game| {
            let script = game
                .get_script()
                .ok_or_else(|| AppError::not_found("No script loaded for the current game"))?;
            // Resolve each name against the current script and store the canonical
            // character name; reject unknown roles so typos surface as a 404.
            let bluffs = req
                .bluffs
                .iter()
                .map(|name| {
                    script
                        .get_character(name)
                        .map(|c| c.name.clone())
                        .ok_or_else(|| {
                            AppError::not_found(format!("Role '{name}' not found in script"))
                                .code(ErrorCode::CharacterNotFound)
                        })
                })
                .collect::<AppResult<Vec<_>>>()?;
            Ok::<_, AppError>(Some(EventPayload::DemonBluffsSet { bluffs }))
        })
        .await?;
    Ok(Json(build_game_state_response(&state).await?))
}

// --- Chopping block ---

#[derive(Deserialize, ToSchema)]
pub struct SetChoppingBlockRequest {
    /// Name of the player to put on the chopping block. Must be a player in
    /// the current game (dead players may be nominated too).
    #[schema(example = "Alice")]
    pub player_name: String,
    /// Vote count that put the player on the block. Optional — record it if you
    /// want it shown on the overlay.
    #[schema(example = 4)]
    pub votes: Option<u32>,
}

/// Put a player on the chopping block (up for execution).
///
/// Replaces any player already on the block. The block clears automatically
/// when the player on it dies or is removed, or when night begins; it can also
/// be cleared explicitly via `POST /game/chopping_block/clear`.
#[utoipa::path(
    post, path = "/game/chopping_block", tag = "Game",
    request_body = SetChoppingBlockRequest,
    responses(
        (status = 200, description = "Chopping block set; full game state returned", body = GameStateResponse),
        (status = 400, description = "The day has already ended"),
        (status = 404, description = "Player not found")
    )
)]
async fn set_chopping_block(
    State(state): State<AppState>,
    AppJson(req): AppJson<SetChoppingBlockRequest>,
) -> AppResult<Json<GameStateResponse>> {
    state
        .manager
        .execute(|game| {
            if game.get_player(&req.player_name).is_none() {
                return Err(AppError::player_not_found(&req.player_name));
            }
            // Setting the block by hand may override a Judge's ruling.
            if game.is_day() && game.nominations_closed() && !game.execution_forced() {
                return Err(AppError::bad_request(match game.executed_today() {
                    Some(name) => format!("{name} was already executed today"),
                    None => "The day has already ended".to_string(),
                })
                .code(ErrorCode::NominationsClosed));
            }
            Ok(Some(EventPayload::ChoppingBlockSet {
                player_name: req.player_name.clone(),
                votes: req.votes,
            }))
        })
        .await?;
    if state.effects.auto_effects().nomination {
        state.effects.trigger(LightingScene::Drama, false).await;
    }
    Ok(Json(build_game_state_response(&state).await?))
}

/// Clear the chopping block, along with any standing tied vote count.
///
/// Safe to call when nothing is on the block and no tie stands — no event is
/// recorded in that case.
#[utoipa::path(
    post, path = "/game/chopping_block/clear", tag = "Game",
    responses((status = 200, description = "Chopping block cleared; full game state returned", body = GameStateResponse))
)]
async fn clear_chopping_block(State(state): State<AppState>) -> AppResult<Json<GameStateResponse>> {
    state
        .manager
        .execute(|game| {
            let standing = game.block.is_some() || game.tied_votes.is_some();
            Ok::<_, AppError>(standing.then_some(EventPayload::ChoppingBlockCleared))
        })
        .await?;
    Ok(Json(build_game_state_response(&state).await?))
}

// --- Game over ---

#[derive(Deserialize, ToSchema)]
pub struct EndGameRequest {
    /// The winning team.
    #[schema(example = "good")]
    pub winner: Alignment,
    /// Allow changing the winner of a game that has already ended.
    #[serde(default)]
    pub change: bool,
}

/// Record the end of the game and which team won.
///
/// The backend surfaces `game_over_hint` in the state when things look
/// game-ending (demon dead, or two players left with the demon standing),
/// but the storyteller makes the call — abilities like the Scarlet Woman can
/// keep a game going. Recorded as an event, so it closes out `/game/journal`;
/// rewind to un-end a game, or send `change` if the other team won.
#[utoipa::path(
    post, path = "/game/end", tag = "Game",
    request_body = EndGameRequest,
    responses(
        (status = 200, description = "Game ended; full game state returned", body = GameStateResponse),
        (status = 400, description = "Winner must be good or evil, or the game already ended")
    )
)]
async fn end_game(
    State(state): State<AppState>,
    AppJson(req): AppJson<EndGameRequest>,
) -> AppResult<Json<GameStateResponse>> {
    if req.winner == Alignment::Unknown {
        return Err(AppError::bad_request("Winner must be good or evil"));
    }
    state
        .manager
        .execute(|game| {
            let unchanged = game.winner.as_deref() == Some(req.winner.as_str());
            if req.change && unchanged {
                return Ok(None);
            }
            if game.winner.is_some() && !req.change {
                return Err(AppError::bad_request(
                    "The game has already ended (rewind to change the outcome)",
                )
                .code(ErrorCode::GameEnded));
            }
            state.vote.clear_silent();
            Ok(Some(EventPayload::GameEnded {
                winner: req.winner.as_str().to_string(),
            }))
        })
        .await?;
    Ok(Json(build_game_state_response(&state).await?))
}

#[derive(Deserialize, ToSchema)]
pub struct RevealRequest {
    /// Everyone whose character to show. Replaces the ones shown before, so an
    /// empty list hides them all.
    #[schema(example = json!(["Alice", "Bob"]))]
    pub players: Vec<String>,
}

/// Show players' characters on the projector once the game is over, one after
/// the other or all at once.
#[utoipa::path(
    post, path = "/game/reveal", tag = "Game",
    request_body = RevealRequest,
    responses(
        (status = 200, description = "Full game state returned", body = GameStateResponse),
        (status = 400, description = "The game isn't over"),
        (status = 404, description = "Player not found")
    )
)]
async fn reveal_roles(
    State(state): State<AppState>,
    AppJson(req): AppJson<RevealRequest>,
) -> AppResult<Json<GameStateResponse>> {
    state
        .manager
        .execute(|game| {
            if game.winner.is_none() {
                return Err(AppError::bad_request(
                    "Characters are only shown once the game has ended",
                ));
            }
            let unknown = req.players.iter().find(|p| game.get_player(p).is_none());
            if let Some(name) = unknown {
                return Err(AppError::player_not_found(name));
            }
            let changed = game.revealed_players() != req.players;
            Ok(changed.then_some(EventPayload::RolesRevealed {
                players: req.players,
            }))
        })
        .await?;
    Ok(Json(build_game_state_response(&state).await?))
}

// --- Journal ---

/// The game as a Markdown story, built from the event log: sections per day
/// and night, one line per event, and the winner if the game has ended.
/// Bookkeeping (role pool, step bookmarks, reveal toggles) is left out.
/// Ready to paste into the group chat.
#[utoipa::path(
    get, path = "/game/journal", tag = "Game",
    responses((status = 200, description = "Markdown journal of the current game", content_type = "text/markdown", body = String))
)]
async fn get_game_journal(
    State(state): State<AppState>,
) -> AppResult<impl axum::response::IntoResponse> {
    let game = state.manager.get_state().await?;
    let events = state.manager.get_history().await?;

    let script = ScriptName::from_str(&game.script_name)
        .map(|s| s.display().to_string())
        .unwrap_or_else(|| game.script_name.clone());
    let date = events
        .first()
        .map(|e| e.timestamp.format(" — %B %-d, %Y").to_string())
        .unwrap_or_default();

    let mut journal = format!("# Blood on the Clocktower: {script}{date}\n");
    journal.push_str("\n## Setup & first night\n");
    // Follow the replayed phase rather than specific events, so games driven by
    // the raw night-step bookmark get their sections too.
    let mut current = GameState::initial(game.game_id, "");
    let mut ending = String::new();
    for event in &events {
        let next = apply(&current, event);
        if next.phase != current.phase {
            journal.push_str(&match next.phase {
                Phase::Day => format!("\n## Day {}\n", next.day_number),
                Phase::Night => format!("\n## Night {}\n", next.day_number + 1),
            });
        }
        current = next;
        match &event.payload {
            EventPayload::DayBegan { cleared_effects }
            | EventPayload::NightBegan { cleared_effects }
            | EventPayload::NightStepSet {
                cleared_effects, ..
            }
            | EventPayload::FirstNightSet {
                cleared_effects, ..
            } => {
                for c in cleared_effects {
                    journal.push_str(&format!("- {}\n", c.describe()));
                }
            }
            EventPayload::PlayersReordered { .. }
            | EventPayload::RoleVisibilitySet { .. }
            | EventPayload::RoleIncluded { .. }
            | EventPayload::RolesIncluded { .. }
            | EventPayload::RoleRemoved { .. }
            | EventPayload::RolesRevealed { .. } => {}
            // The last one counts, if it was corrected.
            EventPayload::GameEnded { winner } => {
                if game.winner.as_ref() == Some(winner) {
                    ending = format!("\n**{}**\n", describe_event(&event.payload));
                }
            }
            payload => {
                journal.push_str(&format!("- {}\n", describe_event(payload)));
            }
        }
    }
    journal.push_str(&ending);

    Ok((
        [(
            axum::http::header::CONTENT_TYPE,
            "text/markdown; charset=utf-8",
        )],
        journal,
    ))
}

// --- Event sourcing endpoints ---

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EventOut {
    /// 1-indexed version produced by this event (use with rewind/fork).
    pub version: i64,
    pub description: String,
    pub event_type: String,
    pub timestamp: String,
    /// The day or night it happened in, e.g. the first night and `1`. What
    /// begins one is part of it.
    pub phase: Phase,
    pub number: u32,
    /// Event-specific payload (fields vary by `event_type`).
    #[schema(value_type = Object)]
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct HistoryResponse {
    pub game_id: String,
    pub version: i64,
    pub events: Vec<EventOut>,
}

/// Full event log for the current game, each with a human-readable description
/// and the version it produced. Use those versions with rewind/fork.
#[utoipa::path(get, path = "/game/history", tag = "Game", responses((status = 200, body = HistoryResponse)))]
async fn get_game_history(State(state): State<AppState>) -> AppResult<Json<HistoryResponse>> {
    let game = state.manager.get_state().await?;
    let events = state.manager.get_history().await?;
    let mut then = GameState::initial(game.game_id, "");
    let event_outs = events
        .into_iter()
        .map(|e| {
            then = apply(&then, &e);
            // Full payload minus the "type" discriminator (matches Python).
            let mut payload = serde_json::to_value(&e.payload).unwrap_or(serde_json::Value::Null);
            if let Some(obj) = payload.as_object_mut() {
                obj.remove("type");
            }
            EventOut {
                version: e.sequence + 1,
                description: describe_event(&e.payload),
                event_type: e.payload.event_type().to_string(),
                timestamp: e.timestamp.to_rfc3339(),
                phase: then.phase,
                number: if then.is_day() {
                    then.day_number
                } else {
                    then.night_number()
                },
                payload,
            }
        })
        .collect();
    Ok(Json(HistoryResponse {
        game_id: game.game_id.to_string(),
        version: game.version,
        events: event_outs,
    }))
}

#[derive(Deserialize, ToSchema)]
pub struct RewindRequest {
    /// Version to rewind to (1-based, inclusive).
    #[schema(example = 5)]
    pub to_version: i64,
}

/// Rewind the current game to a previous version. The later events are kept, and
/// `POST /game/redo` restores them.
#[utoipa::path(
    post, path = "/game/rewind", tag = "Game",
    request_body = RewindRequest,
    responses(
        (status = 200, description = "Rewound state", body = GameStateResponse),
        (status = 400, description = "Version out of range (must be 1..=current)")
    )
)]
async fn rewind_game(
    State(state): State<AppState>,
    AppJson(req): AppJson<RewindRequest>,
) -> AppResult<Json<GameStateResponse>> {
    state.vote.clear_silent();
    state.manager.rewind(req.to_version).await?;
    Ok(Json(build_game_state_response(&state).await?))
}

/// Undo the last event, whatever it was. Undo again to go further back.
#[utoipa::path(
    post, path = "/game/undo", tag = "Game",
    responses(
        (status = 200, description = "The state before the last event", body = GameStateResponse),
        (status = 400, description = "Nothing to undo: the game was only just created")
    )
)]
async fn undo(State(state): State<AppState>) -> AppResult<Json<GameStateResponse>> {
    state.manager.undo().await?;
    state.vote.cancel().await;
    Ok(Json(build_game_state_response(&state).await?))
}

#[derive(Deserialize, IntoParams)]
pub struct RedoParams {
    /// The branch to restore, from `GET /game/undone`. Defaults to the latest.
    pub branch_id: Option<Uuid>,
}

/// Restore what was undone from this point.
///
/// Brings back everything that one undo or rewind removed. If other events were
/// recorded since, undo those first; `GET /game/undone` then lists each version
/// of what happened next.
#[utoipa::path(
    post, path = "/game/redo", tag = "Game",
    params(RedoParams),
    responses(
        (status = 200, description = "The restored state", body = GameStateResponse),
        (status = 400, description = "Nothing was undone from here")
    )
)]
async fn redo(
    State(state): State<AppState>,
    Query(params): Query<RedoParams>,
) -> AppResult<Json<GameStateResponse>> {
    state.manager.redo(params.branch_id).await?;
    state.vote.cancel().await;
    Ok(Json(build_game_state_response(&state).await?))
}

#[derive(Serialize, ToSchema)]
pub struct UndoneBranchOut {
    pub id: Uuid,
    pub undone_at: DateTime<Utc>,
    /// What redoing it brings back, in order.
    pub events: Vec<String>,
}

#[derive(Serialize, ToSchema)]
pub struct UndoneResponse {
    /// Latest first.
    pub branches: Vec<UndoneBranchOut>,
}

/// What `POST /game/redo` can restore from this point.
#[utoipa::path(get, path = "/game/undone", tag = "Game", responses((status = 200, body = UndoneResponse)))]
async fn list_undone(State(state): State<AppState>) -> AppResult<Json<UndoneResponse>> {
    state.manager.get_state().await?;
    let branches = state.manager.get_undone().await?;
    Ok(Json(UndoneResponse {
        branches: branches
            .into_iter()
            .map(|b| UndoneBranchOut {
                id: b.id,
                undone_at: b.undone_at,
                events: b
                    .events
                    .iter()
                    .map(|e| describe_event(&e.payload))
                    .collect(),
            })
            .collect(),
    }))
}

#[derive(Deserialize, ToSchema)]
pub struct ForkRequest {
    /// Version to fork from (1-based, inclusive).
    #[schema(example = 3)]
    pub from_version: i64,
}

#[derive(Serialize, ToSchema)]
pub struct ForkResponse {
    pub new_game_id: String,
    pub version: i64,
}

/// Fork the current game from a version into a new independent game (the
/// original is untouched). The forked game becomes active.
#[utoipa::path(
    post, path = "/game/fork", tag = "Game",
    request_body = ForkRequest,
    responses(
        (status = 200, description = "Forked game", body = ForkResponse),
        (status = 400, description = "Version out of range")
    )
)]
async fn fork_game(
    State(state): State<AppState>,
    AppJson(req): AppJson<ForkRequest>,
) -> AppResult<Json<ForkResponse>> {
    state.vote.clear_silent();
    let new_state = state.manager.fork(req.from_version).await?;
    Ok(Json(ForkResponse {
        new_game_id: new_state.game_id.to_string(),
        version: new_state.version,
    }))
}

#[derive(Deserialize, ToSchema)]
pub struct LoadGameRequest {
    /// UUID of the game to load (from `GET /game/list`).
    pub game_id: String,
}

/// Load a previously saved game by id; it becomes the active game.
#[utoipa::path(
    post, path = "/game/load", tag = "Game",
    request_body = LoadGameRequest,
    responses(
        (status = 200, description = "Loaded state", body = GameStateResponse),
        (status = 400, description = "Invalid or unknown game id")
    )
)]
async fn load_game(
    State(state): State<AppState>,
    AppJson(req): AppJson<LoadGameRequest>,
) -> AppResult<Json<GameStateResponse>> {
    let game_id = Uuid::parse_str(&req.game_id).map_err(|_| {
        AppError::bad_request(format!("Invalid game ID: {}", req.game_id))
            .code(ErrorCode::GameNotFound)
    })?;
    state.vote.clear_silent();
    state.manager.load_game(game_id).await?;
    Ok(Json(build_game_state_response(&state).await?))
}

#[derive(Serialize, ToSchema)]
pub struct GameListResponse {
    pub game_ids: Vec<String>,
    /// The same games with enough to tell them apart, most recent first.
    pub games: Vec<GameSummary>,
}

/// List all saved games. Use with `POST /game/load` to switch games.
#[utoipa::path(get, path = "/game/list", tag = "Game", responses((status = 200, body = GameListResponse)))]
async fn list_games(State(state): State<AppState>) -> AppResult<Json<GameListResponse>> {
    let ids = state.manager.list_games().await?;
    Ok(Json(GameListResponse {
        game_ids: ids.iter().map(|g| g.to_string()).collect(),
        games: state.manager.game_summaries().await?,
    }))
}

/// Stream game-state changes via Server-Sent Events.
///
/// Emits the same JSON as `GET /game/state` in each `data:` frame: once on
/// connect, then again after every change, including each second of a running
/// timer. Prefer this over polling.
#[utoipa::path(
    get, path = "/game/stream", tag = "Game",
    responses((
        status = 200,
        description = "SSE stream; each event's data is a game-state JSON object",
        content_type = "text/event-stream",
        body = GameStateResponse
    ))
)]
async fn stream_game_state(
    State(state): State<AppState>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = state.manager.subscribe();

    // Full state immediately on connect.
    let initial_event = sse_frame(&state).await;

    // Then a frame on every game mutation and every timer change. A frame shows
    // the state as it is by then, so a slow client catches up at once.
    let app = state.clone();
    let updates = BroadcastStream::new(rx)
        .then(move |_| {
            let app = app.clone();
            async move { sse_frame(&app).await }
        })
        .filter_map(|frame| frame);

    let stream = tokio_stream::iter(initial_event).chain(updates);
    Sse::new(stream).keep_alive(KeepAlive::default())
}
