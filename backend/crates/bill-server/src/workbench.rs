use std::collections::HashMap;
use std::sync::Arc;

use bill_domain::{LedgerSession, SessionId, StatementId, StatementLedger};
use tokio::sync::Mutex;

/// Per-session in-memory ledgers. `bill-runtime` currently stores documents only,
/// so Stage 3/4 keep `LedgerSession` aggregates here until extraction lands.
#[derive(Clone, Default)]
pub struct WorkbenchStore {
    inner: Arc<Mutex<HashMap<SessionId, SessionWorkbench>>>,
}

#[derive(Default)]
pub struct SessionWorkbench {
    pub ledgers: HashMap<StatementId, LedgerSession>,
    pub order: Vec<StatementId>,
}

impl WorkbenchStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn drop_session(&self, session_id: SessionId) {
        self.inner.lock().await.remove(&session_id);
    }

    pub async fn clear(&self) {
        self.inner.lock().await.clear();
    }

    pub async fn insert_ledger(
        &self,
        session_id: SessionId,
        ledger: StatementLedger,
    ) -> Result<StatementLedger, bill_domain::DomainError> {
        let session = LedgerSession::new(ledger)?;
        let snapshot = session.ledger.clone();
        let mut guard = self.inner.lock().await;
        let bench = guard.entry(session_id).or_default();
        if !bench.ledgers.contains_key(&snapshot.id) {
            bench.order.push(snapshot.id);
        }
        bench.ledgers.insert(snapshot.id, session);
        Ok(snapshot)
    }

    pub async fn with_session_mut<R>(
        &self,
        session_id: SessionId,
        f: impl FnOnce(&mut SessionWorkbench) -> R,
    ) -> R {
        let mut guard = self.inner.lock().await;
        let bench = guard.entry(session_id).or_default();
        f(bench)
    }

    pub async fn with_session<R>(
        &self,
        session_id: SessionId,
        f: impl FnOnce(&SessionWorkbench) -> R,
    ) -> R {
        let guard = self.inner.lock().await;
        match guard.get(&session_id) {
            Some(bench) => f(bench),
            None => f(&SessionWorkbench::default()),
        }
    }
}

impl SessionWorkbench {
    pub fn snapshots(&self) -> Vec<StatementLedger> {
        self.order
            .iter()
            .filter_map(|id| self.ledgers.get(id).map(|session| session.ledger.clone()))
            .collect()
    }
}
