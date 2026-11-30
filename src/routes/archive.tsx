import { useDeferredValue, useEffect, useState } from "react";
import { createFileRoute, Link, useNavigate } from "@tanstack/react-router";
import {
  Archive,
  ArrowLeft,
  Copy,
  DatabaseBackup,
  Download,
  Eye,
  Flame,
  Loader2,
  Paperclip,
  Printer,
  Search,
  Trash2,
  X,
} from "lucide-react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { useArchiveMarks, useArchiveStatus } from "@/hooks/use-archive";
import {
  useArchiveBrowserActions,
  useArchivedMessage,
  useArchivedMessages,
} from "@/hooks/use-archive-browser";
import { useAccounts, useOpenMessageLink } from "@/hooks/use-mail-data";
import type { PreviewRequest } from "@/hooks/use-mail-data";
import { useMail } from "@/components/mail/mail-context";
import { Avatar, IconButton } from "@/components/mail/mail-primitives";
import { AttachmentPreviewDialog } from "@/components/mail/attachment-preview";
import { MessageBody } from "@/components/mail/message-body";
import {
  canPreview,
  fileBadge,
  fileLabel,
  folderTag,
  formatReportTime,
  formatSize,
} from "@/components/mail/attachment-utils";

type ArchiveSearch = { message?: string };
type Confirmation = "message" | "clear" | "backup";

const FOLDERS = [
  { value: "", label: "All" },
  { value: "inbox", label: "Inbox" },
  { value: "sent", label: "Sent" },
  { value: "archive", label: "Archive" },
  { value: "drafts", label: "Drafts" },
  { value: "spam", label: "Spam" },
  { value: "trash", label: "Trash" },
];

export const Route = createFileRoute("/archive")({
  validateSearch: (search: Record<string, unknown>): ArchiveSearch => {
    const message = search["message"];
    return typeof message === "string" && message ? { message } : {};
  },
  head: () => ({
    meta: [{ title: "Local archive · MailFlow" }],
  }),
  component: ArchiveView,
});

function ArchiveView() {
  const { account } = useMail();
  const accounts = useAccounts();
  const activeAccount = accounts.find((candidate) => candidate.id === account);
  const status = useArchiveStatus();
  const savedForAccount = useArchiveMarks(account).data?.length ?? 0;
  const [folder, setFolder] = useState("");
  const [search, setSearch] = useState("");
  const [limit, setLimit] = useState(100);
  const deferredSearch = useDeferredValue(search);
  // A new filter starts from the first page again.
  useEffect(() => {
    setLimit(100);
  }, [folder, deferredSearch]);
  const { messages, count, isLoading, error } = useArchivedMessages(
    account,
    folder,
    deferredSearch,
    limit,
  );
  const { message: selectedId } = Route.useSearch();
  const selected = useArchivedMessage(selectedId ?? null);
  const actions = useArchiveBrowserActions();
  const openLink = useOpenMessageLink();
  const navigate = useNavigate();
  const [mobileReading, setMobileReading] = useState(false);
  const [confirm, setConfirm] = useState<Confirmation | null>(null);
  const [previewRequest, setPreviewRequest] = useState<PreviewRequest | null>(null);

  const detail = selected.data ?? null;
  const unavailable = status.data && !status.data.available;

  function selectMessage(id: string) {
    void navigate({ to: "/archive", search: { message: id }, replace: true });
    setMobileReading(true);
  }

  function closeMessage() {
    void navigate({ to: "/archive", search: {}, replace: true });
    setMobileReading(false);
  }

  function confirmDelete() {
    if (confirm === "message" && selectedId) {
      actions.deleteMessage.mutate(selectedId, { onSuccess: closeMessage });
    } else if (confirm === "clear") {
      actions.clear.mutate(account, { onSuccess: closeMessage });
    } else if (confirm === "backup") {
      actions.deleteBackup.mutate(undefined, {
        onSuccess: () => {
          setSearch("");
          closeMessage();
        },
      });
    }
    setConfirm(null);
  }

  if (unavailable) {
    const failure = status.data?.lastError;
    return (
      <div className="inbox-layout">
        <section className="email-list-panel" aria-label="Local archive">
          <div className="empty-state min-h-96">
            <div className="empty-state-symbol">
              <DatabaseBackup />
            </div>
            <h2>{failure ? "The local archive is unavailable" : "No local backup yet"}</h2>
            <p>
              {failure ??
                "Turn on the local backup in Settings, then saved mail appears here and can be read offline."}
            </p>
            <Button variant="mail" asChild>
              <Link to="/settings">Open Backup settings</Link>
            </Button>
          </div>
        </section>
      </div>
    );
  }

  return (
    <div className={`inbox-layout${mobileReading ? " mobile-reading" : ""}`}>
      <section className="email-list-panel" aria-label="Saved mail">
        <div className="inbox-heading">
          <div>
            <div className="heading-title">
              <h1>Local archive</h1>
              <span className="heading-count">{count}</span>
            </div>
            <p>{activeAccount?.email ?? "Saved copies on this computer"}</p>
          </div>
          <div className="flex items-center gap-1">
            <Button
              variant="toolbar"
              size="sm"
              disabled={savedForAccount === 0}
              onClick={() => setConfirm("clear")}
            >
              Clear
            </Button>
            <IconButton label="Delete the entire backup" onClick={() => setConfirm("backup")}>
              <Trash2 />
            </IconButton>
          </div>
        </div>

        <div className="list-filters archive-filters">
          <div className="relative min-w-0 flex-1">
            <Search
              size={13}
              className="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-muted-foreground"
            />
            <Input
              value={search}
              onChange={(event) => setSearch(event.target.value)}
              placeholder="Search saved mail..."
              aria-label="Search saved mail"
              className="h-8 pl-8 text-xs"
            />
          </div>
        </div>

        <div className="mail-tabs" role="tablist" aria-label="Saved folders">
          {FOLDERS.map((item) => (
            <Button
              key={item.value || "all"}
              role="tab"
              aria-selected={folder === item.value}
              variant="toolbar"
              className={`mail-tab${folder === item.value ? " active" : ""}`}
              onClick={() => setFolder(item.value)}
            >
              {item.label}
            </Button>
          ))}
        </div>

        <div className="email-list">
          {isLoading && messages.length === 0 ? (
            <div className="empty-state min-h-60">
              <Loader2 className="animate-spin" />
              <p>Reading the local archive…</p>
            </div>
          ) : error ? (
            <div className="empty-state min-h-60">
              <div className="empty-state-symbol">
                <Archive />
              </div>
              <h2>Could not read the archive</h2>
              <p>{error instanceof Error ? error.message : String(error)}</p>
            </div>
          ) : messages.length > 0 ? (
            messages.map((message) => (
              <article
                key={message.id}
                className={`email-row${message.unread ? " unread" : ""}${selectedId === message.id ? " selected" : ""}`}
                role="button"
                tabIndex={0}
                aria-label={`${message.sender}: ${message.subject}`}
                aria-current={selectedId === message.id ? "true" : undefined}
                onClick={() => selectMessage(message.id)}
                onKeyDown={(event) => {
                  if (
                    event.target === event.currentTarget &&
                    (event.key === "Enter" || event.key === " ")
                  ) {
                    event.preventDefault();
                    selectMessage(message.id);
                  }
                }}
              >
                <Avatar name={initialsOf(message.sender, message.address)} />
                <div className="email-row-content">
                  <div className="email-row-top">
                    <span className="sender-name">{message.sender}</span>
                    <span className="email-time">{formatReportTime(message.archivedAt)}</span>
                  </div>
                  <h2 className="email-row-subject">{message.subject}</h2>
                  <p className="email-row-preview">{message.preview}</p>
                  <div className="email-row-bottom">
                    <span className="email-tag">{folderTag(message.folder)}</span>
                    <div className="email-row-end">
                      {message.important && (
                        <span className="important" title="Marked important">
                          <Flame size={11} />
                        </span>
                      )}
                      {message.attachment && <Paperclip size={12} aria-label="Has attachment" />}
                      <span
                        className="archive-badge"
                        title={`Saved ${formatReportTime(message.archivedAt)}`}
                      >
                        <Archive size={11} />
                      </span>
                    </div>
                  </div>
                </div>
              </article>
            ))
          ) : (
            <div className="empty-state min-h-96">
              <div className="empty-state-symbol">{search ? <Search /> : <Archive />}</div>
              <h2>{search ? `No saved mail for “${search}”` : "Nothing saved yet"}</h2>
              <p>
                {search
                  ? "Try a different sender, subject, or word from the message."
                  : "Back up a message or a folder from the inbox, then it appears here."}
              </p>
              {!search && (
                <Button variant="mail" asChild>
                  <Link to="/">Back to the inbox</Link>
                </Button>
              )}
            </div>
          )}
        </div>

        <div className="list-footer">
          <span>
            {count ? `${messages.length} of ${count}` : "0 messages"} · saved on this computer
          </span>
          {messages.length < count && (
            <Button
              variant="outline"
              size="sm"
              className="h-7 text-[11px]"
              onClick={() => setLimit((value) => value + 100)}
            >
              Load more
            </Button>
          )}
        </div>
      </section>

      {selectedId ? (
        <section className="reading-panel" aria-label="Saved email">
          {selected.isLoading ? (
            <div className="empty-state">
              <Loader2 className="animate-spin" />
              <p>Opening the saved copy…</p>
            </div>
          ) : detail ? (
            <>
              <div className="reading-toolbar">
                <div className="reading-tools">
                  <IconButton
                    label="Back to saved mail"
                    className="mobile-back"
                    onClick={() => setMobileReading(false)}
                  >
                    <ArrowLeft />
                  </IconButton>
                  <span className="archive-mode-pill">
                    <DatabaseBackup size={12} /> Saved copy
                  </span>
                  <span className="tool-divider" />
                  <IconButton label="Copy message text" onClick={() => void copyText(detail.body)}>
                    <Copy />
                  </IconButton>
                  <IconButton label="Print or save as PDF" onClick={() => window.print()}>
                    <Printer />
                  </IconButton>
                  <IconButton label="Delete this saved copy" onClick={() => setConfirm("message")}>
                    <Trash2 />
                  </IconButton>
                </div>
                <div className="reading-position">
                  <IconButton label="Close saved message" onClick={closeMessage}>
                    <X />
                  </IconButton>
                </div>
              </div>

              <div className="reading-content">
                <div className="email-subject-heading">
                  <h2>{detail.message.subject}</h2>
                </div>
                <div className="message-labels">
                  <span className="email-tag">{folderTag(detail.message.folder)}</span>
                  {detail.message.important && (
                    <span className="email-tag important">Important</span>
                  )}
                  <span className="email-tag">
                    Saved {formatReportTime(detail.message.archivedAt)}
                  </span>
                </div>
                <div className="sender-details">
                  <Avatar
                    name={initialsOf(detail.message.sender, detail.message.address)}
                    size="lg"
                  />
                  <div className="sender-details-main">
                    <div className="sender-details-name">
                      <strong>{detail.message.sender}</strong>
                      <span className="sender-address">&lt;{detail.message.address}&gt;</span>
                    </div>
                    <div className="recipient-line">
                      {detail.message.recipients ? `to ${detail.message.recipients}` : "to me"}
                    </div>
                  </div>
                  <div className="sender-date">{formatReportTime(detail.message.receivedAt)}</div>
                </div>

                <div className="message-body">
                  <MessageBody
                    text={detail.body}
                    {...(detail.bodyHtml ? { html: detail.bodyHtml } : {})}
                    onOpenLink={(url) => openLink.mutate({ url })}
                  />
                </div>

                {!detail.bodyHtml && detail.links.length > 0 && (
                  <div className="message-links">
                    {detail.links.map((link) => (
                      <button
                        key={`${link.label}:${link.url}`}
                        type="button"
                        className="message-link"
                        onClick={() => openLink.mutate({ url: link.url })}
                      >
                        {link.label}
                      </button>
                    ))}
                  </div>
                )}

                {detail.attachments.length > 0 && (
                  <div className="attachments-section">
                    <div className="attachments-heading">
                      <Paperclip size={12} />
                      {detail.attachments.length} attachment
                      {detail.attachments.length === 1 ? "" : "s"}
                      <span>
                        {formatSize(
                          detail.attachments.reduce((total, file) => total + file.size, 0),
                        )}
                      </span>
                    </div>
                    <div className="attachment-grid">
                      {detail.attachments.map((file) => {
                        const stored = file.state === "stored";
                        return (
                          <div className="attachment-card" key={file.id}>
                            <span className="file-symbol">{fileBadge(file)}</span>
                            <div className="attachment-info">
                              <strong title={file.name}>{file.name}</strong>
                              <span>
                                {formatSize(file.size)} ·{" "}
                                {stored ? fileLabel(file) : attachmentState(file.state)}
                              </span>
                            </div>
                            {stored && canPreview(file.name) && (
                              <IconButton
                                label={`Preview ${file.name}`}
                                onClick={() =>
                                  setPreviewRequest({
                                    source: "archive",
                                    messageId: detail.message.id,
                                    attachmentId: file.id,
                                    name: file.name,
                                  })
                                }
                              >
                                <Eye />
                              </IconButton>
                            )}
                            <IconButton
                              label={
                                stored ? `Save ${file.name}` : `${file.name} is not stored locally`
                              }
                              disabled={!stored || actions.saveAttachment.isPending}
                              onClick={() =>
                                actions.saveAttachment.mutate({
                                  messageId: detail.message.id,
                                  attachmentId: file.id,
                                })
                              }
                            >
                              {actions.saveAttachment.isPending ? (
                                <Loader2 className="animate-spin" />
                              ) : (
                                <Download />
                              )}
                            </IconButton>
                          </div>
                        );
                      })}
                    </div>
                  </div>
                )}
              </div>
            </>
          ) : (
            <div className="empty-state">
              <div className="empty-state-symbol">
                <Archive />
              </div>
              <h2>This saved copy is gone</h2>
              <p>It may have been deleted from the archive.</p>
              <Button variant="mail" onClick={closeMessage}>
                Back to saved mail
              </Button>
            </div>
          )}
        </section>
      ) : (
        <section className="reading-panel">
          <div className="empty-state">
            <div className="empty-state-symbol">
              <Archive />
            </div>
            <h2>Read a saved message</h2>
            <p>Pick a message from the list. It opens without Gmail or a network connection.</p>
          </div>
        </section>
      )}

      <Dialog open={confirm !== null} onOpenChange={(open) => !open && setConfirm(null)}>
        <DialogContent>
          <DialogTitle>
            {confirm === "backup"
              ? "Delete the entire local backup?"
              : confirm === "clear"
                ? "Delete every saved message for this account?"
                : "Delete this saved copy?"}
          </DialogTitle>
          <DialogDescription>
            {confirm === "backup"
              ? "The archive database and every saved attachment are removed from this computer. Your mail on Gmail or Outlook is not touched."
              : confirm === "clear"
                ? "Only the local copies are removed. Your mail on Gmail or Outlook is not touched, and sender rules stay in Settings."
                : "The message and its saved attachments are removed from this computer only."}
          </DialogDescription>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setConfirm(null)}>
              Cancel
            </Button>
            <Button
              variant="mail"
              disabled={
                actions.deleteMessage.isPending ||
                actions.clear.isPending ||
                actions.deleteBackup.isPending
              }
              onClick={confirmDelete}
            >
              {confirm === "backup" ? "Delete backup" : "Delete"}
            </Button>
          </div>
        </DialogContent>
      </Dialog>
      <AttachmentPreviewDialog request={previewRequest} onClose={() => setPreviewRequest(null)} />
    </div>
  );
}

function initialsOf(name: string, address: string): string {
  const source = name.trim() || address;
  const parts = source.split(/[\s.@_-]+/).filter(Boolean);
  const letters = parts.slice(0, 2).map((part) => part[0]?.toUpperCase() ?? "");
  return letters.join("") || "?";
}

function attachmentState(state: "metadata" | "too_large" | "failed" | "stored"): string {
  switch (state) {
    case "too_large":
      return "too large to save";
    case "failed":
      return "download failed";
    case "metadata":
      return "not downloaded";
    default:
      return "saved";
  }
}

async function copyText(text: string) {
  try {
    await navigator.clipboard.writeText(text);
    toast.success("Message copied.");
  } catch {
    toast.error("Could not copy the message.");
  }
}
