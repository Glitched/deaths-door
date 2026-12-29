//! Follows a server's live game state.

use std::time::Duration;

use async_channel::Sender;
use deaths_door::routes::game::GameStateResponse;

/// The server sends something at least every 15 seconds, so this much silence
/// means the connection is gone.
const SILENCE: Duration = Duration::from_secs(35);
const RETRY: Duration = Duration::from_secs(1);

pub enum Update {
    Game(Box<GameStateResponse>),
    /// The connection is down, with the reason. It is being retried.
    Lost(String),
}

/// Send every state from the server at `url` until the receiver is gone.
pub async fn follow(url: String, updates: Sender<Update>) {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .no_proxy()
        .build()
        .expect("a plain HTTP client needs nothing from the system");
    loop {
        let reason = match listen(&client, &url, &updates).await {
            Ok(()) => return,
            Err(reason) => reason,
        };
        if updates.send(Update::Lost(reason)).await.is_err() {
            return;
        }
        tokio::time::sleep(RETRY).await;
    }
}

/// One connection. `Ok` when nobody is listening to `updates` anymore.
async fn listen(
    client: &reqwest::Client,
    url: &str,
    updates: &Sender<Update>,
) -> Result<(), String> {
    let mut reply = client
        .get(format!("{url}/game/stream"))
        .send()
        .await
        .map_err(|_| "Can't reach the server".to_string())?;
    if !reply.status().is_success() {
        return Err("That isn't a Death's Door server".to_string());
    }
    let mut frames = Frames::default();
    loop {
        let bytes = tokio::time::timeout(SILENCE, reply.chunk())
            .await
            .map_err(|_| "The server stopped answering".to_string())?
            .map_err(|_| "The connection dropped".to_string())?
            .ok_or("The server closed the connection")?;
        // Only the latest state matters when several arrive at once.
        let Some(latest) = frames.push(&bytes).pop() else {
            continue;
        };
        let state = serde_json::from_str(&latest).map_err(|error| {
            eprintln!("deaths-door: unreadable state: {error}");
            "The server is a different version of Death's Door".to_string()
        })?;
        if updates.send(Update::Game(Box::new(state))).await.is_err() {
            return Ok(());
        }
    }
}

/// Puts server-sent events back together from the pieces they arrive in.
#[derive(Default)]
pub struct Frames(Vec<u8>);

impl Frames {
    /// The data of each event `bytes` completes. Comments are left out.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.0.extend_from_slice(bytes);
        let mut complete = Vec::new();
        while let Some(end) = self.0.windows(2).position(|pair| pair == b"\n\n") {
            let event: Vec<u8> = self.0.drain(..end + 2).collect();
            let event = String::from_utf8_lossy(&event);
            let data: Vec<&str> = event
                .lines()
                .filter_map(|line| line.strip_prefix("data:"))
                .map(|data| data.strip_prefix(' ').unwrap_or(data))
                .collect();
            if !data.is_empty() {
                complete.push(data.join("\n"));
            }
        }
        complete
    }
}
