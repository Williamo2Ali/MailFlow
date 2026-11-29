import { createContext, useContext, useState, type ReactNode } from "react";
import { useAccounts } from "@/hooks/use-mail-data";
import type { AccountSelection, AttachmentInfo } from "@/types/domain";

/** What Reply, Reply all, Forward, and Edit draft prefill in the compose window. */
export type ComposeDraft = {
  accountId?: string;
  to?: string;
  cc?: string;
  bcc?: string;
  subject?: string;
  body?: string;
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
};
const MailContext = createContext<MailContextValue | null>(null);

export function MailProvider({ children }: { children: ReactNode }) {
  const accounts = useAccounts();
  const [search, setSearch] = useState("");
  const [folder, setFolder] = useState("Inbox");
  const [selectedAccount, setSelectedAccount] = useState("");
  // There is no unified inbox: one account is the workspace at a time, so a
  // launch syncs only that account. The first account is the default until the
  // person picks another, and a removed account falls back to the first instead
  // of leaving the inbox pointed at nothing.
  const account =
    selectedAccount && accounts.some((item) => item.id === selectedAccount)
      ? selectedAccount
      : (accounts[0]?.id ?? "");
  const [composeOpen, setComposeOpen] = useState(false);
  const [composeMode, setComposeMode] = useState("New message");
  const [composeDraft, setComposeDraft] = useState<ComposeDraft>({});
  const [sidebarOpen, setSidebarOpen] = useState(false);
  const [addAccountOpen, setAddAccountOpen] = useState(false);

  function openCompose(mode = "New message", draft: ComposeDraft = {}) {
    setComposeMode(mode);
    setComposeDraft(draft);
    setComposeOpen(true);
  }

  return (
    <MailContext.Provider
      value={{
        search,
        setSearch,
        folder,
        setFolder,
        account,
        setAccount: setSelectedAccount,
        composeOpen,
        setComposeOpen,
        composeMode,
        composeDraft,
        openCompose,
        sidebarOpen,
        setSidebarOpen,
        addAccountOpen,
        setAddAccountOpen,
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
