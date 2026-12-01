import {
  createContext,
  useContext,
  useState,
  type Dispatch,
  type ReactNode,
  type SetStateAction,
} from "react";
import { useAccounts, useReportActiveAccount } from "@/hooks/use-mail-data";
import type { AccountSelection, AttachmentInfo } from "@/types/domain";
import { readStoredAccount, writeStoredAccount } from "./active-account";

/** What Reply, Reply all, Forward, and Edit draft prefill in the compose window. */
export type ComposeDraft = {
  accountId?: string;
  to?: string;
  cc?: string;
  bcc?: string;
  subject?: string;
  /** Plain-text body, converted to HTML when `html` is absent. */
  body?: string;
  /** Sanitized rich text (a reopened draft), so formatting survives editing. */
  html?: string;
  attachments?: AttachmentInfo[];
  /** Set when the composer reopens a draft that already exists in Gmail. */
  draftMessageId?: string;
};

type MailContextValue = {
  search: string;
  setSearch: (value: string) => void;
  folder: string;
  setFolder: (value: string) => void;
  account: AccountSelection;
  setAccount: (value: AccountSelection) => void;
  composeOpen: boolean;
  setComposeOpen: (value: boolean) => void;
  composeMode: string;
  composeDraft: ComposeDraft;
  openCompose: (mode?: string, draft?: ComposeDraft) => void;
  sidebarOpen: boolean;
  setSidebarOpen: (value: boolean) => void;
  addAccountOpen: boolean;
  setAddAccountOpen: (value: boolean) => void;
  /**
   * The message the reading pane shows. It lives here, not in `InboxView`, so
   * the bell can open a message in its real folder (Inbox or Spam) by setting
   * the id before navigating back to "/".
   */
  selectedMessageId: string | null;
  setSelectedMessageId: Dispatch<SetStateAction<string | null>>;
};
const MailContext = createContext<MailContextValue | null>(null);

export function MailProvider({ children }: { children: ReactNode }) {
  const accounts = useAccounts();
  const [search, setSearch] = useState("");
  const [folder, setFolder] = useState("Inbox");
  // Reopen on the account the last session showed; a removed one falls back to
  // the first below, so the inbox is never left pointing at nothing.
  const [selectedAccount, setSelectedAccount] = useState(() => readStoredAccount());
  // There is no unified inbox: one account is the workspace at a time, so a
  // launch syncs only that account. The first account is the default until the
  // person picks another, and a removed account falls back to the first instead
  // of leaving the inbox pointed at nothing.
  const account =
    selectedAccount && accounts.some((item) => item.id === selectedAccount)
      ? selectedAccount
      : (accounts[0]?.id ?? "");
  // The background loop follows the account this window is showing.
  useReportActiveAccount(account);
  const [composeOpen, setComposeOpen] = useState(false);
  const [composeMode, setComposeMode] = useState("New message");
  const [composeDraft, setComposeDraft] = useState<ComposeDraft>({});
  const [sidebarOpen, setSidebarOpen] = useState(false);
  const [addAccountOpen, setAddAccountOpen] = useState(false);
  const [selectedMessageId, setSelectedMessageId] = useState<string | null>(null);

  function openCompose(mode = "New message", draft: ComposeDraft = {}) {
    setComposeMode(mode);
    setComposeDraft(draft);
    setComposeOpen(true);
  }

  /** Switches the workspace and remembers it for the next launch. */
  function setAccount(value: AccountSelection) {
    writeStoredAccount(value);
    setSelectedAccount(value);
  }

  return (
    <MailContext.Provider
      value={{
        search,
        setSearch,
        folder,
        setFolder,
        account,
        setAccount,
        composeOpen,
        setComposeOpen,
        composeMode,
        composeDraft,
        openCompose,
        sidebarOpen,
        setSidebarOpen,
        addAccountOpen,
        setAddAccountOpen,
        selectedMessageId,
        setSelectedMessageId,
      }}
    >
      {children}
    </MailContext.Provider>
  );
}

export function useMail() {
  const context = useContext(MailContext);
  if (!context) throw new Error("Mail components must be inside MailProvider");
  return context;
}
