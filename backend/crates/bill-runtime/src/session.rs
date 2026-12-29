use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bill_domain::{ArtifactId, DocumentId, RedactionStatus, SessionId};
use tokio::sync::{Mutex, RwLock};
use uuid::Uuid;

use crate::artifact::SanitizedArtifact;
use crate::bytes::{ByokSecret, RawDocumentBytes};
use crate::clock::{format_utc, Clock, SystemClock};
use crate::consent::{ProviderConsentToken, DEFAULT_CONSENT_TTL};
use crate::error::RuntimeError;

/// Process-wide RSS budget toward the 200 MB hard cap.
pub const DEFAULT_MEMORY_BUDGET_BYTES: usize = 200 * 1024 * 1024;
/// Idle session TTL. Default 2 hours.
pub const DEFAULT_IDLE_TTL: Duration = Duration::from_secs(2 * 60 * 60);
/// Single-file upload cap used by the memory budgeter.
pub const MAX_DOCUMENT_BYTES: usize = 50 * 1024 * 1024;

/// In-memory source document held only for the lifetime of a session.
pub struct SourceDocument {
    pub id: DocumentId,
    pub session_id: SessionId,
    pub original_filename: String,
    pub status: RedactionStatus,
    pub raw_bytes: Option<RawDocumentBytes>,
    pub active_artifact_id: Option<ArtifactId>,
}

impl SourceDocument {
    pub fn memory_bytes(&self) -> usize {
        self.raw_bytes
            .as_ref()
            .map(RawDocumentBytes::len)
            .unwrap_or(0)
            + self.original_filename.len()
    }

    /// Confirm redaction: freeze is done by the caller; raw bytes MUST be dropped here.
    pub fn release_raw_bytes(&mut self) {
        self.raw_bytes.take();
        self.status = RedactionStatus::RedactedConfirmed;
    }
}

/// Per-session runtime protected by its own mutex.
pub struct SessionRuntime {
    pub id: SessionId,
    pub session_revision: u64,
    pub created_at: SystemTime,
    pub last_access: SystemTime,
    pub created_at_utc: String,
    documents: HashMap<DocumentId, SourceDocument>,
    artifacts: HashMap<ArtifactId, SanitizedArtifact>,
    consent_tokens: HashMap<Uuid, ProviderConsentToken>,
    byok_secrets: HashMap<String, ByokSecret>,
    memory_bytes: usize,
}

impl SessionRuntime {
    pub fn new(id: SessionId, now: SystemTime) -> Self {
        Self {
            id,
            session_revision: 0,
            created_at: now,
            last_access: now,
            created_at_utc: format_utc(now),
            documents: HashMap::new(),
            artifacts: HashMap::new(),
            consent_tokens: HashMap::new(),
            byok_secrets: HashMap::new(),
            memory_bytes: 0,
        }
    }

    pub fn touch(&mut self, now: SystemTime) {
        self.last_access = now;
    }

    pub fn memory_bytes(&self) -> usize {
        self.memory_bytes
    }

    pub fn document_count(&self) -> usize {
        self.documents.len()
    }

    pub fn insert_raw_document(
        &mut self,
        filename: String,
        raw: RawDocumentBytes,
        budget_remaining: usize,
    ) -> Result<DocumentId, RuntimeError> {
        if raw.len() > MAX_DOCUMENT_BYTES {
            return Err(RuntimeError::PayloadTooLarge);
        }
        let needed = raw.len() + filename.len();
        if needed > budget_remaining {
            return Err(RuntimeError::PayloadTooLarge);
        }
        let id = Uuid::new_v4();
        self.memory_bytes = self.memory_bytes.saturating_add(needed);
        self.documents.insert(
            id,
            SourceDocument {
                id,
                session_id: self.id,
                original_filename: filename,
                status: RedactionStatus::Raw,
                raw_bytes: Some(raw),
                active_artifact_id: None,
            },
        );
        Ok(id)
    }

    pub fn store_artifact(
        &mut self,
        artifact: SanitizedArtifact,
        budget_remaining: usize,
    ) -> Result<ArtifactId, RuntimeError> {
        let needed = artifact.byte_len();
        if needed > budget_remaining {
            return Err(RuntimeError::PayloadTooLarge);
        }
        if let Some(document) = self.documents.get_mut(&artifact.document_id) {
            document.release_raw_bytes();
            document.active_artifact_id = Some(artifact.id);
            // Raw bytes were released; budget accounting is refreshed by the store.
        }
        let id = artifact.id;
        self.memory_bytes = self.memory_bytes.saturating_add(needed);
        self.artifacts.insert(id, artifact);
        Ok(id)
    }

    pub fn artifact(&self, id: ArtifactId) -> Option<&SanitizedArtifact> {
        self.artifacts.get(&id)
    }

    pub fn issue_consent_token(
        &mut self,
        sanitized_hash: String,
        target_provider: String,
        target_model: String,
        now: SystemTime,
        ttl: Duration,
    ) -> ProviderConsentToken {
        let token = ProviderConsentToken::issue(
            self.id,
            sanitized_hash,
            target_provider,
            target_model,
            now,
            ttl,
        );
        self.consent_tokens.insert(token.token_id, token.clone());
        token
    }

    /// BLK-04: validate and consume inside the session mutex. Callers must drop the lock
    /// before any network I/O.
    pub fn consume_consent_token(
        &mut self,
        token_id: Uuid,
        sanitized_hash: &str,
        now: SystemTime,
    ) -> Result<ProviderConsentToken, RuntimeError> {
        let token = self
            .consent_tokens
            .get_mut(&token_id)
            .ok_or(RuntimeError::EgressConsentRequired)?;
        token.assert_consumable(sanitized_hash, now)?;
        token.consumed = true;
        Ok(token.clone())
    }

    pub fn consent_token(&self, token_id: Uuid) -> Option<&ProviderConsentToken> {
        self.consent_tokens.get(&token_id)
    }

    pub fn store_byok_secret(&mut self, provider_id: String, secret: ByokSecret) {
        self.byok_secrets.insert(provider_id, secret);
    }

    pub fn invalidate_tokens_for_hash(&mut self, sanitized_hash: &str) {
        self.consent_tokens
            .retain(|_, token| token.sanitized_hash != sanitized_hash || token.consumed);
        for token in self.consent_tokens.values_mut() {
            if token.sanitized_hash == sanitized_hash {
                token.consumed = true;
            }
        }
    }

    fn recompute_memory_bytes(&mut self) {
        let docs: usize = self
            .documents
            .values()
            .map(SourceDocument::memory_bytes)
            .sum();
        let arts: usize = self
            .artifacts
            .values()
            .map(SanitizedArtifact::byte_len)
            .sum();
        self.memory_bytes = docs.saturating_add(arts);
    }
}

/// Handle to a live session mutex.
pub type SessionHandle = Arc<Mutex<SessionRuntime>>;

/// Pure in-memory session table. No filesystem, no disk cache.
pub struct SessionStore {
    sessions: RwLock<HashMap<SessionId, SessionHandle>>,
    idle_ttl: Duration,
    memory_budget: usize,
    consent_ttl: Duration,
    clock: Arc<dyn Clock>,
}

impl SessionStore {
    pub fn new() -> Self {
        Self::with_config(
            DEFAULT_IDLE_TTL,
            DEFAULT_MEMORY_BUDGET_BYTES,
            DEFAULT_CONSENT_TTL,
            Arc::new(SystemClock),
        )
    }

    pub fn with_config(
        idle_ttl: Duration,
        memory_budget: usize,
        consent_ttl: Duration,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            sessions: RwLock::new(HashMap::new()),
            idle_ttl,
            memory_budget,
            consent_ttl,
            clock,
        }
    }

    pub fn clock(&self) -> &dyn Clock {
        self.clock.as_ref()
    }

    pub fn memory_budget(&self) -> usize {
        self.memory_budget
    }

    pub async fn create_session(&self) -> Result<(SessionId, u64), RuntimeError> {
        self.evict_idle().await;
        let now = self.clock.now();
        let id = Uuid::new_v4();
        let runtime = SessionRuntime::new(id, now);
        let revision = runtime.session_revision;
        self.sessions
            .write()
            .await
            .insert(id, Arc::new(Mutex::new(runtime)));
        Ok((id, revision))
    }

    pub async fn get(&self, id: SessionId) -> Result<SessionHandle, RuntimeError> {
        self.evict_idle().await;
        let sessions = self.sessions.read().await;
        let handle = sessions
            .get(&id)
            .cloned()
            .ok_or(RuntimeError::SessionMissing(id))?;
        drop(sessions);
        {
            let mut runtime = handle.lock().await;
            runtime.touch(self.clock.now());
        }
        Ok(handle)
    }

    pub async fn delete_session(&self, id: SessionId) -> Result<(), RuntimeError> {
        let removed = self.sessions.write().await.remove(&id);
        match removed {
            Some(handle) => {
                // Dropping SessionRuntime zeroizes RawDocumentBytes / SanitizedPayload / BYOK keys.
                drop(handle);
                Ok(())
            }
            None => Err(RuntimeError::SessionMissing(id)),
        }
    }

    pub async fn clear(&self) {
        let mut sessions = self.sessions.write().await;
        sessions.clear();
    }

    pub async fn session_count(&self) -> usize {
        self.sessions.read().await.len()
    }

    pub async fn memory_used(&self) -> usize {
        let handles: Vec<SessionHandle> = self.sessions.read().await.values().cloned().collect();
        let mut total = 0usize;
        for handle in handles {
            total = total.saturating_add(handle.lock().await.memory_bytes());
        }
        total
    }

    pub async fn remaining_budget(&self) -> usize {
        self.memory_budget.saturating_sub(self.memory_used().await)
    }

    pub async fn insert_raw_document(
        &self,
        session_id: SessionId,
        filename: String,
        raw: RawDocumentBytes,
    ) -> Result<DocumentId, RuntimeError> {
        let remaining = self.remaining_budget().await;
        let handle = self.get(session_id).await?;
        let mut runtime = handle.lock().await;
        runtime.insert_raw_document(filename, raw, remaining)
    }

    pub async fn store_artifact(
        &self,
        session_id: SessionId,
        artifact: SanitizedArtifact,
    ) -> Result<ArtifactId, RuntimeError> {
        let remaining = self.remaining_budget().await;
        let handle = self.get(session_id).await?;
        let mut runtime = handle.lock().await;
        let id = runtime.store_artifact(artifact, remaining)?;
        runtime.recompute_memory_bytes();
        Ok(id)
    }

    pub async fn issue_consent_token(
        &self,
        session_id: SessionId,
        sanitized_hash: String,
        target_provider: String,
        target_model: String,
    ) -> Result<ProviderConsentToken, RuntimeError> {
        let handle = self.get(session_id).await?;
        let mut runtime = handle.lock().await;
        Ok(runtime.issue_consent_token(
            sanitized_hash,
            target_provider,
            target_model,
            self.clock.now(),
            self.consent_ttl,
        ))
    }

    /// Evict sessions whose idle time exceeds TTL and drop them so buffers zeroize.
    pub async fn evict_idle(&self) -> usize {
        let now = self.clock.now();
        let handles: Vec<(SessionId, SessionHandle)> = self
            .sessions
            .read()
            .await
            .iter()
            .map(|(id, handle)| (*id, Arc::clone(handle)))
            .collect();

        let mut expired = Vec::new();
        for (id, handle) in handles {
            let last_access = handle.lock().await.last_access;
            let idle = now.duration_since(last_access).unwrap_or(Duration::ZERO);
            if idle >= self.idle_ttl {
                expired.push(id);
            }
        }

        if expired.is_empty() {
            return 0;
        }
        let mut sessions = self.sessions.write().await;
        let mut removed = 0usize;
        for id in expired {
            if sessions.remove(&id).is_some() {
                removed += 1;
            }
        }
        removed
    }
}

impl Default for SessionStore {
    fn default() -> Self {
        Self::new()
    }
}
