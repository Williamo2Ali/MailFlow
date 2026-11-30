import { useState } from "react";
import { createFileRoute } from "@tanstack/react-router";
import {
  Check,
  ChevronRight,
  Pin,
  Plus,
  RefreshCw,
  Settings2,
  Trash2,
  ShieldCheck,
  X,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogTitle, DialogDescription } from "@/components/ui/dialog";
import { useAccounts, useRemoveAccount } from "@/hooks/use-mail-data";
import { useReconnect } from "@/hooks/use-reconnect";
import { accountTypeLabel, providerBrand } from "@/types/domain";
import { ProviderIcon, IconButton } from "@/components/mail/mail-primitives";
import { useMail } from "@/components/mail/mail-context";
import { usePreferences } from "@/components/mail/preferences";
import {
  SIDEBAR_ACCOUNT_LIMIT,
  pinnedAccounts,
  toggleSidebarAccount,
} from "@/components/mail/sidebar-accounts";

export const Route = createFileRoute("/accounts")({
  head: () => ({
    meta: [
      { title: "Your accounts · MailFlow" },
      {
        name: "description",
        content: "Your Gmail, Outlook, and Hotmail accounts, together in MailFlow.",
      },
      { property: "og:title", content: "Your accounts · MailFlow" },
      { property: "og:description", content: "A thoughtful home for all your email accounts." },
      { property: "og:type", content: "website" },
      { name: "twitter:card", content: "summary_large_image" },
    ],
  }),
  component: AccountsPage,
});

function AccountsPage() {
  const { setAddAccountOpen, account } = useMail();
  const accounts = useAccounts();
  const removeAccount = useRemoveAccount();
  const {
    reconnect,
    reconnectAll,
    reconnecting,
    pendingCount,
    error: reconnectError,
  } = useReconnect();
  const [manageId, setManageId] = useState<string | null>(null);
  const [removeId, setRemoveId] = useState<string | null>(null);
  const [removeError, setRemoveError] = useState("");
  const selected = accounts.find((a) => a.id === manageId);
  const removing = accounts.find((a) => a.id === removeId);
  const error = reconnectError || removeError;
  const googlePending = accounts.filter((a) => a.needsReconnect && a.kind === "google").length;
  const { sidebarAccountIds, setSidebarAccountIds } = usePreferences();
  const canPinAccounts = accounts.length > SIDEBAR_ACCOUNT_LIMIT;
  const sidebarIds = pinnedAccounts(accounts, sidebarAccountIds).map((a) => a.id);

  async function remove(accountId: string) {
    setRemoveError("");

    try {
      await removeAccount.mutateAsync(accountId);
      setRemoveId(null);
    } catch (cause) {
      setRemoveError(message(cause));
    }
  }
  return (
    <div className="screen-page">
      <div className="page-heading">
        <div>
          <h1>Your accounts</h1>
          <p>A thoughtful home for all your email.</p>
        </div>
        <Button variant="mail" onClick={() => setAddAccountOpen(true)}>
          <Plus size={14} />
          Add new account
        </Button>
      </div>
      <div className="accounts-content">
        {error && (
          <p className="provider-error" role="alert">
            {error}
          </p>
        )}
        {pendingCount > 0 && (
          <div className="reconnect-banner" role="status">
            <RefreshCw size={13} />
            <span className="reconnect-copy">
              {pendingCount === 1
                ? "One account needs to be reconnected."
                : `${pendingCount} accounts need to be reconnected.`}
              {googlePending > 0 && (
                <span className="reconnect-hint">
                  Google sign-ins expire after seven days while the app is in Testing mode.
                </span>
              )}
            </span>
            {pendingCount > 1 && (
              <Button
                variant="outline"
                size="sm"
                disabled={reconnecting !== null}
                onClick={() => void reconnectAll()}
              >
                <RefreshCw size={12} className={reconnecting ? "animate-spin" : ""} />
                {reconnecting ? "Waiting…" : "Reconnect all"}
              </Button>
            )}
          </div>
        )}
        <h2 className="subsection-heading">
          Connected accounts<span>{accounts.length} accounts</span>
        </h2>
        {canPinAccounts && (
          <p className="accounts-pin-hint">
            <Pin size={12} />
            Pin up to {SIDEBAR_ACCOUNT_LIMIT} accounts to the sidebar. The rest stay one click away
            in All accounts.
          </p>
        )}
        <div className="account-cards">
          {accounts.map((a) => (
            <article className="account-card" key={a.id}>
              <div className="account-card-top">
                <div className="account-provider-symbol">
                  <ProviderIcon provider={providerBrand(a)} />
                </div>
                <span className={`connection-status${a.needsReconnect ? " reconnect" : ""}`}>
                  <span className="status-dot" />
                  {a.needsReconnect ? "Needs reconnect" : "Connected"}
                </span>
              </div>
              <h3>{a.email}</h3>
              <p className="account-card-subtitle">
                {a.name} · {accountTypeLabel(a.type)}
              </p>
              {a.syncError && <p className="account-sync-error">{a.syncError}</p>}
              <div className="account-card-details">
                <span>{a.unread} unread messages</span>
                <span>Synced just now</span>
              </div>
              <div className="account-card-actions">
                {a.needsReconnect && (
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={reconnecting !== null}
                    onClick={() => void reconnect(a.id)}
                  >
                    <RefreshCw size={12} className={reconnecting === a.id ? "animate-spin" : ""} />
                    {reconnecting === a.id ? "Waiting…" : "Reconnect"}
                  </Button>
                )}
                <Button variant="outline" size="sm" onClick={() => setManageId(a.id)}>
                  <Settings2 size={12} />
                  Manage account
                </Button>
                {canPinAccounts && (
                  <IconButton
                    className={`account-pin${sidebarIds.includes(a.id) ? " pinned" : ""}`}
                    label={
                      sidebarIds.includes(a.id)
                        ? `Hide ${a.email} from the sidebar`
                        : sidebarIds.length >= SIDEBAR_ACCOUNT_LIMIT
                          ? a.id === account
                            ? `${a.email} is open, so the sidebar shows it. Hide another account to pin it.`
                            : `The sidebar holds ${SIDEBAR_ACCOUNT_LIMIT} accounts. Hide one first.`
                          : `Show ${a.email} in the sidebar`
                    }
                    disabled={
                      !sidebarIds.includes(a.id) && sidebarIds.length >= SIDEBAR_ACCOUNT_LIMIT
                    }
                    onClick={() =>
                      setSidebarAccountIds(toggleSidebarAccount(accounts, sidebarAccountIds, a.id))
                    }
                  >
                    <Pin size={12} />
                  </IconButton>
                )}
                <IconButton label={`Remove ${a.email}`} onClick={() => setRemoveId(a.id)}>
                  <Trash2 />
                </IconButton>
              </div>
            </article>
          ))}
          <article className="account-card add-card">
            <div className="add-card-icon">
              <Plus size={20} />
            </div>
            <h3>One more account. One less tab.</h3>
            <p>Gmail, Outlook, Hotmail & Microsoft 365</p>
            <Button variant="outline" size="sm" onClick={() => setAddAccountOpen(true)}>
              <Plus size={12} />
              Add an account
            </Button>
          </article>
        </div>
        <div className="mt-7 flex items-center gap-2 text-[10px] text-muted-foreground">
          <ShieldCheck size={14} className="text-primary" />
          Your conversations stay private. Just as they should.
        </div>
      </div>
      <Dialog
        open={Boolean(selected)}
        onOpenChange={(open) => {
          if (!open) setManageId(null);
        }}
      >
        <DialogContent>
          <DialogTitle>Account preferences</DialogTitle>
          <DialogDescription>{selected?.email}</DialogDescription>
          {selected && (
            <>
              <div className="setting-row">
                <div>
                  <h3>Account name</h3>
                  <p>{accountTypeLabel(selected.type)}</p>
                </div>
                <ProviderIcon provider={providerBrand(selected)} />
              </div>
              <div className="setting-row">
                <div>
                  <h3>Connection status</h3>
                  <p>Last synced just now</p>
                </div>
                <span className={`connection-status${selected.needsReconnect ? " reconnect" : ""}`}>
                  <Check size={11} />
                  {selected.needsReconnect ? "Needs reconnect" : "Connected"}
                </span>
              </div>
            </>
          )}
        </DialogContent>
      </Dialog>
      <Dialog
        open={Boolean(removing)}
        onOpenChange={(open) => {
          if (!open) setRemoveId(null);
        }}
      >
        <DialogContent>
          <DialogTitle>Remove account?</DialogTitle>
          <DialogDescription>
            {removing?.email} will no longer appear in MailFlow. Your original emails will stay with
            your provider.
          </DialogDescription>
          <div className="flex justify-end gap-2 mt-3">
            <Button variant="outline" size="sm" onClick={() => setRemoveId(null)}>
              Cancel
            </Button>
            <Button
              variant="destructive"
              size="sm"
              disabled={removeAccount.isPending}
              onClick={() => {
                if (removing) void remove(removing.id);
              }}
            >
              <Trash2 size={12} />
              {removeAccount.isPending ? "Removing…" : "Remove account"}
            </Button>
          </div>
        </DialogContent>
      </Dialog>
    </div>
  );
}

function message(cause: unknown): string {
  if (typeof cause === "string") return cause;
  if (cause instanceof Error) return cause.message;
  return "The request did not finish. Please try again.";
}
