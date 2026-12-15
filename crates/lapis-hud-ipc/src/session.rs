//! One connection: the handshake, then what the engine says until it ends.

use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;
use tokio::time::timeout;

use crate::config::Token;
use crate::frame::read_line;
use crate::protocol::{decode, encode_hello, Incoming, ServerNotification, PROTOCOL_VERSION};
use crate::surface::{ERROR_RUN_OVER, ERROR_SHUTTING_DOWN, ERROR_TOO_MANY_CONNECTIONS};
use crate::ClientEvent;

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
    reader: BufReader<S>,
    pub(crate) game_id: String,
    early: Vec<ServerNotification>,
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
    let mut reader = BufReader::new(stream);
    let writer = reader.get_mut();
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
        match decode(&line) {
            Incoming::HelloOk {
                protocol_version,
                game_id,
            } => {
                if protocol_version != PROTOCOL_VERSION {
                    return Err(Failure::Unsupported);
                }
                return Ok(Session {
                    reader,
                    game_id,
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
            Incoming::Notification(_) | Incoming::Ignored => {}
        }
    }
}

impl<S: AsyncRead + Unpin> Session<S> {
    /// Passes on what the engine says until the connection ends. False once nobody listens.
    pub(crate) async fn forward(mut self, events: &mpsc::Sender<ClientEvent>) -> bool {
        for told in self.early.drain(..) {
            if events.send(told.into()).await.is_err() {
                return false;
            }
        }
        let mut line = Vec::new();
        while matches!(read_line(&mut self.reader, &mut line).await, Ok(true)) {
            if let Incoming::Notification(told) = decode(&line) {
                if events.send(told.into()).await.is_err() {
                    return false;
                }
            }
        }
        true
    }
}
