//! Routes for managing players in the game.

use std::time::Duration;

use axum::extract::{Path, State};
use axum::Json;
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::alignment::Alignment;
use crate::app::{AppError, AppJson, AppResult, AppState, ErrorCode};
use crate::events::EventPayload;
use crate::game_state::{GameState, PlayerState};
use crate::lighting::LightingScene;
use crate::player::PlayerOut;
use crate::status_effect::{Expiry, IS_THE_LUNATIC};

const ROLE_REVEAL_TIMEOUT_ATTEMPTS: u32 = 100;
const POLLING_INTERVAL_MS: u64 = 100;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(add_player))
        .routes(routes!(add_player_as_traveler))
        .routes(routes!(list_players))
        .routes(routes!(get_player_role))
        .routes(routes!(set_player_alive))
        .routes(routes!(set_player_has_used_dead_vote))
        .routes(routes!(set_player_alignment))
        .routes(routes!(swap_character))
        .routes(routes!(set_character))
        .routes(routes!(reorder_players))
        .routes(routes!(rename_player))
        .routes(routes!(remove_player))
        .routes(routes!(get_player_names))
        .routes(routes!(get_roles_visibility))
        .routes(routes!(set_roles_visibility))
        .routes(routes!(saw_role))
        .routes(routes!(add_status_effect))
        .routes(routes!(remove_status_effect))
}

// --- Helpers ---

fn get_player_or_404<'a>(state: &'a GameState, name: &str) -> AppResult<&'a PlayerState> {
    state
        .get_player(name)
        .ok_or_else(|| AppError::player_not_found(name))
}

fn to_out(state: &GameState, name: &str) -> AppResult<PlayerOut> {
    Ok(state.player_out(get_player_or_404(state, name)?))
}

pub(crate) async fn push_counts(state: &AppState, game: &GameState) {
    let alive = game.living_player_count() as i64;
    let total = game.players.len() as i64;
    state.timer.push_live_activity_update(alive, total).await;
}

fn require_unused_name(game: &GameState, name: &str) -> AppResult<()> {
    if game.get_player(name).is_some() {
        return Err(
            AppError::conflict(format!("Player with name {name} already exists."))
                .code(ErrorCode::NameTaken),
        );
    }
    Ok(())
}

// --- Add player ---

#[derive(Deserialize, ToSchema)]
pub struct AddPlayerRequest {
    #[schema(example = "Alice")]
    pub name: String,
}

/// Add a player to the game with a random role from the pool.
#[utoipa::path(
    post, path = "/players/add", tag = "Players",
    request_body = AddPlayerRequest,
    responses(
        (status = 200, description = "Player added with a random role", body = PlayerOut),
        (status = 400, description = "No roles in pool"),
        (status = 409, description = "Duplicate name")
    )
)]
async fn add_player(
    State(state): State<AppState>,
    AppJson(req): AppJson<AddPlayerRequest>,
) -> AppResult<Json<PlayerOut>> {
    let change = state
        .manager
        .execute(|game| {
            require_unused_name(game, &req.name)?;
            if game.included_role_names.is_empty() {
                return Err(
                    AppError::bad_request("No roles to assign").code(ErrorCode::NoRolesLeft)
                );
            }
            let script = game
                .get_script()
                .ok_or_else(|| AppError::internal("No script loaded"))?;
            // The Drunk and the Lunatic must not learn who they are, so they
            // are never dealt.
            let dealt: Vec<_> = game
                .included_role_names
                .iter()
                .filter_map(|name| script.get_character(name))
                .filter(|c| c.is_dealt())
                .collect();
            // Randomness is resolved here, before the event is recorded.
            let character = dealt.choose(&mut rand::thread_rng()).ok_or_else(|| {
                AppError::bad_request(format!(
                    "Only {} left in the pool, which would give the role away. Add the character \
                     the player should believe they are, then mark them with the \"Is the ...\" \
                     status effect.",
                    game.included_role_names.join(", ")
                ))
                .code(ErrorCode::NoRolesLeft)
            })?;
            Ok(Some(EventPayload::PlayerAdded {
                player_name: req.name.clone(),
                character_name: character.name.clone(),
                alignment: character.alignment.as_str().to_string(),
            }))
        })
        .await?;
    push_counts(&state, &change.after).await;
    Ok(Json(to_out(&change.after, &req.name)?))
}

#[derive(Deserialize, ToSchema)]
pub struct AddTravelerRequest {
    pub name: String,
    pub traveler: String,
}

/// Add a player to the game as a specific (unclaimed) traveler.
#[utoipa::path(
    post, path = "/players/add_traveler", tag = "Players",
    request_body = AddTravelerRequest,
    responses(
        (status = 200, description = "Traveler player added", body = PlayerOut),
        (status = 404, description = "Traveler not found or already claimed"),
        (status = 409, description = "Duplicate name")
    )
)]
async fn add_player_as_traveler(
    State(state): State<AppState>,
    AppJson(req): AppJson<AddTravelerRequest>,
) -> AppResult<Json<PlayerOut>> {
    let change = state
        .manager
        .execute(|game| {
            require_unused_name(game, &req.name)?;
            let traveler = game
                .get_unclaimed_travelers()
                .into_iter()
                .find(|t| t.name == req.traveler)
                .ok_or_else(|| {
                    AppError::not_found(format!("Traveler not found or in game: {}", req.traveler))
                        .code(ErrorCode::CharacterNotFound)
                })?;
            Ok::<_, AppError>(Some(EventPayload::TravelerAdded {
                player_name: req.name.clone(),
                traveler_name: traveler.name.clone(),
                alignment: traveler.alignment.as_str().to_string(),
            }))
        })
        .await?;
    push_counts(&state, &change.after).await;
    Ok(Json(to_out(&change.after, &req.name)?))
}

/// List all players currently in the game.
#[utoipa::path(
    get, path = "/players/list", tag = "Players",
    responses((status = 200, description = "All players", body = [PlayerOut]))
)]
async fn list_players(State(state): State<AppState>) -> AppResult<Json<Vec<PlayerOut>>> {
    let game = state.manager.get_state().await?;
    Ok(Json(
        game.players.iter().map(|p| game.player_out(p)).collect(),
    ))
}

/// Get a single player's revealed role.
///
/// Long-polls (up to ~10s) until `/players/set_visibility` enables role reveal,
/// then returns the player's role. Used by player devices to wait for the
/// storyteller to reveal roles.
#[utoipa::path(
    get, path = "/players/name/{name}", tag = "Players",
    params(("name" = String, Path, description = "Player name")),
    responses(
        (status = 200, description = "Player role (waits up to ~10s for reveal to be enabled)", body = PlayerOut),
        (status = 404, description = "Player not found"),
        (status = 408, description = "Role reveal not enabled within timeout")
    )
)]
async fn get_player_role(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> AppResult<Json<PlayerOut>> {
    let game = state.manager.get_state().await?;
    get_player_or_404(&game, &name)?;

    // Poll for role reveal.
    let mut attempts = 0;
    loop {
        let game = state.manager.get_state().await?;
        if game.should_reveal_roles {
            let mut player = to_out(&game, &name)?;
            // The player isn't told that they are the Drunk or drunk.
            player.true_character = player.character.name.clone();
            player.impairments.clear();
            // A Lunatic believes they are the Demon, evil team included.
            if get_player_or_404(&game, &name)?.has_effect(IS_THE_LUNATIC) {
                player.alignment = player.character.alignment;
            }
            return Ok(Json(player));
        }
        attempts += 1;
        if attempts >= ROLE_REVEAL_TIMEOUT_ATTEMPTS {
            let timeout_seconds =
                ROLE_REVEAL_TIMEOUT_ATTEMPTS as f64 * (POLLING_INTERVAL_MS as f64 / 1000.0);
            return Err(AppError::timeout(format!(
                "Role reveal timed out after {timeout_seconds}s. Check if roles are set to be revealed."
            ))
            .code(ErrorCode::RolesNotRevealed));
        }
        tokio::time::sleep(Duration::from_millis(POLLING_INTERVAL_MS)).await;
    }
}

#[derive(Deserialize, ToSchema)]
pub struct SetPlayerAliveRequest {
    pub name: String,
    pub is_alive: bool,
    /// With `is_alive: false`: the player only registers as dead and really
    /// lives on (a Zombuul's first death).
    #[serde(default)]
    pub secretly_alive: bool,
}

/// Set whether a player is alive (death clears persistent status effects).
#[utoipa::path(
    post, path = "/players/set_alive", tag = "Players",
    request_body = SetPlayerAliveRequest,
    responses(
        (status = 200, description = "Player updated", body = PlayerOut),
        (status = 404, description = "Player not found")
    )
)]
async fn set_player_alive(
    State(state): State<AppState>,
    AppJson(req): AppJson<SetPlayerAliveRequest>,
) -> AppResult<Json<PlayerOut>> {
    let change = state
        .manager
        .execute(|game| {
            let player = get_player_or_404(game, &req.name)?;
            let secretly_alive = req.secretly_alive && !req.is_alive;
            let died = player.is_truly_alive() && !req.is_alive && !secretly_alive;
            Ok::<_, AppError>(Some(EventPayload::PlayerAliveSet {
                player_name: req.name.clone(),
                is_alive: req.is_alive,
                secretly_alive,
                cleared_effects: if died {
                    game.effects_ended_by_death(&req.name)
                } else {
                    Vec::new()
                },
            }))
        })
        .await?;
    let new_state = &change.after;
    push_counts(&state, new_state).await;
    // Night deaths stay secret (they queue for announcement at dawn instead);
    // only public daytime deaths get the automatic scene.
    if new_state.living_player_count() < change.before.living_player_count()
        && new_state.is_day()
        && state.effects.auto_effects().death
    {
        state.effects.trigger(LightingScene::Death, false).await;
    }
    Ok(Json(to_out(new_state, &req.name)?))
}

#[derive(Deserialize, ToSchema)]
pub struct SetDeadVoteRequest {
    pub name: String,
    pub has_used_dead_vote: bool,
}

/// Set whether a dead player has used their one dead vote.
#[utoipa::path(
    post, path = "/players/set_has_used_dead_vote", tag = "Players",
    request_body = SetDeadVoteRequest,
    responses(
        (status = 200, description = "Player updated", body = PlayerOut),
        (status = 404, description = "Player not found")
    )
)]
async fn set_player_has_used_dead_vote(
    State(state): State<AppState>,
    AppJson(req): AppJson<SetDeadVoteRequest>,
) -> AppResult<Json<PlayerOut>> {
    let new_state = state
        .manager
        .execute(|game| {
            get_player_or_404(game, &req.name)?;
            Ok::<_, AppError>(Some(EventPayload::DeadVoteUsedSet {
                player_name: req.name.clone(),
                has_used_dead_vote: req.has_used_dead_vote,
            }))
        })
        .await?
        .after;
    Ok(Json(to_out(&new_state, &req.name)?))
}

#[derive(Deserialize, ToSchema)]
pub struct SetAlignmentRequest {
    pub name: String,
    pub alignment: Alignment,
}

/// Set a player's alignment (good/evil).
#[utoipa::path(
    post, path = "/players/set_alignment", tag = "Players",
    request_body = SetAlignmentRequest,
    responses(
        (status = 200, description = "Player updated", body = PlayerOut),
        (status = 404, description = "Player not found")
    )
)]
async fn set_player_alignment(
    State(state): State<AppState>,
    AppJson(req): AppJson<SetAlignmentRequest>,
) -> AppResult<Json<PlayerOut>> {
    let new_state = state
        .manager
        .execute(|game| {
            get_player_or_404(game, &req.name)?;
            Ok::<_, AppError>(Some(EventPayload::PlayerAlignmentSet {
                player_name: req.name.clone(),
                alignment: req.alignment.as_str().to_string(),
            }))
        })
        .await?
        .after;
    Ok(Json(to_out(&new_state, &req.name)?))
}

#[derive(Deserialize, ToSchema)]
pub struct SwapCharacterRequest {
    pub name1: String,
    pub name2: String,
    /// Whether alignments move with the characters. Defaults to yes before day
    /// 1 (fixing the deal) and no afterwards (e.g. the Barber).
    pub swap_alignments: Option<bool>,
}

#[derive(Serialize, ToSchema)]
pub struct SwapCharacterResponse {
    pub status: String,
    pub player1: PlayerOut,
    pub player2: PlayerOut,
}

/// Swap the characters of two players.
#[utoipa::path(
    post, path = "/players/swap_character", tag = "Players",
    request_body = SwapCharacterRequest,
    responses(
        (status = 200, description = "Characters swapped", body = SwapCharacterResponse),
        (status = 404, description = "One or both players not found")
    )
)]
async fn swap_character(
    State(state): State<AppState>,
    AppJson(req): AppJson<SwapCharacterRequest>,
) -> AppResult<Json<SwapCharacterResponse>> {
    let new_state = state
        .manager
        .execute(|game| {
            get_player_or_404(game, &req.name1)?;
            get_player_or_404(game, &req.name2)?;
            Ok::<_, AppError>(Some(EventPayload::CharactersSwapped {
                name1: req.name1.clone(),
                name2: req.name2.clone(),
                swap_alignments: req.swap_alignments.unwrap_or(game.is_setup()),
            }))
        })
        .await?
        .after;
    Ok(Json(SwapCharacterResponse {
        status: "success".to_string(),
        player1: to_out(&new_state, &req.name1)?,
        player2: to_out(&new_state, &req.name2)?,
    }))
}

#[derive(Deserialize, ToSchema)]
pub struct SetCharacterRequest {
    pub name: String,
    /// The character the player becomes.
    #[schema(example = "Imp")]
    pub character: String,
    /// The player's alignment afterwards. Defaults to the character's own
    /// before day 1, and to keeping the player's afterwards.
    pub alignment: Option<Alignment>,
}

/// Turn a player into a different character.
///
/// For abilities that change one player: the Scarlet Woman or a Minion becoming
/// the Imp, the Pit-Hag, the Fang Gu. Reminders kept up by their old ability
/// end. To trade two players' characters use `/players/swap_character`.
#[utoipa::path(
    post, path = "/players/set_character", tag = "Players",
    request_body = SetCharacterRequest,
    responses(
        (status = 200, description = "Player updated", body = PlayerOut),
        (status = 400, description = "Travelers can't change character, and the Drunk and Lunatic are set with a status effect"),
        (status = 404, description = "Player or character not found")
    )
)]
async fn set_character(
    State(state): State<AppState>,
    AppJson(req): AppJson<SetCharacterRequest>,
) -> AppResult<Json<PlayerOut>> {
    let new_state = state
        .manager
        .execute(|game| {
            let player = get_player_or_404(game, &req.name)?;
            let character = game.get_character(&req.character).ok_or_else(|| {
                AppError::not_found(format!("Character not found: {}", req.character))
                    .code(ErrorCode::CharacterNotFound)
            })?;
            if game.is_traveler(player) {
                return Err(AppError::bad_request(format!(
                    "{} is a traveler and can't change character",
                    req.name
                )));
            }
            if !character.is_dealt() {
                return Err(AppError::bad_request(format!(
                    "Leave {} the character they believe they are and add the \"Is the {}\" \
                     status effect",
                    req.name, character.name
                )));
            }
            let alignment = match req.alignment {
                Some(alignment) => alignment.as_str().to_string(),
                None if game.is_setup() => character.alignment.as_str().to_string(),
                None => player.alignment.clone(),
            };
            Ok(Some(EventPayload::CharacterChanged {
                player_name: req.name.clone(),
                character_name: character.name.clone(),
                alignment,
                cleared_effects: game.effects_ended_by_change(&req.name),
            }))
        })
        .await?
        .after;
    Ok(Json(to_out(&new_state, &req.name)?))
}

#[derive(Deserialize, ToSchema)]
pub struct ReorderPlayersRequest {
    /// Every player's name, clockwise around the circle.
    #[schema(example = json!(["Alice", "Bob", "Carol"]))]
    pub names: Vec<String>,
}

/// Set the seating order.
///
/// Players sit in the order they joined until this is called. Seats decide each
/// player's `living_neighbors`, and seat numbers match the spotlight's.
#[utoipa::path(
    post, path = "/players/reorder", tag = "Players",
    request_body = ReorderPlayersRequest,
    responses(
        (status = 200, description = "Players in their new order", body = [PlayerOut]),
        (status = 400, description = "The list doesn't name every player exactly once")
    )
)]
async fn reorder_players(
    State(state): State<AppState>,
    AppJson(req): AppJson<ReorderPlayersRequest>,
) -> AppResult<Json<Vec<PlayerOut>>> {
    let new_state = state
        .manager
        .execute(|game| {
            let mut given: Vec<&str> = req.names.iter().map(String::as_str).collect();
            let mut seated: Vec<&str> = game.players.iter().map(|p| p.name.as_str()).collect();
            let unchanged = given == seated;
            given.sort_unstable();
            seated.sort_unstable();
            if given != seated {
                return Err(AppError::bad_request(
                    "The seating order must name every player exactly once",
                ));
            }
            Ok((!unchanged).then(|| EventPayload::PlayersReordered {
                names: req.names.clone(),
            }))
        })
        .await?
        .after;
    Ok(Json(
        new_state
            .players
            .iter()
            .map(|p| new_state.player_out(p))
            .collect(),
    ))
}

#[derive(Deserialize, ToSchema)]
pub struct RenamePlayerRequest {
    pub name: String,
    pub new_name: String,
}

/// Rename a player.
#[utoipa::path(
    post, path = "/players/rename", tag = "Players",
    request_body = RenamePlayerRequest,
    responses(
        (status = 200, description = "Player renamed", body = PlayerOut),
        (status = 404, description = "Player not found"),
        (status = 409, description = "Another player already has the new name")
    )
)]
async fn rename_player(
    State(state): State<AppState>,
    AppJson(req): AppJson<RenamePlayerRequest>,
) -> AppResult<Json<PlayerOut>> {
    let new_state = state
        .manager
        .execute(|game| {
            get_player_or_404(game, &req.name)?;
            if req.new_name != req.name {
                require_unused_name(game, &req.new_name)?;
            }
            state.vote.rename(&req.name, &req.new_name);
            Ok::<_, AppError>(Some(EventPayload::PlayerRenamed {
                old_name: req.name.clone(),
                new_name: req.new_name.clone(),
            }))
        })
        .await?
        .after;
    Ok(Json(to_out(&new_state, &req.new_name)?))
}

#[derive(Deserialize, ToSchema)]
pub struct RemovePlayerRequest {
    pub name: String,
}

#[derive(Serialize, ToSchema)]
pub struct RemovePlayerResponse {
    pub status: String,
    pub remaining_players: Vec<String>,
}

/// Remove a player from the game.
#[utoipa::path(
    post, path = "/players/remove", tag = "Players",
    request_body = RemovePlayerRequest,
    responses(
        (status = 200, description = "Player removed", body = RemovePlayerResponse),
        (status = 404, description = "Player not found")
    )
)]
async fn remove_player(
    State(state): State<AppState>,
    AppJson(req): AppJson<RemovePlayerRequest>,
) -> AppResult<Json<RemovePlayerResponse>> {
    let new_state = state
        .manager
        .execute(|game| {
            get_player_or_404(game, &req.name)?;
            Ok::<_, AppError>(Some(EventPayload::PlayerRemoved {
                player_name: req.name.clone(),
            }))
        })
        .await?
        .after;
    push_counts(&state, &new_state).await;
    Ok(Json(RemovePlayerResponse {
        status: "success".to_string(),
        remaining_players: new_state.players.iter().map(|p| p.name.clone()).collect(),
    }))
}

/// List the names of all players in the game.
#[utoipa::path(
    get, path = "/players/names", tag = "Players",
    responses((status = 200, description = "Player names", body = [String]))
)]
async fn get_player_names(State(state): State<AppState>) -> AppResult<Json<Vec<String>>> {
    let game = state.manager.get_state().await?;
    Ok(Json(game.players.iter().map(|p| p.name.clone()).collect()))
}

/// Get whether roles are currently revealed to players.
#[utoipa::path(
    get, path = "/players/visibility", tag = "Players",
    responses((status = 200, description = "Whether roles are revealed", body = bool))
)]
async fn get_roles_visibility(State(state): State<AppState>) -> AppResult<Json<bool>> {
    let game = state.manager.get_state().await?;
    Ok(Json(game.should_reveal_roles))
}

#[derive(Deserialize, ToSchema)]
pub struct SetVisibilityRequest {
    pub should_reveal_roles: bool,
}

/// Set whether roles are revealed to players (unblocks `/players/name/{name}`).
#[utoipa::path(
    post, path = "/players/set_visibility", tag = "Players",
    request_body = SetVisibilityRequest,
    responses((status = 200, description = "New visibility state", body = bool))
)]
async fn set_roles_visibility(
    State(state): State<AppState>,
    AppJson(req): AppJson<SetVisibilityRequest>,
) -> AppResult<Json<bool>> {
    let new_state = state
        .manager
        .dispatch(EventPayload::RoleVisibilitySet {
            should_reveal_roles: req.should_reveal_roles,
        })
        .await?;
    Ok(Json(new_state.should_reveal_roles))
}

#[derive(Deserialize, ToSchema)]
pub struct SawRoleRequest {
    pub name: String,
}

/// Say that a player's role is on the screen of their phone.
///
/// Only for the player's own device, so the storyteller sees who has looked.
#[utoipa::path(
    post, path = "/players/saw_role", tag = "Players",
    request_body = SawRoleRequest,
    responses(
        (status = 200, description = "Everyone who has looked", body = [String]),
        (status = 400, description = "Roles aren't revealed"),
        (status = 404, description = "Player not found")
    )
)]
async fn saw_role(
    State(state): State<AppState>,
    AppJson(req): AppJson<SawRoleRequest>,
) -> AppResult<Json<Vec<String>>> {
    let game = state.manager.get_state().await?;
    let player = get_player_or_404(&game, &req.name)?;
    if !game.should_reveal_roles {
        return Err(
            AppError::bad_request("Roles aren't revealed").code(ErrorCode::RolesNotRevealed)
        );
    }
    state.looks.add(game.game_id, player.id).await;
    Ok(Json(state.looks.names(&game)))
}

/// When a reminder should be removed automatically.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ExpiryChoice {
    Dusk,
    Dawn,
    Never,
}

#[derive(Deserialize, ToSchema)]
pub struct AddStatusEffectRequest {
    pub name: String,
    pub status_effect: String,
    /// The player whose ability caused it. Defaults to the only player whose
    /// character introduces the effect, if there is exactly one.
    pub source: Option<String>,
    /// When to remove it automatically. Defaults to what the source's character
    /// says (e.g. a Poisoner's "Poisoned" lasts until dusk).
    pub expires: Option<ExpiryChoice>,
}

/// Add a status effect (reminder) to a player.
///
/// The same effect from two different sources is kept as two reminders. Mark
/// the Drunk with "Is the Drunk" on the Townsfolk they believe they are, and
/// the Lunatic with "Is the Lunatic" on the Demon they believe they are (which
/// also makes them good).
#[utoipa::path(
    post, path = "/players/add_status_effect", tag = "Players",
    request_body = AddStatusEffectRequest,
    responses(
        (status = 200, description = "Player updated", body = PlayerOut),
        (status = 404, description = "Player or source not found")
    )
)]
async fn add_status_effect(
    State(state): State<AppState>,
    AppJson(req): AppJson<AddStatusEffectRequest>,
) -> AppResult<Json<PlayerOut>> {
    let new_state = state
        .manager
        .execute(|game| {
            get_player_or_404(game, &req.name)?;
            let source = match &req.source {
                Some(source) => Some(get_player_or_404(game, source)?.name.clone()),
                None => game.infer_effect_source(&req.name, &req.status_effect),
            };
            let expires = match req.expires {
                Some(ExpiryChoice::Dusk) => Some(Expiry::Dusk),
                Some(ExpiryChoice::Dawn) => Some(Expiry::Dawn),
                Some(ExpiryChoice::Never) => None,
                None => match &source {
                    Some(source) => game.default_expiry(source, &req.status_effect),
                    None => game.agreed_expiry(&req.status_effect),
                },
            };
            Ok::<_, AppError>(Some(EventPayload::StatusEffectAdded {
                player_name: req.name.clone(),
                effect: req.status_effect.clone(),
                source,
                expires,
            }))
        })
        .await?
        .after;
    Ok(Json(to_out(&new_state, &req.name)?))
}

#[derive(Deserialize, ToSchema)]
pub struct RemoveStatusEffectRequest {
    pub name: String,
    pub status_effect: String,
    /// Remove only the reminder this player caused. Without it, every reminder
    /// with the name is removed.
    pub source: Option<String>,
}

/// Remove a status effect from a player (safe if effect is absent).
#[utoipa::path(
    post, path = "/players/remove_status_effect", tag = "Players",
    request_body = RemoveStatusEffectRequest,
    responses(
        (status = 200, description = "Player updated", body = PlayerOut),
        (status = 404, description = "Player or source not found")
    )
)]
async fn remove_status_effect(
    State(state): State<AppState>,
    AppJson(req): AppJson<RemoveStatusEffectRequest>,
) -> AppResult<Json<PlayerOut>> {
    let new_state = state
        .manager
        .execute(|game| {
            get_player_or_404(game, &req.name)?;
            if let Some(source) = &req.source {
                get_player_or_404(game, source)?;
            }
            Ok::<_, AppError>(Some(EventPayload::StatusEffectRemoved {
                player_name: req.name.clone(),
                effect: req.status_effect.clone(),
                source: req.source.clone(),
            }))
        })
        .await?
        .after;
    Ok(Json(to_out(&new_state, &req.name)?))
}
