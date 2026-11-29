use std::collections::HashSet;
use std::path::Path;

use chrono::Utc;

use super::attachments::{relative_of, safe_join};
use super::store::{io_error, ArchiveStore};
use crate::error::AppError;
use crate::models::ArchiveVerify;

/// Checks the database and the attachment folder without changing either.
///
/// A missing file is reported, never recreated: the archive's job is to tell
/// the truth about what survived, not to hide a loss.
pub fn run(store: &ArchiveStore) -> Result<ArchiveVerify, AppError> {
    let root = store.root().to_path_buf();
    let database = store.integrity_check()?;

    let mut known = HashSet::new();
    let mut missing_files = 0i64;

    for file in store.stored_files()? {
        known.insert(file.relative_path.clone());

        let Some(path) = safe_join(&root, &file.relative_path) else {
            missing_files += 1;
            continue;
        };

        match std::fs::metadata(&path) {
            Ok(meta) if file.size_bytes <= 0 || meta.len() == file.size_bytes as u64 => {}
            _ => missing_files += 1,
        }
    }

    let mut found = Vec::new();
    let attachments = root.join("attachments");
    if attachments.is_dir() {
        collect_files(&root, &attachments, &mut found)?;
    }
    let orphan_files = found
        .iter()
        .filter(|relative| !known.contains(*relative))
        .count() as i64;

    let checked_at = Utc::now().to_rfc3339();
    store.set_meta("last_verify_at", &checked_at)?;

    Ok(ArchiveVerify {
        database,
        missing_files,
        orphan_files,
        checked_at,
    })
}

/// Lists every file below `dir` as a path relative to the archive root.
fn collect_files(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), AppError> {
    let entries = std::fs::read_dir(dir).map_err(|error| io_error("read the attachments folder", error))?;

    for entry in entries {
        let entry = entry.map_err(|error| io_error("read the attachments folder", error))?;
        let path = entry.path();
        if path.is_dir() {
            collect_files(root, &path, out)?;
        } else if let Some(relative) = relative_of(root, &path) {
            out.push(relative);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(name: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("mailflow-verify-test-{name}"));
        let _ = std::fs::remove_dir_all(&root);
        root
    }

    fn add_stored_attachment(store: &ArchiveStore, relative: &str, size: i64) {
        let connection = store.connection();
        let size = size.to_string();
        connection
            .execute(
                "INSERT INTO archive_attachments
                   (account_id, provider_id, attachment_id, filename, size_bytes,
                    relative_path, state, archived_at)
                 VALUES ('acc', 'msg', ?1, 'file.bin', ?2, ?3, 'stored', '2026-01-01T00:00:00Z')",
                [relative, size.as_str(), relative],
            )
            .unwrap();
    }

    #[test]
    fn a_deleted_file_is_reported_as_missing_not_repaired() {
        let root = temp_root("missing");
        let store = ArchiveStore::open(&root).unwrap();
        add_stored_attachment(&store, "attachments/ab/cd/hash.bin", 3);

        let report = run(&store).unwrap();
        assert_eq!(report.database, "ok");
        assert_eq!(report.missing_files, 1);
        assert_eq!(report.orphan_files, 0);
        assert!(!root.join("attachments/ab/cd/hash.bin").exists());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_file_nobody_points_at_is_reported_as_orphan() {
        let root = temp_root("orphan");
        let store = ArchiveStore::open(&root).unwrap();
        let path = root.join("attachments/aa/bb/stray.bin");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"x").unwrap();

        let report = run(&store).unwrap();
        assert_eq!(report.missing_files, 0);
        assert_eq!(report.orphan_files, 1);
        assert!(path.exists(), "verify must never delete a file");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_matching_file_passes_and_records_the_check_time() {
        let root = temp_root("clean");
        let store = ArchiveStore::open(&root).unwrap();
        add_stored_attachment(&store, "attachments/ab/cd/hash.bin", 3);
        let path = root.join("attachments/ab/cd/hash.bin");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"abc").unwrap();

        let report = run(&store).unwrap();
        assert_eq!(report.missing_files, 0);
        assert_eq!(report.orphan_files, 0);
        assert_eq!(
            store.meta("last_verify_at").unwrap().as_deref(),
            Some(report.checked_at.as_str())
        );

        let _ = std::fs::remove_dir_all(&root);
    }
}
