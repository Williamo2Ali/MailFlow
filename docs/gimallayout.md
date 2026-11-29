# MailFlow — Gmail-style single-column reading layout

> **Status:** implemented (2026-11-29).
> **Scope:** an optional one-column reading mode that looks like Gmail's default
> mailbox, while keeping today's two-pane split view as the default.
> **Companion documents:** `README.md` (product reference), `AGENTS.md`
> (engineering rules), and `docs/backup1.md` (the archive design). This file is
> the source of truth for the layout change; `README.md` describes the feature as
> shipped only after it is built.

The current workspace has three vertical regions: the sidebar, the message list,
and the reading pane. Gmail's default mailbox has two: the sidebar and one
content column in which the list is replaced by the message when a message is
opened. This plan adds that second presentation as a saved preference, without
removing or downgrading the current split view.

Google's extra mailbox commands (Snooze, Categories, Promotions tabs, the right
side rail, and so on) are explicitly **not** part of this work.

---

## 1. Locked decisions

These were chosen in the planning conversation and are not open for
reinterpretation during implementation.

| Area                    | Decision                                                      | Consequence                                                                 |
| ----------------------- | ------------------------------------------------------------- | --------------------------------------------------------------------------- |
| Number of modes         | **Two**: `split` (current) and `single` (Gmail style)         | No third "hybrid" mode                                                     |
| Default                 | **`split`**                                                   | Existing installations and new installs keep today's layout                 |
| Where the choice lives  | `src/components/mail/preferences.tsx`, persisted in `localStorage` | Survives restarts like the sidebar width, text sizes, and inbox type   |
| Setting location        | **Settings → Appearance → Layout**                            | No new Settings section; reuses the existing `Setting` row and select style |
| Single-mode navigation  | Opening a message **replaces** the list in the same column     | The toolbar's **Close message** `X` returns to the list; the list is not a drawer |
| Single-mode header      | **Two compact rows** instead of three                         | Tabs move beside the title; the account line is hidden; split keeps three rows |
| List width in single    | **Full content width**                                        | The list stops being a fixed 388 px rail when no message is open            |
| Small screens           | **Always single**, regardless of the preference               | The existing ≤900 px behaviour stays authoritative                          |
| Full-screen reading     | Control stays **split-only**                                  | Single mode already fills the content column; the overlay still survives a switch |
| Provider / backend      | **No Rust changes**                                           | Pure presentation state; no new command, DTO, or SQLite column              |
| Google extras           | **Out of scope**                                              | No Snooze, Categories, Promotions, or right-hand rail                       |

---

## 2. Current state

- `src/components/mail/mail-shell.tsx` renders the persistent sidebar and the
  routed content inside `MailShell`.
- `src/components/mail/inbox.tsx` renders `.inbox-layout` as a flex row:
  - `.email-list-panel` (fixed 388 px, minimum 330 px) with the heading,
    toolbar, tabs, filters, and rows;
  - `.reading-panel` (flex: 1) when a message is selected.
- A selected message is `selectedId`, resolved with
  `visible.find((m) => m.id === selectedId)`. Selecting a row calls
  `selectMessage`, which sets `selectedId` and `mobileReading`.
- At `max-width: 900px`, `styles.css` already collapses the workspace to one
  pane: `.reading-panel { display: none }`, then `.mobile-reading` shows the
  reading pane and hides the list. `ReadingPane` already renders a
  `.mobile-back` control that is hidden above 900 px.
- `ReadingPane` keeps its own toolbar (archive, delete, read, label, copy, save,
  print, backup), subject-line star/important toggles, full-screen mode, and
  Next/Previous. All of these must keep working in single mode.

---

## 3. User experience

### 3.1 Split (default, unchanged)

Sidebar · list · reading pane, exactly as today. Selecting a row opens it beside
the list. The close `X` and full-screen controls stay available.

### 3.2 Single (Gmail style)

Sidebar · one content column.

- With no message open, the list fills the content width.
- The list header is two rows: the folder title and count share the first row
  with the **All mail / Unread** tabs, and the account line is hidden (the
  sidebar marks the active account). The second row keeps select-all, refresh,
  Inbox type, Filter, and Sort.
- Selecting a row hides the list and shows the message in the same column.
- The reading toolbar keeps its **Close message** `X`; the duplicate back arrow
  and the expand control are hidden.
- Closing (or `Escape`) clears only the selection, so the list returns to the
  same folder (Inbox, Sent, a label view, and so on), account, search, and
  filters.
- Next/Previous move within the message view and keep it open.
- Replying, forwarding, labels, star/important, archive/spam/trash, save, print,
  and backup behave exactly as in split mode.
- Changing folder, account, search, or filter while a message is open returns to
  the list, because `selected` is resolved from the currently visible rows.

### 3.3 Switching

The choice is read once at start and updated immediately when changed in
Settings. Switching while a message is open:

- `split → single`: the message stays open and fills the column.
- `single → split`: the list and the message appear side by side again.

At 900 px and below both choices render the one-pane mobile layout that already
exists.

---

## 4. Implementation

### 4.1 `src/components/mail/preferences.tsx`

Add a second small preference beside the existing ones:

```ts
/** How the inbox divides the list and the open message. */
export type ReadingLayout = "split" | "single";
const READING_LAYOUTS: ReadingLayout[] = ["split", "single"];
```

- New key: `readingLayout: "mailflow.reading-layout"`.
- New validator `readReadingLayout(key, fallback)` that ignores unknown stored
  values, like `readInboxType` and `readAccountsView`.
- Context additions: `readingLayout` and `setReadingLayout`.
- Default `"split"`.
- Persist in a `useEffect` with `remember(KEYS.readingLayout, readingLayout)`.
- No Rust, no `localStorage` migration, no cross-window sync.

### 4.2 `src/routes/settings.tsx`

Inside **Appearance → Layout**, add one `Setting`:

- Title: **Reading layout**.
- Description: "Show the message beside the list, or let it replace the list
  like Gmail."
- Control: the existing `setting-select` with two options:
  - `split` → "Two panes — list beside the message"
  - `single` → "One pane — message replaces the list"
- Bind `value={readingLayout}` and
  `onChange={(e) => setReadingLayout(e.target.value as ReadingLayout)}`.

### 4.3 `src/components/mail/inbox.tsx`

1. Read `readingLayout` from `usePreferences()` and derive:

   ```ts
   const singlePane = readingLayout === "single";
   ```

2. Add the mode class to the root:

   ```tsx
   <div
     className={`inbox-layout${mobileReading ? " mobile-reading" : ""}${
       singlePane ? " single-pane" : ""
     }${singlePane && selected ? " reading-open" : ""}`}
   >
   ```

   `single-pane` is separate from `mobile-reading` on purpose: `mobileReading`
   is already `true` on desktop whenever a message is open, so reusing it would
   hide the list in split mode.

3. Build the tabs once and place them according to the mode:

   ```tsx
   const tabs = (
     <div className="mail-tabs" role="tablist" aria-label="Email status">
       ...
     </div>
   );
   ```

   - `single`: `{singlePane && <div className="heading-tabs">{tabs}</div>}`
     inside `.inbox-heading`.
   - `split`: `{!singlePane && tabs}` where the standalone tabs row was.

   One element, two positions, so the two modes never duplicate markup.

5. Give `close` and `back` one shared `closeMessage` callback that clears the
   selection. Previously `back` only set `mobileReading` to false, which is
   enough on mobile but left the message open in single mode:

   ```ts
   const closeMessage = useCallback(() => {
     setSelectedId(null);
     setMobileReading(false);
     setReadingFullscreen(false);
   }, []);
   ```

   `close={closeMessage}` and `back={closeMessage}` keep the two controls from
   drifting apart. Because only `selectedId` changes, the list returns to the
   same folder, account, search, and filters.

6. When `singlePane` and a message is open, `Escape` returns to the list unless a
   dialog, menu, or listbox is open, or a full-screen message already consumed
   it. The handler calls the same `closeMessage`.

7. Leave `selectedId`, `visible`, Next/Previous, and every message action
   untouched. In single mode they already operate on the same state.

### 4.4 `src/styles.css`

Add one block near `.inbox-layout` (outside the media queries), so the single
mode works at every width:

```css
/* Gmail-style one-column reading: the list fills the content area and gives way
   to the message when one is open. The ≤900 px rules stay independent. */
.inbox-layout.single-pane .email-list-panel {
  width: 100%;
  min-width: 0;
  border-right: 0;
}
.inbox-layout.single-pane.reading-open .email-list-panel {
  display: none;
}
.inbox-layout.single-pane .reading-panel {
  width: 100%;
}
.inbox-layout.single-pane .mobile-back {
  display: none;
}
/* One exit control in the single column: the toolbar's close X returns to the
   list of the folder, account, and filters the message was opened from. */
.inbox-layout.single-pane .reading-panel:not(.fullscreen) .reading-close {
  display: flex;
}
.inbox-layout.single-pane .reading-panel:not(.fullscreen) .reading-expand {
  display: none;
}
/* One-column reading: the list header drops the account line and carries the
   tabs beside the title, so the list starts two compact rows lower. */
.inbox-layout.single-pane .inbox-heading {
  height: 60px;
  padding: 0 22px;
  align-items: center;
}
.inbox-layout.single-pane .inbox-heading p {
  display: none;
}
.inbox-layout.single-pane .heading-tabs {
  display: flex;
  align-items: center;
  align-self: stretch;
  margin-left: auto;
  padding-left: 16px;
  min-width: 0;
}
.inbox-layout.single-pane .heading-tabs .mail-tabs {
  height: 100%;
  padding: 0;
  border-bottom: 0;
  gap: 18px;
}
```

Notes:

- The `.mobile-back` arrow is hidden; the single column uses the toolbar's close
  `X`, so the reading pane never shows two exit controls.
- `.reading-close` is shown with a higher-specificity rule than the ≤900 px
  block, so the `X` stays available on small screens too.
- Hiding `.reading-expand` avoids a redundant full-screen control in a mode that
  already uses the whole column.
- The header rules shrink `.inbox-heading` to 60 px and hide its account line;
  the tabs sit inside `.heading-tabs` with `height: 100%`, so the active-tab
  underline lands on the boundary above the tools row. Total header height drops
  from 187 px (92 + 48 + 47) to 108 px (60 + 48).
- `.reading-panel.fullscreen` is `position: fixed` with `z-index: 48`, so the
  overlay is unaffected by the new flex widths.
- The existing ≤900 px block remains unchanged. It already uses
  `.mobile-reading` and will continue to win on small screens.

### 4.5 Documentation

- `README.md`
  - Add the layout choice to the Settings/Appearance description.
  - Describe single mode under the inbox section.
  - Add a change-log entry.
- `AGENTS.md`
  - Note that `readingLayout` is a `preferences.tsx` value persisted in
    `localStorage`, default `split`.
  - Note that `single` generalises the ≤900 px one-pane behaviour to every
    width, and that `single-pane` must stay separate from `mobile-reading`.
  - Note that `single` uses a two-row list header with the tabs inside
    `.heading-tabs`.

---

## 5. Edge cases

| Case                                                   | Expected result                                                                 |
| ------------------------------------------------------ | ------------------------------------------------------------------------------- |
| Single mode, no message open                           | List fills the content column; two-row header; no empty reading pane            |
| Single mode, message open                              | List hidden, message full width, the `X` returns to the list                    |
| Single mode, tabs                                      | **All mail / Unread** sit beside the title and still filter the list             |
| Split mode                                             | Three-row header unchanged (title, tools, tabs)                                  |
| Selection mode / bulk actions                          | Checkboxes and bulk toolbar work in the list; after the action the list stays     |
| Search, filter, sort, tab change while reading         | The list returns because the selected row is no longer in `visible`              |
| Folder or account switch while reading                 | The list returns; no stale message from another folder/account                    |
| Next/Previous                                          | Stay inside the message view; position counter updates                           |
| Draft opened from the list                             | Edit/Discard still replace the reply actions; the `X` returns to the list         |
| Full screen active, then switch to single              | Overlay stays usable; exiting returns to the single-column message                |
| Resize to ≤900 px in either mode                       | Existing one-pane mobile layout applies; the `X` is visible                      |
| Unknown stored layout value                            | Falls back to `split`                                                            |
| Compose dialog, link confirmation, toasts              | Unaffected; they are overlays outside `.inbox-layout`                             |

---

## 6. Verification

No Rust change is expected. Run:

- `npm run typecheck`
- `npm run lint` (baseline: 0 errors, 8 known fast-refresh warnings)
- `npm test` (5 tests)
- `npm run build`
- `cargo check --manifest-path src-tauri/Cargo.toml` only as a guard that no
  accidental native change was made.

Manual checks in `npm run tauri dev`:

1. Default launch still shows the split view.
2. Settings → Appearance → Layout switches to one pane and back.
3. Restart the app: the choice is remembered.
4. In single mode, open a message, close it with the `X` and with `Escape`,
   then use Next/Previous, reply, star, and important.
5. In single mode the list header is two rows: the tabs beside the title filter
   the list, and split mode still shows three rows.
6. Shrink the window below 900 px in both modes.

---

## 7. Decisions taken after review

1. **No quick toolbar toggle.** The reading layout is changed only in
   Settings → Appearance → Layout, as requested.
2. **Escape returns to the list** in single mode. A full-screen message still
   consumes Escape first, and an open dialog, menu, or listbox keeps it.
3. **The toolbar's close `X` is the exit**, and it clears the selection instead
   of leaving the row highlighted. Closing returns to the same folder the
   message was opened from (Inbox, Sent, a label view, and so on), not to a
   fixed Inbox.
