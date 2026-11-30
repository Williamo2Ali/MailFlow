import { createContext, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";

import { isTauri } from "@/services";
import { INBOX_TYPES, type InboxType } from "./inbox-types";
import type { SenderKeyMode } from "./sender-groups";

export const UI_SCALE_MIN = 0.85;
export const UI_SCALE_MAX = 1.35;
export const MAIL_SCALE_MIN = 0.85;
export const MAIL_SCALE_MAX = 1.6;
export const SIDEBAR_MIN = 200;
export const SIDEBAR_MAX = 420;
export const SIDEBAR_DEFAULT = 246;

/** How the All accounts modal lays out its cards. */
export type AccountsView = "details" | "tiles" | "icons";
const ACCOUNTS_VIEWS: AccountsView[] = ["details", "tiles", "icons"];

/** How the inbox divides the list and the open message. */
export type ReadingLayout = "split" | "single";
const READING_LAYOUTS: ReadingLayout[] = ["split", "single"];

/** The two sender keys the Group menu offers. */
const SENDER_KEY_MODES: SenderKeyMode[] = ["address", "site"];

const KEYS = {
  uiScale: "mailflow.ui-scale",
  mailScale: "mailflow.mail-scale",
  sidebarWidth: "mailflow.sidebar-width",
  sidebarCollapsed: "mailflow.sidebar-collapsed",
  inboxType: "mailflow.inbox-type",
  accountsView: "mailflow.accounts-view",
  sidebarAccounts: "mailflow.sidebar-accounts",
  readingLayout: "mailflow.reading-layout",
  linkBrowser: "mailflow.link-browser",
  confirmLinkOpen: "mailflow.confirm-link-open",
  groupBySender: "mailflow.group-by-sender",
  groupMode: "mailflow.group-mode",
};

type PreferencesValue = {
  /** Scales the whole interface through the webview zoom factor. */
  uiScale: number;
  setUiScale: (value: number) => void;
  /** Scales message text only, leaving the rest of the app alone. */
  mailScale: number;
  setMailScale: (value: number) => void;
  sidebarWidth: number;
  setSidebarWidth: (value: number) => void;
  sidebarCollapsed: boolean;
  setSidebarCollapsed: (value: boolean) => void;
  resetSidebar: () => void;
  /** How the Inbox folder groups its rows (Gmail's "Inbox type"). */
  inboxType: InboxType;
  setInboxType: (value: InboxType) => void;
  /** The card layout inside the All accounts modal. */
  accountsView: AccountsView;
  setAccountsView: (value: AccountsView) => void;
  /** The accounts the sidebar shows, by id; empty means the first ones. */
  sidebarAccountIds: string[];
  setSidebarAccountIds: (value: string[]) => void;
  /** Show the message beside the list, or replace the list like Gmail. */
  readingLayout: ReadingLayout;
  setReadingLayout: (value: ReadingLayout) => void;
  /** Browser executable for message links; empty means the system default. */
  linkBrowser: string;
  setLinkBrowser: (value: string) => void;
  /** Show the address and browser before a link opens. */
  confirmLinkOpen: boolean;
  setConfirmLinkOpen: (value: boolean) => void;
  /** Collapse messages from one sender under one header in the list. */
  groupBySender: boolean;
  setGroupBySender: (value: boolean) => void;
  /** Group by the full address, or by the site part of it. */
  groupMode: SenderKeyMode;
  setGroupMode: (value: SenderKeyMode) => void;
};

const PreferencesContext = createContext<PreferencesValue | null>(null);

function readNumber(key: string, fallback: number, min: number, max: number): number {
  try {
    const raw = window.localStorage.getItem(key);
    const value = raw === null ? Number.NaN : Number(raw);
    if (!Number.isFinite(value)) return fallback;
    return Math.min(max, Math.max(min, value));
  } catch {
    return fallback;
  }
}

function readBoolean(key: string, fallback: boolean): boolean {
  try {
    const raw = window.localStorage.getItem(key);
    return raw === null ? fallback : raw === "true";
  } catch {
    return fallback;
  }
}

function readString(key: string, fallback: string): string {
  try {
    return window.localStorage.getItem(key) ?? fallback;
  } catch {
    return fallback;
  }
}

/** Reads a stored inbox type, ignoring anything a newer build no longer knows. */
function readInboxType(key: string, fallback: InboxType): InboxType {
  try {
    const raw = window.localStorage.getItem(key);
    return INBOX_TYPES.some((option) => option.value === raw) ? (raw as InboxType) : fallback;
  } catch {
    return fallback;
  }
}

/** Reads a stored accounts layout, falling back when the value is unknown. */
function readAccountsView(key: string, fallback: AccountsView): AccountsView {
  try {
    const raw = window.localStorage.getItem(key);
    return ACCOUNTS_VIEWS.includes(raw as AccountsView) ? (raw as AccountsView) : fallback;
  } catch {
    return fallback;
  }
}

/** Reads a stored reading layout, falling back when the value is unknown. */
function readReadingLayout(key: string, fallback: ReadingLayout): ReadingLayout {
  try {
    const raw = window.localStorage.getItem(key);
    return READING_LAYOUTS.includes(raw as ReadingLayout) ? (raw as ReadingLayout) : fallback;
  } catch {
    return fallback;
  }
}

/** Reads a stored sender key mode, falling back when the value is unknown. */
function readGroupMode(key: string, fallback: SenderKeyMode): SenderKeyMode {
  try {
    const raw = window.localStorage.getItem(key);
    return SENDER_KEY_MODES.includes(raw as SenderKeyMode) ? (raw as SenderKeyMode) : fallback;
  } catch {
    return fallback;
  }
}

/** Reads a stored list of ids, ignoring anything that is not a string. */
function readIds(key: string): string[] {
  try {
    const raw = window.localStorage.getItem(key);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    return Array.isArray(parsed)
      ? parsed.filter((value): value is string => typeof value === "string")
      : [];
  } catch {
    return [];
  }
}

function remember(key: string, value: string) {
  try {
    window.localStorage.setItem(key, value);
  } catch {
    // A blocked storage must not break the interface.
  }
}

export function PreferencesProvider({ children }: { children: ReactNode }) {
  const [uiScale, setUiScale] = useState(() =>
    readNumber(KEYS.uiScale, 1, UI_SCALE_MIN, UI_SCALE_MAX),
  );
  const [mailScale, setMailScale] = useState(() =>
    readNumber(KEYS.mailScale, 1, MAIL_SCALE_MIN, MAIL_SCALE_MAX),
  );
  const [sidebarWidth, setSidebarWidth] = useState(() =>
    readNumber(KEYS.sidebarWidth, SIDEBAR_DEFAULT, SIDEBAR_MIN, SIDEBAR_MAX),
  );
  const [sidebarCollapsed, setSidebarCollapsed] = useState(() =>
    readBoolean(KEYS.sidebarCollapsed, false),
  );
  const [inboxType, setInboxType] = useState(() => readInboxType(KEYS.inboxType, "default"));
  const [accountsView, setAccountsView] = useState(() =>
    readAccountsView(KEYS.accountsView, "details"),
  );
  const [sidebarAccountIds, setSidebarAccountIds] = useState(() => readIds(KEYS.sidebarAccounts));
  const [readingLayout, setReadingLayout] = useState(() =>
    readReadingLayout(KEYS.readingLayout, "split"),
  );
  const [linkBrowser, setLinkBrowser] = useState(() => readString(KEYS.linkBrowser, ""));
  const [confirmLinkOpen, setConfirmLinkOpen] = useState(() =>
    readBoolean(KEYS.confirmLinkOpen, false),
  );
  // Off by default: the approved list stays exactly as it was until the person
  // asks for sender groups.
  const [groupBySender, setGroupBySender] = useState(() => readBoolean(KEYS.groupBySender, false));
  const [groupMode, setGroupMode] = useState(() => readGroupMode(KEYS.groupMode, "address"));

  // The webview zoom factor is browser zoom: it scales text, spacing, and the
  // title bar together without breaking `100dvh` the way a CSS zoom would.
  useEffect(() => {
    remember(KEYS.uiScale, String(uiScale));
    if (isTauri()) {
      void getCurrentWebview()
        .setZoom(uiScale)
        .catch(() => undefined);
    } else {
      document.documentElement.style.zoom = String(uiScale);
    }
  }, [uiScale]);

  useEffect(() => {
    remember(KEYS.mailScale, String(mailScale));
    document.documentElement.style.setProperty("--mail-scale", String(mailScale));
  }, [mailScale]);

  useEffect(() => {
    remember(KEYS.sidebarWidth, String(Math.round(sidebarWidth)));
  }, [sidebarWidth]);

  useEffect(() => {
    remember(KEYS.sidebarCollapsed, String(sidebarCollapsed));
  }, [sidebarCollapsed]);

  useEffect(() => {
    remember(KEYS.inboxType, inboxType);
  }, [inboxType]);

  useEffect(() => {
    remember(KEYS.accountsView, accountsView);
  }, [accountsView]);

  useEffect(() => {
    remember(KEYS.sidebarAccounts, JSON.stringify(sidebarAccountIds));
  }, [sidebarAccountIds]);

  useEffect(() => {
    remember(KEYS.readingLayout, readingLayout);
  }, [readingLayout]);

  useEffect(() => {
    remember(KEYS.linkBrowser, linkBrowser);
  }, [linkBrowser]);

  useEffect(() => {
    remember(KEYS.confirmLinkOpen, String(confirmLinkOpen));
  }, [confirmLinkOpen]);

  useEffect(() => {
    remember(KEYS.groupBySender, String(groupBySender));
  }, [groupBySender]);

  useEffect(() => {
    remember(KEYS.groupMode, groupMode);
  }, [groupMode]);

  const value = useMemo<PreferencesValue>(
    () => ({
      uiScale,
      setUiScale,
      mailScale,
      setMailScale,
      sidebarWidth,
      setSidebarWidth,
      sidebarCollapsed,
      setSidebarCollapsed,
      resetSidebar: () => {
        setSidebarWidth(SIDEBAR_DEFAULT);
        setSidebarCollapsed(false);
      },
      inboxType,
      setInboxType,
      accountsView,
      setAccountsView,
      sidebarAccountIds,
      setSidebarAccountIds,
      readingLayout,
      setReadingLayout,
      linkBrowser,
      setLinkBrowser,
      confirmLinkOpen,
      setConfirmLinkOpen,
      groupBySender,
      setGroupBySender,
      groupMode,
      setGroupMode,
    }),
    [
      uiScale,
      mailScale,
      sidebarWidth,
      sidebarCollapsed,
      inboxType,
      accountsView,
      sidebarAccountIds,
      readingLayout,
      linkBrowser,
      confirmLinkOpen,
      groupBySender,
      groupMode,
    ],
  );

  return <PreferencesContext.Provider value={value}>{children}</PreferencesContext.Provider>;
}

export function usePreferences() {
  const context = useContext(PreferencesContext);
  if (!context) throw new Error("Mail components must be inside PreferencesProvider");
  return context;
}
