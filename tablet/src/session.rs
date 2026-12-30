//! A game being hosted here, or a connection to one elsewhere.

use std::net::{IpAddr, UdpSocket};
use std::path::Path;

use anyhow::{Context as _, Result, bail};
use async_channel::{Receiver, Sender};
use deaths_door::app::{AppState, serve};
use deaths_door::routes::game::GameStateResponse;
use tokio::net::TcpListener;
use tokio::runtime::Runtime;

use crate::link::{self, Failure, Request, Update};

/// Where the server listens, unless `PORT` says otherwise.
pub const DEFAULT_PORT: u16 = 8000;

/// Requests to carry out together, and where the reply goes.
type Change = (Vec<Request>, Sender<Result<GameStateResponse, Failure>>);

/// Ends when dropped: the server stops and the connection closes.
pub struct Session {
    /// The server's address, e.g. "http://192.168.1.20:8000".
    pub url: String,
    /// The port served here, when hosting.
    pub hosting: Option<u16>,
    pub updates: Receiver<Update>,
    changes: Sender<Change>,
    runtime: Option<Runtime>,
}

impl Session {
    /// Serve the games in `database` to this app and to the network.
    pub fn host(database: &Path, port: u16) -> Result<Self> {
        if let Some(folder) = database.parent() {
            std::fs::create_dir_all(folder)
                .with_context(|| format!("Can't create {}", folder.display()))?;
        }
        let database = database
            .to_str()
            .context("The saved games' path isn't text")?;
        let runtime = Runtime::new()?;
        let port = runtime.block_on(async {
            let listener = TcpListener::bind(("0.0.0.0", port))
                .await
                .with_context(|| format!("Port {port} is already in use"))?;
            let port = listener.local_addr()?.port();
            let state = AppState::new(database).context("Can't open the saved games")?;
            tokio::spawn(async move {
                if let Err(error) = serve(listener, state, std::future::pending()).await {
                    eprintln!("deaths-door: the server stopped: {error}");
                }
            });
            anyhow::Ok(port)
        })?;
        Ok(Self::follow(
            runtime,
            format!("http://127.0.0.1:{port}"),
            Some(port),
        ))
    }

    /// Use the server at `address`, as the storyteller typed it.
    pub fn connect(address: &str) -> Result<Self> {
        Ok(Self::follow(Runtime::new()?, server_url(address)?, None))
    }

    fn follow(runtime: Runtime, url: String, hosting: Option<u16>) -> Self {
        let (sender, updates) = async_channel::unbounded();
        runtime.spawn(link::follow(url.clone(), sender));
        let (changes, queue) = async_channel::unbounded::<Change>();
        let to = url.clone();
        runtime.spawn(async move {
            let client = link::client();
            while let Ok((requests, reply)) = queue.recv().await {
                let _ = reply.send(link::send(&client, &to, requests).await).await;
            }
        });
        Self {
            url,
            hosting,
            updates,
            changes,
            runtime: Some(runtime),
        }
    }

    /// Change the game, after every change sent before. Nothing arrives if the
    /// session ends first.
    pub fn send(&self, requests: Vec<Request>) -> Receiver<Result<GameStateResponse, Failure>> {
        let (sender, reply) = async_channel::bounded(1);
        let _ = self.changes.try_send((requests, sender));
        reply
    }

    /// Read something that isn't in the state, such as the journal.
    pub fn read(&self, path: &'static str) -> Receiver<Result<String, String>> {
        let (sender, reply) = async_channel::bounded(1);
        let url = self.url.clone();
        if let Some(runtime) = &self.runtime {
            runtime.spawn(async move {
                let read = link::read(&link::client(), &url, path).await;
                let _ = sender.send(read).await;
            });
        }
        reply
    }

    /// The page to open on the TV. `None` when this device isn't on a network.
    pub fn tv_url(&self) -> Option<String> {
        match self.hosting {
            Some(port) => Some(format!("http://{}:{port}/overlay", network_address()?)),
            None => Some(format!("{}/overlay", self.url)),
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // Dropping it would wait for the server's endless streams.
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

/// "192.168.1.20" → "http://192.168.1.20:8000".
pub fn server_url(address: &str) -> Result<String> {
    let address = address.trim().trim_end_matches('/');
    let address = address.strip_prefix("http://").unwrap_or(address);
    if address.is_empty() {
        bail!("Type the server's address");
    }
    let (host, port) = match address.split_once(':') {
        Some((host, port)) => (
            host,
            port.parse()
                .ok()
                .filter(|port| *port != 0)
                .with_context(|| format!("\"{port}\" isn't a port"))?,
        ),
        None => (address, DEFAULT_PORT),
    };
    let known = |c: char| c.is_ascii_alphanumeric() || c == '.' || c == '-';
    let numeric = host.chars().all(|c| c.is_ascii_digit() || c == '.');
    if host.is_empty() || !host.chars().all(known) || (numeric && host.parse::<IpAddr>().is_err()) {
        bail!("\"{host}\" isn't an address");
    }
    Ok(format!("http://{host}:{port}"))
}

/// This device's address on its network. Asks which address would be used to
/// reach another machine; nothing is sent.
fn network_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    let address = socket.local_addr().ok()?.ip();
    (!address.is_loopback() && !address.is_unspecified()).then_some(address)
}
