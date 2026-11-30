import { useState, type ReactNode } from "react";
import { createFileRoute, Link } from "@tanstack/react-router";
import {
  Archive,
  Bell,
  BookOpen,
  Check,
  ChevronRight,
  CircleHelp,
  Download,
  ExternalLink,
  FolderOpen,
  Globe,
  Minus,
  Palette,
  Play,
  Plus,
  Settings2,
  ShieldCheck,
  Trash2,
  TriangleAlert,
  UsersRound,
  X,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { useArchiveActions, useArchiveRules, useArchiveStatus } from "@/hooks/use-archive";
import {
  useAccounts,
  useBrowsers,
  useNotificationSettings,
  usePickBrowser,
  useSetNotificationSettings,
  useTestNotification,
} from "@/hooks/use-mail-data";
import {
  providerBrand,
  type ArchiveMoveMode,
  type ArchiveRule,
  type NotificationScope,
  type NotificationSettings,
} from "@/types/domain";
import { MailFlowMark, ProviderIcon } from "@/components/mail/mail-primitives";
import {
  MAIL_SCALE_MAX,
  MAIL_SCALE_MIN,
  UI_SCALE_MAX,
  UI_SCALE_MIN,
  usePreferences,
  type ReadingLayout,
} from "@/components/mail/preferences";

export const Route = createFileRoute("/settings")({
  head: () => ({
    meta: [
      { title: "Settings · MailFlow" },
      {
        name: "description",
        content:
          "A workspace that feels like yours. Personalize MailFlow’s appearance, notifications, and reading preferences.",
      },
      { property: "og:title", content: "Settings · MailFlow" },
      { property: "og:description", content: "Make a little space for the way you work." },
      { property: "og:type", content: "website" },
      { name: "twitter:card", content: "summary_large_image" },
    ],
  }),
  component: SettingsPage,
});

const sections = [
  { name: "General", Icon: Settings2 },
  { name: "Appearance", Icon: Palette },
  { name: "Accounts", Icon: UsersRound },
  { name: "Notifications", Icon: Bell },
  { name: "Reading", Icon: BookOpen },
  { name: "Links", Icon: ExternalLink },
  { name: "Backup", Icon: Archive },
  { name: "Security", Icon: ShieldCheck },
  { name: "About", Icon: CircleHelp },
];

function SettingsPage() {
  const [section, setSection] = useState("General");
  return (
    <div className="screen-page">
      <div className="page-heading">
        <div>
          <h1>Settings</h1>
          <p>Make a little space for the way you work.</p>
        </div>
      </div>
      <ArchiveProgressPanel />
      <div className="settings-layout">
        <nav className="settings-nav" aria-label="Settings sections">
          {sections.map(({ name, Icon }) => (
            <Button
              variant="navigation"
              key={name}
              className={section === name ? "active" : ""}
              onClick={() => setSection(name)}
            >
              <Icon />
              {name}
            </Button>
          ))}
        </nav>
        <div className="settings-content" key={section}>
          <SettingsSection section={section} />
        </div>
      </div>
    </div>
  );
}

function Setting({
  title,
  description,
  children,
}: {
  title: string;
  description: string;
  children: ReactNode;
}) {
  return (
    <div className="setting-row">
      <div>
        <h3>{title}</h3>
        <p>{description}</p>
      </div>
      {children}
    </div>
  );
}
/** One option in a settings `<select>`: plain text, or a value with its label. */
type SettingOption = string | { value: string; label: string };

function SettingSelect({
  label,
  options,
  value,
  onChange,
  disabled,
}: {
  label: string;
  options: SettingOption[];
  /** Controlled only when both `value` and `onChange` are given. */
  value?: string;
  onChange?: (value: string) => void;
  disabled?: boolean;
}) {
  const normalized = options.map((option) =>
    typeof option === "string" ? { value: option, label: option } : option,
  );

  return (
    <select
      className="setting-select"
      aria-label={label}
      {...(value === undefined ? {} : { value })}
      onChange={onChange ? (event) => onChange(event.target.value) : undefined}
      disabled={disabled}
    >
      {normalized.map((option) => (
        <option key={option.value} value={option.value}>
          {option.label}
        </option>
      ))}
    </select>
  );
}

/** A −/+ control for a percentage-based text size. */
function ScaleStepper({
  label,
  value,
  min,
  max,
  onChange,
  onReset,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  onChange: (value: number) => void;
  onReset: () => void;
}) {
  const step = 0.05;
  const round = (next: number) => Math.round(next * 100) / 100;

  return (
    <div className="scale-stepper" role="group" aria-label={label}>
      <Button
        variant="outline"
        className="scale-button"
        aria-label={`Decrease ${label}`}
        disabled={value <= min}
        onClick={() => onChange(round(Math.max(min, value - step)))}
      >
        <Minus />
      </Button>
      <span className="scale-value">{Math.round(value * 100)}%</span>
      <Button
        variant="outline"
        className="scale-button"
        aria-label={`Increase ${label}`}
        disabled={value >= max}
        onClick={() => onChange(round(Math.min(max, value + step)))}
      >
        <Plus />
      </Button>
      <Button variant="link" className="scale-reset" onClick={onReset}>
        Reset
      </Button>
    </div>
  );
}

function SettingsSection({ section }: { section: string }) {
  const accounts = useAccounts();
  const {
    uiScale,
    setUiScale,
    mailScale,
    setMailScale,
    readingLayout,
    setReadingLayout,
    linkBrowser,
    setLinkBrowser,
    confirmLinkOpen,
    setConfirmLinkOpen,
  } = usePreferences();
  const browsers = useBrowsers();
  const pickBrowser = usePickBrowser();
  const notificationSettings = useNotificationSettings();
  const saveNotifications = useSetNotificationSettings();
  const testNotification = useTestNotification();
  const [density, setDensity] = useState("Comfortable");
  const [browserError, setBrowserError] = useState("");
  const installedBrowsers = browsers.data ?? [];
  // A browser chosen through the file picker is not in the detected list, so it
  // is offered as an extra option until the person changes it.
  const customBrowser =
    linkBrowser && !installedBrowsers.some((item) => item.path === linkBrowser) ? linkBrowser : "";

  async function chooseLinkBrowser() {
    setBrowserError("");

    try {
      const path = await pickBrowser.mutateAsync();
      if (!path) return;
      setLinkBrowser(path);
    } catch (cause) {
      setBrowserError(cause instanceof Error ? cause.message : String(cause));
    }
  }
  // Rust owns these values, so the switches mirror the database instead of
  // local state. While the first read or a save is in flight they are disabled,
  // which also keeps two quick clicks from overwriting each other.
  const notificationValues: NotificationSettings = notificationSettings.data ?? {
    desktop: true,
    preview: true,
    scope: "inbox_spam",
    background: true,
  };
  const notificationBusy = notificationSettings.isLoading || saveNotifications.isPending;
  function saveNotification(patch: Partial<NotificationSettings>) {
    saveNotifications.mutate({ ...notificationValues, ...patch });
  }
  if (section === "General")
    return (
      <>
        <section className="settings-section">
          <h2>General</h2>
          <p>The everyday details, just the way you like them.</p>
          <Setting title="Language" description="Your preferred language across MailFlow.">
            <SettingSelect
              label="Language"
              options={["English (US)", "English (UK)", "Français", "Español"]}
            />
          </Setting>
          <Setting title="Default account" description="The starting point for a new conversation.">
            <SettingSelect label="Default account" options={accounts.map((a) => a.email)} />
          </Setting>
          <Setting title="Start MailFlow on login" description="A calm start to your working day.">
            <Switch defaultChecked aria-label="Start MailFlow on login" />
          </Setting>
          <Setting title="Default mail application" description="Open email links with MailFlow.">
            <Switch defaultChecked aria-label="Default mail application" />
          </Setting>
        </section>
        <section className="settings-section">
          <h2>Dates & time</h2>
          <p>Keep everything in your rhythm.</p>
          <Setting title="Time zone" description="Used for message times and scheduled emails.">
            <SettingSelect
              label="Time zone"
              options={["Singapore (GMT+8)", "London (GMT+0)", "New York (GMT-5)"]}
            />
          </Setting>
          <Setting title="Time format" description="A familiar way to read your day.">
            <SettingSelect label="Time format" options={["12-hour", "24-hour"]} />
          </Setting>
          <Setting title="First day of the week" description="Start your week on your terms.">
            <SettingSelect
              label="First day of the week"
              options={["Monday", "Sunday", "Saturday"]}
            />
          </Setting>
        </section>
      </>
    );
  if (section === "Appearance")
    return (
      <>
        <section className="settings-section">
          <h2>Appearance</h2>
          <p>A workspace that feels like yours.</p>
          <h3 className="text-xs font-medium mt-7">Theme</h3>
          <div className="theme-options">
            <Button variant="ghost" className="theme-option selected" aria-pressed="true">
              <span className="theme-preview" />
              Light<span className="sr-only">Selected</span>
            </Button>
            <Button variant="ghost" className="theme-option" disabled>
              <span className="theme-preview dark-preview" />
              Dark
            </Button>
            <Button variant="ghost" className="theme-option" disabled>
              <span className="theme-preview system-preview" />
              System
            </Button>
          </div>
        </section>
        <section className="settings-section">
          <h2>Layout</h2>
          <Setting
            title="Message density"
            description="A little more detail, or a little more room."
          >
            <select
              className="setting-select"
              aria-label="Message density"
              value={density}
              onChange={(e) => setDensity(e.target.value)}
            >
              <option>Comfortable</option>
              <option>Compact</option>
            </select>
          </Setting>
          <Setting
            title="Reading layout"
            description="Show the message beside the list, or let it replace the list like Gmail."
          >
            <select
              className="setting-select"
              aria-label="Reading layout"
              value={readingLayout}
              onChange={(e) => setReadingLayout(e.target.value as ReadingLayout)}
            >
              <option value="split">Two panes — list beside the message</option>
              <option value="single">One pane — message replaces the list</option>
            </select>
          </Setting>
          <Setting
            title="Show sender avatars"
            description="A familiar face beside each conversation."
          >
            <Switch defaultChecked aria-label="Show sender avatars" />
          </Setting>
          <Setting title="Show message previews" description="A glimpse of what’s inside.">
            <Switch defaultChecked aria-label="Show message previews" />
          </Setting>
          <Setting
            title="App text size"
            description="Scales the whole interface: menus, lists, and labels."
          >
            <ScaleStepper
              label="App text size"
              value={uiScale}
              min={UI_SCALE_MIN}
              max={UI_SCALE_MAX}
              onChange={setUiScale}
              onReset={() => setUiScale(1)}
            />
          </Setting>
        </section>
      </>
    );
  if (section === "Accounts")
    return (
      <section className="settings-section">
        <h2>Accounts</h2>
        <p>All your inboxes, thoughtfully together.</p>
        {accounts.map((a) => (
          <div className="settings-account-link" key={a.id}>
            <ProviderIcon provider={providerBrand(a)} />
            <div>
              <h3>{a.email}</h3>
              <p>{a.name} · Connected</p>
            </div>
            <span className="status-dot" />
          </div>
        ))}
        <Button variant="outline" asChild className="mt-6 text-xs">
          <Link to="/accounts">
            <UsersRound size={13} />
            Manage accounts
            <ChevronRight size={13} />
          </Link>
        </Button>
      </section>
    );
  if (section === "Notifications")
    return (
      <section className="settings-section">
        <h2>Notifications</h2>
        <p>Windows delivers these; MailFlow decides when they are worth your attention.</p>
        <Setting
          title="Desktop notifications"
          description="A Windows notification when new mail lands in Inbox or Spam."
        >
          <Switch
            checked={notificationValues.desktop}
            onCheckedChange={(checked) => saveNotification({ desktop: checked })}
            disabled={notificationBusy}
            aria-label="Desktop notifications"
          />
        </Setting>
        <Setting
          title="Show message previews"
          description="Include the sender and subject in the notification."
        >
          <Switch
            checked={notificationValues.preview}
            onCheckedChange={(checked) => saveNotification({ preview: checked })}
            disabled={notificationBusy}
            aria-label="Notification previews"
          />
        </Setting>
        <Setting
          title="Notify me about"
          description="Choose which folders may raise a notification."
        >
          <SettingSelect
            label="Notify me about"
            value={notificationValues.scope}
            onChange={(value) => saveNotification({ scope: value as NotificationScope })}
            disabled={notificationBusy}
            options={[
              { value: "inbox_spam", label: "Inbox and Spam" },
              { value: "inbox", label: "Inbox only" },
              { value: "spam", label: "Spam only" },
            ]}
          />
        </Setting>
        <Setting
          title="Check for new mail in the background"
          description="Refresh Inbox and Spam every five minutes while MailFlow is open, so notifications can arrive when you are not clicking. Needs desktop notifications on."
        >
          <Switch
            checked={notificationValues.background}
            onCheckedChange={(checked) => saveNotification({ background: checked })}
            disabled={notificationBusy}
            aria-label="Background mail check"
          />
        </Setting>
        <Setting
          title="Send a test notification"
          description="Check that Windows shows MailFlow notifications at all."
        >
          <Button
            variant="outline"
            size="sm"
            onClick={() => testNotification.mutate()}
            disabled={testNotification.isPending}
          >
            <Play size={13} />
            {testNotification.isPending ? "Sending…" : "Send test"}
          </Button>
        </Setting>
        <p className="settings-note">
          Windows controls the sound and Focus Assist for these notifications.
        </p>
        {notificationSettings.isError && (
          <p className="provider-error" role="alert">
            Notification settings could not be loaded.
          </p>
        )}
        {testNotification.isError && (
          <p className="provider-error" role="alert">
            {testNotification.error instanceof Error
              ? testNotification.error.message
              : String(testNotification.error)}
          </p>
        )}
      </section>
    );
  if (section === "Reading")
    return (
      <section className="settings-section">
        <h2>Reading</h2>
        <p>Settle into your conversations.</p>
        <Setting title="Reading pane" description="Where your messages feel most at home.">
          <SettingSelect
            label="Reading pane"
            options={["On the right", "Below the list", "Hidden"]}
          />
        </Setting>
        <Setting title="Mark messages as read" description="Keep your inbox in step with you.">
          <SettingSelect
            label="Mark messages as read"
            options={["When opened", "After 5 seconds", "Manually"]}
          />
        </Setting>
        <Setting title="Group by conversation" description="Keep related messages together.">
          <Switch defaultChecked aria-label="Group by conversation" />
        </Setting>
        <Setting title="Load remote images" description="Show images within your messages.">
          <Switch aria-label="Load remote images" />
        </Setting>
        <Setting
          title="Email text size"
          description="Changes the message and list text only; the rest of the app stays put."
        >
          <ScaleStepper
            label="Email text size"
            value={mailScale}
            min={MAIL_SCALE_MIN}
            max={MAIL_SCALE_MAX}
            onChange={setMailScale}
            onReset={() => setMailScale(1)}
          />
        </Setting>
      </section>
    );
  if (section === "Links")
    return (
      <section className="settings-section">
        <h2>Links</h2>
        <p>Decide where links open, and how much MailFlow checks first.</p>
        <Setting
          title="Open links in"
          description="Message links open in this browser instead of the system default."
        >
          <select
            className="setting-select"
            aria-label="Open links in"
            value={linkBrowser}
            onChange={(event) => setLinkBrowser(event.target.value)}
          >
            <option value="">System default browser</option>
            {installedBrowsers.map((item) => (
              <option key={item.path} value={item.path}>
                {item.name}
              </option>
            ))}
            {customBrowser && <option value={customBrowser}>{fileName(customBrowser)}</option>}
          </select>
        </Setting>
        <div className="settings-inline-action">
          <Button
            variant="outline"
            size="sm"
            onClick={() => void chooseLinkBrowser()}
            disabled={pickBrowser.isPending}
          >
            <Globe size={13} />
            {pickBrowser.isPending ? "Opening…" : "Other browser…"}
          </Button>
          <p>Choose a browser installed outside the usual folders. Links open there from now on.</p>
        </div>
        <Setting
          title="Ask before opening a link"
          description="Show the address and the browser, with a copy button, before anything opens."
        >
          <Switch
            checked={confirmLinkOpen}
            onCheckedChange={setConfirmLinkOpen}
            aria-label="Ask before opening a link"
          />
        </Setting>
        {browserError && (
          <p className="provider-error" role="alert">
            {browserError}
          </p>
        )}
      </section>
    );
  if (section === "Backup") return <BackupSection />;
  if (section === "Security")
    return (
      <section className="settings-section">
        <h2>Security & privacy</h2>
        <p>Your conversations are yours. Let’s keep it that way.</p>
        <Setting title="Block email tracking" description="Keep your reading habits private.">
          <Switch defaultChecked aria-label="Block email tracking" />
        </Setting>
        <Setting
          title="Protect against suspicious links"
          description="A thoughtful check before you click."
        >
          <Switch defaultChecked aria-label="Protect against suspicious links" />
        </Setting>
        <Setting title="App lock" description="A little extra privacy when you step away.">
          <Switch aria-label="App lock" />
        </Setting>
        <Setting title="Auto-lock after" description="Time away before MailFlow locks.">
          <SettingSelect
            label="Auto-lock after"
            options={["15 minutes", "5 minutes", "30 minutes", "1 hour"]}
          />
        </Setting>
      </section>
    );
  return (
    <section className="settings-section">
      <div className="about-logo">
        <MailFlowMark />
        MailFlow
      </div>
      <h2>
        A little more focus.
        <br />A little less noise.
      </h2>
      <p className="mt-4">
        Version 1.0.0
        <br />
        Made for a calmer inbox.
      </p>
      <div className="setting-row">
        <div>
          <h3>MailFlow for desktop</h3>
          <p>Thoughtfully designed for your everyday.</p>
        </div>
        <span className="connection-status">
          <Check size={12} />
          Up to date
        </span>
      </div>
      <p className="mt-7 text-[10px]">© 2026 MailFlow. All rights reserved.</p>
    </section>
  );
}

/**
 * The running job, outside the section switch.
 *
 * A backup belongs to the window, not to one panel: it stays visible while the
 * person reads another Settings section, and it survives the Backup section
 * unmounting.
 */
function ArchiveProgressPanel() {
  const status = useArchiveStatus();
  const actions = useArchiveActions();
  const job = status.data?.job;

  if (!job || job.status !== "running") return null;

  return (
    <div className="backup-progress" role="status" aria-live="polite">
      <div className="backup-progress-copy">
        <strong>{jobKindLabel(job.kind)}</strong>
        <span className="backup-progress-target">{job.target}</span>
        <span className="backup-progress-counts">
          {formatNumber(job.processed)} processed · {formatNumber(job.archived)} archived
          {job.skipped > 0 ? ` · ${formatNumber(job.skipped)} skipped` : ""}
        </span>
        {job.current && <span className="backup-progress-current">{job.current}</span>}
      </div>
      <Button
        variant="outline"
        size="sm"
        disabled={actions.cancel.isPending}
        onClick={() => actions.cancel.mutate()}
      >
        <X size={13} />
        Cancel
      </Button>
    </div>
  );
}

function jobKindLabel(kind: string): string {
  switch (kind) {
    case "messages":
      return "Backing up selected messages";
    case "folder":
      return "Backing up a folder";
    case "rule":
      return "Running a sender rule";
    case "export":
      return "Exporting the archive";
    case "verify":
      return "Checking the archive";
    default:
      return "Backup";
  }
}

/**
 * The local backup section.
 *
 * It owns its own hooks so opening another Settings section never reads the
 * archive: the status query only runs while this panel is on screen.
 */
function BackupSection() {
  const status = useArchiveStatus();
  const rules = useArchiveRules();
  const accounts = useAccounts();
  const actions = useArchiveActions();
  const [capDraft, setCapDraft] = useState<number | null>(null);
  const [accountId, setAccountId] = useState("");
  const [folder, setFolder] = useState("inbox");
  const [full, setFull] = useState(false);
  const [ruleAccount, setRuleAccount] = useState("");
  const [rulePattern, setRulePattern] = useState("");

  const data = status.data;
  const cap = capDraft ?? data?.maxAttachmentMb ?? 50;
  const available = data?.available ?? false;
  const busy = actions.pickFolder.isPending || actions.move.isPending;
  const verifyReport = actions.verify.data;
  const exportReport = actions.exportMbox.data;
  const job = data?.job;
  const running = job?.status === "running";

  // Sample rows have no mailbox behind them, so they never appear here.
  const realAccounts = accounts.filter((account) => !account.id.startsWith("acc_"));
  const selectedAccount = accountId || realAccounts[0]?.id || "";
  const selectedRuleAccount = ruleAccount || realAccounts[0]?.id || "";
  const noAccounts = realAccounts.length === 0;

  async function choose(mode: ArchiveMoveMode) {
    try {
      const path = await actions.pickFolder.mutateAsync();
      if (!path) return;
      actions.move.mutate({ path, mode });
    } catch {
      // The picker already reported the failure as a toast.
    }
  }

  function startFolderBackup() {
    if (!selectedAccount) return;
    actions.backupFolder.mutate({ accountId: selectedAccount, folder, full });
  }

  function addRule() {
    const pattern = rulePattern.trim();
    if (!selectedRuleAccount || !pattern) return;
    actions.addRule.mutate(
      { accountId: selectedRuleAccount, pattern },
      { onSuccess: () => setRulePattern("") },
    );
  }

  return (
    <>
      <section className="settings-section">
        <h2>Backup</h2>
        <p>
          A local copy of your mail that survives deletion in Gmail or Outlook. It lives in its own
          database beside your cache, and nothing leaves this computer.
        </p>

        <div className="backup-card">
          <div className="backup-path">
            <Archive size={14} />
            <code title={data?.path}>{data?.path ?? "Reading the archive…"}</code>
          </div>

          <dl className="backup-stats">
            <div>
              <dt>Messages</dt>
              <dd>{formatNumber(data?.messages ?? 0)}</dd>
            </div>
            <div>
              <dt>Attachments</dt>
              <dd>{formatNumber(data?.attachments ?? 0)}</dd>
            </div>
            <div>
              <dt>On disk</dt>
              <dd>{formatBytes(data?.storedBytes ?? 0)}</dd>
            </div>
            <div>
              <dt>Schema</dt>
              <dd>{data ? `v${data.schemaVersion}` : "—"}</dd>
            </div>
          </dl>

          <div className="backup-actions">
            <Button
              variant="outline"
              size="sm"
              disabled={!available || actions.openFolder.isPending}
              onClick={() => actions.openFolder.mutate()}
            >
              <FolderOpen size={13} />
              Open folder
            </Button>
            <Button variant="outline" size="sm" disabled={busy} onClick={() => void choose("open")}>
              Open existing…
            </Button>
            <Button
              variant="outline"
              size="sm"
              disabled={busy}
              onClick={() => void choose("create")}
            >
              Create new…
            </Button>
            <Button
              variant="outline"
              size="sm"
              disabled={busy || !available}
              onClick={() => void choose("move")}
            >
              Move here…
            </Button>
          </div>
        </div>

        {status.isError && (
          <p className="provider-error" role="alert">
            <TriangleAlert size={13} />
            <span>{describe(status.error)}</span>
          </p>
        )}

        {data && !data.available && (
          <p className="provider-error" role="alert">
            <TriangleAlert size={13} />
            <span>
              {data.lastError ?? "The archive folder is unavailable."} Backups stay paused until the
              folder is reachable.
            </span>
          </p>
        )}

        {data?.available && (
          <p className="backup-note">
            {data.lastRun ? `Last run ${formatWhen(data.lastRun)}.` : "No backup has run yet."}
            {data.lastError ? ` Last error: ${data.lastError}` : ""}
          </p>
        )}
      </section>

      <section className="settings-section">
        <h2>Back up a folder</h2>
        <p>
          The archive keeps its own place in each folder. Off resumes an unfinished folder and then
          picks up new mail; on walks every page again.
        </p>

        <div className="backup-form">
          <label className="backup-field">
            <span>Account</span>
            <select
              className="setting-select"
              value={selectedAccount}
              disabled={noAccounts || running}
              onChange={(event) => setAccountId(event.target.value)}
            >
              {realAccounts.map((account) => (
                <option key={account.id} value={account.id}>
                  {account.email}
                </option>
              ))}
            </select>
          </label>
          <label className="backup-field">
            <span>Folder</span>
            <select
              className="setting-select"
              value={folder}
              disabled={running}
              onChange={(event) => setFolder(event.target.value)}
            >
              {BACKUP_FOLDERS.map((value) => (
                <option key={value} value={value}>
                  {folderLabel(value)}
                </option>
              ))}
            </select>
          </label>
          <label className="backup-toggle">
            <Switch
              checked={full}
              onCheckedChange={setFull}
              disabled={running}
              aria-label="Full scan"
            />
            <span>Full scan</span>
          </label>
          <Button
            variant="mail"
            size="sm"
            disabled={!available || running || noAccounts}
            title={running ? "A backup is already running." : undefined}
            onClick={startFolderBackup}
          >
            <Play size={13} />
            Start backup
          </Button>
        </div>

        {noAccounts && (
          <p className="backup-note">
            Connect a real account first. Sample messages have no mailbox to archive.
          </p>
        )}
      </section>

      <section className="settings-section">
        <h2>Sender rules</h2>
        <p>
          A rule archives what the provider’s own search returns for one sender, so it can reach
          mail that was never loaded into the list. Gmail and Outlook each read the pattern in their
          own way.
        </p>

        <div className="backup-form">
          <label className="backup-field">
            <span>Account</span>
            <select
              className="setting-select"
              value={selectedRuleAccount}
              disabled={noAccounts || running}
              onChange={(event) => setRuleAccount(event.target.value)}
            >
              {realAccounts.map((account) => (
                <option key={account.id} value={account.id}>
                  {account.email}
                </option>
              ))}
            </select>
          </label>
          <label className="backup-field backup-field-wide">
            <span>Sender</span>
            <input
              className="setting-input"
              value={rulePattern}
              maxLength={120}
              placeholder="e.g. HTC or htc.com"
              aria-label="Sender pattern"
              disabled={noAccounts}
              onChange={(event) => setRulePattern(event.target.value)}
            />
          </label>
          <Button
            variant="outline"
            size="sm"
            disabled={!available || noAccounts || !rulePattern.trim() || actions.addRule.isPending}
            onClick={addRule}
          >
            <Plus size={13} />
            Add rule
          </Button>
        </div>

        <div className="rule-list">
          {rules.isError && (
            <p className="provider-error" role="alert">
              <TriangleAlert size={13} />
              <span>{describe(rules.error)}</span>
            </p>
          )}
          {(rules.data ?? []).length === 0 && !rules.isLoading && (
            <p className="backup-note">No sender rules yet.</p>
          )}
          {(rules.data ?? []).map((rule) => (
            <RuleRow
              key={rule.id}
              rule={rule}
              email={realAccounts.find((account) => account.id === rule.accountId)?.email}
              disabled={!available || running}
              onRun={(full) => actions.runRule.mutate({ ruleId: rule.id, full })}
              onDelete={() => actions.deleteRule.mutate(rule.id)}
            />
          ))}
        </div>
      </section>

      <section className="settings-section">
        <h2>Export</h2>
        <p>
          One `.mbox` file holds every archived message, oldest first, with attachments embedded.
          Thunderbird and Apple Mail open it directly.
        </p>
        <Setting
          title="Export the archive"
          description="The native save dialog chooses the file. A failed export never replaces the previous one."
        >
          <Button
            variant="outline"
            size="sm"
            disabled={!available || (data?.messages ?? 0) === 0 || actions.exportMbox.isPending}
            onClick={() => actions.exportMbox.mutate(undefined)}
          >
            <Download size={13} />
            {actions.exportMbox.isPending ? "Exporting…" : "Export .mbox"}
          </Button>
        </Setting>
        {exportReport && (
          <p className="backup-report">
            {formatNumber(exportReport.messages)} message
            {exportReport.messages === 1 ? "" : "s"} · {formatNumber(exportReport.attachments)}{" "}
            attachment{exportReport.attachments === 1 ? "" : "s"} ·{" "}
            {formatBytes(exportReport.bytes)}
            {exportReport.missing > 0
              ? ` · ${formatNumber(exportReport.missing)} missing`
              : ""} · <code>{exportReport.path}</code>
          </p>
        )}
      </section>

      <section className="settings-section">
        <h2>Storage</h2>
        <p>Decide how much of an attachment is worth keeping.</p>
        <Setting
          title="Largest attachment to save"
          description="Files above this size keep their name, type, and size only. Between 1 and 500 MB."
        >
          <div className="backup-cap">
            <input
              className="setting-input"
              type="number"
              min={1}
              max={500}
              value={cap}
              aria-label="Largest attachment to save, in megabytes"
              disabled={!available}
              onChange={(event) => setCapDraft(Number(event.target.value))}
            />
            <span>MB</span>
            <Button
              variant="outline"
              size="sm"
              disabled={!available || actions.setOptions.isPending || cap === data?.maxAttachmentMb}
              onClick={() =>
                actions.setOptions.mutate(
                  { maxAttachmentMb: Math.min(500, Math.max(1, Math.round(cap))) },
                  { onSuccess: () => setCapDraft(null) },
                )
              }
            >
              Save
            </Button>
          </div>
        </Setting>
        <Setting
          title="Check the archive"
          description="Runs SQLite’s integrity check and reports missing or orphan attachment files. It never deletes anything."
        >
          <Button
            variant="outline"
            size="sm"
            disabled={!available || actions.verify.isPending}
            onClick={() => actions.verify.mutate()}
          >
            <ShieldCheck size={13} />
            {actions.verify.isPending ? "Checking…" : "Verify"}
          </Button>
        </Setting>
        {verifyReport && (
          <p className="backup-report">
            {verifyReport.database === "ok" ? "Database healthy" : "Database damaged"} ·{" "}
            {formatNumber(verifyReport.missingFiles)} missing ·{" "}
            {formatNumber(verifyReport.orphanFiles)} orphan · checked{" "}
            {formatWhen(verifyReport.checkedAt)}
          </p>
        )}
      </section>
    </>
  );
}

/** The folders a full crawl may target; starred is a view, not a folder. */
const BACKUP_FOLDERS = ["inbox", "sent", "archive", "drafts", "spam", "trash"] as const;

function folderLabel(value: string): string {
  return value.charAt(0).toUpperCase() + value.slice(1);
}

function RuleRow({
  rule,
  email,
  disabled,
  onRun,
  onDelete,
}: {
  rule: ArchiveRule;
  email: string | undefined;
  disabled: boolean;
  onRun: (full: boolean) => void;
  onDelete: () => void;
}) {
  return (
    <div className="rule-row">
      <div className="rule-copy">
        <strong>{rule.pattern}</strong>
        <span>{email ?? rule.accountId}</span>
        <span className="rule-meta">
          {rule.lastRunAt ? `Last run ${formatWhen(rule.lastRunAt)}` : "Never run"}
          {rule.archived > 0 ? ` · ${formatNumber(rule.archived)} archived` : ""}
        </span>
        {rule.lastError && <span className="rule-error">{rule.lastError}</span>}
      </div>
      <div className="rule-actions">
        <Button
          variant="outline"
          size="sm"
          disabled={disabled}
          title="Pick up new mail"
          onClick={() => onRun(false)}
        >
          <Play size={12} />
          Run
        </Button>
        <Button
          variant="ghost"
          size="sm"
          disabled={disabled}
          title="Walk every page again"
          onClick={() => onRun(true)}
        >
          Full
        </Button>
        <Button
          variant="ghost"
          size="sm"
          className="rule-delete"
          title="Delete the rule; archived mail stays"
          onClick={onDelete}
        >
          <Trash2 size={12} />
          Delete
        </Button>
      </div>
    </div>
  );
}

function describe(error: unknown): string {
  if (error instanceof Error) return error.message;
  return String(error);
}

function formatNumber(value: number): string {
  return new Intl.NumberFormat().format(value);
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let size = bytes / 1024;
  let unit = 0;
  while (size >= 1024 && unit < units.length - 1) {
    size /= 1024;
    unit += 1;
  }
  return `${size >= 10 ? Math.round(size) : size.toFixed(1)} ${units[unit]}`;
}

function formatWhen(value: string): string {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return date.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
}

function fileName(path: string): string {
  return path.split(/[\\/]/).pop() || path;
}
