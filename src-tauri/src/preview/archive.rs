//! Archive previews: a table of entries, never extracted bytes.
//!
//! `7z l -slt` prints one property block per entry. The archive is written to
//! a private temp file and its listing is redirected into another file, so an
//! archive with thousands of names cannot fill a pipe and deadlock the child.
//! Stdin is closed and the process is killed after 30 s, so a password prompt
//! can never keep the dialog waiting.

use std::{
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use super::{classify, escape, safe_extension, tools, Kind, TempDir};
use crate::error::AppError;

const TIMEOUT: Duration = Duration::from_secs(30);

/// Entries shown before the table is truncated with a note.
pub const MAX_ROWS: usize = 500;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub size: u64,
    pub folder: bool,
}

/// Parses `7z l -slt` output.
///
/// Everything before the first `----------` line describes the archive itself
/// and is skipped; the archive path there is not a member.
pub fn parse_listing(output: &str) -> Vec<Entry> {
    let output = output.strip_prefix('\u{feff}').unwrap_or(output);

    let mut entries = Vec::new();
    let mut started = false;
    let mut path: Option<String> = None;
    let mut size: Option<u64> = None;
    let mut folder = false;
    let mut directory_attribute = false;

    for line in output.lines() {
        let line = line.trim_end_matches('\r');

        if !started {
            if line.starts_with("----------") {
                started = true;
            }
            continue;
        }

        // A blank line ends the current block.
        if line.trim().is_empty() {
            if let Some(path) = path.take() {
                let folder = folder || directory_attribute || path.ends_with(['\\', '/']);
                entries.push(Entry {
                    path,
                    size: size.unwrap_or(0),
                    folder,
                });
            }
            size = None;
            folder = false;
            directory_attribute = false;
            continue;
        }

        let Some((key, value)) = line.split_once('=') else {
            continue;
        };

        match key.trim() {
            "Path" => path = Some(value.trim().to_string()),
            "Size" => size = value.trim().parse().ok(),
            "Folder" => folder = value.trim() == "+",
            // 7z-format archives mark directories in `Attributes` rather than
            // with a `Folder` line; `D` is the directory bit.
            "Attributes" => {
                directory_attribute = value.split_whitespace().any(|token| token == "D");
            }
            _ => {}
        }
    }

    // The last block in the listing has no trailing blank line.
    if let Some(path) = path {
        let folder = folder || directory_attribute || path.ends_with(['\\', '/']);
        entries.push(Entry {
            path,
            size: size.unwrap_or(0),
            folder,
        });
    }

    entries
}

fn human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;

    let value = bytes as f64;

    if bytes < 1024 {
        format!("{bytes} B")
    } else if value < MB {
        format!("{:.1} KB", value / KB)
    } else if value < GB {
        format!("{:.1} MB", value / MB)
    } else {
        format!("{:.1} GB", value / GB)
    }
}

fn row(entry: &Entry) -> String {
    let (name, size) = if entry.folder {
        let name = format!("{}/", entry.path.trim_end_matches(['\\', '/']));
        (name, "—".to_string())
    } else {
        (entry.path.clone(), human_size(entry.size))
    };

    // A member that the preview would refuse to open itself is worth flagging
    // before it is extracted somewhere else.
    let flag = if classify(&name) == Kind::Blocked {
        r#" <span class="warn">executable</span>"#
    } else {
        ""
    };

    format!(
        r#"<tr><td class="path">{}{flag}</td><td>{}</td></tr>"#,
        escape(&name),
        escape(&size)
    )
}

/// Lists the entries of one archive. Blocking: call from `spawn_blocking`.
pub fn render(extension: &str, bytes: &[u8]) -> Result<(String, Option<String>), AppError> {
    let extension = safe_extension(extension)?;

    let seven_zip = tools::seven_zip().ok_or_else(|| {
        AppError::Config("7-Zip was not found. Install it or set MAILFLOW_7Z.".into())
    })?;

    let root = std::env::temp_dir().join("mailflow-preview");
    let job = root.join(format!("{:016x}", rand::random::<u64>()));
    std::fs::create_dir_all(&job)?;
    let _cleanup = TempDir(job.clone());

    let input = job.join(format!("input.{extension}"));
    std::fs::write(&input, bytes)?;

    let listing_path = job.join("listing.txt");
    let listing = std::fs::File::create(&listing_path)?;

    let mut command = Command::new(seven_zip);
    command
        .arg("l")
        .arg("-slt")
        .arg("-sccUTF-8")
        .arg("--")
        .arg(&input)
        .stdin(Stdio::null())
        .stdout(Stdio::from(listing))
        .stderr(Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window appears while the background app lists an archive.
        command.creation_flags(0x0800_0000);
    }

    let mut child = command
        .spawn()
        .map_err(|error| AppError::State(format!("7-Zip could not start: {error}")))?;

    let deadline = Instant::now() + TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(AppError::State(
                        "7-Zip took too long to read this archive (30 seconds). It may ask for a password."
                            .into(),
                    ));
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(error) => return Err(AppError::Io(error)),
        }
    };

    // The charset switch makes the listing UTF-8, but never assume it held.
    let output = std::fs::read(&listing_path).unwrap_or_default();
    let entries = parse_listing(&String::from_utf8_lossy(&output));

    if entries.is_empty() {
        if status.success() {
            return Ok((
                r#"<p class="note">This archive contains no entries.</p>"#.into(),
                None,
            ));
        }
        return Err(AppError::State(
            "7-Zip could not read this archive. It may be damaged or password protected.".into(),
        ));
    }

    let total = entries.len();
    let mut body = String::from(
        r#"<table class="archive"><thead><tr><th>Name</th><th>Size</th></tr></thead><tbody>"#,
    );

    for entry in entries.iter().take(MAX_ROWS) {
        body.push_str(&row(entry));
    }

    body.push_str("</tbody></table>");

    let note = (total > MAX_ROWS).then(|| format!("Showing the first {MAX_ROWS} of {total} entries."));

    Ok((body, note))
}

#[cfg(test)]
mod tests {
    use super::{human_size, parse_listing, Entry};

    // A real `7z l -slt` listing, trimmed to the interesting lines.
    const SAMPLE: &str = "\u{feff}7-Zip 26.06 (x64) : Copyright (c) 1999-2026 Igor Pavlov : 2026-06-01\n\
\n\
Scanning the drive for archives:\n\
1 file, 4096 bytes (4 KiB)\n\
\n\
Listing archive: C:\\Temp\\mailflow-preview\\1a2b\\input.zip\n\
\n\
--\n\
Path = C:\\Temp\\mailflow-preview\\1a2b\\input.zip\n\
Type = zip\n\
Physical Size = 4096\n\
\n\
----------\n\
Path = docs\\\n\
Size = 0\n\
Packed Size = 0\n\
Folder = +\n\
\n\
Path = docs/readme.txt\n\
Size = 1024\n\
Packed Size = 512\n\
Folder = -\n\
\n\
Path = setup.exe\n\
Size = 4096\n\
Packed Size = 4096\n\
Folder = -";

    #[test]
    fn parses_entries_after_the_header() {
        let entries = parse_listing(SAMPLE);

        assert_eq!(entries.len(), 3);
        assert_eq!(
            entries[0],
            Entry {
                path: "docs\\".into(),
                size: 0,
                folder: true,
            }
        );
        assert_eq!(
            entries[1],
            Entry {
                path: "docs/readme.txt".into(),
                size: 1024,
                folder: false,
            }
        );
        // The last block has no trailing blank line and must still be read.
        assert_eq!(entries[2].path, "setup.exe");
        assert_eq!(entries[2].size, 4096);
        assert!(!entries[2].folder);
    }

    #[test]
    fn header_only_listing_has_no_entries() {
        assert!(parse_listing("Path = C:\\x.zip\nType = zip\n----------\n").is_empty());
        assert!(parse_listing("not a listing at all").is_empty());
    }

    #[test]
    fn seven_zip_folders_use_the_directory_attribute() {
        let listing = "----------\n\
Path = docs\n\
Size = 0\n\
Attributes = D\n\
\n\
Path = docs\\a.txt\n\
Size = 3\n\
Attributes = A\n";

        let entries = parse_listing(listing);
        assert!(entries[0].folder);
        assert!(!entries[1].folder);
    }

    #[test]
    fn sizes_are_readable() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(1023), "1023 B");
        assert_eq!(human_size(2048), "2.0 KB");
        assert_eq!(human_size(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(human_size(3 * 1024 * 1024 * 1024), "3.0 GB");
    }

    #[test]
    fn member_names_are_escaped() {
        let html = super::row(&Entry {
            path: "<img src=x onerror=alert(1)>.png".into(),
            size: 3,
            folder: false,
        });

        assert!(!html.contains("<img"));
        assert_eq!(
            html,
            r#"<tr><td class="path">&lt;img src=x onerror=alert(1)&gt;.png</td><td>3 B</td></tr>"#
        );
    }

    #[test]
    fn folders_are_listed_with_a_slash() {
        let html = super::row(&Entry {
            path: "docs\\".into(),
            size: 0,
            folder: true,
        });

        assert!(html.contains("docs/"));
    }
}
