//! Attachment previews. Untrusted bytes go in; sanitized HTML comes out.
//! Nothing here touches the network or the webview.

mod archive;
mod office;
mod pdf;
mod text;
pub mod tools;

use crate::error::AppError;
use crate::models::AttachmentPreview;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::path::PathBuf;

pub const MAX_PREVIEW_BYTES: usize = 25 * 1024 * 1024;
pub const MAX_TEXT_BYTES: usize = 2 * 1024 * 1024;

/// Removes a per-attachment temporary folder, whatever happened to the work.
pub(crate) struct TempDir(pub(crate) PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The only extension shape allowed into a temporary file name: a short,
/// lowercase, alphanumeric suffix. The sender's own name never gets there.
pub(crate) fn safe_extension(extension: &str) -> Result<String, AppError> {
    let extension = extension.trim().to_ascii_lowercase();

    if extension.is_empty()
        || extension.len() > 5
        || !extension.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return Err(AppError::InvalidData(
            "That file type cannot be previewed.".into(),
        ));
    }

    Ok(extension)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Image,
    Pdf,
    Text,
    Markdown,
    Office,
    Archive,
    Blocked,
    Unsupported,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Image => "image",
            Kind::Pdf => "pdf",
            Kind::Text => "text",
            Kind::Markdown => "markdown",
            Kind::Office => "office",
            Kind::Archive => "archive",
            Kind::Blocked => "blocked",
            Kind::Unsupported => "unsupported",
        }
    }
}

pub fn extension(filename: &str) -> String {
    std::path::Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// Decides by file extension only. The MIME type from a sender is not trusted.
pub fn classify(filename: &str) -> Kind {
    match extension(filename).as_str() {
        "exe" | "bat" | "cmd" | "js" | "vbs" | "ps1" | "msi" | "lnk" | "scr" | "com" | "jar"
        | "hta" | "reg" | "dll" => Kind::Blocked,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" => Kind::Image,
        "pdf" => Kind::Pdf,
        "txt" | "log" | "json" | "xml" | "csv" | "tsv" | "eml" | "ini" | "yaml" | "yml" => Kind::Text,
        "md" | "markdown" => Kind::Markdown,
        "doc" | "docx" | "odt" | "rtf" | "xls" | "xlsx" | "xlsm" | "ods" | "ppt" | "pptx" | "odp" => {
            Kind::Office
        }
        "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" => Kind::Archive,
        _ => Kind::Unsupported,
    }
}

pub fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Wraps a body fragment in a complete document. Inline CSS only: the app CSP
/// allows it and the sandboxed frame cannot load anything else.
pub fn document(body: &str) -> String {
    format!(
        r#"<!doctype html><html dir="auto"><head><meta charset="utf-8">
<style>
:root{{color-scheme:light}}
body{{font-family:"Segoe UI",Tahoma,sans-serif;margin:16px;line-height:1.6;color:#1f2937;background:#fff}}
pre{{white-space:pre-wrap;word-break:break-word;unicode-bidi:plaintext;font-family:Consolas,monospace;font-size:13px}}
img{{max-width:100%;height:auto;display:block;margin:0 auto 12px}}
table{{border-collapse:collapse;margin:8px 0 24px}}
th,td{{border:1px solid #d1d5db;padding:4px 8px;font-size:13px;unicode-bidi:plaintext;text-align:start}}
th{{background:#f3f4f6}}
.note{{color:#6b7280;font-size:12px;margin:8px 0}}
.warn{{border:1px solid #f59e0b;background:#fffbeb;padding:8px 12px;border-radius:6px}}
.archive{{width:100%}}
.archive td.path{{word-break:break-all}}
.archive th:last-child,.archive td:last-child{{width:1%;white-space:nowrap;text-align:end}}
.archive .warn{{display:inline-block;padding:0 6px;font-size:11px;border-radius:4px;margin-inline-start:6px}}
</style></head><body>{body}</body></html>"#
    )
}

pub fn data_uri(mime: &str, bytes: &[u8]) -> String {
    format!("data:{mime};base64,{}", STANDARD.encode(bytes))
}

fn image_mime(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

fn result(kind: Kind, body: String, note: Option<String>) -> AttachmentPreview {
    AttachmentPreview {
        kind: kind.as_str().into(),
        html: document(&body),
        note,
    }
}

/// Blocking. Call from `spawn_blocking`.
pub fn render(filename: &str, bytes: &[u8]) -> Result<AttachmentPreview, AppError> {
    if bytes.len() > MAX_PREVIEW_BYTES {
        return Err(AppError::State(
            "This attachment is too large to preview. Download it instead.".into(),
        ));
    }

    let kind = classify(filename);
    let ext = extension(filename);

    match kind {
        Kind::Blocked => Ok(result(
            kind,
            format!(
                r#"<p class="warn">Executable and script files are never opened here: <b>{}</b></p>"#,
                escape(filename)
            ),
            None,
        )),
        Kind::Unsupported => Ok(result(
            kind,
            format!(
                "<p>No preview is available for <b>{}</b>. Use Download.</p>",
                escape(filename)
            ),
            None,
        )),
        Kind::Image => Ok(result(
            kind,
            format!(r#"<img src="{}" alt="">"#, data_uri(image_mime(&ext), bytes)),
            None,
        )),
        Kind::Text => {
            let (body, note) = text::plain(bytes);
            Ok(result(kind, body, note))
        }
        Kind::Markdown => {
            let (body, note) = text::markdown(bytes);
            Ok(result(kind, body, note))
        }
        Kind::Pdf => {
            let (body, note) = pdf::render(bytes)?;
            Ok(result(kind, body, note))
        }
        Kind::Office => {
            let pdf_bytes = office::to_pdf(&ext, bytes)?;
            let (body, note) = pdf::render(&pdf_bytes)?;
            Ok(result(kind, body, note))
        }
        Kind::Archive => {
            let (body, note) = archive::render(&ext, bytes)?;
            Ok(result(kind, body, note))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_by_extension() {
        assert_eq!(classify("a.PDF"), Kind::Pdf);
        assert_eq!(classify("x.exe"), Kind::Blocked);
        assert_eq!(classify("noext"), Kind::Unsupported);
    }

    #[test]
    fn extension_handles_odd_names() {
        assert_eq!(extension("a.b.PDF"), "pdf");
        assert_eq!(extension("a.tar.gz"), "gz");
        assert_eq!(extension("تقرير نهائي.pdf"), "pdf");
        // No usable suffix: empty either way, and never a panic.
        assert!(extension("...").is_empty());
        assert!(extension("noext").is_empty());
        assert!(extension("file.").is_empty());
        assert!(extension("صورة بدون امتداد").is_empty());

        assert_eq!(classify("a.b.PDF"), Kind::Pdf);
        assert_eq!(classify("تقرير.pdf"), Kind::Pdf);
        assert_eq!(classify("..."), Kind::Unsupported);
        assert_eq!(classify("صورة بدون امتداد"), Kind::Unsupported);
    }

    #[test]
    fn plain_text_is_escaped() {
        let preview = render("n.txt", b"<script>alert(1)</script>").expect("preview");
        assert!(preview.html.contains("&lt;script&gt;"));
        assert!(!preview.html.contains("<script>"));
    }

    #[test]
    fn markdown_html_is_sanitized() {
        let preview = render("n.md", b"hi <script>alert(1)</script>").expect("preview");
        assert!(!preview.html.contains("<script"));
    }

    #[test]
    fn svg_is_only_an_image_source() {
        let preview = render("a.svg", b"<svg onload=\"alert(1)\"></svg>").expect("preview");
        assert!(preview.html.contains("<img src=\"data:image/svg+xml;base64,"));
        assert!(!preview.html.contains("<svg"));
    }

    #[test]
    fn executables_are_blocked() {
        let preview = render("run.exe", b"MZ").expect("preview");
        assert_eq!(preview.kind, "blocked");
    }

    #[test]
    fn temp_extensions_are_short_and_alphanumeric() {
        assert_eq!(safe_extension("DOCX").expect("docx"), "docx");
        assert!(safe_extension("../x").is_err());
        assert!(safe_extension("doc x").is_err());
        assert!(safe_extension("").is_err());
        assert!(safe_extension("toolongext").is_err());
    }

    #[test]
    fn oversized_input_is_refused() {
        let bytes = vec![0u8; MAX_PREVIEW_BYTES + 1];
        assert!(render("big.txt", &bytes).is_err());
    }
}
