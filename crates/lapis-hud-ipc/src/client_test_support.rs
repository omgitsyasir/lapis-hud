//! An engine in memory: the client connects over `tokio::io::duplex`.

use std::io;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

use serde_json::{json, Value};
use tokio::io::{duplex, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, DuplexStream};
use tokio::sync::mpsc;

use super::{spawn_with, ClientEvent, ClientHandle, ClientOptions};
use crate::config::{IpcConfig, Token};
use crate::transport::Connect;

pub(crate) const SECRET: &str = "very-secret-token";

/// What the next connection attempt finds.
pub(crate) const UP: u8 = 0;
pub(crate) const DOWN: u8 = 1;
pub(crate) const HANGING: u8 = 2;

#[derive(Debug)]
pub(crate) struct Connector {
    accepted: mpsc::UnboundedSender<DuplexStream>,
    mode: Arc<AtomicU8>,
}

impl Connect for Connector {
    type Stream = DuplexStream;

    async fn connect(&self) -> io::Result<DuplexStream> {
        match self.mode.load(Ordering::SeqCst) {
            UP => {
                let (client, server) = duplex(256 * 1024);
                let gone = |_| io::ErrorKind::NotFound;
                self.accepted.send(server).map_err(gone)?;
                Ok(client)
            }
            DOWN => Err(io::ErrorKind::NotFound.into()),
            _ => std::future::pending().await,
        }
    }
}

pub(crate) struct Engine {
    accepted: mpsc::UnboundedReceiver<DuplexStream>,
    pub(crate) mode: Arc<AtomicU8>,
}

pub(crate) fn token() -> Token {
    token_of(SECRET)
}

pub(crate) fn token_of(secret: &str) -> Token {
    #[cfg(windows)]
    let endpoint = r"\\.\pipe\lapis-0a";
    #[cfg(unix)]
    let endpoint = "/tmp/lapis.sock";
    IpcConfig::new(endpoint, secret).unwrap().token
}

pub(crate) fn start(
    mode: u8,
    options: ClientOptions,
) -> (Engine, ClientHandle, mpsc::Receiver<ClientEvent>) {
    start_with_token(mode, options, token())
}

/// As [`start`], with a token of the caller's: the fixtures' is `fixture-token`.
pub(crate) fn start_with_token(
    mode: u8,
    options: ClientOptions,
    token: Token,
) -> (Engine, ClientHandle, mpsc::Receiver<ClientEvent>) {
    let (sender, accepted) = mpsc::unbounded_channel();
    let mode = Arc::new(AtomicU8::new(mode));
    let connector = Connector {
        accepted: sender,
        mode: Arc::clone(&mode),
    };
    let (handle, events) = spawn_with(connector, token, options);
    (Engine { accepted, mode }, handle, events)
}

impl Engine {
    pub(crate) async fn accept(&mut self) -> Server {
        Server(BufReader::new(self.accepted.recv().await.unwrap()))
    }

    /// Whether the client has let go of the connector without connecting again.
    pub(crate) async fn no_more(&mut self) -> bool {
        self.accepted.recv().await.is_none()
    }

    /// The next connection, after reading its hello and letting it in.
    pub(crate) async fn welcome(&mut self) -> Server {
        let mut server = self.accept().await;
        server.read_hello().await;
        server.send(&hello_ok(1)).await;
        server
    }

    /// As [`Engine::welcome`], with `protocolMinor` `minor` in the answer (IPC 1.3).
    pub(crate) async fn welcome_minor(&mut self, minor: u64) -> Server {
        let mut server = self.accept().await;
        server.read_hello().await;
        server.send(&hello_ok_minor(1, minor)).await;
        server
    }
}

pub(crate) struct Server(BufReader<DuplexStream>);

impl Server {
    pub(crate) async fn read_hello(&mut self) -> Value {
        self.read_line().await
    }

    /// The next line the client wrote, as JSON.
    pub(crate) async fn read_line(&mut self) -> Value {
        let mut line = String::new();
        self.0.read_line(&mut line).await.unwrap();
        serde_json::from_str(&line).unwrap()
    }

    /// Reads the client's own `sessionInfo` after hello (IPC 1.3): always id 1.
    pub(crate) async fn read_boundary(&mut self) {
        let wanted = json!({"jsonrpc": "2.0", "id": 1, "method": "sessionInfo", "params": {}});
        assert_eq!(self.read_line().await, wanted);
    }

    /// Reads the boundary and answers it with [`boundary_info`].
    pub(crate) async fn answer_boundary(&mut self) {
        self.read_boundary().await;
        self.answer(1, boundary_info()).await;
    }

    /// Answers query `id` with `result`.
    pub(crate) async fn answer(&mut self, id: u64, result: Value) {
        let line = json!({"jsonrpc": "2.0", "id": id, "result": result});
        self.send(&line.to_string()).await;
    }

    /// Answers query `id` with an error of `code` and, if given, `data.code`.
    pub(crate) async fn refuse(&mut self, id: u64, code: i64, data: Option<&str>) {
        let mut error = json!({"code": code, "message": "no"});
        if let Some(data) = data {
            error["data"] = json!({"code": data});
        }
        let line = json!({"jsonrpc": "2.0", "id": id, "error": error});
        self.send(&line.to_string()).await;
    }

    pub(crate) async fn send(&mut self, line: &str) {
        let line = format!("{line}\n");
        self.0.get_mut().write_all(line.as_bytes()).await.unwrap();
    }

    /// Writes `text` as it is, without a newline.
    pub(crate) async fn send_raw(&mut self, text: &str) {
        self.0.get_mut().write_all(text.as_bytes()).await.unwrap();
    }

    /// Resolves once the client has let go of the connection.
    pub(crate) async fn closed(mut self) {
        let mut rest = Vec::new();
        let _ = self.0.read_to_end(&mut rest).await;
    }
}

pub(crate) fn hello_ok(version: u64) -> String {
    let result = json!({"protocolVersion": version, "gameId": "game-1", "platform": "steam"});
    json!({"jsonrpc": "2.0", "id": 0, "result": result}).to_string()
}

/// [`hello_ok`] with `protocolMinor` (IPC 1.3).
pub(crate) fn hello_ok_minor(version: u64, minor: u64) -> String {
    let result = json!({"protocolVersion": version, "protocolMinor": minor,
        "gameId": "game-1", "platform": "steam"});
    json!({"jsonrpc": "2.0", "id": 0, "result": result}).to_string()
}

/// The result [`Server::answer_boundary`] answers with.
pub(crate) fn boundary_info() -> Value {
    json!({"startedAt": "2026-01-02T03:04:05Z", "playtimeSeconds": 60,
        "totalPlaytimeSeconds": 600, "attributes": {}})
}

pub(crate) fn hello_refused(code: &str) -> String {
    let error = json!({"code": -32000, "message": code, "data": {"code": code}});
    json!({"jsonrpc": "2.0", "id": 0, "error": error}).to_string()
}

pub(crate) fn notification(method: &str, params: Value) -> String {
    json!({"jsonrpc": "2.0", "method": method, "params": params}).to_string()
}

pub(crate) fn connected() -> ClientEvent {
    ClientEvent::Connected {
        game_id: "game-1".into(),
        platform: Some("steam".into()),
        protocol_minor: None,
    }
}
