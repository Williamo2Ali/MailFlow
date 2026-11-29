import {
  useState,
  type CSSProperties,
  type FormEvent,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
} from "react";
import { Link, useNavigate, useRouterState } from "@tanstack/react-router";
import { useQueryClient } from "@tanstack/react-query";
import {
  Search,
  Plus,
  Bell,
  Settings2,
  Check,
  ChevronDown,
  ChevronRight,
  Grid2x2,
  LayoutGrid,
  List,
  Inbox,
  Star,
  Send,
  FileText,
  Flame,
  Archive,
  ShieldAlert,
  Trash2,
  UsersRound,
  HardDrive,
  DatabaseBackup,
  CircleHelp,
  CheckCheck,
  Menu,
  PanelLeftClose,
  PanelLeftOpen,
  X,
  LogOut,
  UserRound,
  Mail,
  SlidersHorizontal,
  Pencil,
  Tag,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Toaster } from "@/components/ui/sonner";
import { Dialog, DialogContent, DialogTitle, DialogDescription } from "@/components/ui/dialog";
import {
  DropdownMenu,
  DropdownMenuTrigger,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
} from "@/components/ui/dropdown-menu";
import {
  useAccounts,
  useCreateLabel,
  useLabels,
  useMessages,
  useRenameLabel,
} from "@/hooks/use-mail-data";
import { useArchiveEvents, useArchiveMarks } from "@/hooks/use-archive";
import { isTauri } from "@/services";
import { providerBrand, type Account, type Label, type Mail as MailMessage } from "@/types/domain";
import { MailProvider, useMail } from "./mail-context";
import { IconButton, Avatar, MailFlowMark, ProviderIcon } from "./mail-primitives";
import { ComposeDialog } from "./compose-dialog";
import { AddAccountDialog } from "./add-account-dialog";
import { TitleBar } from "./titlebar";
import { PreferencesProvider, usePreferences, type AccountsView } from "./preferences";

/**
 * TanStack Router adds a bare `active` class to every link that matches the
 * current location. Every sidebar link points at "/", so all of them matched
 * and inherited the sidebar's own `.active` styling — the whole menu turned
 * green. Passing an empty class keeps the router's state without its class.
 */
const NO_ROUTE_ACTIVE = { className: "" };

/** The sidebar keeps two account rows; the rest wait behind All accounts. */
const SIDEBAR_ACCOUNT_LIMIT = 2;

/**
 * The rows the sidebar may show.
 *
 * When the list is longer than the limit, the active account replaces the last
 * row if it would otherwise be hidden, so the sidebar never claims an account
 * is selected while showing a different set of two.
 */
function sidebarAccounts(accounts: Account[], activeId: string): Account[] {
  if (accounts.length <= SIDEBAR_ACCOUNT_LIMIT) return accounts;

  const head = accounts.slice(0, SIDEBAR_ACCOUNT_LIMIT);
  if (head.some((item) => item.id === activeId)) return head;

  const active = accounts.find((item) => item.id === activeId);
  return active ? [...accounts.slice(0, SIDEBAR_ACCOUNT_LIMIT - 1), active] : head;
}

/** The layouts offered by the view menu in the All accounts modal. */
const ACCOUNT_VIEWS = [
  { value: "details", label: "Details", Icon: List },
  { value: "tiles", label: "Tiles", Icon: LayoutGrid },
  { value: "icons", label: "Large icons", Icon: Grid2x2 },
] as const satisfies readonly { value: AccountsView; label: string; Icon: typeof List }[];

export function MailShell({ children }: { children: ReactNode }) {
  return (
    <PreferencesProvider>
      <MailProvider>
        <Shell>{children}</Shell>
      </MailProvider>
    </PreferencesProvider>
  );
}

function Shell({ children }: { children: ReactNode }) {
  // One listener for the whole window: a backup started from Settings, the
  // inbox, or the reading pane reports its progress in the same place.
  useArchiveEvents();

  const {
    search,
    setSearch,
    folder,
    setFolder,
    account,
    setAccount,
    openCompose,
    sidebarOpen,
    setSidebarOpen,
    setAddAccountOpen,
  } = useMail();
  const path = useRouterState({ select: (state) => state.location.pathname });
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const {
    sidebarWidth,
    setSidebarWidth,
    sidebarCollapsed,
    setSidebarCollapsed,
    resetSidebar,
    accountsView,
    setAccountsView,
  } = usePreferences();
  const [notificationsOpen, setNotificationsOpen] = useState(false);
  const [accountsOpen, setAccountsOpen] = useState(false);
  const [labelsOpen, setLabelsOpen] = useState(false);
  const [accountsExpanded, setAccountsExpanded] = useState(true);
  const [resizing, setResizing] = useState(false);
  const [labelDialogOpen, setLabelDialogOpen] = useState(false);
  const [labelTarget, setLabelTarget] = useState<Label | null>(null);
  const [labelName, setLabelName] = useState("");
  const accounts = useAccounts();
  // A label is a view over cached mail, not a folder to refresh, so it shares
  // the inbox sync instead of asking the provider for a folder that cannot exist.
  const refreshFolder = folder.startsWith("label:") ? "inbox" : folder.toLowerCase();
  const messages = useMessages(account, refreshFolder);
  const labels = useLabels(account);
  const createLabel = useCreateLabel();
  const renameLabel = useRenameLabel();
  const unreadInbox = messages.filter((m) => m.unread && m.folder === "inbox");
  const unreadTotal = unreadInbox.length;
  // A short, scannable slice; the inbox itself holds the full list.
  const notifications = unreadInbox.slice(0, 6);
  const drafts = messages.filter((m) => m.folder === "drafts").length;
  const spam = messages.filter((m) => m.folder === "spam").length;
  const archivedCount = useArchiveMarks(account).data?.length ?? 0;
  const primary = accounts.find((a) => !a.id.startsWith("acc_")) ?? accounts[0];
  const pendingReconnect = accounts.filter((a) => a.needsReconnect).length;
  const sidebarRows = sidebarAccounts(accounts, account);
  const activeView = ACCOUNT_VIEWS.find((view) => view.value === accountsView) ?? ACCOUNT_VIEWS[0];
  const ViewIcon = activeView.Icon;
  const folders = [
    { name: "Inbox", Icon: Inbox, count: unreadTotal ? String(unreadTotal) : "" },
    { name: "Starred", Icon: Star, count: "" },
    { name: "Important", Icon: Flame, count: "" },
    { name: "Sent", Icon: Send, count: "" },
    { name: "Drafts", Icon: FileText, count: drafts ? String(drafts) : "" },
    { name: "Archive", Icon: Archive, count: "" },
    { name: "Spam", Icon: ShieldAlert, count: spam ? String(spam) : "" },
    { name: "Trash", Icon: Trash2, count: "" },
  ];
  function selectFolder(name: string) {
    setFolder(name);
    setSearch("");
    setSidebarOpen(false);
  }
  /**
   * Makes one account the workspace and syncs only that account.
   *
   * The invalidation matters when the account was visited recently: its cached
   * query is still fresh, so mounting it alone would not talk to the provider.
   * The prefix only matches this account, never the others.
   */
  function switchAccount(accountId: string) {
    if (accountId !== account) {
      void queryClient.invalidateQueries({ queryKey: ["messages", accountId] });
      void queryClient.invalidateQueries({ queryKey: ["messages-more", accountId] });
    }
    setAccount(accountId);
    selectFolder("Inbox");
    setAccountsOpen(false);
    if (path !== "/") void navigate({ to: "/" });
  }
  function openLabelDialog(target: Label | null = null) {
    setLabelTarget(target);
    setLabelName(target?.name ?? "");
    createLabel.reset();
    renameLabel.reset();
    setLabelDialogOpen(true);
  }
  async function submitLabel(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const name = labelName.trim();
    if (!name) return;

    try {
      if (labelTarget) {
        await renameLabel.mutateAsync({ labelId: labelTarget.id, name });
      } else {
        // A label belongs to one Gmail account, so it is created on the account
        // the workspace is showing.
        const owner = account || primary?.id;
        if (!owner) return;
        const created = await createLabel.mutateAsync({ accountId: owner, name });
        selectFolder(`label:${created.id}`);
      }
      setLabelDialogOpen(false);
    } catch {
      // Keep the dialog open; the mutation error is shown under the field.
    }
  }
  function selectLabel(labelId: string) {
    selectFolder(`label:${labelId}`);
    setLabelsOpen(false);
    if (path !== "/") void navigate({ to: "/" });
  }
  function editLabel(target: Label | null) {
    setLabelsOpen(false);
    openLabelDialog(target);
  }
  function openNotification(message: MailMessage) {
    setAccount(message.accountId);
    selectFolder("Inbox");
    setNotificationsOpen(false);
    if (path !== "/") void navigate({ to: "/" });
  }
  function beginResize(event: ReactPointerEvent<HTMLDivElement>) {
    if (event.button !== 0) return;
    event.preventDefault();

    const startX = event.clientX;
    const startWidth = sidebarWidth;
    setResizing(true);
    document.body.classList.add("resizing-sidebar");

    const move = (pointer: PointerEvent) => {
      const next = Math.min(420, Math.max(200, startWidth + pointer.clientX - startX));
      setSidebarWidth(next);
    };
    const stop = () => {
      setResizing(false);
      document.body.classList.remove("resizing-sidebar");
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", stop);
    };

    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", stop);
  }
  return (
    <div
      className={`app-frame${sidebarCollapsed ? " sidebar-hidden" : ""}${isTauri() ? " desktop" : ""}`}
      style={{ "--sidebar-width": `${sidebarWidth}px` } as CSSProperties}
    >
      <TitleBar />
      <header className="app-header">
        <IconButton
          label="Open navigation"
          className="mobile-menu"
          onClick={() => setSidebarOpen(true)}
        >
          <Menu />
        </IconButton>
        <IconButton
          label={sidebarCollapsed ? "Expand sidebar" : "Collapse sidebar"}
          className="sidebar-toggle"
          aria-pressed={!sidebarCollapsed}
          onClick={() => setSidebarCollapsed(!sidebarCollapsed)}
        >
          {sidebarCollapsed ? <PanelLeftOpen /> : <PanelLeftClose />}
        </IconButton>
        <Link
          to="/"
          className="brand"
          onClick={() => {
            selectFolder("Inbox");
          }}
        >
          <MailFlowMark />
          <span className="brand-name">MailFlow</span>
        </Link>
        <div className="header-search">
          <Search size={16} />
          <input
            aria-label="Search emails"
            placeholder="Search emails..."
            value={search}
            onChange={(e) => {
              setSearch(e.target.value);
              if (path !== "/") void navigate({ to: "/" });
            }}
          />
          {search && (
            <IconButton label="Clear search" className="h-5 w-5" onClick={() => setSearch("")}>
              <X size={12} />
            </IconButton>
          )}
          <SlidersHorizontal size={13} className="shrink-0" />
        </div>
        <div className="header-actions">
          <Button variant="mail" className="compose-button" onClick={() => openCompose()}>
            <Plus size={16} />
            <span>Compose</span>
          </Button>
          <div className="header-divider" />
          <IconButton
            label={unreadTotal ? `${unreadTotal} unread emails` : "Notifications"}
            className={`notification-button${unreadTotal ? " has-unread" : ""}`}
            onClick={() => setNotificationsOpen(true)}
          >
            <Bell />
          </IconButton>
          <Button
            variant="toolbar"
            size="icon"
            asChild
            className="icon-button settings-shortcut"
            title="Settings"
          >
            <Link to="/settings" aria-label="Settings">
              <Settings2 />
            </Link>
          </Button>
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button variant="ghost" className="profile-button" aria-label="Account menu">
                <Avatar name={initialsOf(primary?.name ?? "", primary?.email ?? "")} />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="action-menu">
              <DropdownMenuLabel className="text-xs">
                {primary?.name ?? "MailFlow"}
                <span className="block text-[10px] font-normal text-muted-foreground mt-1">
                  {primary?.email ?? "No account connected"}
                </span>
              </DropdownMenuLabel>
              <DropdownMenuSeparator />
              <DropdownMenuItem asChild>
                <Link to="/accounts">
                  <UsersRound />
                  Your accounts
                </Link>
              </DropdownMenuItem>
              <DropdownMenuItem asChild>
                <Link to="/settings">
                  <Settings2 />
                  Preferences
                </Link>
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </header>
      <div className="workspace">
        {sidebarOpen && (
          <div className="sidebar-shade" onClick={() => setSidebarOpen(false)} aria-hidden="true" />
        )}
        <aside
          className={`app-sidebar${sidebarOpen ? " open" : ""}${sidebarCollapsed ? " collapsed" : ""}`}
          aria-label="Mail navigation"
        >
          <IconButton
            label="Close navigation"
            className="mobile-close"
            onClick={() => setSidebarOpen(false)}
          >
            <X />
          </IconButton>
          <div className="section-heading">
            <span>Workspace</span>
            <ChevronDown size={11} />
          </div>
          <Button
            variant="navigation"
            className="sidebar-item all-accounts"
            title={sidebarCollapsed ? "All accounts" : undefined}
            onClick={() => setAccountsOpen(true)}
          >
            <UsersRound />
            <span className="sidebar-label">All accounts</span>
            {accounts.length > 0 && <span className="item-count">{accounts.length}</span>}
          </Button>
          <div className="section-heading mt-3 mb-2">
            <span>Your accounts</span>
            <IconButton
              label={accountsExpanded ? "Collapse accounts" : "Expand accounts"}
              className="h-4 w-4"
              onClick={() => setAccountsExpanded(!accountsExpanded)}
            >
              {accountsExpanded ? <ChevronDown /> : <ChevronRight />}
            </IconButton>
          </div>
          {accountsExpanded && (
            <div className="account-navigation">
              {sidebarRows.map((a) => (
                <Button
                  key={a.id}
                  variant="navigation"
                  asChild
                  className={`sidebar-item account-item${account === a.id && path === "/" ? " active" : ""}`}
                >
                  <Link
                    to="/"
                    title={sidebarCollapsed ? a.email : undefined}
                    activeProps={NO_ROUTE_ACTIVE}
                    onClick={() => switchAccount(a.id)}
                  >
                    <ProviderIcon provider={providerBrand(a)} />
                    <span className="sidebar-label">{a.email}</span>
                    {account === a.id ? (
                      <span className="active-dot" />
                    ) : (
                      <span className="item-count">{a.unread}</span>
                    )}
                  </Link>
                </Button>
              ))}
            </div>
          )}
          <hr className="sidebar-rule" />
          <div className="section-heading">
            <span>Mailboxes</span>
          </div>
          <nav className="folder-nav" aria-label="Mailboxes">
            {folders.map(({ name, Icon, count }) => (
              <Button
                key={name}
                variant="navigation"
                asChild
                className={`sidebar-item${folder === name && path === "/" && !search ? " active" : ""}`}
              >
                <Link
                  to="/"
                  title={sidebarCollapsed ? name : undefined}
                  activeProps={NO_ROUTE_ACTIVE}
                  onClick={() => selectFolder(name)}
                >
                  <Icon />
                  <span className="sidebar-label">{name}</span>
                  {count && <span className="item-count">{count}</span>}
                </Link>
              </Button>
            ))}
          </nav>
          <Button
            variant="navigation"
            asChild
            className={`sidebar-item archive-nav-item${path === "/archive" ? " active" : ""}`}
          >
            <Link
              to="/archive"
              title={sidebarCollapsed ? "Local archive" : undefined}
              activeProps={NO_ROUTE_ACTIVE}
              onClick={() => setSidebarOpen(false)}
            >
              <DatabaseBackup />
              <span className="sidebar-label">Local archive</span>
              {archivedCount > 0 && <span className="item-count">{archivedCount}</span>}
            </Link>
          </Button>
          <div className="labels-section">
            <div className="section-heading">
              <span>Labels</span>
              <IconButton
                label="Create label"
                className="h-4 w-4"
                onClick={() => openLabelDialog()}
              >
                <Plus size={12} />
              </IconButton>
            </div>
            {/* One entry point for every label: a rail of coloured dots is
                impossible to read, especially when the sidebar is collapsed. */}
            <Button
              variant="navigation"
              className={`sidebar-item${folder.startsWith("label:") && path === "/" ? " active" : ""}`}
              title={sidebarCollapsed ? "Labels" : undefined}
              onClick={() => setLabelsOpen(true)}
            >
              <Tag />
              <span className="sidebar-label">Labels</span>
              {labels.length > 0 && <span className="item-count">{labels.length}</span>}
            </Button>
          </div>
          <div className="sidebar-bottom">
            <div className="storage">
              <div className="storage-heading">
                <HardDrive size={12} />
                <span>Storage</span>
                <span>3.6 GB of 15 GB</span>
              </div>
              <div className="storage-track" />
              <p className="storage-caption">A little room for everything.</p>
            </div>
          </div>
        </aside>
        {!sidebarCollapsed && (
          <div
            className={`sidebar-resizer${resizing ? " dragging" : ""}`}
            role="separator"
            aria-orientation="vertical"
            aria-label="Resize sidebar"
            onPointerDown={beginResize}
            onDoubleClick={resetSidebar}
          />
        )}
        <main className="main-content">{children}</main>
      </div>
      <footer className="status-bar">
        <span>
          <span className={`status-dot${pendingReconnect > 0 ? " warn" : ""}`} />
          {pendingReconnect > 0 ? (
            <Link to="/accounts" className="status-link">
              {pendingReconnect === 1
                ? "One account needs to be reconnected"
                : `${pendingReconnect} accounts need to be reconnected`}
            </Link>
          ) : (
            "All accounts up to date"
          )}
          <span className="mx-1">·</span>Last synced just now
        </span>
        <span>
          <CheckCheck size={11} />A little more focus. A little less noise.
          <span className="mx-2">·</span>MailFlow
        </span>
      </footer>
      <ComposeDialog />
      <AddAccountDialog />
      <Toaster position="bottom-right" />
      <Dialog open={notificationsOpen} onOpenChange={setNotificationsOpen}>
        <DialogContent>
          <DialogTitle>Notifications</DialogTitle>
          <DialogDescription>
            {notifications.length
              ? `${unreadTotal} unread message${unreadTotal === 1 ? "" : "s"} in your inbox.`
              : "You’re up to date."}
          </DialogDescription>
          <div className="notice-list">
            {notifications.map((message) => (
              <button
                key={message.id}
                type="button"
                className="notice-row"
                onClick={() => openNotification(message)}
              >
                <Avatar
                  name={message.initials}
                  {...(message.avatar ? { src: message.avatar } : {})}
                  {...(message.tone ? { tone: message.tone } : {})}
                />
                <span className="notice-copy">
                  <strong>{message.sender}</strong>
                  <span className="notice-subject">{message.subject}</span>
                  <span className="notice-time">{message.time}</span>
                </span>
              </button>
            ))}
            {notifications.length === 0 && (
              <p className="notice-empty">No new messages. Enjoy the quiet.</p>
            )}
          </div>
          {notifications.length > 0 && (
            <Button
              variant="mail"
              onClick={() => {
                selectFolder("Inbox");
                setNotificationsOpen(false);
                if (path !== "/") void navigate({ to: "/" });
              }}
            >
              <Inbox size={13} />
              Open inbox
            </Button>
          )}
        </DialogContent>
      </Dialog>
      <Dialog open={accountsOpen} onOpenChange={setAccountsOpen}>
        <DialogContent className="accounts-switcher">
          <div className="accounts-switcher-head">
            <div className="accounts-switcher-titles">
              <DialogTitle>All accounts</DialogTitle>
              <DialogDescription>
                {accounts.length === 0
                  ? "No account is connected yet."
                  : `${accounts.length} account${accounts.length === 1 ? "" : "s"}. Switching syncs only the account you pick.`}
              </DialogDescription>
            </div>
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <Button
                  variant="outline"
                  size="sm"
                  className="accounts-view-trigger"
                  title="Change view"
                >
                  <ViewIcon size={13} />
                  <span>{activeView.label}</span>
                  <ChevronDown size={12} />
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end" className="action-menu">
                {ACCOUNT_VIEWS.map(({ value, label, Icon }) => (
                  <DropdownMenuItem key={value} onClick={() => setAccountsView(value)}>
                    {accountsView === value ? <Check /> : <span className="w-4" />}
                    <Icon />
                    {label}
                  </DropdownMenuItem>
                ))}
              </DropdownMenuContent>
            </DropdownMenu>
          </div>
          <div className={`account-switch-list ${accountsView}`}>
            {accounts.map((a) => (
              <button
                key={a.id}
                type="button"
                className={`account-switch${a.id === account ? " current" : ""}`}
                onClick={() => switchAccount(a.id)}
              >
                <span className="account-switch-icon">
                  <ProviderIcon provider={providerBrand(a)} />
                </span>
                <span className="account-switch-copy">
                  <strong>{a.email}</strong>
                  <span>
                    {a.needsReconnect
                      ? "Needs reconnect"
                      : a.unread > 0
                        ? `${a.unread} unread`
                        : "Up to date"}
                  </span>
                </span>
                {a.id === account && <Check size={14} className="account-switch-check" />}
              </button>
            ))}
          </div>
          <div className="account-switch-actions">
            <Button
              variant="outline"
              onClick={() => {
                setAccountsOpen(false);
                setAddAccountOpen(true);
              }}
            >
              <Plus size={13} />
              Add account
            </Button>
            <Button variant="mail" onClick={() => setAccountsOpen(false)}>
              Close
            </Button>
          </div>
        </DialogContent>
      </Dialog>
      <Dialog open={labelsOpen} onOpenChange={setLabelsOpen}>
        <DialogContent>
          <DialogTitle>Labels</DialogTitle>
          <DialogDescription>
            Pick a label to see its messages. Labels live in Gmail, so they follow you to every
            device.
          </DialogDescription>
          <div className="label-list">
            {labels.length === 0 ? (
              <p className="labels-empty">No labels yet. Create one to group messages.</p>
            ) : (
              labels.map((label) => (
                <div
                  key={label.id}
                  className={`label-list-row${folder === `label:${label.id}` && path === "/" ? " active" : ""}`}
                >
                  <button
                    type="button"
                    className="label-list-pick"
                    onClick={() => selectLabel(label.id)}
                  >
                    <span
                      className="label-dot"
                      style={label.color ? { background: label.color } : undefined}
                    />
                    <span className="label-list-name">{label.name}</span>
                    <span className="item-count">{label.count}</span>
                  </button>
                  <IconButton label={`Rename ${label.name}`} onClick={() => editLabel(label)}>
                    <Pencil size={11} />
                  </IconButton>
                </div>
              ))
            )}
          </div>
          <div className="label-list-actions">
            <Button variant="mail" onClick={() => editLabel(null)}>
              <Plus size={13} />
              New label
            </Button>
          </div>
        </DialogContent>
      </Dialog>
      <Dialog open={labelDialogOpen} onOpenChange={setLabelDialogOpen}>
        <DialogContent>
          <DialogTitle>{labelTarget ? "Rename label" : "New label"}</DialogTitle>
          <DialogDescription>
            {labelTarget
              ? "The new name is saved in Gmail as well."
              : "Labels live in Gmail, so your groups follow you to every device."}
          </DialogDescription>
          <form className="label-form" onSubmit={(event) => void submitLabel(event)}>
            <Input
              autoFocus
              value={labelName}
              maxLength={60}
              placeholder="Label name, e.g. Jobs"
              aria-label="Label name"
              onChange={(event) => setLabelName(event.target.value)}
            />
            {(createLabel.error ?? renameLabel.error) && (
              <p className="form-error" role="alert">
                {String(createLabel.error ?? renameLabel.error)}
              </p>
            )}
            <div className="label-form-actions">
              <Button type="button" variant="outline" onClick={() => setLabelDialogOpen(false)}>
                Cancel
              </Button>
              <Button
                type="submit"
                variant="mail"
                disabled={!labelName.trim() || createLabel.isPending || renameLabel.isPending}
              >
                {labelTarget ? "Rename" : "Create"}
              </Button>
            </div>
          </form>
        </DialogContent>
      </Dialog>
    </div>
  );
}

function initialsOf(name: string, email: string): string {
  const words = name.split(/\s+/).filter(Boolean);
  const first = words[0]?.[0] ?? "";
  const second = words[1]?.[0] ?? "";

  if (words.length >= 2) return (first + second).toUpperCase();
  if (words.length === 1) return words[0]?.slice(0, 2).toUpperCase() || first.toUpperCase();
  return email.slice(0, 2).toUpperCase() || "MF";
}
