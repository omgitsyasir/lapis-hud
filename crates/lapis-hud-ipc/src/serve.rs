//! A connection after its handshake: what the engine says, the queries the HUD asks, and
//! their answers, until the connection ends. From IPC 1.3 the first request after `hello`
//! is the client's own `sessionInfo`, the end of the arrival notices (`arrival.rs`).

use std::io;

use tokio::io::{AsyncBufRead, AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc;
use tokio::time::{sleep_until, timeout, Instant};

use crate::arrival::{ends_arrival, Boundary};
use crate::frame::read_line;
use crate::queries::Query;
use crate::query::{MenuAnswer, MenuRequest, QueryFailure};
use crate::rpc::{failed, Admit, Calls};
use crate::session::Session;
use crate::wire::{decode, encode_query, Incoming};
use crate::{ClientEvent, ClientOptions};

impl<S: AsyncRead + AsyncWrite + Unpin> Session<S> {
    /// Passes on what the engine says and asks what `queries` brings, until the connection
    /// ends; then every query still waiting is answered [`QueryFailure::Lost`]. False once
    /// nobody listens.
    pub(crate) async fn serve(
        self,
        events: &mpsc::Sender<ClientEvent>,
        queries: &mut mpsc::Receiver<Query>,
        options: &ClientOptions,
    ) -> bool {
        let Session {
            reader,
            mut writer,
            early,
            protocol_minor,
            ..
        } = self;
        for told in early {
            if events.send(told.into()).await.is_err() {
                return false;
            }
        }
        let mut calls = Calls::new(options.request_timeout, Instant::now());
        // `read_line` keeps a part-read line in its buffer, so it is never dropped midway:
        // the same read goes on across the other branches until it completes.
        let mut reading = Box::pin(next_line(reader, Vec::new()));
        let mut asking = true;
        let mut boundary = Boundary::new(protocol_minor);
        let mut arrival_open = ends_arrival(protocol_minor);
        loop {
            // Queries out of time are answered first: a full queue past its first deadline
            // would otherwise arm the retry below at once, again and again, until the
            // deadline branch ran.
            if !answer_all(events, calls.expired(Instant::now())).await {
                return false;
            }
            if let Some(id) = boundary.send(&mut calls, Instant::now()) {
                // Never answered to anyone should it fail: nobody asked it.
                match encode_query(id, &MenuRequest::SessionInfo) {
                    Ok(line) => {
                        if write_line(&mut writer, &line, options).await.is_err() {
                            break;
                        }
                    }
                    Err(_) => drop(calls.cancel(id, QueryFailure::Unexpected)),
                }
            }
            let deadline = calls.next_deadline();
            let retry = boundary.retry_at(&calls, Instant::now());
            let event = tokio::select! {
                (reader, line, read) = &mut reading => {
                    if !matches!(read, Ok(true)) {
                        break;
                    }
                    let event = match decode(&line, false) {
                        Incoming::Notification(told) => Some(told.into()),
                        Incoming::Response { id, body } => {
                            let result = body.is_ok() && calls.waits(id);
                            let answer = calls.resolve(id, body, Instant::now());
                            if result && arrival_open {
                                arrival_open = false;
                                if events.send(ClientEvent::ArrivalEnded).await.is_err() {
                                    return false;
                                }
                            }
                            answer.map(ClientEvent::MenuAnswer)
                        }
                        _ => None,
                    };
                    reading.set(next_line(reader, line));
                    event
                }
                query = queries.recv(), if asking => match query {
                    Some(query) => match ask(&mut writer, &mut calls, query, options).await {
                        Ok(answer) => answer.map(ClientEvent::MenuAnswer),
                        Err(()) => break,
                    },
                    None => {
                        asking = false;
                        None
                    }
                },
                () = sleep_until(deadline.unwrap_or_else(Instant::now)), if deadline.is_some() => {
                    if !answer_all(events, calls.expired(Instant::now())).await {
                        return false;
                    }
                    None
                }
                // The boundary was held back: it is tried again at the top of the loop.
                () = sleep_until(retry.unwrap_or_else(Instant::now)), if retry.is_some() => None,
            };
            if let Some(event) = event {
                if events.send(event).await.is_err() {
                    return false;
                }
            }
        }
        answer_all(events, calls.lost()).await
    }
}

/// Sends `query`, or answers it at once. `Err` when the connection can't be written to.
async fn ask(
    writer: &mut (impl AsyncWrite + Unpin),
    calls: &mut Calls,
    query: Query,
    options: &ClientOptions,
) -> Result<Option<MenuAnswer>, ()> {
    let now = Instant::now();
    let kind = query.request.kind();
    if now.saturating_duration_since(query.at) > options.request_timeout {
        return Ok(Some(failed(kind, QueryFailure::TimedOut)));
    }
    let id = match calls.admit(kind, now) {
        Admit::Send(id) => id,
        Admit::Answer(answer) => return Ok(Some(answer)),
        Admit::Drop => return Ok(None),
    };
    let Ok(line) = encode_query(id, &query.request) else {
        return Ok(calls.cancel(id, QueryFailure::Unexpected));
    };
    write_line(writer, &line, options).await.map(|()| None)
}

/// Writes one encoded line. `Err` when the connection can't be written to in time.
async fn write_line(
    writer: &mut (impl AsyncWrite + Unpin),
    line: &[u8],
    options: &ClientOptions,
) -> Result<(), ()> {
    let sent = async {
        writer.write_all(line).await?;
        writer.flush().await
    };
    match timeout(options.hello_timeout, sent).await {
        Ok(Ok(())) => Ok(()),
        _ => Err(()),
    }
}

async fn answer_all(events: &mpsc::Sender<ClientEvent>, answers: Vec<MenuAnswer>) -> bool {
    for answer in answers {
        if events.send(ClientEvent::MenuAnswer(answer)).await.is_err() {
            return false;
        }
    }
    true
}

/// The next line, with the reader and buffer handed back for the one after.
async fn next_line<R: AsyncBufRead + Unpin>(
    mut reader: R,
    mut line: Vec<u8>,
) -> (R, Vec<u8>, io::Result<bool>) {
    let read = read_line(&mut reader, &mut line).await;
    (reader, line, read)
}
