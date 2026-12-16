//! One connection's handshake. What follows it is in `serve.rs`.

use std::time::Duration;

use lapis_ipc_types::PROTOCOL_VERSION;
use tokio::io::{split, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader, ReadHalf, WriteHalf};
use tokio::time::timeout;

use crate::config::Token;
use crate::frame::read_line;
use crate::surface::{ERROR_RUN_OVER, ERROR_SHUTTING_DOWN, ERROR_TOO_MANY_CONNECTIONS};
use crate::wire::{decode, encode_hello, Incoming, ServerNotification};

/// Notifications kept when they arrive ahead of the answer to `hello`.
const MAX_EARLY: usize = 64;

/// Why a connection got no further than the handshake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Failure {
    /// Closed or refused without an answer: the token or its run is no good.
    Rejected,
    /// Worth another try however often it happens.
    Transient,
    /// The engine says the run is over or that it is shutting down.
    Over,
    /// The engine speaks another version.
    Unsupported,
}

/// A connection that has said hello.
#[derive(Debug)]
pub(crate) struct Session<S> {
    pub(crate) reader: BufReader<ReadHalf<S>>,
    pub(crate) writer: WriteHalf<S>,
    pub(crate) game_id: String,
    /// The game's own platform, from engines of IPC 1.1 on.
    pub(crate) platform: Option<String>,
    /// `protocolMinor` from the `hello` answer, since IPC 1.3.
    pub(crate) protocol_minor: Option<u32>,
    pub(crate) early: Vec<ServerNotification>,
}

/// Says hello on `stream` and waits at most `patience` for the answer.
pub(crate) async fn greet<S: AsyncRead + AsyncWrite + Unpin>(
    stream: S,
    token: &Token,
    patience: Duration,
) -> Result<Session<S>, Failure> {
    let answered = timeout(patience, handshake(stream, token)).await;
    answered.unwrap_or(Err(Failure::Transient))
}

async fn handshake<S: AsyncRead + AsyncWrite + Unpin>(
    stream: S,
    token: &Token,
) -> Result<Session<S>, Failure> {
    let (reader, mut writer) = split(stream);
    let mut reader = BufReader::new(reader);
    let sent = async {
        writer.write_all(&encode_hello(token)).await?;
        writer.flush().await
    };
    sent.await.map_err(|_| Failure::Rejected)?;

    let (mut line, mut early) = (Vec::new(), Vec::new());
    loop {
        if !matches!(read_line(&mut reader, &mut line).await, Ok(true)) {
            return Err(Failure::Rejected);
        }
        match decode(&line, true) {
            Incoming::HelloOk {
                protocol_version,
                game_id,
                platform,
                protocol_minor,
            } => {
                if protocol_version != PROTOCOL_VERSION {
                    return Err(Failure::Unsupported);
                }
                return Ok(Session {
                    reader,
                    writer,
                    game_id,
                    platform,
                    protocol_minor,
                    early,
                });
            }
            Incoming::HelloError { code } => {
                return Err(match code.as_deref() {
                    Some(ERROR_TOO_MANY_CONNECTIONS) => Failure::Transient,
                    Some(ERROR_RUN_OVER | ERROR_SHUTTING_DOWN) => Failure::Over,
                    _ => Failure::Rejected,
                });
            }
            Incoming::Notification(told) if early.len() < MAX_EARLY => early.push(told),
            Incoming::Notification(_) | Incoming::Response { .. } | Incoming::Ignored => {}
        }
    }
}
