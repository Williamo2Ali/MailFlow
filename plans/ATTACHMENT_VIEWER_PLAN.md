# MailFlow — Attachment Preview Plan

Audience: the coding agent (DeepSeek in OpenCode). Read this whole file, then work **one phase at a time**.
Goal: let the user preview mail attachments (PDF, images, text, Markdown, Word, Excel, PowerPoint, ZIP/RAR/7z listings) inside the app. **All parsing and conversion happens in Rust.** React only shows the finished HTML.

---

## 0. Rules for the agent (read first)

1. Work one phase at a time. After each phase run the checks listed in that phase, fix what fails, then write a short report (what changed, which checks passed) and **stop and wait** for the user to say "next".
2. Before editing, read `AGENTS.md`. Its conventions win over anything here if they conflict. Report the conflict instead of guessing.
3. Do not refactor anything unrelated. The only existing code you may touch is listed in each phase.
4. Never edit `src/routeTree.gen.ts`.
5. No `unwrap()` / `expect()` outside tests. Return `AppError` (see `src-tauri/src/error.rs`).
6. React must never receive a file path or raw attachment bytes. React receives only the `AttachmentPreview` DTO (sanitized HTML string).
7. Rust DTOs (`src-tauri/src/models.rs`) and `src/types/domain.ts` change together.
8. Machine has 16 GB RAM: use `cargo check --manifest-path src-tauri/Cargo.toml` (jobs=4 is already configured). Never pass `-j`.
9. If a crate API differs from the snippets below (versions move), follow the compiler and the crate docs. The snippets show intent, not guaranteed-compiling code.
10. If you need information that is not in this plan, ask the user. Do not invent.

---

## 1. Facts about the project (already verified in the repo)

- Tauri 2 + React 19 + TypeScript + Vite. Windows only. Personal use, not distributed.
- Mail comes from **Gmail API and Microsoft Graph** (not IMAP). Attachments are **not stored locally** by default: `download_attachment` in `src-tauri/src/commands.rs` fetches the bytes from the provider on demand, then asks for a Save-As path.
- Existing building blocks to reuse:
  - `commands::split_id(&str) -> (account_id, provider_id)`
  - `Database::attachment(message_id, attachment_id) -> Option<StoredAttachment { filename }>` (validates the id exists in the cache)
  - `Database::stored_account`, `sync::access_token`, `providers::mailbox::download_attachment(http, token, kind, provider_message, attachment_id) -> Vec<u8>`
  - Local archive: `ArchiveState::archived_attachment(&database, account_id, provider_id, attachment_id) -> Option<(filename, bytes)>`
  - `providers::text::sanitize_html(&str) -> String` (ammonia, pinned `=4.0.3`). Reuse it; do not add a second sanitizer.
  - `AppError` variants: `State(String)`, `InvalidData(String)`, `Io`, `Network`, ... serialized as a plain string.
- Frontend:
  - Services: `src/services/contracts.ts` (interface), `tauri-service.ts` (real), `mock-service.ts` (browser preview). Hooks in `src/hooks/use-mail-data.ts` use `mailService`.
  - Attachment cards: `src/components/mail/inbox.tsx` (~line 1672, class `attachment-card`, `IconButton` with `Download`) and `src/routes/archive.tsx` (~line 403, same markup, uses `file.state === "stored"`).
  - Helpers: `src/components/mail/attachment-utils.ts`. UI primitives: `src/components/ui/dialog.tsx`, `IconButton` from mail primitives, icons from `lucide-react`.
- CSP in `src-tauri/tauri.conf.json`: `default-src 'self'; img-src 'self' asset: http://asset.localhost data:; style-src 'self' 'unsafe-inline' ...`. `data:` images and inline styles are allowed; scripts are not. Do **not** loosen `script-src` / `default-src`.
- Cargo currently has: `ammonia`, `base64`, `rand`, `url`, `reqwest`, `rusqlite`, `tokio`, `tauri`, `rfd`. It does **not** have: `pulldown-cmark`, `pdfium-render`, `image`.

## 2. Locked decisions

| Topic | Decision |
|---|---|
| Output | One `AttachmentPreview { kind, html, note }` per attachment. HTML is a full self-contained document. |
| Display | React shows it in `<iframe sandbox="" srcDoc=...>` inside a Dialog. Empty `sandbox` = no scripts, no forms, no navigation, no popups. |
| Images, text, Markdown | Pure Rust. Images are embedded as `data:` URIs inside `<img>`. SVG is only ever shown through `<img>` (never inlined). |
| PDF | `pdfium-render` renders pages to JPEG data URIs (first 30 pages). `pdfium.dll` is provided by the user. |
| Word / Excel / PowerPoint / RTF / ODF | Converted to PDF by **LibreOffice headless**, then rendered by the PDF path. |
| Archives (zip/rar/7z/tar/gz) | **Listing only**, via `7z.exe l -slt`. Nothing is extracted or executed. |
| Executables (`exe, bat, cmd, js, vbs, ps1, msi, lnk, scr, com, jar, hta, reg`) | Never previewed. Return `kind = "blocked"` with an explanation. |
| Limits | 25 MB per attachment, 2 MB of text, 30 PDF pages, 500 archive entries, 90 s conversion timeout. |
| Caching | None in v1. |
| Out of scope | Editing, printing, extracting archives, `.doc` fidelity beyond what LibreOffice gives, password-protected files. |

---

## Phase 0 — Baseline and environment (no code changes)

Run and report the output of each (do not modify files):

```text
cargo check --manifest-path src-tauri/Cargo.toml
npm run typecheck
npm run lint
npm test
rustc --version
node --version
where soffice
where 7z
dir "C:\Program Files\LibreOffice\program\soffice.exe"
dir "C:\Program Files\7-Zip\7z.exe"
```

Also search the repo for any file named `pdfium.dll` and report the result.

**Done when:** you have reported all outputs. If LibreOffice, 7-Zip or `pdfium.dll` are missing, say so; the user will install them (`winget install TheDocumentFoundation.LibreOffice`, `winget install 7zip.7zip`, and download `pdfium-win-x64` from github.com/bblanchon/pdfium-binaries/releases, file `bin/pdfium.dll`). Phases 1–3 do not need them.

---

## Phase 1 — Rust preview module: text, Markdown, images

**Files to add:** `src-tauri/src/preview/mod.rs`, `preview/text.rs`, `preview/tools.rs` (empty stub for now).
**Files to edit:** `src-tauri/Cargo.toml` (add `pulldown-cmark = "0.12"`), `src-tauri/src/lib.rs` (`mod preview;` only), `src-tauri/src/models.rs` (new DTO).

### 1.1 DTO (`models.rs`, next to `AttachmentInfo`)

```rust
/// A finished, sanitized preview of one attachment.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentPreview {
    /// "image" | "pdf" | "text" | "markdown" | "office" | "archive" | "blocked" | "unsupported"
    pub kind: String,
    /// A complete HTML document, safe to put in a sandboxed iframe.
    pub html: String,
    /// A short human note (e.g. "Showing the first 30 of 120 pages."), if any.
    pub note: Option<String>,
}
```

### 1.2 `preview/mod.rs`

```rust
//! Attachment previews. Untrusted bytes go in; sanitized HTML comes out.
//! Nothing here touches the network or the webview.

mod text;
pub mod tools;

use crate::error::AppError;
use crate::models::AttachmentPreview;
use base64::{engine::general_purpose::STANDARD, Engine};

pub const MAX_PREVIEW_BYTES: usize = 25 * 1024 * 1024;
pub const MAX_TEXT_BYTES: usize = 2 * 1024 * 1024;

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
    AttachmentPreview { kind: kind.as_str().into(), html: document(&body), note }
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
            format!("<p>No preview is available for <b>{}</b>. Use Download.</p>", escape(filename)),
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
        // Phases 4-6 replace these arms.
        Kind::Pdf | Kind::Office | Kind::Archive => Ok(result(
            kind,
            "<p>This preview type is not available yet.</p>".into(),
            None,
        )),
    }
}
```

### 1.3 `preview/text.rs`

```rust
use super::{escape, MAX_TEXT_BYTES};

fn clip(bytes: &[u8]) -> (String, Option<String>) {
    let cut = bytes.len().min(MAX_TEXT_BYTES);
    let text = String::from_utf8_lossy(&bytes[..cut]).into_owned();
    let note = (bytes.len() > cut).then(|| "Showing the first 2 MB of the file.".to_string());
    (text, note)
}

pub fn plain(bytes: &[u8]) -> (String, Option<String>) {
    let (text, note) = clip(bytes);
    (format!("<pre>{}</pre>", escape(&text)), note)
}

pub fn markdown(bytes: &[u8]) -> (String, Option<String>) {
    let (text, note) = clip(bytes);
    let options = pulldown_cmark::Options::ENABLE_TABLES
        | pulldown_cmark::Options::ENABLE_STRIKETHROUGH
        | pulldown_cmark::Options::ENABLE_TASKLISTS;
    let parser = pulldown_cmark::Parser::new_ext(&text, options);
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, parser);
    // Raw HTML inside Markdown is untrusted: reuse the app's sanitizer.
    (crate::providers::text::sanitize_html(&html), note)
}
```

### 1.4 Unit tests (inside `preview/mod.rs` or `preview/text.rs`, `#[cfg(test)]`)

- `classify("a.PDF") == Kind::Pdf`; `classify("x.exe") == Kind::Blocked`; `classify("noext") == Kind::Unsupported`.
- `render("n.txt", b"<script>alert(1)</script>")` → html contains `&lt;script&gt;` and not `<script>`.
- `render("n.md", b"hi <script>alert(1)</script>")` → html does not contain `<script`.
- `render("a.svg", ...)` → html contains `<img src="data:image/svg+xml;base64,` and no `<svg`.
- `render("run.exe", ...)` → `kind == "blocked"`.
- Oversized input (`MAX_PREVIEW_BYTES + 1` bytes) → `Err`.

**Done when:** `cargo check` and `cargo test --manifest-path src-tauri/Cargo.toml preview` pass. Report and stop.

---

## Phase 2 — Tauri commands (mail + local archive)

**Files to edit:** `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs` (register two commands).

### 2.1 Extract a helper from `download_attachment` (behaviour must not change)

Move the "validate row → account → token → provider bytes" part into:

```rust
/// Returns (stored filename, bytes). Shared by Save-As and Preview.
async fn fetch_attachment_bytes(
    database: &Database,
    session: &Session,
    message_id: &str,
    attachment_id: &str,
) -> Result<(String, Vec<u8>), AppError> {
    let (account_id, provider_message) = split_id(message_id)?;
    let stored = database
        .attachment(message_id, attachment_id)?
        .ok_or_else(|| AppError::InvalidData("That attachment is no longer cached.".into()))?;
    let account = database
        .stored_account(&account_id)?
        .ok_or_else(|| AppError::InvalidData("That account is not connected.".into()))?;
    let token = sync::access_token(database, session, &account).await?;
    let bytes = mailbox::download_attachment(
        &session.http, &token, &account.kind, &provider_message, attachment_id,
    )
    .await?;
    Ok((stored.filename, bytes))
}
```

`download_attachment` then calls it (`&database`, `&session` deref from `State`) and keeps its Save-As dialog code unchanged. Match the exact types/names already used in that function; adjust the snippet to them.

### 2.2 New commands

```rust
async fn render_preview(filename: String, bytes: Vec<u8>) -> Result<AttachmentPreview, AppError> {
    tauri::async_runtime::spawn_blocking(move || crate::preview::render(&filename, &bytes))
        .await
        .map_err(|_| AppError::State("The preview stopped unexpectedly.".into()))?
}

/// Builds a preview of one attachment of a cached message. Only HTML leaves Rust.
#[tauri::command]
pub async fn preview_attachment(
    database: State<'_, Database>,
    session: State<'_, Session>,
    message_id: String,
    attachment_id: String,
) -> Result<AttachmentPreview, AppError> {
    let (filename, bytes) =
        fetch_attachment_bytes(&database, &session, &message_id, &attachment_id).await?;
    render_preview(filename, bytes).await
}

/// Same, for a saved copy in the local archive (works offline).
#[tauri::command]
pub async fn archive_preview_attachment(
    database: State<'_, Database>,
    archive: State<'_, ArchiveState>,
    message_id: String,
    attachment_id: String,
) -> Result<AttachmentPreview, AppError> {
    let (account_id, provider_id) = split_id(&message_id)?;
    let Some((filename, bytes)) =
        archive.archived_attachment(&database, &account_id, &provider_id, &attachment_id)?
    else {
        return Err(AppError::InvalidData(
            "That attachment is not stored in the local archive.".into(),
        ));
    };
    render_preview(filename, bytes).await
}
```

Add both to `tauri::generate_handler![...]` in `lib.rs`, next to `download_attachment` / `archive_save_attachment`. Import `AttachmentPreview` where `commands.rs` imports its other models.

**Done when:** `cargo check` passes and the existing download/save-as code path is byte-for-byte equivalent in behaviour. Report and stop.

---

## Phase 3 — Frontend shell (thin, no parsing logic)

**Files to add:** `src/components/mail/attachment-preview.tsx`.
**Files to edit:** `src/types/domain.ts`, `src/services/contracts.ts`, `tauri-service.ts`, `mock-service.ts`, `src/hooks/use-mail-data.ts`, `src/components/mail/attachment-utils.ts`, `src/components/mail/inbox.tsx`, `src/routes/archive.tsx`.

### 3.1 Types and services

`domain.ts`:

```ts
/** A finished preview built in Rust. `html` is a complete sanitized document. */
export type AttachmentPreview = {
  kind: "image" | "pdf" | "text" | "markdown" | "office" | "archive" | "blocked" | "unsupported";
  html: string;
  note: string | null;
};
```

`contracts.ts` (next to `downloadAttachment` / `archiveSaveAttachment`):

```ts
/** Renders one attachment as sanitized HTML in Rust. */
previewAttachment(messageId: string, attachmentId: string): Promise<AttachmentPreview>;
/** Same, from the local archive. */
archivePreviewAttachment(messageId: string, attachmentId: string): Promise<AttachmentPreview>;
```

`tauri-service.ts`:

```ts
previewAttachment: (messageId, attachmentId) =>
  invoke<AttachmentPreview>("preview_attachment", { messageId, attachmentId }),
archivePreviewAttachment: (messageId, attachmentId) =>
  invoke<AttachmentPreview>("archive_preview_attachment", { messageId, attachmentId }),
```

`mock-service.ts`: return a small fixed preview (`kind: "text"`, a one-paragraph HTML document) so `npm run dev` still works.

### 3.2 `attachment-utils.ts`

Add (extension list must match Rust `classify`, minus `Blocked`/`Unsupported`):

```ts
const PREVIEWABLE = new Set([
  "png","jpg","jpeg","gif","webp","bmp","svg","pdf","txt","log","json","xml","csv","tsv","eml",
  "ini","yaml","yml","md","markdown","doc","docx","odt","rtf","xls","xlsx","xlsm","ods","ppt",
  "pptx","odp","zip","rar","7z","tar","gz","tgz","bz2","xz",
]);

export function canPreview(name: string): boolean {
  const extension = name.split(".").pop()?.toLowerCase() ?? "";
  return PREVIEWABLE.has(extension);
}
```

Add a vitest test for it in the existing test layout (look at how other tests are named).

### 3.3 Hook (`use-mail-data.ts`)

```ts
export type PreviewRequest = {
  source: "mail" | "archive";
  messageId: string;
  attachmentId: string;
  name: string;
};

export function useAttachmentPreview(request: PreviewRequest | null) {
  return useQuery({
    queryKey: ["attachment-preview", request?.source, request?.messageId, request?.attachmentId],
    queryFn: () =>
      request!.source === "archive"
        ? mailService.archivePreviewAttachment(request!.messageId, request!.attachmentId)
        : mailService.previewAttachment(request!.messageId, request!.attachmentId),
    enabled: request !== null,
    staleTime: Infinity,
    gcTime: 60_000, // previews can be several MB
    retry: false,
  });
}
```

(Follow the file's existing import style; `useQuery` may need importing.)

### 3.4 Dialog component

`attachment-preview.tsx`: a controlled `Dialog` (copy class names and structure from an existing dialog, e.g. the "All accounts" modal, so it matches the design system).

Requirements:
- Props: `{ request: PreviewRequest | null; onClose: () => void }`.
- Title = `request.name`. While `isPending`: `Loader2` spinner ("Preparing preview…"). On error: the error text (Tauri errors arrive as **plain strings**, so use `typeof error === "string" ? error : "Preview failed."`).
- Success: `<iframe title={...} sandbox="" srcDoc={data.html} className="…" />`, filling the dialog body (about 80 vw × 75 vh, follow the modal sizing already in `styles.css`). Show `data.note` under it if present.
- **`sandbox` must stay exactly `""`.** Never add `allow-scripts` or `allow-same-origin`.
- Escape closes it (Radix Dialog does this already).
- Add the minimal CSS to `src/styles.css`, following that file's role-based style.

### 3.5 Buttons

In `inbox.tsx` (card ~line 1672) and `archive.tsx` (~line 403): add an `IconButton` with the `Eye` icon (label `Preview ${file.name}`) **before** the Download button, shown only when `canPreview(file.name)` (in the archive also only when `stored`). On click: set a local `previewRequest` state; render `<AttachmentPreviewDialog request={previewRequest} onClose={() => setPreviewRequest(null)} />` once per view.

**Done when:** `npm run typecheck`, `npm run lint`, `npm test` pass, and the user runs `npm run tauri dev` and confirms: a `.txt`, a `.md` and a `.png` attachment preview correctly, a `.exe` shows the blocked notice, a `.pdf` shows "not available yet". If the iframe stays blank, open devtools and read the console CSP message first; report it, do not weaken the CSP. Report and stop.

---

## Phase 4 — PDF (pdfium)

**Prerequisite from the user:** `pdfium.dll` (Windows x64, from bblanchon/pdfium-binaries) placed at `src-tauri/resources/pdfium.dll`. Check it exists before starting; if not, ask the user. Add `src-tauri/resources/pdfium.dll` handling to `.gitignore`? No: keep it untracked only if the user prefers; ask.

**Edit:** `Cargo.toml` (`pdfium-render = "0.8"`; if `image` is needed directly, pick the same major version that `cargo tree -i image` shows for pdfium-render to avoid type mismatches), `tauri.conf.json` (`bundle.resources`: add `"resources/pdfium.dll"` **only after the file exists**, or the build fails), `preview/mod.rs` (new arm), add `preview/pdf.rs`, fill `preview/tools.rs`.

### 4.1 `tools.rs` — locating external files (override by env var first)

```rust
use std::path::PathBuf;

fn first_existing(candidates: Vec<PathBuf>) -> Option<PathBuf> {
    candidates.into_iter().find(|p| p.is_file())
}

pub fn pdfium_dir() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Ok(v) = std::env::var("MAILFLOW_PDFIUM_DIR") { dirs.push(PathBuf::from(v)); }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() { dirs.push(d.to_path_buf()); dirs.push(d.join("resources")); }
    }
    dirs.push(PathBuf::from("resources"));
    dirs.push(PathBuf::from("src-tauri/resources"));
    dirs.into_iter().find(|d| d.join("pdfium.dll").is_file())
}

pub fn soffice() -> Option<PathBuf> {
    let mut c = Vec::new();
    if let Ok(v) = std::env::var("MAILFLOW_SOFFICE") { c.push(PathBuf::from(v)); }
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(base) = std::env::var(var) {
            c.push(PathBuf::from(base).join(r"LibreOffice\program\soffice.exe"));
        }
    }
    first_existing(c)
}

pub fn seven_zip() -> Option<PathBuf> {
    let mut c = Vec::new();
    if let Ok(v) = std::env::var("MAILFLOW_7Z") { c.push(PathBuf::from(v)); }
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(base) = std::env::var(var) {
            c.push(PathBuf::from(base).join(r"7-Zip\7z.exe"));
        }
    }
    first_existing(c)
}
```

### 4.2 `pdf.rs`

```rust
use super::{data_uri, tools};
use crate::error::AppError;
use pdfium_render::prelude::*;
use std::{io::Cursor, sync::Mutex};

pub const MAX_PAGES: usize = 30;
// Pdfium is not thread-safe: one render at a time.
static PDFIUM_LOCK: Mutex<()> = Mutex::new(());

fn fail(message: impl std::fmt::Display) -> AppError {
    AppError::State(format!("PDF preview failed: {message}"))
}

/// Returns (body html, optional note). Blocking.
pub fn render(bytes: &[u8]) -> Result<(String, Option<String>), AppError> {
    let _guard = PDFIUM_LOCK.lock()?;
    let dir = tools::pdfium_dir().ok_or_else(|| {
        AppError::Config(
            "pdfium.dll was not found. Put it in src-tauri/resources or set MAILFLOW_PDFIUM_DIR.".into(),
        )
    })?;
    let bindings = Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(&dir))
        .map_err(fail)?;
    let pdfium = Pdfium::new(bindings);
    let document = pdfium.load_pdf_from_byte_slice(bytes, None).map_err(fail)?;
    let total = document.pages().len() as usize;
    let config = PdfRenderConfig::new().set_target_width(1000);

    let mut html = String::new();
    for page in document.pages().iter().take(MAX_PAGES) {
        let image = page.render_with_config(&config).map_err(fail)?.as_image();
        let rgb = image.to_rgb8(); // JPEG has no alpha channel
        let mut out = Cursor::new(Vec::new());
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80)
            .encode_image(&rgb)
            .map_err(fail)?;
        html.push_str(&format!(r#"<img src="{}" alt="">"#, data_uri("image/jpeg", &out.into_inner())));
    }
    let note = (total > MAX_PAGES).then(|| format!("Showing the first {MAX_PAGES} of {total} pages."));
    Ok((html, note))
}
```

(If `as_image()` returns a `Result` in the installed version, handle it. A password-protected PDF returns an error: show it as is.)

### 4.3 Wire it

In `render()` (mod.rs) replace the `Kind::Pdf` arm:

```rust
Kind::Pdf => {
    let (body, note) = pdf::render(bytes)?;
    Ok(result(kind, body, note))
}
```

and add `mod pdf;`.

**Done when:** `cargo check` passes; the user previews a real multi-page PDF in `npm run tauri dev`. Also test a corrupted `.pdf` (rename a text file): it must show an error, not crash. Report and stop.

---

## Phase 5 — Word / Excel / PowerPoint via LibreOffice

**Add:** `preview/office.rs`. **Edit:** `preview/mod.rs`.

Behaviour:
1. Write the bytes to a fresh temp folder `%TEMP%\mailflow-preview\<random hex>\input.<ext>`. The input file name is fixed (never the sender's name); `<ext>` is the validated lowercase extension (alphanumeric, ≤ 5 chars).
2. Run `soffice.exe --headless --norestore --nolockcheck --nodefault --nologo -env:UserInstallation=<file URL of %TEMP%\mailflow-preview\lo-profile> --convert-to pdf --outdir <folder> <input>` with `CREATE_NO_WINDOW` (`0x08000000`, via `std::os::windows::process::CommandExt::creation_flags`, behind `#[cfg(windows)]`). Build the profile URL with `url::Url::from_directory_path`.
3. Poll `child.try_wait()` every 100 ms; kill the process and return an error after **90 s**.
4. Read `input.pdf`, delete the temp folder in all cases (a small `Drop` guard), then pass the PDF bytes to `pdf::render`.
5. Serialize conversions with a `static CONVERT_LOCK: Mutex<()>` (one LibreOffice profile cannot run twice at once).
6. If `tools::soffice()` is `None`, return `AppError::Config("LibreOffice was not found. Install it or set MAILFLOW_SOFFICE.")`.

Skeleton:

```rust
use super::{pdf, tools};
use crate::error::AppError;
use std::{path::{Path, PathBuf}, process::{Command, Stdio}, sync::Mutex, time::{Duration, Instant}};

static CONVERT_LOCK: Mutex<()> = Mutex::new(());
const TIMEOUT: Duration = Duration::from_secs(90);

struct TempDir(PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

pub fn to_pdf(extension: &str, bytes: &[u8]) -> Result<Vec<u8>, AppError> {
    // 1. validate extension  2. temp dir + input file  3. spawn soffice  4. wait with timeout
    // 5. read input.pdf      6. TempDir drops and cleans up
    todo!()
}
```

(Implement it fully; the `todo!()` only marks the part to write.)

Wire up in `mod.rs`:

```rust
Kind::Office => {
    let pdf_bytes = office::to_pdf(&ext, bytes)?;
    let (body, note) = pdf::render(&pdf_bytes)?;
    Ok(result(kind, body, note))
}
```

Security notes: LibreOffice's default macro security blocks macros in headless conversion; do not change it. Never use the sender's file name in a path or command line.

**Done when:** `cargo check` passes and the user previews one `.docx`, one `.xlsx`, one `.pptx`. The first conversion may take several seconds (LibreOffice cold start). Also test: timeout/failure shows an error and leaves no folder behind in `%TEMP%\mailflow-preview` (except `lo-profile`). Report and stop.

---

## Phase 6 — Archives (listing only)

**Add:** `preview/archive.rs`. **Edit:** `preview/mod.rs`.

Run `7z.exe l -slt -sccUTF-8 -- <temp file>` (same temp-file technique and `CREATE_NO_WINDOW`; `stdin` = `Stdio::null()`; 30 s timeout so encrypted archives cannot hang waiting for a password). Parse the `-slt` output into entries (`Path = ...`, `Size = ...`, `Folder = +/-`). Keep the parser a **pure function** `fn parse_listing(output: &str) -> Vec<Entry>` so it can be unit-tested with a pasted sample. Skip the first block (the archive itself, which appears before the `----------` line). Show at most 500 entries in a table (name, size); if there are more, add a note. Mark executable extensions with the `warn` class and the word "executable". Escape every name.

If `tools::seven_zip()` is `None`: `AppError::Config("7-Zip was not found. Install it or set MAILFLOW_7Z.")`.

**Done when:** `cargo test` for `parse_listing` passes; the user previews a `.zip` and a `.rar`. Report and stop.

---

## Phase 7 — Hardening, tests, docs

1. Unit tests: archive parser, `extension()` on odd names (`"a.b.PDF"`, `"..."`, no extension, Arabic file names), `tools` env overrides.
2. Make sure no panic path remains (`cargo clippy --manifest-path src-tauri/Cargo.toml` if available; fix only warnings in the new `preview/` code).
3. Update `AGENTS.md` with a short **"Attachment preview"** section in the same style as the others: Rust renders everything to sanitized HTML; commands `preview_attachment` and `archive_preview_attachment`; iframe `sandbox=""`; limits; external tools (LibreOffice, 7-Zip, `pdfium.dll`) and their env overrides; blocked extensions; "React never receives paths or bytes".
4. Run the whole suite: `cargo check`, `cargo test`, `npm run typecheck`, `npm run lint`, `npm test`, `npm run build`.

---

## Manual test checklist (for the user)

| File | Expected |
|---|---|
| `.txt` with `<script>` inside | text shown literally |
| `.md` with a table and a `<script>` | table rendered, script gone |
| `.png`, `.jpg`, `.svg` | image shown |
| `.pdf` 1 page and 50+ pages | pages shown, note about the first 30 |
| `.docx` Arabic text | text and layout shown, RTL preserved |
| `.xlsx` | sheets as pages of the PDF |
| `.pptx` | slides as pages |
| `.zip`, `.rar` | entry list |
| `.exe` | blocked notice, nothing executed |
| Attachment > 25 MB | clear "download instead" message |
| Archive view, no internet | stored attachment previews offline |

## Rejected alternatives (do not implement)

- `docx-rs` / `calamine` as the main Word/Excel path: they lose layout, tables and images; LibreOffice is installed on this machine.
- Showing the PDF with WebView2's built-in viewer: needs the asset protocol and CSP changes, which weakens the app's security model.
- Rendering HTML inline in React without an iframe: document CSS could leak into the app UI.
- Extracting archives to disk: not needed for a preview and widens the attack surface.
