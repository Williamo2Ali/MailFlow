//! Streaming `.mbox` writer.
//!
//! The database is read one page at a time and each message is written straight
//! to a temporary file, so exporting a large archive never holds it in memory.

use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, Utc};

use super::attachments::safe_join;
use super::store::{ArchiveStore, ExportAttachment, ExportRow};
use crate::error::AppError;
use crate::models::ArchiveExport;
use crate::providers::mime::{base64, base64_bytes, encoded_word, one_line, wrap_base64};

/// How many messages one database page holds during an export.
const PAGE_SIZE: i64 = 200;

/// Writes one CRLF-terminated line. `writeln!` would use the platform newline,
/// and mbox requires CRLF on every line.
macro_rules! line {
    ($writer:expr, $($arg:tt)*) => {{
        write!($writer, $($arg)*)
            .map_err(|error| AppError::State(format!("Could not write the export: {error}")))?;
        $writer
            .write_all(b"\r\n")
            .map_err(|error| AppError::State(format!("Could not write the export: {error}")))?;
    }};
}

/// Writes every archived message, oldest first, to `path`.
///
/// The output is built as `<name>.part` and renamed only on success, so a failed
/// export never replaces the previous file.
pub fn run(store: &ArchiveStore, path: &Path) -> Result<ArchiveExport, AppError> {
    let part = PathBuf::from(format!("{}.part", path.display()));
    let file = std::fs::File::create(&part)
        .map_err(|error| AppError::State(format!("Could not create the export file: {error}")))?;
    let mut writer = BufWriter::new(file);

    let mut offset = 0i64;
    let mut messages = 0i64;
    let mut attachments = 0i64;
    let mut missing = 0i64;

    loop {
        let page = store.export_page(offset, PAGE_SIZE)?;
        if page.is_empty() {
            break;
        }

        for row in &page {
            let files = store.export_attachments(&row.account_id, &row.provider_id)?;
            write_message(
                &mut writer,
                store.root(),
                row,
                &files,
                messages as usize,
                &mut attachments,
                &mut missing,
            )?;
            messages += 1;
        }

        offset += page.len() as i64;
    }

    writer
        .flush()
        .map_err(|error| AppError::State(format!("Could not finish the export: {error}")))?;
    drop(writer);

    std::fs::rename(&part, path)
        .map_err(|error| AppError::State(format!("Could not save the export: {error}")))?;

    let bytes = std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0) as i64;
    store.set_meta("last_export_at", &Utc::now().to_rfc3339())?;
    let _ = store.measure_size();

    Ok(ArchiveExport {
        path: path.display().to_string(),
        messages,
        attachments,
        missing,
        bytes,
    })
}

fn write_message(
    writer: &mut BufWriter<std::fs::File>,
    root: &Path,
    row: &ExportRow,
    files: &[ExportAttachment],
    index: usize,
    attachments: &mut i64,
    missing: &mut i64,
) -> Result<(), AppError> {
    let date = DateTime::parse_from_rfc3339(&row.received_at)
        .map(|moment| moment.with_timezone(&Local))
        .unwrap_or_else(|_| Local::now());

    let address = if row.sender_addr.trim().is_empty() {
        "unknown@mailflow.local".to_string()
    } else {
        one_line(&row.sender_addr)
    };

    // The mbox envelope line every reader uses to split messages.
    line!(
        writer,
        "From {} {}",
        address,
        date.format("%a %b %e %H:%M:%S %Y")
    );

    let from = if row.sender_name.trim().is_empty() {
        address.clone()
    } else {
        format!(
            "{} <{}>",
            encoded_word(&one_line(&row.sender_name)),
            address
        )
    };
    write_header(writer, "From", &from)?;
    if !row.recipients.trim().is_empty() {
        write_header(writer, "To", &one_line(&row.recipients))?;
    }
    if !row.cc.trim().is_empty() {
        write_header(writer, "Cc", &one_line(&row.cc))?;
    }
    write_header(writer, "Subject", &encoded_word(&one_line(&row.subject)))?;
    write_header(writer, "Date", &date.to_rfc2822())?;
    write_header(writer, "Message-ID", &message_id(row))?;
    if !row.in_reply_to.trim().is_empty() {
        write_header(writer, "In-Reply-To", &one_line(&row.in_reply_to))?;
    }
    if !row.references.trim().is_empty() {
        write_header(writer, "References", &one_line(&row.references))?;
    }
    write_header(writer, "X-MailFlow-Account", &one_line(&row.account_id))?;
    write_header(writer, "X-MailFlow-Folder", &one_line(&row.folder))?;
    write_header(
        writer,
        "X-MailFlow-Archived-At",
        &one_line(&row.archived_at),
    )?;
    write_header(writer, "MIME-Version", "1.0")?;

    // Only rows whose bytes are actually on disk can be embedded.
    let mut stored: Vec<(&ExportAttachment, PathBuf)> = Vec::new();
    for file in files {
        if file.state != "stored" {
            write_header(writer, "X-MailFlow-Attachment-Missing", &file.state)?;
            *missing += 1;
            continue;
        }

        match safe_join(root, &file.relative_path).filter(|path| path.is_file()) {
            Some(path) => stored.push((file, path)),
            None => {
                write_header(writer, "X-MailFlow-Attachment-Missing", "stored")?;
                *missing += 1;
            }
        }
    }

    let text = if row.body_text.trim().is_empty() {
        String::new()
    } else {
        row.body_text.clone()
    };
    let html = row.body_html.trim();

    let alt_boundary = format!("mailflow-alt-{index}");
    let mixed_boundary = format!("mailflow-mixed-{index}");

    if stored.is_empty() {
        if html.is_empty() {
            write_header(writer, "Content-Type", "text/plain; charset=\"UTF-8\"")?;
            write_header(writer, "Content-Transfer-Encoding", "base64")?;
            writer.write_all(b"\r\n")?;
            write_body(writer, &base64(&text))?;
        } else {
            write_header(
                writer,
                "Content-Type",
                &format!("multipart/alternative; boundary=\"{alt_boundary}\""),
            )?;
            writer.write_all(b"\r\n")?;
            write_text_part(
                writer,
                &alt_boundary,
                "text/plain; charset=\"UTF-8\"",
                &text,
            )?;
            write_text_part(
                writer,
                &alt_boundary,
                "text/html; charset=\"UTF-8\"",
                html,
            )?;
            line!(writer, "--{alt_boundary}--");
        }
    } else {
        write_header(
            writer,
            "Content-Type",
            &format!("multipart/mixed; boundary=\"{mixed_boundary}\""),
        )?;
        writer.write_all(b"\r\n")?;

        line!(writer, "--{mixed_boundary}");
        if html.is_empty() {
            write_header(writer, "Content-Type", "text/plain; charset=\"UTF-8\"")?;
            write_header(writer, "Content-Transfer-Encoding", "base64")?;
            writer.write_all(b"\r\n")?;
            write_body(writer, &base64(&text))?;
        } else {
            write_header(
                writer,
                "Content-Type",
                &format!("multipart/alternative; boundary=\"{alt_boundary}\""),
            )?;
            writer.write_all(b"\r\n")?;
            write_text_part(
                writer,
                &alt_boundary,
                "text/plain; charset=\"UTF-8\"",
                &text,
            )?;
            write_text_part(
                writer,
                &alt_boundary,
                "text/html; charset=\"UTF-8\"",
                html,
            )?;
            line!(writer, "--{alt_boundary}--");
        }

        for (file, path) in stored {
            let bytes = match std::fs::read(&path) {
                Ok(bytes) => bytes,
                Err(_) => {
                    write_header(writer, "X-MailFlow-Attachment-Missing", "stored")?;
                    *missing += 1;
                    continue;
                }
            };

            line!(writer, "--{mixed_boundary}");
            write_header(
                writer,
                "Content-Type",
                &format!(
                    "{}; name=\"{}\"",
                    if file.mime_type.trim().is_empty() {
                        "application/octet-stream"
                    } else {
                        file.mime_type.as_str()
                    },
                    encoded_word(&one_line(&file.filename))
                ),
            )?;
            write_header(
                writer,
                "Content-Disposition",
                &format!(
                    "attachment; filename=\"{}\"",
                    encoded_word(&one_line(&file.filename))
                ),
            )?;
            write_header(writer, "Content-Transfer-Encoding", "base64")?;
            writer.write_all(b"\r\n")?;
            write_body(writer, &base64_bytes(&bytes))?;
            *attachments += 1;
        }

        line!(writer, "--{mixed_boundary}--");
    }

    // One blank line separates this message from the next envelope line.
    writer.write_all(b"\r\n")?;
    Ok(())
}

fn write_header(
    writer: &mut BufWriter<std::fs::File>,
    name: &str,
    value: &str,
) -> Result<(), AppError> {
    // Header values never carry CR/LF: `one_line` and the encoded words above
    // have already flattened them.
    let value = value.replace(['\r', '\n'], " ");
    line!(writer, "{name}: {value}");
    Ok(())
}

fn write_text_part(
    writer: &mut BufWriter<std::fs::File>,
    boundary: &str,
    content_type: &str,
    body: &str,
) -> Result<(), AppError> {
    line!(writer, "--{boundary}");
    write_header(writer, "Content-Type", content_type)?;
    write_header(writer, "Content-Transfer-Encoding", "base64")?;
    writer.write_all(b"\r\n")?;
    write_body(writer, &base64(body))?;
    Ok(())
}

fn write_body(writer: &mut BufWriter<std::fs::File>, encoded: &str) -> Result<(), AppError> {
    writer.write_all(wrap_base64(encoded).as_bytes())?;
    Ok(())
}

/// A stable id when the provider did not report a `Message-ID`.
fn message_id(row: &ExportRow) -> String {
    if !row.rfc_message_id.trim().is_empty() {
        return one_line(&row.rfc_message_id);
    }

    let provider = row
        .provider_id
        .chars()
        .filter(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
        .collect::<String>();

    format!("<{}@mailflow.local>", if provider.is_empty() {
        "message"
    } else {
        &provider
    })
}

/// mboxrd quoting for any raw body line that starts with `From `.
///
/// Bodies are base64 in this writer, so only the export tests use the helper
/// today; a future plain-text path would use it as-is.
#[cfg(test)]
pub fn escape_from(body: &str) -> String {
    let mut escaped = String::with_capacity(body.len());
    for line in body.split_inclusive('\n') {
        let trimmed = line.trim_start_matches('>');
        if trimmed.starts_with("From ") {
            escaped.push('>');
        }
        escaped.push_str(line);
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::store::{ArchiveStore, NewMessage};

    fn temp_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("mailflow-export-test-{name}"));
        let _ = std::fs::remove_dir_all(&root);
        root
    }

    #[test]
    fn from_lines_are_quoted_once() {
        assert_eq!(escape_from("From here\n>From there\n"), ">From here\n>>From there\n");
    }

    #[test]
    fn an_export_writes_headers_and_renames_the_part_file() {
        let root = temp_root("message");
        let store = ArchiveStore::open(&root).unwrap();
        store
            .upsert_messages(
                &[NewMessage {
                    account_id: "acc",
                    provider_id: "m1",
                    rfc_message_id: "<m1@example.com>",
                    in_reply_to: "",
                    references: "",
                    folder: "inbox",
                    sender_name: "Sara",
                    sender_addr: "sara@example.com",
                    recipients: "me@example.com",
                    cc: "",
                    subject: "Hello",
                    preview: "Hi",
                    received_at: "2026-01-02T10:00:00+00:00",
                    is_read: true,
                    is_starred: false,
                    is_important: false,
                    has_attachments: false,
                    label_ids: "INBOX",
                    body_text: "Body text",
                    body_html: "",
                    links: "[]",
                    unsubscribe: "",
                    source: "messages",
                }],
                "2026-01-02T10:05:00+00:00",
            )
            .unwrap();

        let path = root.join("out.mbox");
        let report = run(&store, &path).unwrap();

        assert_eq!(report.messages, 1);
        assert_eq!(report.attachments, 0);
        assert!(!root.join("out.mbox.part").exists());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("From sara@example.com "));
        assert!(text.contains("Subject: Hello\r\n"));
        assert!(text.contains("Message-ID: <m1@example.com>\r\n"));

        let _ = std::fs::remove_dir_all(&root);
    }
}
