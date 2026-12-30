//! Application wiring: shared state, error type, and the axum router.

use std::future::Future;
use std::sync::Arc;

use axum::body::to_bytes;
use axum::extract::{FromRequest, Request};
use axum::http::{header, StatusCode};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use serde_json::json;
use tokio::net::TcpListener;
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::{DefaultMakeSpan, DefaultOnResponse, TraceLayer};
use tracing::Level;
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;

use crate::effects::EffectsEngine;
use crate::error::{GameError, StoreError};
use crate::event_store::EventStore;
use crate::game_manager::GameManager;
use crate::lighting::LightingManager;
use crate::looks::RoleLooks;
use crate::request_guard::{self, RequestGuard};
use crate::routes;
use crate::timer_state::TimerState;
use crate::vote::VoteSession;

/// Shared application state, injected into handlers via `State<AppState>`.
#[derive(Clone)]
pub struct AppState {
    pub manager: Arc<GameManager>,
    pub timer: Arc<TimerState>,
    pub lighting: Arc<LightingManager>,
    pub effects: Arc<EffectsEngine>,
    /// The live vote tally, if one is being taken (ephemeral, like the timer).
    pub vote: Arc<VoteSession>,
    /// Who has looked at their role on a phone (ephemeral too).
    pub looks: Arc<RoleLooks>,
    /// Runs changes one at a time and remembers recent ones, for safe retries.
    pub guard: Arc<RequestGuard>,
}

impl AppState {
    /// Build state backed by a SQLite database at `db_path`.
    pub fn new(db_path: &str) -> Result<Self, StoreError> {
        let store = EventStore::open(db_path)?;
        Ok(Self::with_store(store))
    }

    /// Build state backed by an arbitrary [`EventStore`] (e.g. in-memory tests).
    pub fn with_store(store: EventStore) -> Self {
        let manager = Arc::new(GameManager::new(store));
        let timer = Arc::new(TimerState::new(Arc::clone(&manager)));
        timer.spawn_ticker();
        let lighting = Arc::new(LightingManager::new());
        let effects = Arc::new(EffectsEngine::new(
            Arc::clone(&lighting),
            Arc::clone(&manager),
        ));
        let vote = Arc::new(VoteSession::new(Arc::clone(&manager)));
        let looks = Arc::new(RoleLooks::new(Arc::clone(&manager)));
        AppState {
            manager,
            timer,
            lighting,
            effects,
            vote,
            looks,
            guard: Arc::new(RequestGuard::default()),
        }
    }
}

/// Why a request failed, for clients to act on. `detail` is for people to read
/// and may be reworded; these values don't change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// The request is malformed, or a value in it isn't allowed.
    InvalidRequest,
    NotFound,
    Internal,
    /// The game changed since the state named in `If-Match`. Nothing was done.
    StaleState,
    /// The `Idempotency-Key` was already used for a different request.
    RequestIdReused,
    PlayerNotFound,
    CharacterNotFound,
    /// Another player already has the name.
    NameTaken,
    /// It is day and the request needs night, or the other way round.
    WrongPhase,
    /// The game already has a winner.
    GameEnded,
    NoVoteOpen,
    /// The player was already nominated (or their exile called) today.
    AlreadyNominated,
    NominationsClosed,
    /// The nominator is dead, already nominated today, or a Bishop is in play.
    CannotNominate,
    /// A voter has no vote to give.
    CannotVote,
    JudgeCannotRule,
    /// The role pool is empty.
    NoRolesLeft,
    /// The player isn't in `deaths_to_announce`.
    NotAwaitingAnnouncement,
    /// Roles weren't revealed before the long poll ran out; ask again.
    RolesNotRevealed,
    /// The version to rewind or fork to doesn't exist.
    InvalidVersion,
    GameNotFound,
    NothingToRedo,
}

/// The body of every error response.
#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorBody {
    /// What went wrong, in words.
    pub detail: String,
    pub code: ErrorCode,
}

/// An error that maps to an HTTP status and an [`ErrorBody`].
#[derive(Debug)]
pub struct AppError {
    pub status: StatusCode,
    pub detail: String,
    pub code: ErrorCode,
}

impl AppError {
    pub fn new(status: StatusCode, detail: impl Into<String>) -> Self {
        AppError {
            status,
            detail: detail.into(),
            code: match status {
                StatusCode::NOT_FOUND => ErrorCode::NotFound,
                s if s.is_server_error() => ErrorCode::Internal,
                _ => ErrorCode::InvalidRequest,
            },
        }
    }
    /// Give a more specific code than the status implies.
    pub fn code(self, code: ErrorCode) -> Self {
        AppError { code, ..self }
    }
    pub fn player_not_found(name: &str) -> Self {
        Self::not_found(format!("Player not found: {name}")).code(ErrorCode::PlayerNotFound)
    }
    pub fn bad_request(detail: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, detail)
    }
    pub fn not_found(detail: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, detail)
    }
    pub fn conflict(detail: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, detail)
    }
    pub fn timeout(detail: impl Into<String>) -> Self {
        Self::new(StatusCode::REQUEST_TIMEOUT, detail)
    }
    pub fn internal(detail: impl Into<String>) -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, detail)
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let body = ErrorBody {
            detail: self.detail,
            code: self.code,
        };
        (self.status, Json(body)).into_response()
    }
}

/// Map domain errors to HTTP responses, so handlers can use `?` directly.
impl From<GameError> for AppError {
    fn from(err: GameError) -> Self {
        match err {
            // Validation failures the caller can fix.
            GameError::InvalidVersion(_) => {
                AppError::bad_request(err.to_string()).code(ErrorCode::InvalidVersion)
            }
            GameError::GameNotFound(_) => {
                AppError::bad_request(err.to_string()).code(ErrorCode::GameNotFound)
            }
            GameError::NothingToRedo => {
                AppError::bad_request(err.to_string()).code(ErrorCode::NothingToRedo)
            }
            // Internal invariants / storage problems.
            GameError::NoActiveGame | GameError::EmptyReplay | GameError::Storage(_) => {
                AppError::internal(err.to_string())
            }
        }
    }
}

impl From<StoreError> for AppError {
    fn from(err: StoreError) -> Self {
        AppError::internal(err.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;

/// A `Json` request extractor whose rejection renders as our `{"detail": ...}`
/// error shape, so malformed or ill-typed request bodies return the same error
/// format as everything else.
pub struct AppJson<T>(pub T);

impl<T, S> FromRequest<S> for AppJson<T>
where
    T: serde::de::DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        match Json::<T>::from_request(req, state).await {
            Ok(Json(value)) => Ok(AppJson(value)),
            Err(rejection) => Err(AppError::new(rejection.status(), rejection.body_text())),
        }
    }
}

/// Give errors raised outside our handlers (a bad path parameter, a wrong
/// method, a panic) the same JSON body as the rest.
async fn json_errors(response: Response) -> Response {
    let status = response.status();
    let is_json = response
        .headers()
        .get(header::CONTENT_TYPE)
        .is_some_and(|v| v.as_bytes().starts_with(b"application/json"));
    if is_json || !(status.is_client_error() || status.is_server_error()) {
        return response;
    }
    let body = to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap_or_default();
    let detail = match String::from_utf8_lossy(&body).trim() {
        "" => status.canonical_reason().unwrap_or("Error").to_string(),
        text => text.to_string(),
    };
    AppError::new(status, detail).into_response()
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok", "version": "0.0.1" }))
}

/// OpenAPI document for the Death's Door API. The human-readable usage guide
/// lives in the `info.description` below (served at `/openapi.json`).
#[derive(OpenApi)]
#[openapi(
    info(
        title = "Death's Door — Blood on the Clocktower API",
        version = "1.0.0",
        description = r#"
A Blood on the Clocktower game-management API.

## Setup workflow (important)

A new game starts with an **empty role pool**. The usual sequence is:

1. `POST /game/new` with a `script_name` (e.g. `trouble_brewing`).
2. `POST /characters/add/multi` to build the role pool.
3. `POST /players/add` for each player — each is assigned a **random** role from the pool, which is then removed from the pool. Use `POST /players/add_traveler` to assign a specific traveler instead.
4. `POST /players/set_visibility` with `{ "should_reveal_roles": true }` when roles should become visible. Until then, `GET /players/name/{name}` long-polls (~10s) and returns 408 if reveal is never enabled. Once a role is on the screen, the phone sends `POST /players/saw_role`, and the state lists the player in `saw_role`.

## Real-time updates

`GET /game/stream` is a Server-Sent Events stream: each `data:` frame is the same JSON as `/game/state`, sent on connect and after every change, including each second of a running timer. REST endpoints remain available for polling.

Every state carries a `revision` that only goes up, even across rewinds and server restarts. Ignore a state whose `revision` is lower than the last one you showed: responses and stream frames can arrive out of order.

## Safe retries and outdated screens

Two optional headers work on every `POST`:

- `Idempotency-Key`: any unique string, such as a UUID. If a reply gets lost, send the same request with the same key: a change that already happened isn't made again, and you get the original reply. Keys are remembered for the last 256 requests, until the server restarts.
- `If-Match`: the `state_tag` of the state on screen. If the game has changed since, nothing happens and the reply is 412 with code `stale_state`. Worth sending with rewinds and other changes that would be wrong on an old screen. The timer and an open vote tally don't change the tag.

## Event sourcing

Every mutation is an event. `GET /game/history` returns the log with the version each event produced; `POST /game/rewind` and `POST /game/fork` operate on those versions. Nothing is lost by going back: `POST /game/undo` steps back once, and `POST /game/redo` returns to what was undone while `can_redo` is true.

## Errors

All errors share the shape `{ "detail": "<message>", "code": "<code>" }`. Show `detail` to people and act on `code`, whose values are listed under `ErrorCode`. Common statuses: 400 (validation), 404 (not found), 408 (role-reveal timeout), 409 (duplicate player), 412 (outdated `If-Match`), 422 (malformed or ill-typed request body).
"#
    ),
    tags(
        (name = "Game", description = "Create/manage games, night phases, history, and the SSE stream."),
        (name = "Players", description = "Add/remove players, set status, swap roles, control role visibility."),
        (name = "Characters", description = "Manage the role pool players are drawn from."),
        (name = "Scripts", description = "Browse scripts/editions and their characters and travelers."),
        (name = "Timer", description = "Countdown timer for discussion phases plus APNS push-token registration."),
        (name = "Sounds", description = "Play sound effects."),
        (name = "Lighting", description = "DMX lighting scenes, fixtures, and player spotlights.")
    )
,
    components(schemas(ErrorBody, ErrorCode))
)]
struct ApiDoc;

/// Document what applies to every endpoint: the error body, and the headers
/// that work on any change.
fn finish_spec(api: utoipa::openapi::OpenApi) -> serde_json::Value {
    let mut spec = serde_json::to_value(api).unwrap_or_default();
    let error = json!({
        "application/json": { "schema": { "$ref": "#/components/schemas/ErrorBody" } }
    });
    let headers = [
        (
            "Idempotency-Key",
            "Unique per change; repeating it returns the first reply instead of making the change again.",
        ),
        (
            "If-Match",
            "The `state_tag` this change is based on; 412 if the game has moved on.",
        ),
    ]
    .map(|(name, description)| {
        json!({
            "name": name, "in": "header", "required": false,
            "description": description, "schema": { "type": "string" }
        })
    });
    let paths = spec["paths"].as_object_mut().into_iter().flatten();
    for (_, item) in paths {
        for (method, operation) in item.as_object_mut().into_iter().flatten() {
            let Some(operation) = operation.as_object_mut() else {
                continue;
            };
            if method == "post" {
                let parameters = operation.entry("parameters").or_insert_with(|| json!([]));
                if let Some(parameters) = parameters.as_array_mut() {
                    parameters.extend(headers.iter().cloned());
                }
                // Operations also served as GET need an ID of their own.
                if let Some(id) = operation.get("operationId").and_then(|id| id.as_str()) {
                    if id.ends_with("_timer") || id == "add_seconds" {
                        operation.insert("operationId".into(), json!(format!("{id}_post")));
                    }
                }
            }
            let responses = operation.entry("responses").or_insert_with(|| json!({}));
            if let Some(responses) = responses.as_object_mut() {
                for (status, response) in responses.iter_mut() {
                    if status.starts_with(['4', '5']) && response.get("content").is_none() {
                        response["content"] = error.clone();
                    }
                }
                responses.entry("default").or_insert_with(
                    || json!({ "description": "Any other error", "content": error.clone() }),
                );
            }
        }
    }
    spec
}

/// Answer requests on `listener` until `shutdown` resolves.
pub async fn serve(
    listener: TcpListener,
    state: AppState,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    axum::serve(listener, build_router(state))
        .with_graceful_shutdown(shutdown)
        .await
}

/// Build the full application router.
pub fn build_router(state: AppState) -> Router {
    let (router, api) = OpenApiRouter::with_openapi(ApiDoc::openapi())
        .merge(routes::sounds::router())
        .merge(routes::scripts::router())
        .merge(routes::game::router())
        .merge(routes::day::router())
        .merge(routes::timer::router())
        .merge(routes::players::router())
        .merge(routes::characters::router())
        .merge(routes::lights::router())
        .split_for_parts();

    let spec = finish_spec(api);
    let files = crate::config::resource_dir().join("static");
    let router = router
        .route("/health", get(health))
        .route(
            "/openapi.json",
            get(move || {
                let spec = spec.clone();
                async move { Json(spec) }
            }),
        )
        .route_service("/reveal", ServeFile::new(files.join("role.html")))
        // SSE inspector: raw game-state dump for debugging.
        .route_service("/debug", ServeFile::new(files.join("debug.html")))
        .nest_service("/static", ServeDir::new(&files))
        // Serve the built frontend (if present) as a fallback so API routes win.
        // Unknown paths fall back to index.html (with a 200) so the SPA's
        // client-side routes (e.g. /overlay) work when served from the backend.
        .fallback_service(
            ServeDir::new(files.join("app")).fallback(ServeFile::new(files.join("app/index.html"))),
        )
        .layer(middleware::from_fn_with_state(
            state.clone(),
            request_guard::guard,
        ))
        .with_state(state);

    router
        // A panic in a handler becomes a 500 and the server stays up.
        .layer(CatchPanicLayer::new())
        .layer(middleware::map_response(json_errors))
        // Log method/path/status/latency for every request.
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(DefaultMakeSpan::new().level(Level::INFO))
                .on_response(DefaultOnResponse::new().level(Level::INFO)),
        )
        .layer(CorsLayer::permissive())
}
