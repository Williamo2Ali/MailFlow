# MailFlow — Implementation Plan

> Companion to `README.md`. This file records the decisions taken and the
> concrete, file-level work for each phase. `README.md` stays the product
> specification; this is the engineering plan.

---

## 1. Locked decisions

| Area              | Decision                                                        | Why                                                               |
| ----------------- | --------------------------------------------------------------- | ----------------------------------------------------------------- |
| Frontend          | React 19 + TypeScript + Vite (SPA)                              | Already migrated; no SSR, no server runtime                       |
| Routing           | TanStack Router, file-based                                     | Preserves the existing `src/routes` structure                     |
| Styling           | Tailwind v4 + `src/styles.css` design system                    | The existing UI is the approved visual baseline                   |
| Desktop shell     | Tauri 2 (Rust)                                                  | Local-first, small footprint, OS credential store                 |
| Local database    | SQLite via `rusqlite` (bundled)                                 | No SQL exposure to the frontend                                   |
| Frontend ↔ native | Narrow typed commands in `src/services`                         | No filesystem/shell/SQL surface in React                          |
| Secrets           | `keyring` → Windows Credential Manager                          | Never in SQLite, JSON, logs, or browser storage                   |
| Google OAuth      | Desktop app client, **External** user type                      | Personal mode is limited to one account; we have 3 Gmail accounts |
| Google publishing | Testing while developing → **Publish** before daily use         | Testing expires refresh tokens after 7 days                       |
| Scopes            | `gmail.modify`, `gmail.send`, `openid email` requested together | One consent per account instead of three                          |
| Microsoft OAuth   | One app registration, Personal Microsoft accounts               | No verification, no user cap                                      |
| Redirect          | Loopback `http://127.0.0.1:<port>` + PKCE                       | Native-app flow; no deep-link registration                        |
| Sync              | Polling (`historyId` / Graph `delta`)                           | Push needs a public endpoint, which contradicts local-first       |
| Distribution      | One Windows installer, per-person sign-in                       | Each machine stores its own tokens                                |

### Known, accepted trade-offs

- Unverified Google app: one "Google hasn't verified this app" screen per account,
  and a **lifetime cap of 100 users** on the project. We use 3.
- Google issues a `client_secret` for Desktop clients that must be sent in the
  token exchange. Google documents it as "not treated as a secret"; we embed it
  and document the exception in `SECURITY.md` (Phase 2).
- The installer is unsigned: SmartScreen shows "More info → Run anyway".
  Code signing is not justified for two users.

---

## 2. Current state

- React + Vite SPA, three routes (`/`, `/accounts`, `/settings`), working UI.
- All data is mock and synchronous; every control is presentation-only.
- `npm run build`, `npm test`, `npm run lint` pass; UI verified in a browser with
  zero console errors.

### Structural problem to fix first

`Provider` is currently used as the **account identity**:

```ts
export type Provider = "gmail" | "outlook" | "hotmail" | "microsoft";
const accounts: { id: Provider; ... }[]; // three accounts => three providers
```

Three Gmail accounts would collide on `id: "gmail"`. Provider (API + icon) and
account (identity) must be separate.

---

## 3. Target architecture

```
React (presentation)
  └── src/services        typed contracts, mock + Tauri adapters
        └── invoke()      narrow commands only
              └── Rust (src-tauri)
                    ├── commands/     request validation, DTOs
                    ├── auth/         OAuth, token lifecycle, keyring
                    ├── providers/    gmail | microsoft | mock
                    ├── db/           rusqlite, migrations
                    └── sync/         incremental sync, scheduling
```

Rules:

1. React never imports `rusqlite`, `reqwest`, or `keyring`.
2. Every command takes and returns an explicit typed DTO.
3. The frontend never receives an access token or a refresh token.
4. A mock provider implements the same trait as Gmail and Microsoft, so the UI
   can be developed and tested without credentials.

---

## 4. Domain model

### TypeScript (`src/types/domain.ts`)

```ts
export type ProviderKind = "google" | "microsoft"; // API routing
export type ProviderBrand = "gmail" | "outlook" | "hotmail" | "microsoft"; // icon
export type AccountType = "personal" | "work";

export type Account = {
  id: string; // "acc_01" — independent of provider
  kind: ProviderKind;
  email: string;
  name: string;
  type: AccountType;
  unread: number;
};
```

`brand` is **derived** from `kind` + email domain, never stored.

### SQLite schema v1

Schema history: v2 added `avatar_url`, `needs_reconnect`, `is_sample`, `folder`,
and `body`; v3 added `folder_state` so every mailbox keeps its own Gmail page
cursor; v4 added `messages.label_ids` and the `labels` table, so user labels
(Gmail's name for tags) are cached and can group messages without a join table.
`PRAGMA user_version` carries the version.

```sql
CREATE TABLE accounts (
  id            TEXT PRIMARY KEY,
  provider_kind TEXT NOT NULL CHECK (provider_kind IN ('google','microsoft')),
  email         TEXT NOT NULL,
  display_name  TEXT NOT NULL,
  account_type  TEXT NOT NULL DEFAULT 'personal',
  include_unified INTEGER NOT NULL DEFAULT 1,
  notifications INTEGER NOT NULL DEFAULT 1,
  created_at    TEXT NOT NULL,
  UNIQUE (provider_kind, email)
);

CREATE TABLE mailboxes (
  id         TEXT PRIMARY KEY,
  account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  kind       TEXT NOT NULL,
  name       TEXT NOT NULL,
  unread     INTEGER NOT NULL DEFAULT 0,
  UNIQUE (account_id, kind)
);

CREATE TABLE messages (
  id            TEXT PRIMARY KEY,
  account_id    TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  mailbox_kind  TEXT NOT NULL,
  sender_name   TEXT NOT NULL,
  sender_addr   TEXT NOT NULL,
  subject       TEXT NOT NULL,
  preview       TEXT NOT NULL,
  received_at   TEXT NOT NULL,
  is_read       INTEGER NOT NULL DEFAULT 0,
  is_starred    INTEGER NOT NULL DEFAULT 0,
  has_attachments INTEGER NOT NULL DEFAULT 0,
  label         TEXT
);

CREATE INDEX idx_messages_account_received ON messages(account_id, received_at DESC);

CREATE TABLE attachments (
  id         TEXT PRIMARY KEY,
  message_id TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
  filename   TEXT NOT NULL,
  mime_type  TEXT NOT NULL,
  size_bytes INTEGER NOT NULL
);

CREATE TABLE sync_state (
  account_id  TEXT PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
  cursor      TEXT,
  last_sync_at TEXT,
  last_error  TEXT
);

CREATE TABLE settings (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

-- v3: one cursor and sync time per mailbox, so folders paginate independently.
CREATE TABLE folder_state (
  account_id   TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  folder       TEXT NOT NULL,
  cursor       TEXT,
  last_sync_at TEXT,
  PRIMARY KEY (account_id, folder)
);
```

Tokens live in the OS credential store keyed by `account_id`. Deleting a row
from `accounts` never deletes a remote message.

---

## 5. Phases

### Phase 0 — Repository inspection ✅ done

### Phase 0.5 — React + Vite, no server runtime ✅ done

- Removed SSR, Cloudflare worker config, and all third-party prototype tooling.
- Added `index.html`, `src/main.tsx`, plain `vite.config.ts`.

### Phase 1 — Application foundation ✅ done

| #   | Task                                          | Files                                            | Acceptance                                     | Status |
| --- | --------------------------------------------- | ------------------------------------------------ | ---------------------------------------------- | ------ |
| 1.1 | Domain types, account decoupled from provider | `src/types/domain.ts`, `mail-data.ts`, consumers | UI identical; three accounts with distinct ids | done   |
| 1.2 | Typed service contracts                       | `src/services/contracts.ts`                      | `MailService` interface, no `any`              | done   |
| 1.3 | Mock + Tauri adapters, runtime selection      | `src/services/*`                                 | Browser uses mock; Tauri uses `invoke`         | done   |
| 1.4 | Data access hook with TanStack Query          | `src/hooks/use-mail-data.ts`                     | No loading flash, no visual change             | done   |
| 1.5 | Tauri scaffold                                | `src-tauri/**`                                   | `cargo check` passes, window opens             | done   |
| 1.6 | SQLite + migrations + mock provider           | `src-tauri/src/db`, `providers/mock`             | `list_accounts` returns seeded rows            | done   |
| 1.7 | Verification                                  | tests, lint, build, browser                      | All green                                      | done   |

**Exit criteria:** the UI renders from data crossing the service boundary, the
native layer compiles, and no credential-related code exists yet.

### Phase 2 — Accounts and authentication ← current

| #    | Task                                                                                                                                                                                                                                                                                                 | Files                                                                             | Acceptance                                                                                | Status |
| ---- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------- | ------ |
| 2.1  | Google Desktop OAuth: loopback listener, PKCE S256, `state`, `select_account consent`                                                                                                                                                                                                                | `src-tauri/src/oauth.rs`                                                          | Sign-in returns a code and a refresh token                                                | done   |
| 2.2  | Credentials loaded at runtime from a gitignored file, never compiled in                                                                                                                                                                                                                              | `oauth.rs`, `src-tauri/oauth-client.json`                                         | App starts with no client secrets in the binary                                           | done   |
| 2.3  | Refresh tokens in Windows Credential Manager, access tokens in memory only                                                                                                                                                                                                                           | `oauth.rs`, `src-tauri/src/session.rs`                                            | No token in SQLite, logs, or the frontend                                                 | done   |
| 2.4  | Gmail inbox adapter: 25 newest, header decoding, HTML→text body                                                                                                                                                                                                                                      | `src-tauri/src/providers/google.rs`                                               | Real messages render in the reading pane                                                  | done   |
| 2.5  | Sync orchestration: 20 s throttle, one fetch per account, error capture                                                                                                                                                                                                                              | `src-tauri/src/sync.rs`                                                           | Opening two views does not double-fetch                                                   | done   |
| 2.6  | Account lifecycle commands: add, list, remove, reconnect                                                                                                                                                                                                                                             | `src-tauri/src/commands.rs`, `src/routes/accounts.tsx`                            | Add and remove work without touching the console                                          | done   |
| 2.7  | Schema v2: `avatar_url`, `needs_reconnect`, `is_sample`, `folder`, `body`                                                                                                                                                                                                                            | `src-tauri/src/db/migrations.rs`                                                  | Migration applies to an existing v1 database                                              | done   |
| 2.8  | First real login deletes the bundled samples                                                                                                                                                                                                                                                         | `src-tauri/src/db/mod.rs`                                                         | Inbox shows only real mail                                                                | done   |
| 2.9  | Explicit failure states in the UI: waiting, error, needs reconnect, sync error                                                                                                                                                                                                                       | `add-account-dialog.tsx`, `accounts.tsx`, `inbox.tsx`                             | A failure is visible, never silent                                                        | done   |
| 2.10 | Verification: `npm run build`, `npm test`, `npm run lint`, `cargo check`, `cargo test`                                                                                                                                                                                                               | —                                                                                 | All green                                                                                 | done   |
| 2.11 | Inbox pagination: Gmail `pageToken` kept in `sync_state.cursor`, "Load more" loads older pages, refreshes keep loaded pages                                                                                                                                                                          | `google.rs`, `sync.rs`, `db/mod.rs`, `commands.rs`, `inbox.tsx`                   | The whole inbox is reachable, not just the newest page                                    | done   |
| 2.12 | Custom window title bar in the app palette (undecorated window, drag region, minimize/maximize/close)                                                                                                                                                                                                | `tauri.conf.json`, `capabilities/default.json`, `titlebar.tsx`, `styles.css`      | No black system title bar; controls work                                                  | done   |
| 2.13 | Every mailbox syncs: sent, drafts, spam, trash, archive, starred                                                                                                                                                                                                                                     | `google.rs`, `sync.rs`, `db/mod.rs`, `commands.rs`                                | Selecting any sidebar folder shows real mail                                              | done   |
| 2.14 | Per-folder page cursors in `folder_state` (schema v3); starred is a view, never a prune                                                                                                                                                                                                              | `db/migrations.rs`, `db/mod.rs`                                                   | Loading older pages in one folder leaves the others alone                                 | done   |
| 2.15 | Folder comes from Gmail labels, not from the query that found the message                                                                                                                                                                                                                            | `google.rs`                                                                       | Starring a message does not move it out of Inbox                                          | done   |
| 2.16 | Collapsible and drag-resizable sidebar, persisted in `localStorage`; collapsed is a narrow icon rail with a staged width/text animation                                                                                                                                                              | `mail-shell.tsx`, `preferences.tsx`, `styles.css`                                 | Width and collapsed state survive a restart                                               | done   |
| 2.17 | Separate app-wide and email-only text sizes (webview zoom + `--mail-scale`)                                                                                                                                                                                                                          | `preferences.tsx`, `settings.tsx`, `styles.css`                                   | Each control changes only what it names                                                   | done   |
| 2.18 | Copy message text, save as `.txt` to Downloads, print to PDF                                                                                                                                                                                                                                         | `inbox.tsx`, `commands.rs`, `styles.css`                                          | Copy, save, and PDF all work from the reading pane                                        | done   |
| 2.19 | Real message actions: star, read/unread, archive, delete to Gmail Trash, spam; per-row checkboxes and a bulk toolbar                                                                                                                                                                                 | `inbox.tsx`, `commands.rs`, `google.rs`, `db/mod.rs`, `use-mail-data.ts`          | Gmail changes first, the cache mirrors it, and a failed request rolls the UI back         | done   |
| 2.20 | Sorting (newest, oldest, unread, starred, sender, subject) and filters (all, unread, starred, attachments)                                                                                                                                                                                           | `inbox.tsx`                                                                       | Every option changes the list immediately, and "starred only" works                       | done   |
| 2.21 | User labels as sidebar groups (schema v4): create and rename from the sidebar, assign from the reading pane or the bulk toolbar, filter by clicking a label. The sidebar has one Labels button (Tag icon) that opens a modal listing every label, so the collapsed rail never shows unexplained dots | `mail-shell.tsx`, `inbox.tsx`, `commands.rs`, `db/mod.rs`, `google.rs`            | A label created in MailFlow appears in Gmail, and its messages survive a restart          | done   |
| 2.22 | Compose and send: rich text (HTML + plain text), recipient validation, prefilled Reply/Forward, inline reply send, "Send new" in the reading pane                                                                                                                                                    | `compose-dialog.tsx`, `inbox.tsx`, `commands.rs`, `google.rs`, `contracts.ts`     | A message sent from MailFlow arrives at the recipient and appears in Gmail's Sent folder  | done   |
| 2.23 | Drafts (schema v5): manual Save draft beside Discard, `drafts.create`/`drafts.update`, `draft_meta` maps a cached message id to Gmail's draft id and its recipients                                                                                                                                  | `compose-dialog.tsx`, `commands.rs`, `google.rs`, `db/migrations.rs`, `db/mod.rs` | Saving twice keeps one draft, and reopening it restores the recipients, subject, and body | done   |
| 2.24 | Drafts folder: opening a draft offers "Edit draft" (never "Send new") and reopens the composer with the saved content; sending updates the draft and removes it from Drafts                                                                                                                          | `inbox.tsx`, `compose-dialog.tsx`, `commands.rs`                                  | A draft is editable, sendable, and discarded without leaving a copy behind                | done   |
| 2.25 | Attachments and formatting: native `rfd` picker returns paths only, Rust reads and caps them at 18 MB, `multipart/mixed`; bold/italic/underline/strike, lists, links, emoji, `dir="auto"` and `unicode-bidi: plaintext` for mixed Arabic/English                                                     | `compose-dialog.tsx`, `commands.rs`, `google.rs`, `styles.css`                    | Files arrive as attachments; one body can mix Arabic and English                          | done   |
| 2.26 | Window size and position persist across restarts (`tauri-plugin-window-state`)                                                                                                                                                                                                                       | `lib.rs`, `Cargo.toml`                                                            | Closing and reopening restores the same desktop layout                                    | done   |
| 2.27 | Working notifications (real unread inbox messages, dot only while unread), unread subjects in `--primary`, and a mobile drawer that starts behind the app header so the header stays visible                                                                                                         | `mail-shell.tsx`, `styles.css`                                                    | The bell lists real mail and navigates to the inbox; the drawer never covers the header   | done   |
| 2.28 | Multi-account sign-in across browsers: the add-account dialog lists installed browsers and opens Google in the chosen one, with an optional `login_hint` and a "Other browser…" file picker                                                                                                          | `add-account-dialog.tsx`, `commands.rs`, `oauth.rs`, `accounts.tsx`               | Five Gmail accounts that live in five browsers can all be connected from one machine      | done   |
| 2.29 | Incoming attachments (schema v6): metadata cached per message, listed in the reading pane with name/type/size, downloaded through the native save dialog, "Download all" for several files                                                                                                          | `providers/google.rs`, `providers/microsoft.rs`, `commands.rs`, `db/mod.rs`, `inbox.tsx` | A real message shows its files and each one can be saved where the person chooses  | done   |

**Exit criteria:** a real Gmail account is connected from inside the app, its
inbox is cached in SQLite, and every failure path shows a message instead of an
empty screen.

Still open for Phase 2:

- Google Auth Platform → **Data access** must list `gmail.modify`, `gmail.send`,
  `openid`, `email`; without them sign-in fails with `invalid_scope`.
- `oauth-client.json` is bundled as a Tauri resource (`"resources": ["oauth-client*.json"]`),
  so a packaged build reads it from the resource directory.
- The OAuth app stays in Google's **Testing** publishing status: publishing would
  require a public privacy-policy URL, and MailFlow has no web presence. The cost
  is a refresh token that expires every 7 days, so the account card shows
  "Needs reconnect" and a Reconnect button.
- `SECURITY.md` documenting the desktop client secret (Google treats it as
  non-confidential for installed apps) is not written yet.
- Microsoft sign-in is enabled; it needs an Entra app registration and
  `microsoft-client.json` before an Outlook account can be added.

### Phase 3 — Read and browse ← current

| #   | Task                                                                                                                                                              | Files                                                    | Acceptance                                                                                                      | Status |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------- | ------ |
| 3.1 | One provider trait: `MailProvider` + provider-neutral `FetchedMessage` / `MessagePage` / `PageRequest`; `for_kind()` maps a stored `provider_kind` to its adapter | `src-tauri/src/providers/mod.rs`, `google.rs`, `sync.rs` | `sync` holds a `&dyn MailProvider`; no provider-name match outside `for_kind`; `cargo test` covers the registry | done   |
| 3.2 | Folder support asked of the adapter, not of Gmail; an unfillable folder is skipped before any request                                                             | `providers/mod.rs`, `sync.rs`                            | A provider that cannot fill a folder leaves the cache alone                                                     | done   |
| 3.3 | Microsoft Graph adapter and sign-in                                                                                                                               | `providers/microsoft.rs`, `oauth.rs`, `add-account-dialog.tsx`, `accounts.tsx` | Adding an Outlook account caches its inbox beside Gmail                                                         | done   |
| 3.4 | Unified inbox verified across mixed accounts                                                                                                                      | `db/mod.rs`, `inbox.tsx`                                 | Gmail and Microsoft rows interleave by date                                                                     | open   |
| 3.5 | Incremental cursors (`historyId` / Graph `delta`) in `folder_state`                                                                                               | `providers/*`, `db/mod.rs`                               | A refresh fetches changes, not the newest page again                                                            | open   |

### Phase 4 — Actions and composing

- Send, reply, reply-all, forward, drafts, attachments.
- Read/unread, star, archive, move, delete, spam.
- Capability detection: never pretend providers are equivalent.

### Phase 5 — Search and organization

- Local index search (FTS5) with documented per-provider limitations.
- Filters: account, read state, starred, attachments, date range.

### Phase 6 — Synchronization and notifications

- Background polling with backoff and rate-limit handling.
- Manual refresh, sync status, desktop notifications (opt-in).

### Phase 7 — Hardening and release

- Defensive HTML rendering, remote-content blocking, attachment path validation.
- Security review, performance pass, Windows installer, signing decision.

---

## 6. Security rules (non-negotiable)

1. Never ask for or store an email password.
2. Refresh tokens only in the OS credential store.
3. No token, message body, or credential in logs.
4. HTML email is sanitized and rendered without script or native access.
5. Attachment paths and filenames are validated before writing.
6. Deleting local cache never deletes a remote message.
7. Commands validate input; the frontend cannot request arbitrary SQL or paths.

---

## 7. Risks

| Risk                                     | Impact                                | Mitigation                                                                                            |
| ---------------------------------------- | ------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| Google restricted-scope review pressure  | Could block distribution later        | Stay unverified under the 100-user cap; personal use only                                             |
| Refresh token revoked / expired          | Broken account                        | Explicit "Needs reconnect" state, never a crash                                                       |
| Provider API changes                     | Adapter breaks                        | One trait, two adapters, fixture-based tests                                                          |
| Copying app data between machines        | Accounts appear connected but are not | Treat "row without token" as disconnected                                                             |
| First Tauri build is slow                | Long feedback loop                    | `cargo check` during development, full build only for releases                                        |
| Placeholder data hides a failing command | A broken backend still looks healthy  | Phase 2 adds explicit error and "needs reconnect" states; the placeholder only covers the first paint |

---

## 8. Checklist

- [x] Repository inspected
- [x] React + Vite, no server runtime
- [x] UI verified in a browser
- [x] Account decoupled from provider
- [x] Typed service boundary
- [x] Tauri scaffold compiles
- [x] SQLite schema and migrations
- [x] Mock provider
- [x] Google OAuth
- [x] Tokens in Windows Credential Manager
- [x] Gmail inbox cache
- [x] Account add / remove / reconnect
- [x] Every mailbox folder syncs with its own cursor
- [x] Collapsible, resizable sidebar and two text-size controls
- [x] Copy / save as text / print to PDF
- [x] Message actions: star, read, archive, trash, spam, bulk select
- [x] Sorting, filtering, and Gmail labels as sidebar groups
- [x] Microsoft OAuth
- [ ] Read and browse
- [ ] Composing and sending
- [ ] Search
- [ ] Synchronization
- [ ] Windows installer
