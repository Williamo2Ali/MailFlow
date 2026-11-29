# MailFlow — Local backup and archive

> **Status:** planned, not implemented (2026-11-29).
> **Scope:** a manual, local-only backup of mail that survives deletion from
> Gmail or Microsoft Graph.
> **Companion documents:** `README.md` (product reference) and `AGENTS.md`
> (engineering rules). This file is the source of truth for the backup design;
> `README.md` will describe the feature as shipped only after it is built.

The working cache (`mailflow.db`) is a prunable window over the provider: it
keeps the newest page of each folder and drops rows that leave that window.
Deleting a message in Gmail therefore deletes it from MailFlow. The archive is a
second, independent database that is never pruned and never written to by a
normal sync.

---

## 1. Locked decisions

These were chosen in the planning conversation and are not open for
reinterpretation during implementation.

| Area                    | Decision                                             | Consequence                                                   |
| ----------------------- | ---------------------------------------------------- | ------------------------------------------------------------- |
| Database engine         | **SQLite only**, in its own file                     | No MySQL adapter and no storage trait in this phase           |
| Attachment bytes        | **Saved**, up to **50 MB per file**                  | Larger files keep name, type, and size only                   |
| Attachment location     | **A folder beside the archive database**             | The database stays small and every file is inspectable        |
| Access to archived mail | **Settings, the local archive screen, and export**     | The screen reads the backup only; no provider action          |
| When it runs            | **Manual only**                                      | No automatic copy after a normal sync                         |
| Export format           | **One `.mbox` file**                                 | Opens in Thunderbird and Apple Mail; attachments are embedded |
| Selection               | **Selected rows, a whole folder, and a sender rule** | Covers one message, one folder, and "every HTC mail"          |
| Spam and Trash          | **Manual choice per folder**                         | Not archived unless the person ticks them                     |
| Encryption              | Plain SQLite, like `mailflow.db`                     | Documented; SQLCipher is a later option                       |
| Raw MIME                | Not stored                                           | Export rebuilds MIME from text, HTML, and attachments         |

Explicitly out of scope for this phase:

- MySQL or any server database.
- Automatic or scheduled backups.
- Restoring archived mail back into Gmail or Graph.
- Preserving Gmail's original MIME, DKIM signatures, or server-side labels as
  raw headers.
- Encryption at rest.

> Later addition: `/archive` (**Local archive**) reads, searches, and deletes
> saved copies and saves their attachments. It is read-only with respect to the
> provider and does not change any decision above. See the README's "Local
> archive browser" section.

---

## 2. Storage layout

Default location:

```
%APPDATA%\app.mailflow.desktop\archive\
  mailflow-archive.db          archive database (WAL + SHM beside it)
  attachments\
    ab\
      cd\
        abcd1234...<sha256>.<ext>
```

- The archive database is a **second SQLite file**. It has no foreign keys to
  `mailflow.db` and no rows that point at cache ids.
- `archive.path` in the working database's `settings` table stores the chosen
  root. When the key is absent the default above is used.
- Attachment paths are stored **relative to the archive root**
  (`attachments/ab/cd/<sha256>.pdf`), so moving the whole folder does not
  invalidate the database.
- Every attachment is written once per SHA-256. Two messages carrying the same
  file share one blob on disk.
- A backup of the archive is a copy of the whole `archive` folder. For a
  consistent copy while the app is open, the export command can also produce a
  `VACUUM INTO` snapshot.
- Changing the folder offers three actions:
  - **Open an existing archive** — validate the schema, then use it.
  - **Create a new archive here** — an empty database and attachments folder.
  - **Move the archive here** — copy the database (via `VACUUM INTO`) and the
    attachments, verify counts, switch the setting, and only then remove the
    old copy.
- The archive path is never created implicitly on a drive that disappeared. A
  missing or read-only folder produces a clear error in Settings and disables
  the backup buttons; the app keeps running.

---

## 3. Archive schema (version 1)

The archive owns its own migration list in `src-tauri/src/archive/schema.rs`,
tracked by `archive_meta.schema_version`. It is independent of
`mailflow.db`'s `PRAGMA user_version` (currently 11).

Connection settings:

```sql
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA busy_timeout = 5000;
PRAGMA foreign_keys = OFF;
```

`foreign_keys = OFF` is deliberate: the archive must not acquire a dependency
on the cache. Integrity is enforced by the writer, not by the cache.

### 3.1 Tables

```sql
CREATE TABLE archive_meta (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

CREATE TABLE archive_accounts (
  account_id        TEXT PRIMARY KEY,
  provider_kind     TEXT NOT NULL,
  email             TEXT NOT NULL,
  display_name      TEXT NOT NULL DEFAULT '',
  first_archived_at TEXT NOT NULL DEFAULT '',
  last_archived_at  TEXT NOT NULL DEFAULT ''
);

CREATE TABLE archive_messages (
  account_id      TEXT NOT NULL,
  provider_id     TEXT NOT NULL,
  thread_id       TEXT NOT NULL DEFAULT '',
  rfc_message_id  TEXT NOT NULL DEFAULT '',
  in_reply_to     TEXT NOT NULL DEFAULT '',
  references_hdr  TEXT NOT NULL DEFAULT '',
  folder          TEXT NOT NULL DEFAULT '',
  sender_name     TEXT NOT NULL DEFAULT '',
  sender_addr     TEXT NOT NULL DEFAULT '',
  recipients      TEXT NOT NULL DEFAULT '',
  cc              TEXT NOT NULL DEFAULT '',
  subject         TEXT NOT NULL DEFAULT '',
  preview         TEXT NOT NULL DEFAULT '',
  received_at     TEXT NOT NULL DEFAULT '',
  is_read         INTEGER NOT NULL DEFAULT 0,
  is_starred      INTEGER NOT NULL DEFAULT 0,
  is_important    INTEGER NOT NULL DEFAULT 0,
  has_attachments INTEGER NOT NULL DEFAULT 0,
  label_ids       TEXT NOT NULL DEFAULT '',
  body_text       TEXT NOT NULL DEFAULT '',
  body_html       TEXT NOT NULL DEFAULT '',
  links           TEXT NOT NULL DEFAULT '[]',
  unsubscribe     TEXT NOT NULL DEFAULT '',
  source          TEXT NOT NULL DEFAULT '',
  archived_at     TEXT NOT NULL,
  last_seen_at    TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (account_id, provider_id)
);

CREATE INDEX archive_messages_received
  ON archive_messages (account_id, received_at DESC);
CREATE INDEX archive_messages_sender
  ON archive_messages (account_id, sender_addr);
CREATE INDEX archive_messages_folder
  ON archive_messages (account_id, folder);

CREATE TABLE archive_attachments (
  account_id    TEXT NOT NULL,
  provider_id   TEXT NOT NULL,
  attachment_id TEXT NOT NULL,
  filename      TEXT NOT NULL,
  mime_type     TEXT NOT NULL DEFAULT '',
  size_bytes    INTEGER NOT NULL DEFAULT 0,
  is_inline     INTEGER NOT NULL DEFAULT 0,
  sha256        TEXT NOT NULL DEFAULT '',
  relative_path TEXT NOT NULL DEFAULT '',
  state         TEXT NOT NULL DEFAULT 'metadata',
  error         TEXT NOT NULL DEFAULT '',
  archived_at   TEXT NOT NULL,
  PRIMARY KEY (account_id, provider_id, attachment_id)
);

CREATE INDEX archive_attachments_sha
  ON archive_attachments (sha256);

CREATE TABLE archive_folder_state (
  account_id  TEXT NOT NULL,
  folder      TEXT NOT NULL,
  cursor      TEXT NOT NULL DEFAULT '',
  completed   INTEGER NOT NULL DEFAULT 0,
  archived    INTEGER NOT NULL DEFAULT 0,
  last_run_at TEXT NOT NULL DEFAULT '',
  last_error  TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (account_id, folder)
);

CREATE TABLE archive_rules (
  id          TEXT PRIMARY KEY,
  account_id  TEXT NOT NULL,
  pattern     TEXT NOT NULL,
  created_at  TEXT NOT NULL,
  last_run_at TEXT NOT NULL DEFAULT '',
  archived    INTEGER NOT NULL DEFAULT 0,
  last_error  TEXT NOT NULL DEFAULT ''
);

CREATE TABLE archive_rule_state (
  rule_id     TEXT PRIMARY KEY,
  cursor      TEXT NOT NULL DEFAULT '',
  completed   INTEGER NOT NULL DEFAULT 0,
  archived    INTEGER NOT NULL DEFAULT 0,
  last_run_at TEXT NOT NULL DEFAULT ''
);

CREATE TABLE archive_runs (
  id          TEXT PRIMARY KEY,
  kind        TEXT NOT NULL,           -- messages | folder | rule | export | verify
  account_id  TEXT NOT NULL DEFAULT '',
  target      TEXT NOT NULL DEFAULT '',
  status      TEXT NOT NULL,           -- running | done | cancelled | failed
  archived    INTEGER NOT NULL DEFAULT 0,
  skipped     INTEGER NOT NULL DEFAULT 0,
  error       TEXT NOT NULL DEFAULT '',
  started_at  TEXT NOT NULL,
  finished_at TEXT NOT NULL DEFAULT ''
);
```

When a provider omits an attachment id, the writer keys the row with
`<index>:<filename>` so it stays stable for that message. `state` moves from
`metadata` to `stored`, `too_large`, or `failed` as the bytes are handled.

`archive_meta` keys:

| Key                    | Meaning                                             |
| ---------------------- | --------------------------------------------------- |
| `schema_version`       | `1`                                                 |
| `max_attachment_bytes` | `52428800` (50 MB), editable in Settings            |
| `last_export_at`       | ISO timestamp of the last successful export         |
| `last_verify_at`       | ISO timestamp of the last verify run                |
| `archive_bytes`        | Last measured size of the database plus attachments |

The last 50 rows of `archive_runs` are kept; older rows are pruned when the
archive is opened.

### 3.2 Upsert rules

- A message is keyed by `(account_id, provider_id)`. `Mail.id` is
  `"<account_id>:<provider_id>"`, so both sides agree without sharing a table.
- `INSERT ... ON CONFLICT DO UPDATE` refreshes the content and sets
  `last_seen_at`, but **never changes `archived_at`** and never deletes a row.
- A message that disappears from the provider is kept. Absence is not proof of
  deletion, and the archive's purpose is to survive that deletion.
- `body_html` is sanitized again with `providers::text::sanitize_html` before
  storage, even though the cache already sanitized it. The archive must be safe
  if it is ever opened by a later build.
- `links` is the same JSON array the cache stores; `unsubscribe` is the same
  JSON object, or an empty string.
- `folder` is the provider-derived folder (`google::folder_of` or Graph's
  `parentFolderId`), never the query that found the message. A sender-rule hit
  in Sent therefore stays in Sent.

---

## 4. Module layout

```
src-tauri/src/archive/
  mod.rs          Public commands' backend: open/close, status, options, jobs
  schema.rs       Migration list and PRAGMAs for the archive file
  store.rs        SQLite reads/writes: upsert, state, rules, stats, marks
  job.rs          Page loop, resume, cancel, progress, attachment pipeline
  attachments.rs  SHA-256, sharded paths, atomic writes, dedupe
  export.rs       Streaming .mbox writer and its report
  verify.rs       Integrity check, missing/orphan attachment report
```

There is **no `ArchiveStore` trait** in this phase. `store.rs` is a plain
struct over one `rusqlite::Connection` behind a `Mutex`, and the commands never
see SQL. Keeping the SQL in one module is enough to add another engine later
without pretending that an unused abstraction is already justified.

`src-tauri/src/lib.rs` adds one managed value:

```rust
app.manage(archive::ArchiveState::new(&data_dir));
```

The archive connection is opened lazily on first use and closed when the path
changes. The job runner owns the single writer connection. Status and mark
reads take its mutex briefly; the exporter opens its own read-only connection
so a long export never blocks a running backup.

---

## 5. Commands and DTOs

Commands follow the existing pattern: declared in `commands.rs`, registered in
`lib.rs`, wrapped once in `src/services/tauri-service.ts`, and called only
through `src/services`.

| Command                   | Args                          | Returns             | Notes                                                   |
| ------------------------- | ----------------------------- | ------------------- | ------------------------------------------------------- |
| `archive_status`          | —                             | `ArchiveStatus`     | Path, counts, size, last run, options, current job      |
| `archive_set_options`     | `options`                     | `ArchiveStatus`     | Attachment cap; path changes use `archive_move`         |
| `archive_pick_folder`     | —                             | `string \| null`    | Native folder picker, no side effects                   |
| `archive_move`            | `path`, `mode`                | `ArchiveStatus`     | `open`, `create`, or `move`; validates before switching |
| `archive_open_folder`     | —                             | `void`              | Opens the archive root in Explorer                      |
| `archive_backup_messages` | `messageIds`                  | `ArchiveJobStarted` | Copies cached rows, then downloads attachments          |
| `archive_backup_folder`   | `accountId`, `folder`, `full` | `ArchiveJobStarted` | Crawls with the archive's own cursor                    |
| `archive_list_rules`      | —                             | `ArchiveRule[]`     | Rules for every account                                 |
| `archive_add_rule`        | `accountId`, `pattern`        | `ArchiveRule`       | Validates and stores the pattern                        |
| `archive_delete_rule`     | `ruleId`                      | `void`              | Deletes the rule, never the archived mail               |
| `archive_run_rule`        | `ruleId`, `full`              | `ArchiveJobStarted` | Provider search for that sender                         |
| `archive_cancel`          | —                             | `bool`              | Raises the running job's cancel flag                    |
| `archive_export_mbox`     | `path?`                       | `ArchiveExport`     | Native save dialog when `path` is absent                |
| `archive_verify`          | —                             | `ArchiveVerify`     | Integrity, missing files, orphans                       |
| `archive_marks`           | `accountId`                   | `ArchiveMark[]`     | Archived provider ids for the row badge                 |

DTOs live in `models.rs` and mirror new types in `src/types/domain.ts`:

```ts
type ArchiveJobKind = "messages" | "folder" | "rule" | "export" | "verify";
type ArchiveJobStatus = "running" | "done" | "cancelled" | "failed";

interface ArchiveStatus {
  path: string;
  available: boolean;
  schemaVersion: number;
  messages: number;
  attachments: number;
  storedBytes: number;
  maxAttachmentMb: number;
  lastRun: string | null;
  lastError: string | null;
  job: ArchiveJob | null;
}

interface ArchiveJob {
  id: string;
  kind: ArchiveJobKind;
  status: ArchiveJobStatus;
  accountId: string;
  target: string;
  processed: number;
  archived: number;
  skipped: number;
  current: string;
  startedAt: string;
}

interface ArchiveJobStarted {
  jobId: string;
}

interface ArchiveOptions {
  maxAttachmentMb: number;
}

interface ArchiveMark {
  messageId: string;
  archivedAt: string;
}

interface ArchiveRule {
  id: string;
  accountId: string;
  pattern: string;
  lastRunAt: string | null;
  archived: number;
  lastError: string | null;
}

interface ArchiveExport {
  path: string;
  messages: number;
  attachments: number;
  missing: number;
  bytes: number;
}

interface ArchiveVerify {
  database: "ok" | "damaged";
  missingFiles: number;
  orphanFiles: number;
  checkedAt: string;
}
```

Progress is pushed through two events, emitted on the `AppHandle`:

- `archive://progress` — `ArchiveProgress` at most four times per second and
  once per page: job id, kind, target, processed, archived, skipped, current
  subject, and an optional non-fatal error.
- `archive://finished` — the final `ArchiveJob` plus a short message.

The frontend listens once in `src/hooks/use-archive.ts` and writes the payload
into React Query's cache, so the Settings screen and the list badge share one
source of truth.

---

## 6. The job runner

Only **one archive job runs at a time**. A second start command returns a clear
"a backup is already running" error instead of queueing silently.

### 6.1 Shared rules

- The runner claims the account's provider slot with
  `Session::begin_sync(account_id)` and releases it with `end_sync`, so an
  archive never overlaps a normal sync for the same account. If the slot is
  already taken, it waits up to 30 seconds and then reports "the account is
  busy" instead of firing parallel requests.
- One access token is fetched per account through `sync::access_token`, not per
  message. `AppError::ReconnectRequired` marks the account and ends that
  account's part of the job without failing the others.
- A page is one SQLite transaction: upsert the messages and their attachment
  metadata, update the cursor, commit. A crash can lose at most the page in
  flight, never a half-written row.
- Between pages the runner sleeps 250–400 ms (with jitter). On HTTP 429 or 5xx
  it retries three times with 2 s, 4 s, and 8 s backoff, then records the error
  and stops that target.
- `archive_cancel` is checked at every page boundary and between attachment
  downloads. The current page is committed first, so cancelling never corrupts
  the cursor.
- A full disk, a removed drive, or a locked database stops the job with a
  readable error in `archive_runs.error` and `archive_folder_state.last_error`.
  Nothing is deleted.
- Sample accounts (`acc_*`) are rejected: they have no provider to crawl.

### 6.2 Folder crawl

`archive_backup_folder(account_id, folder, full)`:

1. Reject `starred` as a crawl target. It is a view over the other folders and
   would duplicate every hit; the UI hides it in the folder list.
2. Load `archive_folder_state` for the pair.
3. If `completed = 0`, resume from `cursor` (empty means the newest page).
4. If `completed = 1` and `full = false`, walk from the newest page until one
   whole page contains no message that is missing from the archive, or five
   pages have been read. This is the cheap "pick up new mail" pass.
5. If `full = true`, clear the cursor, walk every page, and upsert everything.
6. For each page: call `MailProvider::fetch_folder` with the archive's own
   cursor, never `folder_state` from the cache. The cache and the archive page
   positions are independent, so an archive never disturbs "Load more".
7. After the page commits, download attachments that are not yet stored.
8. On completion set `cursor = ''`, `completed = 1`, and update `last_run_at`.

The folder list in Settings is `inbox`, `sent`, `archive`, `drafts`, `spam`,
`trash`. The first four are ticked by default; Spam and Trash are opt-in.

### 6.3 Selected messages

`archive_backup_messages(message_ids)`:

- Validate every id, split it on the first `:`, and confirm the account is real.
- Read one cache snapshot per message: headers, recipients, body text, sanitized
  HTML, links, unsubscribe, label ids, folder, and attachment metadata. Add
  `Database::archive_snapshot(message_id)` rather than calling `list_messages`
  and filtering the whole account.
- Upsert the message immediately; no provider message request is needed.
- Download attachments up to the cap, one at a time, and update their rows.
- A message deleted from the provider between the cache read and the attachment
  download keeps its text and metadata; the attachment row ends as `failed` with
  the provider's error. The report names the count.

### 6.4 Sender rules

`archive_add_rule(account_id, pattern)` stores a rule such as `HTC` or
`htc.com`. A rule is scoped to one account because provider search is
per-account.

`archive_run_rule(rule_id, full)`:

1. Claim the account slot and get a token.
2. Ask the provider for messages whose sender matches the pattern:
   - **Gmail**: `GET /messages?q=from:(<pattern>)`, with the normal
     `maxResults` and `pageToken`.
   - **Graph**: `GET /me/messages?$search="from:<pattern>"`, with `$select`
     and `$top`; `$orderby` is omitted because Graph rejects it with `$search`.
     If the tenant rejects `$expand=attachments` on a search request, the
     adapter falls back to `GET /me/messages/{id}/attachments` for each hit.
     The `@odata.nextLink` is the cursor, but Graph caps a search at 1,000
     results; a rule that needs more must be split by date range (a later
     option) or use an exact address filter.
3. Store the page, its attachments, and `archive_rule_state.cursor` in one
   transaction.
4. `completed = 1` when the provider has no next page. A later run uses the
   same incremental rule as a folder: newest page first, stop once a page is
   entirely known, unless `full = true`.
5. Deleting the rule deletes only the rule and its cursor. Archived messages
   stay.

Pattern validation: trim, require 1–120 characters, reject quotes, control
characters, and line breaks. The pattern is URL-encoded by the HTTP client, and
the Graph query is wrapped in quotes after that validation, so it cannot break
out of the search expression. Provider search semantics still apply: Gmail
matches display names and addresses and excludes Spam/Trash by default; Graph
matches its own KQL subset. The Settings copy says "matches what the provider's
search matches", not "exact sender".

### 6.5 Provider search plumbing

`PageRequest` gains one optional field:

```rust
pub query: Option<&'a str>,
```

- `sync.rs` always passes `None`.
- `google.rs` adds `q` when `query` is set and keeps `labelIds` for folders.
- `microsoft.rs` uses `/me/messages` with `$search` when `query` is set and
  omits `$orderby`.
- `mock.rs` filters its sample messages by sender substring.

No new trait is needed, and the sync path stays byte-for-byte equivalent when
`query` is `None`.

### 6.6 Message-ID for export

`FetchedMessage` gains `rfc_message_id: String`, read from the `Message-ID`
header (Gmail) or `internetMessageHeaders` (Graph, already fetched). The cache
does not need a new column for this phase; the archive stores it, and the
export synthesizes `<account.provider_id@mailflow.local>` when the provider
omits it. This keeps every exported message uniquely identifiable without
pretending to preserve DKIM.

---

## 7. Attachments

- Cap: **50 MB per file** by default, stored as `max_attachment_bytes` in
  `archive_meta` and editable in Settings (1–500 MB).
- A file at or below the cap is downloaded through the existing
  `providers::mailbox::download_attachment` path, hashed with SHA-256 while it
  streams to a temporary file, and then renamed to
  `attachments/<first2>/<next2>/<sha256><ext>`.
- A file above the cap is recorded with `state = 'too_large'`, its real name,
  type, and size. No bytes are written. The report counts it.
- A failed download is recorded with `state = 'failed'` and the provider's
  error. The next run retries it; a successful retry moves it to `stored`.
- A duplicate hash reuses the existing relative path. No second copy is written.
- The extension is taken from the original filename, sanitized to
  `[A-Za-z0-9]{1,8}`; the stored name itself is the hash, so no provider
  filename can escape the folder.
- Inline images are stored like any other attachment with `is_inline = 1`.
  `cid:` references inside the sanitized HTML are **not** rewritten in this
  phase; the reading pane already blocks remote content, and a later `.mbox`
  refinement can add `Content-ID` mapping.
- Attachment bytes never enter SQLite. `archive_attachments` holds only
  metadata, the hash, and the relative path.

---

## 8. `.mbox` export

`archive_export_mbox` builds one file from every archived message, oldest
first, across all accounts.

- Output path: the native save dialog, defaulting to
  `mailflow-archive-<YYYY-MM-DD>.mbox` in Documents.
- Streaming: `BufWriter`, one message at a time; the database is read in
  `received_at` order with a paged query. Memory stays bounded.
- Write to `<name>.mbox.part`, then rename on success. A failed export leaves
  the previous file untouched.
- Each message starts with an mbox `From ` envelope line using the sender
  address and the received date.
- Headers: `From`, `To`, `Cc`, `Subject`, `Date`, `Message-ID`,
  `In-Reply-To`, `References`, `X-MailFlow-Account`, `X-MailFlow-Folder`,
  `X-MailFlow-Archived-At`.
- Body:
  - HTML and text present: `multipart/alternative`.
  - Text only: `text/plain; charset="UTF-8"`.
  - Attachments: wrapped in `multipart/mixed`; each part is base64 with
    76-character lines and an RFC 2047 `filename`.
- Missing attachments (`too_large` or `failed`) are omitted and marked with
  `X-MailFlow-Attachment-Missing: <state>` on the message, so the loss is
  visible in the export rather than silent.
- Every body line beginning with `From ` is escaped as `>From ` (mboxrd), and
  all line endings are CRLF.
- The report returns the path, message count, attachment count, missing count,
  and byte size. The Settings section shows the last report until the next
  export.

Known fidelity limits, stated in the UI: Gmail's original MIME, DKIM
signatures, and server-side label names are not preserved. The text, HTML,
attachments, and threading headers are.

---

## 9. Settings UI

A new section, **Backup**, in `src/routes/settings.tsx`, next to Accounts and
Security.

### 9.1 Status card

- Archive path, with **Open folder** and **Change folder**.
- Message count, attachment count, total size, schema version.
- Last run and last error.
- A red notice when the folder is missing, read-only, or on a disconnected
  drive. Every backup button is disabled in that state.

### 9.2 Back up a folder

- Account select (real accounts only) and folder select (Inbox, Sent, Archive,
  Drafts, Spam, Trash).
- **Full scan** toggle, off by default. Off means "resume if unfinished, then
  pick up new mail"; on means "walk every page again".
- **Start backup**.
- A line per folder/account: last run, archived count, completed or resumable,
  last error.

### 9.3 Sender rules

- Add form: account, pattern, **Add rule**.
- Each rule: pattern, account, last run, archived count, **Run**, **Delete**.
- Copy explains that a rule archives what the provider's search returns, so it
  can reach mail that was never loaded into the list.

### 9.4 Export and verify

- **Export .mbox** opens the native save dialog and streams the archive.
- The last export report stays visible: path, messages, attachments, missing.
- **Verify** runs `PRAGMA integrity_check`, checks every `stored` attachment
  exists at its relative path with the recorded size, and lists orphan files.
  It reports counts and never deletes anything automatically.

### 9.5 Progress

While a job runs, a fixed panel shows the kind, target, pages processed,
messages archived, current subject, and **Cancel**. It stays visible when the
person navigates to another Settings section, and the job continues when the
Settings screen is unmounted.

---

## 10. Inbox integration

- **Bulk toolbar**: a **Back up selected** icon button beside Star and Label.
  It is disabled while another archive job runs, with a title explaining why.
- **Reading pane**: **Back up this message** in the overflow menu.
- **Row badge**: a small archive icon on rows that exist in the archive, with
  `title="Archived <date>"`. It is fed by `archive_marks(accountId)` and
  invalidated when a job finishes.
- **Delete warning**: when Trash is pressed for one or more messages that are
  not in the archive, a dialog says how many are unprotected and offers:
  - **Back up and delete** — archive the selection, then trash it.
  - **Delete anyway** — keep today's behaviour.
  - **Cancel**.
    The warning appears only when an archive path is configured and available. A
    missing archive never blocks a normal delete; it shows the warning with only
    **Delete anyway** and **Cancel**.
- No automatic archive runs after sync. The badge is the only ambient signal
  that a message is protected.

---

## 11. Security rules

- Sanitize HTML in Rust before storing it in the archive, even though the cache
  already did. Never store or render raw provider HTML.
- Keep links to `http`/`https` only, and open them through the existing
  `open_message_link` command.
- Parameterize every SQL statement. No string-built SQL, even for the export
  ordering.
- Treat provider filenames as untrusted: the on-disk name is a hash, and only a
  short sanitized extension survives.
- Resolve and validate the archive root from the native picker; refuse paths
  whose database or attachments folder escapes that root.
- Never store tokens, passwords, or OAuth client secrets in the archive. It
  contains mail, account email addresses, and display names only.
- Escape every header written to `.mbox`; flatten subjects to one line and
  reject CR/LF in addresses and filenames.
- Do not log message bodies, attachment bytes, or tokens.

---

## 12. Performance and quotas

- One page is 25 messages, matching the sync path.
- Gmail charges 5 quota units per `messages.get`. A 10,000-message folder is
  about 400 pages and 50,000 units, plus attachment downloads. With the
  250–400 ms page pause and parallel body fetches inside a page, the first full
  scan is expected to take roughly 15–45 minutes, not seconds.
- Graph's per-mailbox throttling is stricter under load; the same pause and
  backoff apply, and a 429 stops the target rather than spinning.
- The archive database is small compared with the attachments folder. Text and
  HTML for 10,000 messages are typically 0.5–2 GB; attachments can be much
  larger. Settings shows the measured size after each job and warns before a
  first full scan when free space looks low.
- One transaction per page, WAL, and a single writer keep the UI responsive
  while the job runs.
- `archive_status` reads counts from SQL; the byte size is measured after jobs
  and on demand, not on every render.

---

## 13. Files to change

| File                                   | Work                                                         |
| -------------------------------------- | ------------------------------------------------------------ |
| `src-tauri/src/archive/mod.rs`         | New: state, open/close, status, options, command backends    |
| `src-tauri/src/archive/schema.rs`      | New: migration v1, PRAGMAs                                   |
| `src-tauri/src/archive/store.rs`       | New: upserts, state, rules, stats, marks                     |
| `src-tauri/src/archive/job.rs`         | New: page loop, resume, cancel, progress                     |
| `src-tauri/src/archive/attachments.rs` | New: hashing, sharded paths, atomic writes                   |
| `src-tauri/src/archive/export.rs`      | New: streaming mbox writer                                   |
| `src-tauri/src/archive/verify.rs`      | New: integrity and file checks                               |
| `src-tauri/src/lib.rs`                 | Manage `ArchiveState`; register the commands                 |
| `src-tauri/src/commands.rs`            | `archive_*` commands and validation                          |
| `src-tauri/src/models.rs`              | Archive DTOs                                                 |
| `src-tauri/src/db/mod.rs`              | `archive_snapshot(message_id)`; no schema change             |
| `src-tauri/src/providers/mod.rs`       | `PageRequest.query`, `FetchedMessage.rfc_message_id`         |
| `src-tauri/src/providers/google.rs`    | Sender query and `Message-ID` header                         |
| `src-tauri/src/providers/microsoft.rs` | `$search` path and `Message-ID` header                       |
| `src-tauri/src/providers/mock.rs`      | Sender filter for tests                                      |
| `src-tauri/src/providers/mime.rs`      | Shared base64/header helpers (extracted from `google.rs`)    |
| `src/services/contracts.ts`            | Archive methods on `MailService`                             |
| `src/services/tauri-service.ts`        | One `invoke` per archive command                             |
| `src/services/mock-service.ts`         | In-memory no-op/preview behaviour for the browser            |
| `src/hooks/use-archive.ts`             | Status, marks, jobs, mutations, event listener               |
| `src/types/domain.ts`                  | Archive types                                                |
| `src/routes/settings.tsx`              | Backup section                                               |
| `src/components/mail/inbox.tsx`        | Back up selected, reading-pane action, badge, delete warning |
| `src/styles.css`                       | Backup panel, rule rows, progress, badge                     |
| `README.md`, `AGENTS.md`               | Document the shipped feature after implementation            |

`src/routeTree.gen.ts` is generated; it is never edited by hand.

---

## 14. Tests

Backend (`cargo test --manifest-path src-tauri/Cargo.toml -j 1`):

- `schema::tests` — migration v1 is idempotent and sets `schema_version`.
- `store::tests`:
  - The same message archived twice stays one row, keeps `archived_at`, and
    advances `last_seen_at`.
  - Removing an account from `mailflow.db` leaves every archive row untouched.
  - Two attachments with the same bytes share one relative path.
  - A folder cursor survives a simulated cancel and resumes on the next run.
  - A rule cursor is independent of a folder cursor.
- `attachments::tests` — sharding, extension sanitizing, duplicate hash, and a
  size above the cap recorded as `too_large`.
- `export::tests` — `From ` escaping, CRLF, multipart boundaries, missing
  attachment markers, and a stable message order.
- `verify::tests` — a deleted attachment file is reported as missing, not
  repaired.
- `job::tests` — a fake provider yields two pages; the job stores both, moves
  the cursor, and stops at the second page when `full = false` and every
  message is already known.
- Provider tests — `query` builds `from:` for Gmail and `$search` for Graph;
  `query = None` leaves the existing URLs unchanged.

Frontend (`npm test`): the existing five tests stay green. New tests are
optional for this phase; the service boundary is thin and the behaviour lives
in Rust.

---

## 15. Implementation order

### Phase 1 — Storage foundation

- `archive/schema.rs`, `store.rs`, `mod.rs`.
- `archive_status`, `archive_set_options`, `archive_pick_folder`,
  `archive_move`, `archive_open_folder`, `archive_verify`.
- Settings: status card, path controls, verify.
- Done when: a fresh archive is created at the default path, survives a restart,
  and `archive_verify` reports a clean database.

### Phase 2 — Selected messages

- `archive_snapshot`, `archive_backup_messages`, attachments pipeline, marks.
- Inbox: Back up selected, reading-pane action, row badge.
- Done when: selecting a message and pressing Back up writes the row, stores
  attachments up to 50 MB, and the badge appears without a restart.

### Phase 3 — Folder crawl

- `archive_backup_folder`, folder state, resume, cancel, progress events.
- Settings: folder form and per-folder status.
- Done when: a folder backup can be cancelled halfway and resumed from the same
  page, and the cache's "Load more" position is unchanged.

### Phase 4 — Sender rules

- `PageRequest.query`, Gmail/Graph/mock search, `rfc_message_id`.
- Rules table, add/list/delete/run, rule status in Settings.
- Done when: a rule such as `HTC` archives messages that were never loaded into
  the list, and a second run only picks up new matches.

### Phase 5 — Export

- `archive/export.rs`, `mime.rs` helpers, `archive_export_mbox`.
- Settings: export button and last report.
- Done when: the exported `.mbox` opens in Thunderbird with bodies and
  attachments, and the missing-attachment count is accurate.

### Phase 6 — Delete warning and polish

- Bulk and reading-pane delete warning.
- Error states for a missing drive, a full disk, and a running job.
- README/AGENTS update after the feature ships.

### Phase 7 — Verification

- `cargo check`, `cargo test -j 1`, `npm run build`, `npm run lint`,
  `npm test`.
- A manual pass by the user in `npm run tauri dev`: archive one message, cancel
  and resume a folder, run a sender rule, export, and reopen the `.mbox`.

The assistant must not launch the app or take screenshots. The user runs
`npm run tauri dev`.

---

## 16. Acceptance criteria

The feature is complete when all of these are true:

1. The archive lives in a separate SQLite file and a sibling `attachments`
   folder, and deleting an account or a message from `mailflow.db` leaves it
   intact.
2. Selected messages, a whole folder, and a sender rule all archive text,
   sanitized HTML, metadata, and attachments up to 50 MB.
3. A cancelled folder or rule job resumes at the last committed page, and a
   normal sync's cache cursor is unaffected.
4. The Settings screen shows the path, counts, size, last run, progress, and a
   readable error when the archive is unavailable.
5. Export produces one `.mbox` that opens in Thunderbird with readable bodies
   and attachments, and reports what was skipped.
6. Deleting unarchived mail warns first, and "Back up and delete" archives it
   before trashing.
7. All existing checks stay green: TypeScript clean, ESLint 0 errors (8 known
   warnings), 5 frontend tests, 40 Rust tests, production build succeeds.

---

## 17. Risks and mitigations

| Risk                                                              | Mitigation                                                                                       |
| ----------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| Gmail quota exhaustion during a first full scan                   | 25-message pages, 250–400 ms pause, 429 backoff, cancel and resume                               |
| App closed mid-job                                                | One transaction per page and a committed cursor; the next run resumes                            |
| Disk full or drive removed                                        | Job stops with a clear error; nothing is deleted; Settings disables backup                       |
| Archive folder moved outside the app                              | Relative attachment paths and a validated root keep the database usable                          |
| Message deleted from the provider before its attachments download | Text and metadata stay; the attachment is marked `failed` and retried later                      |
| Duplicate messages from search and folders                        | `(account_id, provider_id)` primary key and an idempotent upsert                                 |
| Graph search stops at 1,000 hits                                  | The rule reports the cap; a later date-range split can reach older mail                          |
| HTML or header injection in the export                            | Sanitized HTML, `one_line` headers, CR/LF rejection, base64 parts                                |
| Archive mistaken for the cache                                    | Separate file, no foreign keys, no cache ids, and README wording that calls it a backup          |
| A later engine (MySQL) is wanted                                  | SQL stays in `store.rs`; adding an engine means a second store module, not a rewrite of commands |

---

## 18. Deliberate non-goals

- A unified inbox or cross-account archive view.
- Background or scheduled archiving.
- Reading archived messages inside MailFlow.
- Restoring mail to Gmail or Graph.
- Preserving raw MIME, DKIM, or Gmail's own label names.
- Encrypting the archive.
- Deduplicating identical messages across accounts.

These can be added later without changing the storage decisions above.
