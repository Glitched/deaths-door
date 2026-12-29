//! Makes changes safe to retry, and safe to send from an outdated screen.
//!
//! Every `POST` runs alone, so the checks here and the handler's own work can't
//! interleave with another device's change. Two optional headers build on that:
//! `Idempotency-Key` and `If-Match` (both described in the API guide).

use std::collections::VecDeque;

use axum::body::{to_bytes, Body, Bytes};
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, HeaderName, Method, StatusCode, Uri};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use tokio::sync::Mutex;

use crate::app::{AppError, AppState, ErrorCode};

const IDEMPOTENCY_KEY: HeaderName = HeaderName::from_static("idempotency-key");
/// How many keyed requests to remember.
const REMEMBERED: usize = 256;
/// Far above any real request body.
const MAX_BODY: usize = 1024 * 1024;

/// A change that went through, and the reply it got.
struct PastRequest {
    key: String,
    uri: Uri,
    body: Bytes,
    status: StatusCode,
    headers: HeaderMap,
    reply: Bytes,
}

/// Held while a change runs.
#[derive(Default)]
pub struct RequestGuard {
    recent: Mutex<VecDeque<PastRequest>>,
}

fn header_text(headers: &HeaderMap, name: HeaderName) -> Option<String> {
    let value = headers.get(name)?.to_str().ok()?.trim();
    (!value.is_empty()).then(|| value.to_string())
}

pub async fn guard(State(app): State<AppState>, request: Request, next: Next) -> Response {
    if request.method() != Method::POST {
        return next.run(request).await;
    }
    // On its own task, so a client that disconnects halfway can't cancel a
    // change after it is made but before its reply is remembered.
    match tokio::spawn(run_alone(app, request, next)).await {
        Ok(Ok(response)) => response,
        Ok(Err(error)) => error.into_response(),
        Err(_) => AppError::internal("The server hit a bug handling this request").into_response(),
    }
}

async fn run_alone(app: AppState, request: Request, next: Next) -> Result<Response, AppError> {
    let key = header_text(request.headers(), IDEMPOTENCY_KEY);
    let expected_tag = header_text(request.headers(), header::IF_MATCH);
    let uri = request.uri().clone();
    let (parts, body) = request.into_parts();
    let body = to_bytes(body, MAX_BODY)
        .await
        .map_err(|e| AppError::new(StatusCode::PAYLOAD_TOO_LARGE, e.to_string()))?;

    let mut recent = app.guard.recent.lock().await;

    if let Some(past) = key
        .as_ref()
        .and_then(|key| recent.iter().find(|past| &past.key == key))
    {
        if past.uri != uri || past.body != body {
            return Err(AppError::bad_request(
                "This Idempotency-Key was already used for a different request",
            )
            .code(ErrorCode::RequestIdReused));
        }
        return Ok((past.status, past.headers.clone(), past.reply.clone()).into_response());
    }

    if let Some(expected) = expected_tag.filter(|tag| tag != "*") {
        let current = app.manager.get_state().await?.last_event.to_string();
        if expected.trim_matches('"') != current {
            return Err(AppError::new(
                StatusCode::PRECONDITION_FAILED,
                "The game has changed since this screen was loaded",
            )
            .code(ErrorCode::StaleState));
        }
    }

    let response = next
        .run(Request::from_parts(parts, Body::from(body.clone())))
        .await;
    // A request that failed changed nothing, so its retry should run.
    let Some(key) = key.filter(|_| response.status().is_success()) else {
        return Ok(response);
    };
    let (parts, reply) = response.into_parts();
    let reply = to_bytes(reply, usize::MAX)
        .await
        .map_err(|e| AppError::internal(e.to_string()))?;
    if recent.len() == REMEMBERED {
        recent.pop_front();
    }
    recent.push_back(PastRequest {
        key,
        uri,
        body,
        status: parts.status,
        headers: parts.headers.clone(),
        reply: reply.clone(),
    });
    Ok(Response::from_parts(parts, Body::from(reply)))
}
