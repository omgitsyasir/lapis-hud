//! Staying connected to the engine, and knowing when to stop trying.

use std::time::Duration;

use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout, timeout_at, Instant};

use crate::attributes::RunAttributes;
use crate::config::{IpcConfig, Token};
use crate::queries::{drain_lost, IpcQueries, Query, QUERY_CAPACITY};
use crate::query::MenuAnswer;
use crate::reconnect::Retry;
use crate::session::{greet, Failure};
use crate::sync::{SyncDataset, SyncUpdate};
use crate::transport::{Connect, PlatformConnector};
use crate::unlock::AchievementUnlock;

/// What the client tells the HUD.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientEvent {
    Connected {
        game_id: String,
        /// The game's own platform, from engines of IPC 1.1 on.
        platform: Option<String>,
        /// The IPC minor version from `hello`, since 1.3; `None` from older engines.
        protocol_minor: Option<u32>,
    },
    AchievementUnlocked(AchievementUnlock),
    Suspended,
    Resumed,
    /// How the sync of one of the game's datasets stands (IPC 1.2). May still arrive after
    /// the game exits, during the clean-up after it, until the connection closes.
    SyncStateChanged(SyncUpdate),
    /// The game's saves have diverged between devices (IPC 1.2); the player resolves it in
    /// the host. May arrive after the game exits, as [`ClientEvent::SyncStateChanged`].
    ConflictDetected {
        dataset: SyncDataset,
    },
    /// The engine's sync notices on arrival are over (IPC 1.3, `protocolMinor` 3 or later):
    /// the first answer with a result on this connection came in, normally that of the
    /// `sessionInfo` the client sends right after `hello`. At most once per connection,
    /// between [`ClientEvent::Connected`] and [`ClientEvent::Disconnected`], and right
    /// before that answer's [`ClientEvent::MenuAnswer`] (if any). Only at minor 3 or later.
    ArrivalEnded,
    /// Every attribute of the run (IPC 1.3), the full map. Arrives on any change, including
    /// the HUD's own and the host's.
    RunAttributesChanged(RunAttributes),
    /// What came of a query asked through [`ClientHandle::queries`]. Every query gets one,
    /// and those of a connection come before its [`ClientEvent::Disconnected`].
    MenuAnswer(MenuAnswer),
    /// A connection ended and another is being tried. What happened meanwhile is lost.
    Disconnected,
    /// The last event: nothing more will be tried.
    Stopped(StopReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    /// The engine keeps refusing the token and never accepted it: the run is over or was
    /// never known.
    Rejected,
    /// The run is over: the engine said so, or stopped taking the HUD back.
    RunOver,
    /// No engine for too long.
    Unreachable,
    UnsupportedProtocol,
}

#[derive(Debug, Clone, Copy)]
pub struct ClientOptions {
    /// How long a connection and then the answer to `hello` may each take.
    pub hello_timeout: Duration,
    /// Refusals before giving up, while no connection has been accepted yet.
    pub max_rejections: u32,
    /// How long to keep trying before giving up, while no connection has been accepted yet.
    pub give_up_after: Duration,
    /// How long to look for the engine again after a connection ends.
    pub reconnect_window: Duration,
    /// Refusals after a connection ends before the run counts as over.
    pub rejections_after_loss: u32,
    /// Events that may wait to be taken.
    pub event_capacity: usize,
    /// A connection that lasted this long is retried at once when it ends. Shorter ones are
    /// spaced out more each time.
    pub stable_after: Duration,
    /// How long a query may wait for its answer, from when the client takes it up.
    pub request_timeout: Duration,
}

impl Default for ClientOptions {
    fn default() -> Self {
        Self {
            hello_timeout: Duration::from_secs(5),
            max_rejections: 3,
            give_up_after: Duration::from_secs(30),
            reconnect_window: Duration::from_millis(1500),
            rejections_after_loss: 2,
            event_capacity: 64,
            stable_after: Duration::from_secs(5),
            request_timeout: Duration::from_secs(3),
        }
    }
}

/// The running client. Dropping it stops it without waiting.
#[derive(Debug)]
pub struct ClientHandle {
    task: JoinHandle<()>,
    queries: IpcQueries,
}

impl ClientHandle {
    /// A way to ask the engine. Requests made once the client has stopped are refused.
    pub fn queries(&self) -> IpcQueries {
        self.queries.clone()
    }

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
    let (asked, mut queries) = mpsc::channel(QUERY_CAPACITY);
    let task = tokio::spawn(async move {
        tokio::select! {
            () = events.closed() => {}
            () = run(connector, &token, options, &events, &mut queries) => {}
        }
    });
    let queries = IpcQueries::new(asked);
    (ClientHandle { task, queries }, receiver)
}

/// Returns after [`ClientEvent::Stopped`], or once nobody listens.
async fn run<C: Connect>(
    connector: C,
    token: &Token,
    options: ClientOptions,
    events: &mpsc::Sender<ClientEvent>,
    queries: &mut mpsc::Receiver<Query>,
) {
    let mut retry = Retry::new(options, Instant::now());
    let reason = loop {
        let attempt = async {
            match timeout(options.hello_timeout, connector.connect()).await {
                Ok(Ok(stream)) => greet(stream, token, options.hello_timeout).await,
                _ => Err(Failure::Transient),
            }
        };
        let greeted = match retry.deadline() {
            Some(deadline) => timeout_at(deadline, attempt)
                .await
                .unwrap_or(Err(Failure::Transient)),
            None => attempt.await,
        };
        let wait = match greeted {
            Ok(session) => {
                let connected_at = Instant::now();
                let connected = ClientEvent::Connected {
                    game_id: session.game_id.clone(),
                    platform: session.platform.clone(),
                    protocol_minor: session.protocol_minor,
                };
                if events.send(connected).await.is_err()
                    || !session.serve(events, queries, &options).await
                {
                    return;
                }
                let lasted = connected_at.elapsed();
                if events.send(ClientEvent::Disconnected).await.is_err() {
                    return;
                }
                retry.lost(lasted, Instant::now())
            }
            Err(failure) => {
                // Asked while there was no connection: nothing could be sent.
                if !drain_lost(queries, events).await {
                    return;
                }
                match retry.failed(failure, Instant::now()) {
                    Ok(wait) => wait,
                    Err(reason) => break reason,
                }
            }
        };
        if !wait.is_zero() {
            if !drain_lost(queries, events).await {
                return;
            }
            sleep(wait).await;
        }
        if let Some(reason) = retry.expired(Instant::now()) {
            break reason;
        }
    };
    if drain_lost(queries, events).await {
        let _ = events.send(ClientEvent::Stopped(reason)).await;
    }
}

#[cfg(test)]
#[path = "client_test_support.rs"]
pub(crate) mod support;

#[cfg(test)]
#[path = "client_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "client_stop_tests.rs"]
mod stop_tests;

#[cfg(test)]
#[path = "client_shutdown_tests.rs"]
mod shutdown_tests;

#[cfg(test)]
#[path = "client_query_tests.rs"]
mod query_tests;

#[cfg(test)]
#[path = "client_attribute_tests.rs"]
mod attribute_tests;

#[cfg(test)]
#[path = "client_arrival_tests.rs"]
mod arrival_tests;
