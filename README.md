# MailFlow — Local-First Desktop Email Client

> **Status:** working desktop application (Gmail and Microsoft/Outlook complete)  
> **Platform:** **Windows 10/11 only** — a native desktop app built with Tauri 2,  
> **not** a website and **not** a hosted web app  
> **Run it with:** `npm run tauri dev` (the real app)  
> **Stack:** React 19 + TypeScript + Vite + Tauri 2 (Rust) + SQLite  
> **Companion documents:** `AGENTS.md` (engineering rules), `plan1.md` (phase log),
> and `docs/backup1.md` (backup/archive design)

This README is the reference for what MailFlow **actually does today**: its
architecture, its data model, its native commands, and the behaviour of every
screen. It replaces the earlier "UI prototype" description — the prototype has
been turned into a real application.

---

## 1. What MailFlow is

A local-first desktop email client that talks directly to Gmail. There is no
MailFlow server, no web deployment, and no analytics. Mail is cached in a local
SQLite database, credentials live in the Windows Credential Manager, and every
network call is made by the Rust layer.

> **Platform scope — Windows only, for now.** MailFlow is a **Tauri 2 desktop
> application**: the shipped product is a native `.exe` window that hosts the
> React UI in WebView2 and runs the Rust backend beside it. It is **not a web
> page, not a website, and not a hosted web app**, and nothing in this repository
> is deployed to a server. The browser build (`npm run dev`) is a mock-data
> preview harness for UI work only — it has no OAuth, no native commands, and no
> real mail. The real app is `npm run tauri dev`. macOS and Linux are not
> supported yet.

Supported today:

- Several Gmail, Outlook, Hotmail, and Microsoft 365 accounts at once, one
  account per workspace with a fast switcher.
- An **All accounts** modal with Details, Tiles, and Large-icons layouts when
  the sidebar's two-row cap would hide an account.
- Reading, searching, sorting, and filtering cached mail.
- Star, important, read/unread, archive, spam, trash, and bulk versions of each.
- Gmail labels: list, create, rename, assign, filter.
- Rich-text compose, attachments, drafts, reply, reply all, forward.
- Folder pagination ("Load more") with per-folder cursors.
- Desktop window that remembers its size and position.
- Sidebar that resizes, collapses to an icon rail, and persists both.
- Working notifications and unread styling.
- A local backup and archive: a separate SQLite file beside a sibling
  `attachments` folder, filled by selected messages, whole folders, or sender
  rules, with one `.mbox` export and an inbox badge for protected mail.
- An in-app local archive browser: read saved mail with no network, search it,
  save attachments with the native dialog, and delete one copy, one account's
  copies, or the whole backup.

Not implemented yet: server-side search, background push, and
packaging/installer.

---

## 2. Repository map

### Frontend

```
src/
  routes/
    __root.tsx            Root route: renders MailShell around every page
    index.tsx             Inbox route ("/")
    archive.tsx           Local archive browser ("/archive")
    accounts.tsx          Account management screen
    settings.tsx          Settings screen (most controls are visual only)
  components/mail/
    mail-shell.tsx        App frame: title bar, header, sidebar, All accounts modal
    inbox.tsx             Message list, filters, reading pane, inline reply
    compose-dialog.tsx    Rich composer, drafts, attachments, formatting
    add-account-dialog.tsx  Provider + browser + account hint, then OAuth
    mail-context.tsx      Transient UI state (selection, compose, dialogs)
    preferences.tsx       Sidebar geometry, text sizes, inbox type, accounts view,
                          link settings (localStorage)
    inbox-types.ts        The "Inbox type" values and their menu copy
    row-actions.ts        Which hover buttons each message folder gets
    row-actions.tsx       The row hover bar (icons and buttons only)
    sender-groups.ts      Pure sender grouping for the list (keys, entries)
    sender-group.tsx      One collapsible sender-group header
    sender-group-order.ts Saved drag order for groups, per list scope
    mail-primitives.tsx   IconButton, Avatar, provider icon, brand mark
    titlebar.tsx          Custom window frame (desktop only)
    mail-data.ts          Bundled sample accounts and messages
  services/
    contracts.ts          The MailService interface (single boundary)
    index.ts              Picks mock vs Tauri adapter at runtime
    mock-service.ts       In-memory sample data for the browser
    tauri-service.ts      One `invoke` per native command
  hooks/use-mail-data.ts  React Query hooks over MailService
  hooks/use-archive-browser.ts  Archive list, detail, and delete actions
  types/domain.ts         Shared domain types (mirror of Rust DTOs)
  styles.css              Hand-written design system + Tailwind v4 layers
```

### Native layer (`src-tauri/src`)

```
lib.rs            Builder, plugins, managed state, command registration
commands.rs       Every Tauri command (the only public native surface)
models.rs         Serde DTOs that mirror src/types/domain.ts
error.rs          AppError (serialised to the frontend as a string)
oauth.rs          Google loopback flow, PKCE, token exchange, keyring
session.rs        In-memory access tokens + one-sync-per-account guard
sync.rs           Refresh, pagination, throttling, reconnect handling
notify.rs         Toast planning and the one sync-and-announce path
background.rs     Five-minute Inbox/Spam refresh and mailflow://synced
providers/
  mod.rs          MailProvider trait, folder vocabulary, for_kind()
  google.rs       Gmail adapter, MIME builder, labels, drafts
  microsoft.rs    Microsoft Graph adapter: folders, categories, drafts, MIME
  mailbox.rs      Write dispatch by provider kind (labels vs folders/flags)
  text.rs         Header decoding, HTML→text, initials, avatar tone
  mock.rs         Sample provider (used by tests)
db/
  mod.rs          Queries and row mapping
  migrations.rs   Schema v1 → v12, applied with PRAGMA user_version
time_format.rs    "Today at 10:42", "Yesterday", date fallbacks
```

---

## 3. Quick start

### Prerequisites

- Node.js 20+ and npm
- Rust toolchain (stable) with the MSVC target
- WebView2 (installed with Windows 11; Windows 10 may need it)
- A Google Cloud project with the Gmail API enabled
- A Microsoft Entra app registration for Outlook/Hotmail/Microsoft 365 (optional)

### Commands

> **MailFlow is a Windows desktop application, not a website.** It is built with
> Tauri 2, so the shipped product is a native `.exe` window with the Rust
> backend, WebView2, SQLite, and the Windows Credential Manager. There is no
> hosted web version and no web server. **Run the real app with
> `npm run tauri dev`.** `npm run dev` only serves the React frontend in a
> browser as a design/preview harness with bundled mock data: no OAuth, no
> native commands, no real mail.

| Command                                            | Purpose                                          |
| -------------------------------------------------- | ------------------------------------------------ |
| `npm run tauri dev`                                | **The real app** — desktop window + Rust backend |
| `npm run dev`                                      | Preview only — browser UI with mock data         |
| `npm run build`                                    | Type-check + production frontend build           |
| `npm run typecheck`                                | `tsc --noEmit`                                   |
| `npm run lint`                                     | ESLint (0 errors; 8 known fast-refresh warnings) |
| `npm test`                                         | Vitest (5 tests)                                 |
| `cargo check --manifest-path src-tauri/Cargo.toml` | Fast native check                                |
| `cargo test --manifest-path src-tauri/Cargo.toml`  | Native tests (40)                                |

`src-tauri/.cargo/config.toml` sets `jobs = 4` and line-tables-only debug info,
so no `-j` flag or environment variable is needed. On low-memory machines keep
the job limit low: many parallel `rustc` processes surface as misleading
compiler errors rather than an out-of-memory message.

### Google Cloud setup

1. Create an OAuth client of type **Desktop app**.
2. Enable the **Gmail API**.
3. Add `openid email`, `gmail.modify`, `gmail.send`, and
   `https://mail.google.com/` under **Google Auth Platform → Data access**.
   The full-mail scope is what allows permanent deletion; without it Empty
   Trash answers 403 even though reading and sending work.
4. Put the client JSON in `src-tauri/oauth-client.json` (gitignored), or set
   `MAILFLOW_OAUTH_CLIENT` to inline JSON or a path.
5. If the app is still in **Testing** mode, add every Gmail address you want to
   connect under **Test users**. Otherwise Google answers "Access blocked" and
   no code change can fix it. The list lives on the **Audience** page:
   `https://console.cloud.google.com/auth/audience` (add
   `?project=<project-number>` to preselect the project). Testing allows up to
   100 test users, and each authorisation expires after seven days.

Credentials are read at runtime and never compiled in. Refresh tokens expire
after 7 days while the OAuth app is in Testing mode; the account then shows
"Needs reconnect" and one click re-authorises it.

### Microsoft (Entra) setup

1. In **Microsoft Entra ID → App registrations**, create a registration that
   supports **Personal Microsoft accounts** (and work/school accounts if you
   want Microsoft 365 mailboxes).
2. Under **Authentication**, add the platform **Mobile and desktop
   applications** and the redirect URI `http://localhost`.
3. Under **API permissions**, add the delegated Microsoft Graph permissions
   `User.Read`, `Mail.ReadWrite`, and `Mail.Send` (consent is requested at
   sign-in, so `offline_access` comes with it).
4. Copy `src-tauri/microsoft-client.example.json` to
   `src-tauri/microsoft-client.json` and put the application (client) id in it:

   ```json
   { "client_id": "<application-client-id>", "tenant": "common" }
   ```

   or set `MAILFLOW_MICROSOFT_CLIENT` to the id, inline JSON, or a path. The
   real file is gitignored; the example is what keeps the Tauri resource glob
   matching even when no Microsoft account is configured yet.

Microsoft desktop apps are public clients: no client secret is read or stored.
`tenant` may be a tenant id or domain for a single organisation; `common`
(default) accepts both personal and work accounts.

---

## 4. Feature reference

### 4.1 Accounts and sign-in

- `Account.id` is independent of the provider, so several Gmail accounts
  coexist: `google_<sub>` for real accounts, `acc_*` for bundled samples.
- `ProviderKind` (`google` | `microsoft`) selects the API. The visual brand
  (`gmail` | `outlook` | `hotmail` | `microsoft`) is derived with
  `providerBrand()` and used only for icons and labels.
- The add-account dialog offers a provider (Google, Outlook, Hotmail, or
  Microsoft 365), then a **browser**, then an optional **account email**.
  - The browser list comes from `list_browsers` (install-path detection for
    Chrome, Edge, Firefox, Opera, Opera GX, Brave, Vivaldi, UC Browser).
  - "Other browser…" calls `pick_browser` (native file picker) for a browser
    installed elsewhere.
  - The email becomes the provider's `login_hint`, which preselects that
    account in the chooser.
- This exists because one Windows user often keeps different Google accounts
  in different browsers, while the default browser is signed in to only one of
  them. Opening the chosen browser is what makes account #2, #3, … reachable.
  The same holds for Microsoft accounts, which are often split between Edge and
  another browser.
- Inside one browser, **Use another account** still works; the chooser is
  forced by `prompt=select_account`.
- `Reconnect` on the Accounts screen sends the account's own email as the hint,
  so it cannot silently reconnect a different account.
- Removing an account deletes its cached mail, its labels, its draft metadata,
  and its keyring entry. It never touches the remote mailbox.
- Sample accounts (`acc_*`) are seeded once per database (tracked by the
  `samples_seeded` setting): two previews, one Gmail and one Outlook. Adding the
  first real account deletes them, and leftover samples are cleaned on every
  open; a database seeded by an earlier build has its retired Hotmail sample
  removed on open. Sample accounts cannot send or attach files in the desktop
  app.
- The sidebar is an account workspace: **Workspace** holds **All accounts**
  (with the total count) and a collapsible **Your accounts** list capped at
  two rows, followed by **Mailboxes** and **Labels**. The active account is
  always one of the two, even when it would fall beyond the cap.
- **All accounts** opens a workspace-sized modal: 80% width, 65% height (max
  1100 × 760, minimum height 380). Its header carries the title, the account
  count, and the view menu; the card area scrolls on its own while the header
  and the Add account / Close footer stay put.
  - **Details** is one row per account; **Tiles** and **Large icons** are card
    grids with progressively larger provider marks.
  - The layout persists in `localStorage` under `mailflow.accounts-view`.
  - Each card shows the provider icon, the address, and a status line
    ("Needs reconnect", "N unread", or "Up to date"); the current account has a
    green check and a tinted border.
  - At 700 px and below the modal becomes nearly full width (70vh) and the
    grids use smaller minimum card widths.
- Switching an account closes the modal, selects Inbox, returns to "/", and
  invalidates that account's message queries, so it syncs even when the cache
  is still inside the 15 s freshness window.
- One account is the workspace at a time — there is no unified inbox. The first
  account is selected on launch. Sidebar unread counts, notifications, and the
  Drafts/Spam badges follow the selected account.
- Manage accounts and Settings live in the header (the profile menu and the
  settings icon), not in the sidebar. Adding an account is on the Accounts
  screen and in the All accounts modal.

### 4.2 Folders, list, search

- Folders: `inbox`, `starred`, `important`, `sent`, `drafts`, `archive`, `spam`,
  `trash`. A user label is selected as `label:<label id>`.
- **Reading layout** (Settings → Appearance → Layout) has two values:
  `split` (default) keeps the list and the message side by side, and `single`
  gives the list the full content width, then replaces it with the message when
  a row is opened, like Gmail's default mailbox. The reading toolbar keeps its
  **Close message** `X`; closing (or `Escape`) clears only the selection, so the
  list returns to the same folder, account, search, and filters it came from.
  The choice persists in `localStorage`.
- In `single` the list header is two compact rows instead of three: the folder
  title and count share the first row with the **All mail / Unread** tabs, and
  the account line is hidden because the sidebar already marks the active
  account. The second row keeps the selection/refresh tools plus the Inbox type
  and Sort menus (the Filter menu is paused, see below). Split mode keeps the
  original three rows.
- `list_messages` refreshes the requested folder (throttled) and returns **all
  cached rows for the account**. The frontend filters by `Mail.folder` or
  `Mail.labelIds`, so switching folders never discards another folder's cache.
  The interface always passes one concrete account id; the command still accepts
  `all`, but that would sync every account, so the UI never sends it.
- Search is client-side over the cached rows: sender, subject, and preview.
  It is not Gmail's server-side search.
- Sort options: newest, oldest, unread first, starred first, sender A–Z,
  subject A–Z.
- **Inbox type** (Gmail's own menu, in the list toolbar, Inbox folder only). The
  choice persists in `localStorage` and never reorders another folder:
  - `Default` — one list, newest first.
  - `Important first` — messages the provider marked important lead the list.
  - `Unread first` and `Starred first` — the same lead-with rule for unread or
    starred mail.
  - `Priority Inbox` — three sections: Important and unread, Starred, and
    Everything else. A message can appear in two sections, as in Gmail.
  - `Attachments first` — messages carrying an attachment lead the list.
- Filters: the Filter menu is paused for now. Its code stays in `inbox.tsx`
  behind a comment, because all of its options except "Has attachments"
  duplicate the tabs and the sidebar mailboxes.
- Tabs: "All mail" and "Unread" (the unread tab shows a count). The count is
  set a step larger than before, and the Unread tab turns red while its count is
  above zero, so unread work is visible at a glance; an empty inbox keeps the
  quiet muted style. The Inbox type and Sort menus use the same 12 px label and
  16 px icons as the rest of the toolbar.
- Opening a message marks it read, as in Gmail. The unread dot, the tab count,
  and the Unread view change at once through the optimistic cache update, and
  the provider is told in the background; no manual Refresh is needed. The open
  message stays in the Unread list until it is closed, so the reading pane never
  disappears the moment it is opened, and a manual "mark as unread" on the open
  message is respected (reopening it marks it read again).
- "Load more" appends the next Gmail page; it is hidden while searching or
  when Gmail has no further pages.
- **Row hover actions.** Pointing at a row (or tabbing to it) shows a small
  toolbar over the row's time, with the actions that fit the message's own
  folder. Inbox: archive, delete, read/unread, important, star, back up.
  Archive drops archive; Spam keeps delete, read/unread, and back up; Sent keeps
  delete, star, and back up; Drafts has delete only; Trash shows **Delete
  permanently** and back up. Each button acts on that one message without
  opening it or changing the selection, and it uses the same paths as the
  reading pane, so the unarchived warning and the Trash confirmation still
  apply. The bar exists only for a mouse (`hover: hover` and `pointer: fine`)
  and disappears in selection mode. The row itself no longer draws the small
  star and flame buttons at its bottom; the bar is the only place in the list
  where they appear, so the resting row stays quieter. The star and flame are
  gold only while the message is actually starred or important; an inactive
  button keeps the normal muted icon colour. A starred or important message
  also shows a small gold star/flame under its avatar, so the state is visible
  without hovering; the bar remains the place where it is changed.
- **Group by sender** is a toolbar toggle after Sort, off by default and saved in
  `localStorage`. Two or more messages from the same address collapse under one
  header that shows the sender, how many messages there are, how many are
  unread, and the newest subject and time. The header sits where the sender's
  first message sat, so the chosen sort still decides the order; its members keep
  their own order and appear when the header is opened. A sender with one
  message, or with no address and no name, stays a normal row. By default the
  key is the full address (`Name <address>` is reduced to the address and
  lowercased), so different addresses at one site are separate groups; the menu
  below can fold them together. Grouping is off while searching, in Sent and
  Drafts, and it applies inside each Priority Inbox section separately.
  Next/Previous and the "x of y" count walk only what is on screen, so a
  collapsed group is one step; Select all and the "1–N of N" footer still count
  every row. Opening a message that belongs to a collapsed group reveals that
  group once, and it can be collapsed again afterwards. The toggle and the
  headers follow the email text size; the label hides first in a narrow list
  column, like the Inbox type label.
- While Group is on, a small **By address / By site** menu sits beside it. By
  site reduces `newsletter.trip.com` to `trip.com`, so every address at one site
  shares a group; the rule keeps the last two labels, or three before a
  two-letter country code (`b.co.uk`). It is a deliberate approximation, not a
  public-suffix list.
- Drag a group header by the grip at its right edge to reorder groups. The order
  is saved per account/folder (and per Priority section) in `localStorage`;
  dragging moves groups between the existing group slots, so single rows and the
  order inside each group stay where they were.

### 4.3 Reading pane

- Shows sender, subject, recipient line ("to me", "Draft", sample extras),
  time, the message body, and an attachments section.
- HTML mail is rendered from **sanitized** HTML stored in `Mail.bodyHtml`. Rust
  removes scripts, event handlers, forms, frames, remote CSS, and CSS that can
  fetch resources or escape the message box before the markup is stored; the
  plain-text twin stays in `Mail.body` for copy, save, print, and search. Remote
  images remain blocked by the app's CSP, so tracking pixels cannot run.
- Buttons and action links are also extracted from the HTML in Rust and stored
  as data (`Mail.links`), so "Unsubscribe", "View in browser", and similar
  controls stay available when a message has no usable HTML body. Bare URLs in a
  plain-text body are clickable too.
- A message that offers an unsubscribe method gets a bar above its body:
  `List-Unsubscribe` / `List-Unsubscribe-Post` (RFC 2369 / RFC 8058) when
  present, otherwise its own unsubscribe link. A one-click target is POSTed in
  Rust, a page opens in the system browser, and a `mailto:` target opens the
  composer. Links are validated in Rust and only `http`/`https` can open.
- Actions: Reply, Reply all, Forward, Star, Mark important, Mark read/unread,
  Archive, Spam, Delete (Gmail Trash), Copy, Save as text, Print, Back up this
  message, Close.
- The reading pane expands to fill the window from the toolbar. The message
  covers everything below the desktop title bar (which stays usable), the
  toolbar keeps every action, and **X** or `Escape` returns to the normal view.
  The close-message button is hidden while the overlay is up, so the toolbar
  never shows two identical X icons. Next/Previous stay inside the overlay.
  In the normal view the content is
  centred in a 960 px column; full screen halves those side gutters. Message
  bodies are no longer capped at 710 px, and a sender's 600 px template cap is
  lifted, so the message fills the pane in both modes.
- A saved draft shows **Edit draft** and **Discard draft** instead of the
  reply actions. "Edit draft" reopens the composer with the recipients,
  subject, and body restored.
- Labels are assigned from the reading pane; a chip lists the labels a message
  already carries.
- "Save as text" writes `<subject>.txt` to Downloads with a unique name.
- Print uses the browser/webview print dialog (save as PDF).

### 4.4 Compose, send, drafts

- The composer is a real `contentEditable` editor. Formatting: bold, italic,
  underline, strikethrough, bulleted list, numbered list, link, emoji.
- `dir="auto"` plus `unicode-bidi: plaintext` lets one message mix Arabic and
  English lines, each taking its own direction.
- Fields: From (account select), To, Cc, Bcc, Subject. `Ctrl+Enter` sends.
- Sending is a blocking action: a spinner covers the composer while Gmail accepts
  the message, and the Send button becomes a spinner with "Sending…".
- A sent message names its real recipients in the reading pane and the details
  popover, read from the provider's `To` header, instead of the old "to me".
- The compose window is a floating panel: drag its heading to move it and drag
  the bottom-right corner to resize it. The size and position are remembered
  for the session. Below 901 px it returns to a full-width centred dialog.
- **Save draft** sits beside the discard button; the status line shows
  "Unsaved changes" or "Draft saved". Saving twice updates the same Gmail
  draft instead of creating a copy.
- **Discard** moves an existing Gmail draft to Trash; a never-saved message
  simply closes.
- Sending a draft updates it with the latest content and sends it, which also
  removes it from Drafts.
- After sending, Gmail keeps its own copy in Sent; MailFlow shows it after the
  next Sent refresh.
- Inline reply in the reading pane uses the same `send_message` path.
- Every send MailFlow performs is recorded in `send_log`, and every sent row
  carries its result: **green** accepted, **red** bounced or failed, **orange**
  pending. An opened sent message shows the same state in a banner, and
  **Delivery report** opens the full record: recipients, subject, sent time,
  Gmail's message id, and, for a bounce, the failed recipient, SMTP status,
  diagnostic text, and a button that opens the bounce email itself.
- `send_message` success means Gmail accepted the message. Personal accounts
  have no read receipt or final-delivery API, so a bounce is the only failure
  signal: a message with no bounce may still have been filtered by the
  recipient's server.

### 4.5 Attachments

- The composer's paperclip opens the native `rfd` picker. Only paths and sizes
  cross into React; Rust reads the bytes at send time.
- The total is capped at **18 MB** of raw files, because base64 inflates the
  encoded message towards Gmail's 25 MB ceiling.
- Attachments are sent as `multipart/mixed`; the body is
  `multipart/alternative` (HTML + plain text).
- Files appear as chips with name and size; each can be removed before sending.
- Attachment names come from Windows file paths, which cannot contain quotes
  or line breaks, so they cannot inject a MIME header; non-ASCII names are
  RFC 2047 encoded.
- Incoming attachments are listed by name/type/size and can be saved one by one
  or all at once. The bytes are downloaded in Rust and written to the path the
  native save dialog returns; the cache keeps metadata only.

### 4.6 Labels

- Labels are Gmail's own. MailFlow **creates** and **renames** them, but never
  deletes them, so a mistake here cannot destroy the user's Gmail organisation.
- The sidebar has exactly **one** entry point: a `Tag` row named "Labels".
  It opens a modal listing every label with its colour and message count.
  - Click a label to filter the list by it.
  - The pencil renames it (the change is pushed to Gmail).
  - "New label" creates one.
  - The current label is highlighted inside the modal.
- `list_labels` refreshes from Gmail and falls back to the cache when the
  network fails, so the sidebar never empties itself.
- Membership is cached per message in `messages.label_ids`, so filtering by a
  label needs no request.
- Labels are assigned from the reading pane and from the bulk toolbar.

### 4.7 Selection and bulk actions

- The master checkbox lives in the list toolbar. It is the **only** checkbox
  visible by default.
- Pressing it enters **selection mode**: every row then shows a checkbox of
  the same size (14 px), and the toolbar shows "N selected".
- Row checkboxes never appear on hover and never shift the row layout.
- Selection mode ends when: select-all is pressed again, the X clears the
  selection, a bulk action runs, or the last row is unchecked.
- Bulk actions: read, unread, star, important, archive, spam, trash, label
  assignment, and **Back up selected** (disabled while another backup runs).
- Rows already in the local archive show a small archive icon with
  `title="Archived <date>"`.
- Deleting a selection that is not fully archived opens a warning with
  **Back up and delete**, **Delete anyway**, and **Cancel**. It appears only
  while an archive is available, so a missing archive never slows a delete.
- Checkbox appearance is inverted from the default: a white box with a green
  tick (`.mail-check`), drawn identically for the master and the rows.
- The row hover bar is separate from this toolbar: it always acts on one
  message and is not rendered while selection mode is on, so "this row" and
  "the selected rows" never mix.
- A sender-group header carries its own checkbox while selection mode is on. It
  selects or clears **every member**, shows the partial state (an indeterminate
  tick) when only some are selected, and never opens or closes the group.
- The header's `⋯` menu acts on the whole group even while it is collapsed:
  **Mark all as read** (only when something is unread), **Archive all** (not in
  Trash), and **Move all to Trash** (inside Trash: **Delete all permanently**).
  Both delete shapes go through `deleteMessages`, so the unarchived warning and
  the permanent-delete confirmation still appear. Members removed by the action
  drop out of the current selection.

### 4.8 Notifications and unread styling

- Unread subjects use `--primary` (green), with a heavier weight.
- The bell counts every unread message in **Inbox and Spam** for the current
  account and shows the number as a badge (`99+` beyond 99); it never shows a
  silent dot.
- The dialog has an Inbox section and a Spam section (up to four rows each, with
  a `Spam` tag), a summary such as "5 unread — 3 in Inbox, 2 in Spam", the
  per-section empty states, and "You’re up to date." when both are empty.
- Clicking a row switches to that account, opens the message's own folder
  (Inbox or Spam), selects the message, and navigates to "/". **Mark all as
  read** marks every listed message read and closes the dialog; **Open inbox**
  stays.
- The bell is visible at every width, including the 900 px drawer layout.
- The notification scope setting applies to Windows toasts only; the bell
  always covers Inbox and Spam.
- A Windows toast is grouped per folder: one toast for Inbox and one for Spam
  per sync, at most. It names the sender and subject only when previews are on,
  and never contains the message body.

### 4.9 Window, layout, text size

- The window is created undecorated (`decorations: false`) because the native
  Windows title bar cannot take the app palette. `titlebar.tsx` draws it,
  owns drag/minimise/maximise/close, and renders nothing in a browser.
- `tauri-plugin-window-state` persists size and position across restarts.
- Sidebar: resizable 200–420 px (default 246), collapsible to a 68 px icon
  rail. Both states persist in `localStorage`.
  - Collapsed rows keep their icon and gain a `title` tooltip; the text half
    (`.sidebar-label`) shrinks and fades after the width animates.
- App text size is the webview zoom factor
  (`getCurrentWebview().setZoom()`; a CSS zoom fallback is used in a browser);
  the capability `core:webview:allow-set-webview-zoom` must stay granted or the
  call fails silently.
- Email text size is the `--mail-scale` CSS variable, applied only to message
  and list text.
- At 900 px and below the sidebar becomes a drawer: `position: fixed`,
  `z-index: 45`, while the header sits at 46 and the title bar at 47. The
  drawer's content is padded by `--chrome-height + header height`, so the
  header stays visible and clickable above it.
- `--chrome-height` is 34 px in the desktop window and 0 in a browser.

### 4.10 Settings

`src/routes/settings.tsx` renders the full settings screen. The section rail
lists General, Appearance, Accounts, Notifications, Reading, Links, Backup,
Security, and About. Controls wired to real behaviour are the app and email text
sizes (shared with the sidebar preferences), the **Reading layout** choice in
Appearance (two panes or the Gmail-style one-column view), the **Links** section
(the browser message links open in, and whether MailFlow asks before opening
one), the **Notifications** section, and the whole **Backup** section:

- **Backup** shows the archive path, message and attachment counts, size,
  schema version, last run, last error, and folder controls (Open, Open
  existing, Create new, Move here).
- **Back up a folder** picks a real account and one of Inbox, Sent, Archive,
  Drafts, Spam, or Trash, with an off-by-default **Full scan** toggle.
- **Sender rules** add, run, fully re-scan, and delete a pattern scoped to one
  account; the rule list reports its last run, archived count, and last error.
- **Export** streams the whole archive into one `.mbox` and reports the file,
  messages, attachments, missing files, and size.
- **Storage** sets the per-attachment cap (1–500 MB) and runs the integrity
  check.
- A sticky progress panel shows the running job's kind, target, counts, current
  subject, and **Cancel**, and stays visible while another Settings section is
  open.
- **Notifications** is stored in SQLite and read by Rust before any toast:
  **Desktop notifications** and **Show message previews** are switches,
  **Notify me about** offers Inbox and Spam / Inbox only / Spam only,
  **Check for new mail in the background** turns the five-minute Inbox/Spam
  refresh on or off, and **Send test** shows one toast whatever the switches
  say. Windows owns the sound and Focus Assist.

Preferences persist in `localStorage` through `preferences.tsx`. Theme, density,
language, time zone, and similar controls are still visual-only.

### 4.11 Local archive browser

`src/routes/archive.tsx` is the **Local archive** row in the sidebar, a separate
destination from the provider's Archive folder. It is scoped to the current
account and reads only the local backup, so it works with no network, no
connected provider, and no refresh token.

- The list shows saved copies newest-saved first, with a literal substring
  search over sender, address, subject, preview, and body text (`instr`, not
  `LIKE`, so `%` and `_` are ordinary characters). Folder tabs filter by the
  folder the message had when it was saved.
- Pages are 100 rows with **Load more**, and the header count comes from a
  separate count query with the same filter.
- The reading pane is read-only: sanitized `body_html` through `MessageBody`,
  the plain-text body as a fallback, the extracted links, and the attachment
  list. There is no reply, star, archive, or provider action.
- **Save** on an attachment opens the native Save As dialog; Rust reads the
  bytes from the archive root, so React never sees a file path.
- **Delete** removes one saved copy and any attachment blob no other row still
  references. **Clear** empties the current account's saved copies and resets
  its folder and rule cursors while keeping sender rules. **Delete backup**
  removes `mailflow-archive.db` and `attachments/` and clears the stored path;
  it never deletes unrelated files in a chosen folder.
- The sidebar badge counts the current account's saved copies through the same
  `archive_marks` query the inbox uses for its row badges.

---

## 5. Architecture

### 5.1 Frontend boundary

React never imports `rusqlite`, `reqwest`, or `keyring`, and never sees a
token. It calls one interface:

```ts
// src/services/contracts.ts
interface MailService {
  listAccounts(): Promise<Account[]>;
  listMessages(query: MailQuery): Promise<Mail[]>; // refresh: true bypasses the throttle
  loadMoreMessages(accountId, folder): Promise<Mail[]>;
  hasMoreMessages(accountId, folder): Promise<boolean>;
  saveMessageText(accountId, messageId): Promise<string>;
  messageAction(messageIds, action): Promise<void>;
  listLabels(accountId): Promise<Label[]>;
  createLabel(accountId, name): Promise<Label>;
  renameLabel(labelId, name): Promise<void>;
  setMessageLabel(labelId, messageIds, add): Promise<void>;
  sendMessage(message): Promise<SendReport>;
  listSendReports(accountId): Promise<SendReport[]>;
  saveDraft(message): Promise<DraftSaved>;
  draftDetails(messageId): Promise<DraftDetails>;
  pickAttachments(): Promise<AttachmentInfo[]>;
  listBrowsers(): Promise<BrowserInfo[]>;
  pickBrowser(): Promise<string | null>;
  addAccount(kind, browserPath?, emailHint?): Promise<Account>;
  removeAccount(accountId): Promise<void>;
}
```

`src/services/index.ts` chooses `mock-service.ts` in a browser and
`tauri-service.ts` inside the Tauri window (`__TAURI_INTERNALS__`).

Server state is owned by TanStack Query (`use-mail-data.ts`); React context
(`mail-context.tsx`) holds transient presentation state only: current folder,
account selection, search text, compose target, and dialog visibility.

### 5.2 Native commands

All commands are declared in `commands.rs` and registered in `lib.rs`.

| Command               | Args                                 | Returns             | Notes                                                          |
| --------------------- | ------------------------------------ | ------------------- | -------------------------------------------------------------- |
| `list_accounts`       | —                                    | `Account[]`         | Newest account order preserved                                 |
| `list_messages`       | `accountId?`, `folder?`, `refresh?`  | `Mail[]`            | Syncs that folder first (Inbox also syncs Spam), shows toasts, then returns all cached rows |
| `load_more_messages`  | `accountId?`, `folder?`              | `Mail[]`            | Appends the next page, returns the full cache                  |
| `has_more_messages`   | `accountId?`, `folder?`              | `bool`              | Drives the "Load more" control                                 |
| `message_action`      | `messageIds`, `action`               | `void`              | `read`, `unread`, `star`, `unstar`, `archive`, `trash`, `spam` |
| `delete_messages_forever` | `messageIds`                     | `DeleteResult`      | Permanent; only rows whose cached folder is `trash`            |
| `empty_trash`         | `accountId`                          | `DeleteResult`      | Empties the provider's Trash, then drops the cached page       |
| `save_message_text`   | `accountId`, `messageId`             | `string`            | Writes to Downloads, returns the path                          |
| `download_attachment` | `messageId`, `attachmentId`          | `string \| null`    | Native save dialog; bytes downloaded in Rust                   |
| `open_message_link`   | `url`, `browserPath?`                | `void`              | Opens an `http`/`https` link in the chosen browser or default  |
| `unsubscribe_message` | `messageId`                          | `UnsubscribeResult` | One-click POST, browser page, or mailto handed to the composer |
| `list_labels`         | `accountId?`                         | `Label[]`           | Refreshes from Gmail, falls back to cache                      |
| `create_label`        | `accountId`, `name`                  | `Label`             | Creates in Gmail first                                         |
| `rename_label`        | `labelId`, `name`                    | `void`              | Renames in Gmail first                                         |
| `set_message_label`   | `labelId`, `messageIds`, `add`       | `void`              | Add/remove membership                                          |
| `send_message`        | `message: OutgoingMail`              | `SendReport`        | Builds MIME in Rust; sends or updates-and-sends a draft        |
| `list_send_reports`   | `accountId?`                         | `SendReport[]`      | Send log for the selection, newest first                       |
| `save_draft`          | `message: OutgoingMail`              | `DraftSaved`        | Creates or updates one draft                                   |
| `draft_details`       | `messageId`                          | `DraftDetails`      | Recipients for reopening                                       |
| `pick_attachments`    | —                                    | `AttachmentInfo[]`  | Native picker, paths only                                      |
| `list_browsers`       | —                                    | `BrowserInfo[]`     | Installed browsers by path                                     |
| `pick_browser`        | —                                    | `string \| null`    | File picker for an executable                                  |
| `add_account`         | `kind`, `browserPath?`, `emailHint?` | `Account`           | Loopback OAuth                                                 |
| `cancel_add_account`  | —                                    | `bool`              | Stops a waiting sign-in; the dialog calls it on close          |
| `remove_account`      | `accountId`                          | `void`              | Cache + keyring cleanup                                        |
| `notification_settings` | —                                  | `NotificationSettings` | Desktop, preview, scope, and background switches             |
| `set_notification_settings` | `settings`                     | `void`              | Rejects an unknown scope before storing anything               |
| `test_notification`   | —                                    | `void`              | One toast regardless of the switches                           |
| `archive_status`      | —                                    | `ArchiveStatus`     | Path, counts, size, options, last run, current job             |
| `archive_set_options` | `options`                            | `ArchiveStatus`     | Attachment cap; refused while a job runs                       |
| `archive_pick_folder` | —                                    | `string \| null`    | Native folder picker                                           |
| `archive_move`        | `path`, `mode`                       | `ArchiveStatus`     | `open`, `create`, or `move` (VACUUM INTO + copy + count check) |
| `archive_open_folder` | —                                    | `void`              | Shows the archive root in the file manager                     |
| `archive_verify`      | —                                    | `ArchiveVerify`     | Integrity, missing files, orphan files                         |
| `archive_backup_messages` | `messageIds`                     | `ArchiveJobStarted` | Copies cached rows, then downloads attachments                 |
| `archive_backup_folder` | `accountId`, `folder`, `full`      | `ArchiveJobStarted` | Crawls with the archive's own cursor                           |
| `archive_list_rules`  | —                                    | `ArchiveRule[]`     | Every sender rule                                              |
| `archive_add_rule`    | `accountId`, `pattern`               | `ArchiveRule`       | Validates the pattern before storing it                        |
| `archive_delete_rule` | `ruleId`                             | `void`              | Deletes the rule and cursor, never archived mail               |
| `archive_run_rule`    | `ruleId`, `full`                     | `ArchiveJobStarted` | Provider search for that sender                                |
| `archive_cancel`      | —                                    | `bool`              | Raises the running job's cancel flag                           |
| `archive_marks`       | `accountId`                          | `ArchiveMark[]`     | Archived provider ids for the row badge                        |
| `archive_list_messages` | `accountId`, `folder?`, `search?`, `limit?`, `offset?` | `ArchivedMessage[]` | One page of the local archive browser            |
| `archive_count_messages` | `accountId`, `folder?`, `search?` | `number`            | Rows matching the same filter                                  |
| `archive_get_message` | `messageId`                          | `ArchivedMessageDetail \| null` | Body, links, and attachment metadata for one copy |
| `archive_save_attachment` | `messageId`, `attachmentId`      | `string \| null`    | Native Save As; bytes read from the archive root               |
| `archive_delete_message` | `messageId`                       | `bool`              | Deletes one saved copy and unreferenced attachment blobs       |
| `archive_clear`       | `accountId`                          | `ArchiveDeleteResult` | Empties one account's copies, keeping its sender rules       |
| `archive_delete_backup` | —                                  | `void`              | Deletes the archive database and attachments folder            |
| `archive_export_mbox` | `path?`                              | `ArchiveExport \| null` | Native save dialog when `path` is absent                   |

Commands return explicit DTOs (`models.rs`) that mirror `types/domain.ts`.
Change both sides together.

### 5.3 Provider abstraction

Every mail API implements `providers::MailProvider` (folders + one page
fetch). `providers::for_kind()` maps a stored `provider_kind` to its adapter;
`sync.rs` holds a `&dyn MailProvider` and never matches on the provider name.

Gmail (`google.rs`) and Microsoft Graph (`microsoft.rs`) are both adapters.
Writes have no shared trait: `providers/mailbox.rs` dispatches on `account.kind`
because Gmail uses labels and Graph uses folders, categories, and flags.

A kind with no adapter is skipped with its cache left alone, so a stale sample
row never shows an error.

---

## 6. Local database (schema v12)

SQLite lives in the app data directory as `mailflow.db`. Migrations are
appended, never edited after shipping, and tracked by `PRAGMA user_version`.

| Table          | Purpose                                                                                                                                                                                                                               |
| -------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `accounts`     | id, provider_kind, email, display_name, account_type, include_unified, notifications, avatar_url, needs_reconnect, is_sample, created_at                                                                                              |
| `mailboxes`    | Legacy per-account mailbox rows (kind, name, unread)                                                                                                                                                                                  |
| `messages`     | id, account_id, folder, sender_name, sender_addr, recipients, sender_initials, avatar, tone, subject, preview, received_at, is_read, is_starred, is_important, has_attachments, label, label_ids, body, body_html, links, unsubscribe |
| `attachments`  | Incoming attachment metadata (id, message_id, provider_id, filename, mime_type, size_bytes); the bytes are never cached                                                                                                               |
| `sync_state`   | Legacy single cursor per account                                                                                                                                                                                                      |
| `folder_state` | account_id + folder, cursor, last_sync_at, last_error — one cursor per folder                                                                                                                                                         |
| `labels`       | id, account_id, provider_id, name, color, created_at                                                                                                                                                                                  |
| `draft_meta`   | message_id, draft_id, to_list, cc, bcc, updated_at                                                                                                                                                                                    |
| `send_log`     | One row per send: message_id, provider_id, thread_id, recipients, cc, bcc, subject, status, error, bounce fields, created_at, updated_at                                                                                              |
| `notified_messages` | message_id, account_id, notified_at — what a toast was shown for; no foreign key                                                                                                  |
| `settings`     | key/value, including `samples_seeded`                                                                                                                                                                                                 |

Key rules:

- `Mail.id` is `"<account_id>:<provider_message_id>"`; both parts split on the
  first `:`.
- `Label.id` is `"<account_id>:<provider_label_id>"`.
- Label membership is a comma-separated list on the message row — no join
  table; a message's labels travel with it through every refresh.
- Refresh replaces only the newest page window of one folder; older loaded
  pages survive. `starred` is a view over the other folders, so it never
  prunes.
- `draft_meta` exists because a Gmail draft id is not its message id, and the
  composer needs the draft's editable recipients (the cached row's `recipients`
  only carries the sent `To` header).
- `attachments.provider_id` (v6) is the id a download request needs. The native
  layer checks that the message/attachment pair is cached before asking the
  provider, so the webview cannot download an arbitrary id.
- `messages.is_important` (v7) is the provider's own importance signal: Gmail's
  `IMPORTANT` label, Graph's `importance = high`. It is stored, not computed, so
  the "Important first" and "Priority Inbox" views need no request. Existing
  rows default to 0 and are corrected on the next sync.
- `messages.links` and `messages.unsubscribe` (v8) hold what the HTML offered as
  JSON: the buttons the reading pane draws, and how the message asks to be
  unsubscribed from.
- `messages.body_html` (v9) is sanitized HTML for the reading pane; `messages.body`
  remains the plain-text twin used for copy, save, print, and search. Existing
  rows are repaired on open: an HTML document mistakenly stored in `body` is
  converted to text and sanitized, and its buttons are extracted.
- `messages.recipients` (v10) is the provider's `To` header, so a sent message
  can show who it went to. Existing rows default to empty and are filled by the
  next sync of their folder.
- `send_log` (v11) is written before the provider request as `pending`, then
  `accepted` with Gmail's own `Message-ID`, or `failed` with the error. A
  delivery failure report (a DSN in the Inbox) flips it to `bounced`: matching
  uses the exact `Message-ID` in `In-Reply-To`/`References` first, then the
  failed recipient plus a send within 14 days. The status is a `CHECK`
  constraint, so no typo can invent a state.
- `notified_messages` (v12) is written before a toast is shown — even while
  notifications are off, and even during a folder's first sync — so turning
  them on never announces old mail. Rows older than 90 days are pruned on
  sync. The table has no foreign key because `messages` is rewritten with
  `INSERT OR REPLACE`; a cascade would forget what was announced.

### 6.1 The archive database

The backup is a **separate** SQLite file, `mailflow-archive.db`, beside an
`attachments/` folder. It tracks its own schema in `archive_meta`
(`schema_version = 1`), independently of the cache's `user_version`. Moving the
archive copies both into the chosen folder and verifies the message count before
deleting the old copy.

| Table                  | Purpose                                                                 |
| ---------------------- | ----------------------------------------------------------------------- |
| `archive_accounts`     | One row per archived account (kind, email, name, first/last archived)   |
| `archive_messages`     | Sanitized body text and HTML, headers, labels, folder, source, timestamps |
| `archive_attachments`  | Metadata plus the SHA-256 path and state (`stored`, `metadata`, `too_large`, `failed`) |
| `archive_folder_state` | Per-folder cursor, completion, archived count, last error               |
| `archive_rules`        | Sender pattern, account, last run, archived count, last error           |
| `archive_rule_state`   | Per-rule cursor, completion, archived count                             |
| `archive_runs`         | One row per job: kind, target, status, counts, started/finished         |
| `archive_meta`         | Schema version, attachment cap, measured size, last export              |

Attachment bytes are content-addressed (`attachments/<aa>/<bb>/<sha256>.<ext>`),
so two messages carrying the same file store it once. Only the default root
(`<app data>/archive`) is created implicitly; a chosen folder that disappears is
reported as unavailable instead of being rebuilt empty.

---

## 7. Google OAuth

### Flow

1. Bind a loopback listener on `127.0.0.1:<random port>` **before** opening the
   browser, so the redirect URI is known and no firewall prompt interrupts the
   flow.
2. Generate PKCE S256, a random `state`, and build the authorization URL with
   `access_type=offline`, `prompt=select_account consent`,
   `include_granted_scopes=true`, and an optional `login_hint`.
3. Open the URL in the browser chosen in the dialog (`browserPath`) or in the
   system default.
4. Wait up to 600 seconds for the redirect on the loopback listener, validate
   `state`, and answer the browser with a small "MailFlow is connected" page.
   The wait is cancellable: closing the dialog calls `cancel_add_account`, so a
   closed browser tab never leaves the app stuck on "Waiting for Google…".
   Starting a new attempt stops the previous one, so an old tab cannot outlive
   its listener.
5. Exchange the code for tokens, verify the required scopes, decode the
   `id_token`, and store the account.

### Scopes

`openid email`, `https://www.googleapis.com/auth/gmail.modify`,
`https://www.googleapis.com/auth/gmail.send`, and
`https://mail.google.com/`.

They must also be listed under Google Auth Platform → Data access, or Google
answers `invalid_scope`. `gmail.modify` explicitly does not allow immediate or
permanent deletion, so `https://mail.google.com/` is the scope behind Empty
Trash and the permanent delete. `missing_scopes()` treats the full-mail scope as
covering the narrower Gmail scopes, because Google may report only the broader
one; a consent that grants no Gmail scope at all is refused instead of storing
an account that cannot read mail.

### Token storage

- Refresh tokens: Windows Credential Manager, service `mailflow`, user
  `<account_id>`.
- Access tokens: memory only (`session.rs`), with expiry; refreshed on demand.
- Nothing sensitive is written to SQLite, JSON, logs, or frontend storage.

### Multi-account, multi-browser

One machine can hold several Google accounts in different browsers. The
default browser is already signed in to one of them, which is why the browser
choice is explicit:

- `list_browsers` detects executables under `%ProgramFiles%`,
  `%ProgramFiles(x86)%`, and `%LOCALAPPDATA%`.
- `pick_browser` covers anything installed elsewhere.
- `login_hint` preselects the account typed in the dialog, but Google still
  shows its chooser, so a wrong hint is an inconvenience, never a dead end.
- The loopback redirect is on `127.0.0.1`, so whichever browser finishes the
  flow reaches the same listener.

### Reconnect semantics

`AppError::ReconnectRequired` means the refresh token is gone or revoked. The
account flips `needs_reconnect`, the UI shows "Needs reconnect", and other
accounts keep syncing. Any other sync failure is stored in
`folder_state.last_error` so an empty folder is never silent.

The status bar turns that notice into a link to **Accounts**, the inbox shows a
banner above the list, and **Accounts** offers **Reconnect all** when several
accounts expired together. The repairs run one after another, because the
native flow owns a single loopback listener and one browser window at a time.
A Google authorisation issued while the OAuth app is in Testing mode expires
after seven days, which is the usual reason this screen appears.

### Microsoft OAuth

- Public desktop client: no client secret. Redirect `http://localhost:<random
port>` (Entra requires the `http://localhost` form and ignores the port).
- PKCE S256, `state`, `prompt=select_account`, optional `login_hint`. The tenant
  defaults to `common`, so personal and work accounts both work.
- Scopes: `openid profile email offline_access User.Read Mail.ReadWrite
Mail.Send`. A consent missing the mail scopes is rejected before the account
  is stored.
- The client id lives in `src-tauri/microsoft-client.json` (gitignored) or
  `MAILFLOW_MICROSOFT_CLIENT`.
- Graph `/me` identifies the mailbox, because personal accounts often have no
  `mail` field; `userPrincipalName` is the fallback.

---

## 8. Provider integration

### 8.1 Gmail folder mapping

| MailFlow  | Gmail request                                        |
| --------- | ---------------------------------------------------- |
| `inbox`     | `labelIds=INBOX`                                     |
| `starred`   | `labelIds=STARRED`                                   |
| `important` | `labelIds=IMPORTANT`                                 |
| `sent`      | `labelIds=SENT`                                      |
| `drafts`  | `labelIds=DRAFT`                                     |
| `spam`    | `labelIds=SPAM`                                      |
| `trash`   | `labelIds=TRASH`                                     |
| `archive` | `q=-in:inbox -in:sent -in:drafts -in:spam -in:trash` |

`google::folder_of()` derives a message's folder from its labels (DRAFT, SENT,
SPAM, TRASH, INBOX, otherwise archive), so starring or marking a message
important never moves it out of Inbox.

### 8.2 Sync and pagination

- One page is 25 messages.
- A 20-second throttle per account and folder keeps tab switches from
  hammering Gmail; `refresh: true` bypasses it.
- Only one fetch per account runs at a time (`Session::begin_sync`).
- Each folder keeps its own `pageToken` in `folder_state.cursor`.
- `sync_account` refreshes the newest page and prunes only that window;
  `load_more` appends the next page and moves the cursor.
- `starred` never prunes because it is a view over the other folders.
- A failing account never hides the others: each is synced independently.
- `list_messages` also syncs Spam after Inbox (best effort, its own throttle),
  so the bell and the toasts see Spam without opening it.
- `background.rs` repeats that Inbox + Spam sync every five minutes while the
  app is open. It runs only when **Desktop notifications** and the background
  switch are on, defers to a running query, and emits `mailflow://synced` after
  each round so React refreshes its cached rows.

### 8.3 Message conversion

- `format=full` per message; bodies are stored as plain text plus sanitized
  HTML.
- RFC 2047 encoded headers (`=?UTF-8?B?...?=`) are decoded.
- HTML entities are decoded; HTML bodies are reduced to text for `Mail.body`,
  while `Mail.bodyHtml` keeps the safe layout. A `text/plain` part that actually
  contains an HTML document is treated as HTML instead of being shown verbatim.
- Sender initials and a deterministic avatar tone are derived from the sender.
- Importance is mapped into `Mail.important`: Gmail's `IMPORTANT` label, Graph's
  `importance = high`. Everything else is "not important".
- Times are formatted relative to the local day by `time_format.rs`.

### 8.4 Actions

`message_action` changes Gmail first and SQLite second, so a failed request
never leaves the cache lying. Delete is Gmail Trash (`trash_message`), never
permanent. One access token is fetched per account for a whole batch, not per
message.

`archive` removes `INBOX`; `spam` adds `SPAM`; `trash` calls Gmail's trash
endpoint; `star`/`unstar`, `important`/`unimportant`, and `read`/`unread`
modify `STARRED`, `IMPORTANT`, and `UNREAD`.

Trash is a place, not a label. Gmail keeps `STARRED`, `IMPORTANT`, and user
labels on a trashed message, so `inbox.tsx` excludes `folder === "trash"` from
Starred, Important, and every label view: only the Trash folder shows a deleted
message. Without that guard a message deleted from Important stayed visible
there while it was already in Trash.

Inside Trash the delete control changes meaning. `delete_messages_forever`
refuses any id whose cached folder is not `trash`, deletes it through the
provider (`DELETE /messages/{id}` for Gmail, `DELETE /me/messages/{id}` for
Graph), and removes the cached row. `empty_trash` lists the provider's Trash
ids and deletes them in batches (Gmail `messages.batchDelete`, Graph `$batch`),
then clears the cached Trash page and its cursor so the next sync rebuilds it.
Both ask for confirmation in the interface; this is the only permanent delete
in the app.

### 8.5 Sending and MIME

- Recipients are validated and split in Rust (`recipient_list`), and subjects
  are flattened to one line (`one_line`), so no frontend string can inject a
  header.
- The MIME message is built in Rust (`google::encode_message`):
  `multipart/alternative` for HTML + plain text, wrapped in `multipart/mixed`
  when attachments exist.
- The From identity comes from the account row, never from the frontend.
- Gmail stores its own copy in Sent.

### 8.6 Drafts

- `save_draft` calls `drafts.create` for a new draft and `drafts.update` when
  `draftMessageId` is set.
- After saving, the Drafts folder is force-synced so the row appears
  immediately.
- `draft_meta` stores cached message id → Gmail draft id + To/Cc/Bcc.
- `draft_details` returns those recipients when the reading pane reopens a
  draft.
- `send_message` with `draft_message_id` resolves the Gmail draft id, updates
  it with the latest content, sends it, and removes the metadata.

### 8.7 Labels

- `users.labels.list` is refreshed on demand; `create` and `update` (rename)
  are the only writes. Deletion is deliberately not exposed.
- The local `labels` table caches name and colour per account.
- `set_message_label` calls `messages.modify` with `addLabelIds` or
  `removeLabelIds`, then updates `messages.label_ids`.

### 8.8 Microsoft Graph

| MailFlow  | Graph request                                                           |
| --------- | ----------------------------------------------------------------------- |
| `inbox`   | `/me/mailFolders/inbox/messages`                                        |
| `sent`    | `/me/mailFolders/sentitems/messages`                                    |
| `drafts`  | `/me/mailFolders/drafts/messages`                                       |
| `spam`    | `/me/mailFolders/junkemail/messages`                                    |
| `trash`   | `/me/mailFolders/deleteditems/messages`                                 |
| `archive` | `/me/mailFolders/archive/messages`                                      |
| `starred` | `/me/messages?$filter=flag/flagStatus eq 'flagged'` (no starred folder) |
| `important` | `/me/messages?$filter=importance eq 'high'` (no important folder)   |

- One page is 25 messages, ordered by `receivedDateTime desc`; `@odata.nextLink`
  is the cursor stored in `folder_state`.
- `parentFolderId` plus one folder listing decides which folder a message
  really sits in, so starring never moves it.
- `isRead` → read state, `flagStatus=flagged` → starred, `importance=high` →
  important, categories → labels, and a move to `deleteditems` → trash.
- `sendMail` sends; drafts are plain messages, so create/update/send use
  `/me/messages`, PATCH, and `/send`.
- Attachments are downloaded as `fileAttachment.contentBytes` (base64) and
  saved through the same native dialog as Gmail.
- Graph cannot rename a category, so `rename_label` refuses instead of creating
  a duplicate.

---

## 9. Security rules

- Never store passwords, refresh tokens, or plaintext credentials in the
  frontend, in SQLite, or in source control.
- Never render raw provider HTML. HTML is sanitized in Rust before storage
  (`providers::text::sanitize_html`), removing scripts, event handlers, forms,
  frames, remote CSS, and dangerous CSS declarations. The reading pane renders
  only that sanitized `bodyHtml`; links open through `open_message_link` after
  an `http`/`https` check, and remote images stay blocked by the CSP.
- Never expose arbitrary filesystem, shell, or credential access to the
  frontend; only the narrow commands above exist.
- Validate recipients in Rust and read attachments only from paths returned by
  the native picker; build MIME in Rust.
- Cap attachment uploads at 18 MB total.
- Treat email content as untrusted input.
- Keep the OAuth client secret out of the frontend (it is a desktop client
  secret and lives only in the native layer). Microsoft is a public client and
  has no secret at all.
- Do not log message content or tokens.

---

## 10. Verification

Every change must pass:

```bash
npx tsc --noEmit
npm run lint
npm test
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
```

Expected baseline: TypeScript clean, ESLint 0 errors (8 known fast-refresh
warnings), 5 frontend tests, 60 Rust tests, production build succeeds.

The assistant working on this repository must **not** launch or manually test
the app; it compiles, tests, and reports, and the user runs
`npm run tauri dev` to verify behaviour.

---

## 11. Known limits and troubleshooting

| Symptom                                      | Cause / fix                                                                                |
| -------------------------------------------- | ------------------------------------------------------------------------------------------ |
| "Access blocked" on sign-in                  | OAuth app in Testing mode and the address is not a Test user                               |
| Account needs reconnect every week           | Testing-mode refresh tokens expire after 7 days; publish the app or re-authorise           |
| `invalid_scope`                              | Scopes missing from Google Auth Platform → Data access                                     |
| New account opens the wrong Google session   | Pick the right browser in the add-account dialog, or use "Use another account"             |
| A folder looks empty but Gmail has mail      | Check the folder error banner; the account may need reconnect                              |
| A deleted message is gone from MailFlow      | The cache mirrors the provider; back the message up first (Settings → Backup or Back up selected) |
| A backup stops with a clear error            | Disk full, drive removed, or a revoked token; the archive keeps every committed page |
| A rule misses old mail                       | Graph search stops at 1,000 hits; split the rule by date range (a later feature)    |
| Send fails around 18 MB                      | Attachments are capped before base64 inflation                                             |
| Zoom control does nothing in the desktop app | `core:webview:allow-set-webview-zoom` missing from `capabilities/default.json`             |
| Sample accounts cannot send                  | Samples are read-only previews; connect a real account                                     |
| Microsoft sign-in: "client id was not found" | Add `src-tauri/microsoft-client.json` or set `MAILFLOW_MICROSOFT_CLIENT`                   |
| Microsoft: "redirect URI" error              | The Entra registration needs the platform **Mobile and desktop** + `http://localhost`      |
| Microsoft: missing mail permission           | Grant `Mail.ReadWrite` and `Mail.Send` in Entra, then reconnect and keep all boxes checked |
| Microsoft 401 after a password change        | Refresh token revoked; the card shows "Needs reconnect" and one click re-authorises        |
| A toast is titled "PowerShell" in development | The dev host owns the toast; an installed build shows the MailFlow name and icon            |
| No toast appears although mail arrived       | Focus Assist or Windows notification settings; **Send test** in Settings proves the path     |
| A new message shows up to five minutes late  | Background checking runs every five minutes while the app is open, and only when enabled     |

Not implemented yet, and intentionally absent:

- Server-side Gmail search.
- Push delivery while MailFlow is closed or asleep; the five-minute check runs
  only while the app is open.
- Opening a specific message by clicking a Windows toast (the toast focuses the
  window only).
- A custom notification sound, a taskbar badge, Do not disturb, or per-account
  muting; Windows owns the sound and Focus Assist.
- Attachment preview inside the app (download and save work).
- Packaging and installer.
- Automatic backups after sync.
- Row hover actions on touch or coarse-pointer screens; the bar is mouse-only.
- Undo after archive or delete from the hover bar (a delete goes to Trash).
- Hover actions on **Local archive** rows, where the actions would mean something different.
- A group's open/closed state lasts for the session only; it is not saved across
  restarts and never reaches the provider.
- Sender groups key on the address by default; **By site** is an approximation
  that knows `co.uk`-style suffixes by a short label rule, not every public
  suffix, and an address without `@` never merges.
- A dragged group order is saved per account/folder and can outlive the sort that
  produced it; it never syncs or reaches the provider.
- Groups cover the rows already loaded; a sender's older messages appear only
  after **Load more**.
- macOS and Linux builds — the current target is **Windows 10/11 only**.

---

## 12. Roadmap

1. **Server-side search** — Gmail `q=` with debounce, cached results.
2. **Incremental sync** — Gmail History API / Graph `delta` instead of
   re-reading the newest page.
3. **Attachment preview** — render images and PDFs without leaving MailFlow.
4. **Settings wiring** — theme, density, and the remaining visual-only controls.
5. **Packaging** — signed Windows installer and first-run setup.

---

## 13. Guidelines for contributors and AI agents

1. Read this README and `AGENTS.md` before changing architecture.
2. Treat the existing UI as the approved visual baseline; do not redesign it.
3. Keep security-sensitive work in Rust: OAuth, tokens, HTTP, SQLite, MIME,
   file reads.
4. Keep provider-specific API logic out of React.
5. Change Rust DTOs and TypeScript types together.
6. Append migrations; never edit a shipped step.
7. Preserve the single-service boundary; do not call `invoke` from components.
8. Add tests for security-sensitive or provider-specific logic.
9. Update this README when behaviour, commands, or setup change.
10. Do not claim an integration works until it has been verified against the
    real provider.
11. Keep `docs/backup1.md` in step with the archive design; update it before
    changing one of its locked decisions.
12. Remember that MailFlow is a **Windows-only Tauri 2 desktop app**, not a web
    page or a website. Keep native work in Rust, never assume a browser or a
    hosted backend, and verify with `npm run tauri dev` — `npm run dev` is only a
    mock-data preview.

---

## 14. Change log

### 2026-11-30 — A working bell, real notification settings, and background sync

- The bell now counts unread mail in **Inbox and Spam** for the current account
  and shows a numeric badge (`99+` past 99). Its dialog has an Inbox section and
  a Spam section, tags Spam rows, offers **Mark all as read**, and opens the
  clicked message in its own folder; the selection lives in the mail context so
  a row click can reach the reading pane. The bell is no longer hidden at
  900 px.
- Notifications in Settings are real: desktop, previews, scope, a background
  check switch, and a test toast, all stored in SQLite
  (`notify.desktop`, `notify.preview`, `notify.scope`, `notify.background`) and
  read by Rust before anything is shown. The sound, badge, and Do not disturb
  placeholders are gone.
- Schema v12 adds `notified_messages`, and the v11 step now writes its own
  version so the new step cannot be skipped. Every existing message is recorded
  as already announced, so upgrading never fires a burst.
- A sync of Inbox also refreshes Spam (best effort, same throttle), so the bell
  and the toasts see Spam without opening it. Every synced folder announces at
  most one toast, once per message, with names and subjects only when previews
  are on.
- While the app is open, a five-minute background loop refreshes Inbox and Spam
  when desktop notifications and the background switch are on; it emits
  `mailflow://synced` so the list and the badge refresh without a click.
  Notifications never fail a sync, and clicking a toast only focuses the window.

### 2026-11-30 — Group by sender in the list

- The list toolbar has a **Group** toggle after Sort. It folds every run of two
  or more messages from one address under a collapsible header with the count,
  the unread count, and the newest subject and time. The feature is off by
  default and its choice persists; with it off the list is byte-for-byte the old
  one.
- Grouping is a view over cached rows only: no Rust, SQLite, or provider call
  changed. It is disabled while searching and in Sent/Drafts, and it applies per
  Priority Inbox section.
- Next/Previous and the reading pane's position count walk the visible entries,
  so a collapsed group is one step; Select all and the list footer still count
  every message. Opening a message inside a collapsed group opens that group
  once.
- A group header has its own checkbox in selection mode (all/none/partial) and a
  `⋯` menu for **Mark all as read**, **Archive all**, and **Move all to Trash**
  (permanent delete inside Trash). Both go through the existing action paths, so
  the unarchived warning and the delete confirmation still apply.
- A **By address / By site** menu beside Group switches the key: site mode folds
  every address at one domain into one group with a small registrable-domain
  approximation (`newsletter.trip.com` → `trip.com`, `a.b.co.uk` → `b.co.uk`).
- Group headers can be dragged by their grip to reorder the groups. The order is
  stored per account/folder (and per Priority section) in `localStorage`; plain
  rows and the members inside each group keep their positions, and the order
  never leaves the frontend.

### 2026-11-30 — Opening a message marks it read

- Opening a message now marks it read, as Gmail does. `InboxView` watches the
  selected id, sends one `read` action through `useMessageAction` (optimistic
  cache update, provider call in the background), and remembers that id so a
  manual "mark as unread" on the open message is not undone by the next render.
  The unread dot, the tab count, the Unread tab's red state, and the sidebar
  badge all update without a manual Refresh.
- The message being read stays in the Unread list while it is open, so the
  reading pane does not vanish the instant it is opened; it leaves the list when
  it is closed. `All mail` still contains read and unread rows, exactly as
  Gmail's All mail does, so a message is not duplicated — the two tabs are views
  over one list.

### 2026-11-30 — List toolbar and unread tab legibility

- The **Inbox type** and **Sort** menus were the smallest controls in the list
  toolbar: their label is now 12px in a 30px target with 16px icons (14px
  chevrons). The narrow-column rule still hides the Inbox type label first.
- The tab counts grew from 9px to 11px semibold, and the folder count beside
  the title is now 11px semibold too. The **Unread** tab turns red
  (`--destructive` label and count on `--destructive-soft`) whenever its count
  is above zero, so unread work is visible without opening the tab. At zero it
  stays muted.

### 2026-11-30 — Reading toolbar legibility

- The reading pane's position count ("27 of 27"), previous/next arrows, and the
  close/expand controls were a step smaller than the action icons beside them.
  The count is now 11px and those buttons use 18px icons in 32px targets, so
  they read clearly without competing with the message tools. The narrow-pane
  rule still drops the count first.

### 2026-11-30 — Row hover actions

- Every message row now shows a small toolbar on hover (or when it holds
  keyboard focus): archive, delete, read/unread, important, star, and back up,
  chosen by the message's own folder. Archive, Spam, Sent, Drafts, and Trash
  each get only the actions that make sense there, and Trash's delete is
  **Delete permanently** behind the existing confirmation.
- The matrix and labels live in `row-actions.ts` with unit tests;
  `row-actions.tsx` only draws the buttons. The bar is CSS-only (`display:none`
  until `:hover`/`:focus-within`, pointer-fine only) and is not rendered in
  selection mode, so moving the mouse never re-renders `InboxView`.
- Hover buttons reuse `applyAction`/`deleteMessages`, so the unarchived-delete
  warning, the Trash confirmation, and the backup state all behave exactly as
  in the reading pane. Clicking one never opens the message.
- Fixed `applyAction` and `trashAnyway`: archiving or deleting one row used to
  clear `selectedId` unconditionally, so acting on message B closed the open
  message A. The selection is now cleared only when the open message is among
  the affected ids.
- The small star and flame buttons at the bottom of the row were removed: the
  bar is now the only place in the list where they appear, and its surface is
  the same white as the header so the standard `--secondary` hover fill stays
  visible (a hovered row's `--sidebar` was too close to it). The gold colour is
  now conditional: an inactive star or flame stays muted, and only a starred or
  important message shows the `--favorite` icon. At rest, the same two states
  appear as small gold indicators under the avatar (the avatar column has the
  spare height), and the row's accessible name now says ", starred" or
  ", important". Without hover the row is otherwise unchanged.

### 2026-11-29 — Trash sync and the permanent-delete permission

- Fixed `Database::last_sync`: it used `query_row` without `.optional()`, so the
  **first** sync of any folder with no `folder_state` row (Trash, Sent, Spam,
  Drafts, Archive) failed with "The local database is unavailable: Query
  returned no rows" and stored that as the account's sync error. A missing row
  now means "never synced", which is what the throttle expects.
- Gmail's permanent delete needs `https://mail.google.com/`; `gmail.modify`
  explicitly excludes immediate and permanent deletion, which is why Empty
  Trash answered 403. That scope is now requested and required next to
  `gmail.modify`/`gmail.send`, and `missing_scopes()` accepts the full-mail
  scope as covering the narrower ones. Existing accounts must reconnect once
  after the scope is added under Google Auth Platform → Data access.
- The permanent-delete and Empty Trash errors now offer a **Reconnect** action
  in the toast when the provider reports a missing permission.

### 2026-11-29 — Empty Trash, permanent delete, and no ghosts in Important

- The Trash folder now carries **Empty trash** beside Refresh, plus a real
  permanent delete for one message or a selection. Both show a confirmation
  that names the account and says the mail leaves MailFlow and the provider.
- New commands: `delete_messages_forever` (only accepts rows whose cached folder
  is `trash`, deletes each through the provider, removes the cached row) and
  `empty_trash` (lists the provider's Trash ids, deletes them in batches, then
  clears the cached Trash page and cursor).
- Providers: Gmail uses `DELETE /messages/{id}` and `messages/batchDelete`;
  Microsoft uses `DELETE /me/messages/{id}` and Graph `$batch`. Graph reports a
  per-item status, so a message already gone elsewhere does not fail the batch.
- Fixed the ghost row: deleting from **Important**, **Starred**, or a label used
  to leave the message visible there, because Gmail keeps those labels on a
  trashed message. Those views now exclude `folder === "trash"`; only Trash
  shows a deleted message.
- The Trash toolbar and the reading pane rename the delete control to
  "Delete permanently" inside Trash, and a result toast reports how many rows
  the provider refused.
- Tests: a new `db` test covers folder lookup, row removal, and clearing a
  folder together with its cursor.

### 2026-11-29 — Windows-only reminder in the run instructions

- The README header and the **Commands** section now state plainly that MailFlow
  is a **Windows desktop application built with Tauri 2**, not a web page or a
  hosted website, and that **`npm run tauri dev` is the command that runs the
  real app**.
- `npm run dev` is documented as a preview-only harness (React in a browser with
  mock data, no OAuth, no native commands, no real mail), so it is never mistaken
  for the product.
- `AGENTS.md` carries the same rule.

### 2026-11-29 — Inbox type cleanup, the Filter pause, and the platform reminder

**Inbox type menu**

- Removed **Multiple Inboxes** entirely. It is gone from `inbox-types.ts` (the
  `multiple` value and its menu entry), from `inbox.tsx` (the second
  `email-list-panel secondary` section and the `secondaryInbox` derivation), and
  from `styles.css` (the `.email-list-panel.secondary` block and its two
  responsive overrides). The feature had already been unreachable in `single`
  mode, and the second pane was a duplicate of the Starred mailbox.
- A stored `multiple` value in `localStorage` is harmless: `readInboxType`
  validates the raw string against `INBOX_TYPES` and falls back to `default`, so
  an old preference cannot leave the list in a removed mode.
- Added **Attachments first**. It uses the same stable `leadWith` partition as
  Unread first and Starred first: messages carrying an attachment move to the
  top, both halves keep the chosen sort order, and nothing is filtered out. The
  menu is now `Default`, `Important first`, `Unread first`, `Starred first`,
  `Priority Inbox`, `Attachments first`.

**Filter menu**

- Paused, not deleted. Every option except "Has attachments" (`All messages`,
  `Unread`, `Important`, `Starred`) duplicates a control that already exists: the
  **All mail / Unread** tabs and the Starred/Important mailboxes in the sidebar.
  Keeping a second route to the same state was pure repetition in the toolbar.
- The full `DropdownMenu` markup stays in `inbox.tsx` inside a JSX comment with
  a note explaining why it is off and what to do to restore it. `filter`,
  `setFilter`, `FILTER_OPTIONS`, and the `SlidersHorizontal` import are all still
  there, so re-enabling it — ideally once a real **Has attachments** filter
  exists — is uncommenting one block, not rewriting it.

**Documentation and platform**

- `README.md` §4.2, `AGENTS.md`, and `docs/gimallayout.md` were updated: the
  Inbox type list is now six values, the Filter menu is documented as paused, and
  every Multiple Inboxes reference was removed.
- Reminder recorded in this file, `AGENTS.md`, and the Quick start: **MailFlow is
  a Windows 10/11 desktop application built with Tauri 2, not a web page or a
  hosted website.** The product is the native `.exe` window (WebView2 + Rust +
  SQLite + Windows Credential Manager); `npm run tauri dev` is the only command
  that runs it. `npm run dev` remains a browser-only mock preview and must never
  be treated as the app.
- Verification for this change was done with the command-line checks only —
  `npm run typecheck`, `npm run lint`, `npm test`, and `npm run build` — without
  launching the application. The final manual pass belongs to the person running
  `npm run tauri dev`.

### 2026-11-29 — Two-row list header in the one-column view

- In `single`, the list header now uses two compact rows (108 px instead of
  187 px): the folder title and count share the first row with the **All mail /
  Unread** tabs, and the account email line is hidden because the sidebar marks
  the active account. The second row keeps select-all, refresh, Inbox type, and
  Sort (Filter is paused).
- The tabs are one shared `tabs` element rendered either inside
  `.heading-tabs` (single) or as the standalone `.mail-tabs` row (split), so the
  two modes never duplicate the markup. Split mode is visually unchanged.
- The `heading-tabs` styles live beside the `single-pane` block in
  `styles.css`; the ≤900 px rules still apply.
- Checked in the browser: single mode measures 60 + 48 px, the Unread tab
  filters the list, and split mode still shows the three original rows.

### 2026-11-29 — Gmail-style one-column layout

- Added a persisted **Reading layout** choice in Settings → Appearance → Layout:
  `split` (the existing list + reading pane, still the default) and `single`.
- In `single`, the list fills the content column and opening a message replaces
  it, like Gmail's default mailbox. The toolbar's **Close message** `X` and
  `Escape` return to the list; Next/Previous stay inside the message.
- Closing a message clears only the selection, so the list returns to the same
  folder (Inbox, Sent, a label view, and so on) with the same account, search,
  and filters. `close` and `back` share one `closeMessage` callback in
  `InboxView`, so the two controls can never drift apart again.
- The ≤900 px one-pane layout still applies in both modes.
- Implementation: `preferences.tsx` owns the stored value
  (`mailflow.reading-layout`), `settings.tsx` renders the Appearance → Layout
  select, `inbox.tsx` adds `single-pane`/`reading-open` and the shared
  `closeMessage`, and `styles.css` holds the one-column rules. The `X` is kept
  visible even at ≤900 px, while the duplicate back arrow and the expand control
  stay hidden.
- `Escape` in single mode returns to the list unless a dialog, menu, or listbox
  is open; a full-screen message consumes `Escape` first.
- Checked with `npm run typecheck`, `npm run lint` (0 errors, 8 known warnings),
  `npm test` (5 passing), and `npm run build`.
- No provider or database change; the preference lives in `preferences.tsx` and
  `localStorage` under `mailflow.reading-layout`.

### 2026-11-29 — Mark important

- Added `important` / `unimportant` message actions. Gmail adds or removes its
  `IMPORTANT` label; Graph patches `importance` to `high` or `normal`; the cache
  updates `is_important` and the label list only after the provider accepts it.
- The reading pane has an importance toggle beside the star, each row shows a
  flame toggle after the star (filled when important), the bulk toolbar marks
  the selection important, and the list filter gains **Important**.
- The sidebar's **Mailboxes** list gains **Important** right after **Starred**.
  It is a view over the other folders (Gmail's `IMPORTANT` label, Graph's
  `importance = high`), so it never prunes and is never an archive target.
- Archived rows and the archive reading pane show the saved importance without
  offering to change it.

### 2026-11-29 — Two preview accounts, users icon

- The bundled preview now seeds two sample accounts (Gmail and Outlook) instead
  of three; a database seeded by an earlier build drops the retired Hotmail
  sample on open.
- The sidebar shows at most two account rows; the rest wait behind **All
  accounts**.
- **All accounts** in the sidebar uses the multi-user icon, so it reads as a
  group of accounts rather than a stack of layers.

### 2026-11-29 — Local archive browser and attachment fix

**Archive browser**

- New `/archive` route (**Local archive** in the sidebar, separate from the
  provider's Archive folder) reads only the local backup for the current
  account. It works offline and never calls a provider.
- The list has a literal substring search (`instr`, so `%` and `_` are safe),
  folder tabs, 100-row pages with **Load more**, and a separate count query.
- The reading pane is read-only and reuses the shared `MessageBody`: sanitized
  `body_html`, the plain-text fallback, extracted links, and the attachment
  list. **Save** uses the native dialog and Rust reads the bytes.
- **Delete** removes one copy and only attachment blobs no other row references.
  **Clear** empties one account's copies and resets its folder and rule cursors
  but keeps sender rules. **Delete backup** removes `mailflow-archive.db` and
  `attachments/` and clears `archive.path` without touching unrelated files.
- New commands: `archive_list_messages`, `archive_count_messages`,
  `archive_get_message`, `archive_save_attachment`, `archive_delete_message`,
  `archive_clear`, `archive_delete_backup`; new DTOs `ArchivedMessage`,
  `ArchivedAttachment`, `ArchivedMessageDetail`, `ArchiveDeleteResult`.
- Shared presentation helpers moved to `components/mail/message-body.tsx` and
  `components/mail/attachment-utils.ts` so the inbox and the archive render
  bodies, file badges, and sizes the same way.

**Attachment fix**

- Gmail's `Body` struct was missing `#[serde(rename_all = "camelCase")]`, so
  `attachmentId` never deserialized and every Gmail message looked
  attachment-free. Added the rename and the regression test
  `gmail_attachment_ids_are_read_from_camel_case`.
- Messages already cached before the fix keep their empty attachment rows until
  their folder is refreshed again (newest page, or **Load more** for older
  pages).

**Verification**

- `npx tsc --noEmit` clean, `npm run lint` 0 errors (8 known fast-refresh
  warnings), `npm test` 5 tests, `cargo test -j 1` 60 tests, `cargo check`
  clean, `npm run build` clean.

### 2026-11-29 — Local backup and archive

**Archive store**

- The backup is implemented end to end: `mailflow-archive.db` (schema v1, its
  own `archive_meta` version) beside `attachments/<aa>/<bb>/<sha256>.<ext>`.
  SQL lives only in `archive/store.rs`; the connection sits behind one mutex and
  every page commits in a single transaction with its cursor.
- Attachment bytes are content-addressed and deduplicated, capped at 50 MB by
  default (1–500 MB in Settings). A file above the cap keeps its name, type, and
  size with state `too_large`; a failed download is recorded, never retried in a
  loop.
- Moving the archive uses `VACUUM INTO`, copies the attachment tree, checks the
  message count, and only then deletes the old root. Only the default folder is
  created implicitly; a missing chosen folder is reported as unavailable.

**Jobs**

- One job at a time (`archive/job.rs`): selected messages, a folder crawl, or a
  sender rule. Progress goes out on `archive://progress` and the final state on
  `archive://finished`; the interface follows both through React Query.
- Folder and rule cursors are independent. A completed folder runs a cheap
  newest-page pass that stops once a page is fully known; **Full scan** walks
  every page again. Cancel keeps the page in flight, and the next run resumes
  from it.
- Selected-message backups copy from the cache and then download attachments
  through `providers::mailbox`. Folder and rule crawls page the provider with
  `PageRequest.query`, which Gmail reads as `from:(…)` and Graph as
  `$search="from:…"`; Graph reports its 1,000-hit search cap instead of
  paginating forever.
- A rule records its own outcome (`last_run_at`, cumulative archived, last
  error) so Settings can explain a failed run.

**Export and verify**

- `archive/export.rs` streams every archived message, oldest first, into one
  `.mbox` through `<name>.part` + rename. Bodies are `multipart/alternative`
  (text + HTML), attachments are `multipart/mixed` and embedded, and missing
  files are reported in `X-MailFlow-Attachment-Missing` headers and the report.
- Verify runs `PRAGMA integrity_check`, checks every stored attachment at its
  relative path and size, and counts orphan files without deleting anything.

**Inbox and Settings**

- Settings gains Back up a folder, Sender rules, Export, a sticky progress
  panel with Cancel, and the attachment cap. The panel stays visible while
  another Settings section is open.
- The bulk toolbar has **Back up selected**; the reading pane has **Back up
  this message**; rows already archived show a small archive icon with the
  archive date.
- Deleting a selection that is not fully archived asks first and offers **Back
  up and delete**, **Delete anyway**, and **Cancel**. An unavailable archive
  never blocks a normal delete.

**Verification**

- `npx tsc --noEmit` clean, `npm run lint` 0 errors (8 known fast-refresh
  warnings), `npm test` 5 tests, `cargo test -j 1` 57 tests, and
  `cargo check` clean.

### 2026-11-29 — Account workspace, All accounts modal, backup plan

**Sidebar and accounts**

- The sidebar is now a mail workspace rather than a settings menu:
  **Workspace** holds **All accounts** (with the total count) and a collapsible
  **Your accounts** list capped at two rows, followed by **Mailboxes** and
  **Labels**. The active account is always one of the two, even when it would
  fall beyond the cap.
- **All accounts** is a workspace-sized modal (80% width, 65% height; max
  1100 × 760, minimum height 380) with a fixed header and footer and a
  scrolling card area. Its view menu offers **Details**, **Tiles**, and
  **Large icons**, persisted in `localStorage` as `mailflow.accounts-view`.
  Each card shows the provider, address, and status ("Needs reconnect",
  "N unread", or "Up to date"), and the current account carries a green check
  and a tinted border. At 700 px and below the modal becomes nearly full width
  (70vh) and the grids tighten.
- Switching an account closes the modal, selects Inbox, returns to "/", and
  invalidates that account's message queries, so a recently visited account
  refreshes instead of showing a stale cache.
- Manage accounts, Settings, and Add account are no longer sidebar rows: they
  live in the header's profile menu, the header's settings icon, the Accounts
  screen, and the modal's footer.
- Spacing polish: the sidebar uses 16 px padding, **All accounts** has a 6 px
  bottom margin, and the **Your accounts** heading uses `mt-3`.

**Backup and archive (planned)**

- Locked the design for a manual, local backup that survives provider deletion:
  a second SQLite file plus a sibling `attachments` folder, 50 MB per
  attachment, selected messages / whole folders / sender rules, and one
  `.mbox` export. There is no automatic backup and no in-app archive browser.
- The complete plan, archive schema, commands, job runner, and phase order are
  in `docs/backup1.md`. No archive code has been written yet.

**Verification**

- `npm run build` succeeds, `npm run lint` reports 0 errors (8 known
  fast-refresh warnings), `npm test` passes 5 tests, and `cargo test -j 1`
  passes 40 tests. No Rust or database-schema change was made for this entry.

### 2026-11-28 — Inbox types and the importance signal

- Gmail's **Inbox type** menu is now in the list toolbar (Inbox folder only):
  Default, Important first, Unread first, Starred first, Priority Inbox, and
  Multiple Inboxes. The first four only reorder the list; Priority Inbox draws
  three sections, and Multiple Inboxes adds a second starred pane.
- The choice lives in `localStorage` with the other preferences and applies to
  Inbox alone, so a label view or another folder keeps its plain newest-first
  order.
- `Mail.important` is new on both sides: Gmail's `IMPORTANT` label, Graph's
  `importance = high`. Schema v7 adds `messages.is_important`; existing rows
  default to 0 and are corrected by the next sync.
- `INBOX_TYPES` and `InboxType` live in `src/components/mail/inbox-types.ts`, not
  in `preferences.tsx`, so the preferences module keeps exporting only
  components and the fast-refresh warning count stays at eight.
- Repaired the half-finished state left by an interrupted session: the two
  mock-service rows built without `important` (the only TypeScript errors) and a
  Prettier break in `preferences.tsx`.
- Verification: `npx tsc --noEmit` clean, `npm run lint` 0 errors (8 known
  warnings), `npm test` 5 passed, `npm run build` succeeds, `cargo check` clean,
  `cargo test -j 1` 31 passed.

### 2026-11-28 — Cancellable sign-in

- `oauth::OAuthFlow` owns the single waiting flow and a cancel flag; the dialog
  raises it through the new `cancel_add_account` command, so closing the window
  (or pressing Cancel in the waiting panel) ends the wait immediately instead of
  leaving the app on "Waiting for Google…" until the timeout.
- Starting an attempt cancels the previous one, so a browser tab left open from
  an earlier try cannot point at a port that no longer listens — the usual cause
  of `ERR_CONNECTION_REFUSED` on the redirect.
- The wait is now 600 seconds (a fresh account often needs a password, a phone
  code, or a longer consent), and the timeout message is provider-neutral.
- Verification: `npx tsc --noEmit` clean, `npm run lint` 0 errors (8 known
  warnings), `npm test` 5 passed, `npm run build` succeeds, `cargo check` clean,
  `cargo test` 31 passed (2 new OAuth tests).

### 2026-11-28 — Build repair, Microsoft sign-in, attachments, reconnect UX

**Build**

- Repaired the 15 Rust errors left by an interrupted refactor:
  `sync::access_token` and `sync_account` no longer take a `ClientConfig` (the
  provider is chosen from `account.kind`), `providers/mailbox.rs` adapts the
  label/draft return types, and `providers/microsoft.rs` no longer moves a
  folder id before using it.
- `tauri.conf.json` bundles `microsoft-client*.json`; the new
  `src-tauri/microsoft-client.example.json` keeps that glob valid when no
  Microsoft app is configured yet, and `microsoft-client.json` is gitignored.

**Microsoft / Outlook**

- All four providers in the add-account dialog are selectable (Gmail, Outlook,
  Hotmail, Microsoft 365), with provider-aware icons, copy, placeholders, and
  waiting text.
- `Reconnect` uses the account's own `kind` instead of hardcoding Google.
- README, `AGENTS.md`, and `plan1.md` now describe the Graph adapter as shipped.

**Attachments**

- Incoming attachment metadata is cached per message (schema v6), listed in the
  reading pane with name/type/size, and saved through the native dialog — one
  file or all at once.

**Reconnect UX**

- New `src/hooks/use-reconnect.ts` owns the repair flow: a single account, or
  every flagged account one after another. The native flow owns one loopback
  listener and one browser window, so parallel sign-ins would collide.
- The inbox shows a banner with a direct **Reconnect** / **Reconnect all**
  button, and any failure appears inside that banner.
- The status bar turns the reconnect notice into a link to **Accounts** and
  shows an amber dot while an account is expired.
- **Accounts** shows a banner with **Reconnect all** when several accounts
  expired together, disables the buttons while a flow is running, and explains
  the seven-day Testing-mode limit only when a Google account is affected.

**Verification**

- `npx tsc --noEmit` clean, `npm run lint` 0 errors (8 known fast-refresh
  warnings), `npm test` 5 passed, `npm run build` succeeds,
  `cargo check` clean, `cargo test` 29 passed.

---

**Document purpose:** this is the implementation reference for MailFlow. It
describes the system as built, including its limits, so a future contributor
can extend it without re-discovering the design.
