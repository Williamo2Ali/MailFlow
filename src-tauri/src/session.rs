use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Shared HTTP client and the short-lived access tokens kept in memory.
///
/// Refresh tokens live in Windows Credential Manager; access tokens are only
/// cached for the life of the process so a restart simply refreshes once.
pub struct Session {
    pub http: reqwest::Client,
    tokens: Mutex<HashMap<String, CachedToken>>,
    syncing: Mutex<HashSet<String>>,
    /// The account the interface is showing. The background loop follows it.
    active: Mutex<Option<String>>,
}

struct CachedToken {
    access_token: String,
    expires_at: Instant,
}

impl Session {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(45))
            .user_agent("MailFlow/0.1")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        Self {
            http,
            tokens: Mutex::new(HashMap::new()),
            syncing: Mutex::new(HashSet::new()),
            active: Mutex::new(None),
        }
    }

    /// Claims the sync slot for an account so two windows never fetch at once.
    pub fn begin_sync(&self, account_id: &str) -> bool {
        match self.syncing.lock() {
            Ok(mut syncing) => syncing.insert(account_id.to_string()),
            Err(_) => true,
        }
    }

    pub fn end_sync(&self, account_id: &str) {
        if let Ok(mut syncing) = self.syncing.lock() {
            syncing.remove(account_id);
        }
    }

    pub fn access_token(&self, account_id: &str) -> Option<String> {
        let tokens = self.tokens.lock().ok()?;
        let cached = tokens.get(account_id)?;

        if cached.expires_at > Instant::now() {
            Some(cached.access_token.clone())
        } else {
            None
        }
    }

    pub fn store(&self, account_id: &str, access_token: &str, expires_in: Option<i64>) {
        let Ok(mut tokens) = self.tokens.lock() else {
            return;
        };

        let lifetime = expires_in.unwrap_or(3000).max(120) as u64;
        // Refresh a minute early so a request never starts with a stale token.
        let lifetime = lifetime.saturating_sub(60);

        tokens.insert(
            account_id.to_string(),
            CachedToken {
                access_token: access_token.to_string(),
                expires_at: Instant::now() + Duration::from_secs(lifetime),
            },
        );
    }

    pub fn forget(&self, account_id: &str) {
        if let Ok(mut tokens) = self.tokens.lock() {
            tokens.remove(account_id);
        }
    }

    /// Remembers the account the interface is showing, so background work
    /// follows it. An empty id (the selection before accounts load) clears it.
    pub fn set_active_account(&self, account_id: Option<String>) {
        if let Ok(mut active) = self.active.lock() {
            *active = account_id.filter(|id| !id.is_empty());
        }
    }

    pub fn active_account(&self) -> Option<String> {
        self.active.lock().ok().and_then(|active| active.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::Session;

    #[test]
    fn remembers_the_active_account() {
        let session = Session::new();
        session.set_active_account(Some("google_1".into()));
        assert_eq!(session.active_account(), Some("google_1".into()));
    }

    #[test]
    fn an_empty_id_clears_the_active_account() {
        let session = Session::new();
        session.set_active_account(Some("google_1".into()));
        session.set_active_account(Some(String::new()));
        assert_eq!(session.active_account(), None);
    }

    #[test]
    fn none_clears_the_active_account() {
        let session = Session::new();
        session.set_active_account(Some("google_1".into()));
        session.set_active_account(None);
        assert_eq!(session.active_account(), None);
    }
}
