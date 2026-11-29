use serde::{Serialize, Serializer};

/// Errors returned by native commands.
///
/// They are serialized as a single readable string so the frontend never sees
/// internal types, SQL, or file paths.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("The local database is unavailable: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("A file could not be written: {0}")]
    Io(#[from] std::io::Error),

    #[error("Stored data is invalid: {0}")]
    InvalidData(String),

    #[error("{0}")]
    State(String),

    #[error("{0}")]
    Config(String),

    #[error("{0}")]
    Network(String),

    #[error("{0}")]
    OAuth(String),

    #[error("This account needs to be reconnected.")]
    ReconnectRequired,

    #[error("Sign-in timed out. Please try again.")]
    Timeout,

    #[error("Sign-in cancelled.")]
    Cancelled,
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<T> From<std::sync::PoisonError<T>> for AppError {
    fn from(_: std::sync::PoisonError<T>) -> Self {
        AppError::State("The local database lock is unusable.".into())
    }
}
