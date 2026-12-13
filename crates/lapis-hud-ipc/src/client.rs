//! Staying connected to the engine, and knowing when to stop trying.

use std::time::Duration;

use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout, Instant};

use crate::backoff::Backoff;
use crate::config::{IpcConfig, Token};
use crate::protocol::{AchievementUnlock, ServerNotification};
use crate::session::{greet, Failure};
use crate::transport::{Connect, PlatformConnector};

/// What the client tells the HUD.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientEvent {
    Connected {
        game_id: String,
    },
    AchievementUnlocked(AchievementUnlock),
    Suspended,
    Resumed,
    /// A connection ended and another is being tried. What happened meanwhile is lost.
    Disconnected,
    /// The last event: nothing more will be tried.
    Stopped(StopReason),
}

impl From<ServerNotification> for ClientEvent {
    fn from(told: ServerNotification) -> Self {
        match told {
            ServerNotification::AchievementUnlocked(unlock) => Self::AchievementUnlocked(unlock),
            ServerNotification::Suspended => Self::Suspended,
            ServerNotification::Resumed => Self::Resumed,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    /// The engine keeps refusing the token: the run is over or was never known.
    Rejected,
    /// No engine for too long.
    Unreachable,
    UnsupportedProtocol,
}

#[derive(Debug, Clone, Copy)]
pub struct ClientOptions {
    /// How long a connection and then the answer to `hello` may each take.
    pub hello_timeout: Duration,
    /// Refusals in a row before giving up.
    pub max_rejections: u32,
    /// How long to keep trying without a connection before giving up.
    pub give_up_after: Duration,
    /// Events that may wait to be taken.
    pub event_capacity: usize,
    /// A connection that lasted this long makes the next retry quick again.
    pub stable_after: Duration,
}

impl Default for ClientOptions {
    fn default() -> Self {
        Self {
            hello_timeout: Duration::from_secs(5),
            max_rejections: 5,
            give_up_after: Duration::from_secs(5 * 60),
            event_capacity: 64,
            stable_after: Duration::from_secs(5),
        }
    }
}

/// The running client. Dropping it stops it without waiting.
#[derive(Debug)]
pub struct ClientHandle {
    task: JoinHandle<()>,
}

impl ClientHandle {
    /// Closes the connection and waits until that is done. No further events are sent.
    pub async fn shutdown(mut self) {
        self.task.abort();
        // It can only end by returning or being aborted, and is over either way.
        let _ = (&mut self.task).await;
    }
}

impl Drop for ClientHandle {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Starts connecting. Call inside a tokio runtime with I/O and time enabled; a renderer on its own thread can take
/// the events with `blocking_recv` or `try_recv`. Dropping the receiver stops the client.
pub fn spawn(
    config: IpcConfig,
    options: ClientOptions,
) -> (ClientHandle, mpsc::Receiver<ClientEvent>) {
    let connector = PlatformConnector {
        endpoint: config.endpoint,
    };
    spawn_with(connector, config.token, options)
}

pub(crate) fn spawn_with<C: Connect>(
    connector: C,
    token: Token,
    options: ClientOptions,
) -> (ClientHandle, mpsc::Receiver<ClientEvent>) {
    let (events, receiver) = mpsc::channel(options.event_capacity.max(1));
    let task = tokio::spawn(async move {
        tokio::select! {
            () = events.closed() => {}
            () = run(connector, &token, options, &events) => {}
        }
    });
    (ClientHandle { task }, receiver)
}

/// Returns after [`ClientEvent::Stopped`], or once nobody listens.
async fn run<C: Connect>(
    connector: C,
    token: &Token,
    options: ClientOptions,
    events: &mpsc::Sender<ClientEvent>,
) {
    let mut backoff = Backoff::default();
    let mut rejections = 0;
    let mut failing_since = Instant::now();
    let reason = loop {
        let greeted = match timeout(options.hello_timeout, connector.connect()).await {
            Ok(Ok(stream)) => greet(stream, token, options.hello_timeout).await,
            _ => Err(Failure::Transient),
        };
        match greeted {
            Ok(session) => {
                rejections = 0;
                let connected_at = Instant::now();
                let game_id = session.game_id.clone();
                let connected = ClientEvent::Connected { game_id };
                if events.send(connected).await.is_err() || !session.forward(events).await {
                    return;
                }
                if connected_at.elapsed() >= options.stable_after {
                    backoff.reset();
                }
                if events.send(ClientEvent::Disconnected).await.is_err() {
                    return;
                }
                failing_since = Instant::now();
            }
            Err(failure) => {
                match failure {
                    Failure::Rejected => {
                        rejections += 1;
                        if rejections >= options.max_rejections {
                            break StopReason::Rejected;
                        }
                    }
                    Failure::Unsupported => break StopReason::UnsupportedProtocol,
                    Failure::Transient => {}
                }
                if failing_since.elapsed() >= options.give_up_after {
                    break StopReason::Unreachable;
                }
            }
        }
        sleep(backoff.next_delay()).await;
    };
    let _ = events.send(ClientEvent::Stopped(reason)).await;
}

#[cfg(test)]
#[path = "client_test_support.rs"]
mod support;

#[cfg(test)]
#[path = "client_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "client_stop_tests.rs"]
mod stop_tests;
