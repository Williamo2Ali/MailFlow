use std::io::Write;
use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::AppError;

/// The hex SHA-256 of a file's bytes, which is also its on-disk name.
pub fn hash_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

/// Keeps a short, safe extension from a provider filename.
///
/// Only ASCII letters and digits survive, so nothing from a message can escape
/// the archive folder through its name.
pub fn sanitize_extension(filename: &str) -> String {
    let extension = Path::new(filename)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default();

    extension
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .take(8)
        .collect()
}

/// The sharded path of one stored file: `attachments/ab/cd/<sha256>.<ext>`.
pub fn sharded_relative(hash: &str, extension: &str) -> String {
    let first = hash.get(0..2).unwrap_or("00");
    let second = hash.get(2..4).unwrap_or("00");
    let suffix = if extension.is_empty() {
        String::new()
    } else {
        format!(".{extension}")
    };

    format!("attachments/{first}/{second}/{hash}{suffix}")
}

/// Writes one attachment atomically, reusing the file when the hash exists.
pub fn write_atomic(root: &Path, relative: &str, bytes: &[u8]) -> Result<(), AppError> {
    let path = safe_join(root, relative).ok_or_else(|| {
        AppError::State("An attachment path pointed outside the archive folder.".into())
    })?;

    // Two messages carrying the same file share one blob on disk.
    if path.exists() {
        return Ok(());
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            AppError::State(format!("Could not create the attachment folder: {error}"))
        })?;
    }

    let part = PathBuf::from(format!("{}.part", path.display()));
    {
        let mut file = std::fs::File::create(&part)
            .map_err(|error| AppError::State(format!("Could not save an attachment: {error}")))?;
        file.write_all(bytes)
            .map_err(|error| AppError::State(format!("Could not save an attachment: {error}")))?;
        file.sync_all()
            .map_err(|error| AppError::State(format!("Could not save an attachment: {error}")))?;
    }

    std::fs::rename(&part, &path)
        .map_err(|error| AppError::State(format!("Could not finish an attachment: {error}")))?;
    Ok(())
}

/// Resolves a stored relative path inside the archive root.
///
/// The database is not trusted to point outside its own folder: an absolute
/// path, a `..` segment, or a Windows prefix is rejected rather than joined.
pub fn safe_join(root: &Path, relative: &str) -> Option<PathBuf> {
    let relative = relative.trim();
    if relative.is_empty() {
        return None;
    }

    let mut joined = root.to_path_buf();
    for component in Path::new(relative).components() {
        match component {
            Component::Normal(part) => joined.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(joined)
}

/// The forward-slash path of `path` relative to `root`, for storing in SQLite.
pub fn relative_of(root: &Path, path: &Path) -> Option<String> {
    let rest = path.strip_prefix(root).ok()?;
    let parts: Vec<String> = rest
        .components()
        .filter_map(|component| match component {
            Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();

    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_a_plain_relative_path() {
        let joined = safe_join(Path::new("C:/archive"), "attachments/ab/cd/file.pdf");
        assert_eq!(
            joined.unwrap(),
            PathBuf::from("C:/archive/attachments/ab/cd/file.pdf")
        );
    }

    #[test]
    fn refuses_to_escape_the_root() {
        let root = Path::new("C:/archive");
        assert!(safe_join(root, "../secret.txt").is_none());
        assert!(safe_join(root, "attachments/../../secret.txt").is_none());
        assert!(safe_join(root, "C:/Windows/win.ini").is_none());
        assert!(safe_join(root, "\\\\server\\share\\file").is_none());
        assert!(safe_join(root, "  ").is_none());
    }

    #[test]
    fn reports_a_path_relative_to_the_root() {
        let root = Path::new("C:/archive");
        let path = Path::new("C:/archive/attachments/ab/cd/file.pdf");
        assert_eq!(
            relative_of(root, path).as_deref(),
            Some("attachments/ab/cd/file.pdf")
        );
        assert!(relative_of(root, Path::new("C:/elsewhere/file.pdf")).is_none());
    }
}
