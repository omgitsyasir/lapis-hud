//! The way in for the quick menu's queries: a bounded queue the client task reads.

use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::query::{MenuAnswer, MenuRequest, MenuRequestKind, QueryFailure, QuickMenuSource};
use crate::rpc::failed;
use crate::ClientEvent;

/// Queries that may wait for the client task.
pub(crate) const QUERY_CAPACITY: usize = 8;

/// A query and when it was asked.
#[derive(Debug)]
pub(crate) struct Query {
    pub(crate) request: MenuRequest,
    pub(crate) at: Instant,
}

/// Asks the engine over the client's connection; the answers arrive as
/// [`ClientEvent::MenuAnswer`]. Never blocks, and works from any thread.
#[derive(Debug, Clone)]
pub struct IpcQueries {
    sender: mpsc::Sender<Query>,
}

impl IpcQueries {
    pub(crate) fn new(sender: mpsc::Sender<Query>) -> Self {
        Self { sender }
    }
}

impl QuickMenuSource for IpcQueries {
    /// Whether the engine knows a query is only found out by asking: one it doesn't is
    /// answered [`QueryFailure::Unsupported`].
    fn supports(&self, _kind: MenuRequestKind) -> bool {
        true
    }

    /// False when the queue is full or the client has stopped.
    fn request(&mut self, request: MenuRequest) -> bool {
        let at = Instant::now();
        self.sender.try_send(Query { request, at }).is_ok()
    }
}

/// Answers every queued query as lost. False once nobody listens.
pub(crate) async fn drain_lost(
    queries: &mut mpsc::Receiver<Query>,
    events: &mpsc::Sender<ClientEvent>,
) -> bool {
    while let Ok(query) = queries.try_recv() {
        let answer: MenuAnswer = failed(query.request.kind(), QueryFailure::Lost);
        if events.send(ClientEvent::MenuAnswer(answer)).await.is_err() {
            return false;
        }
    }
    true
}
