import { useCallback, useEffect, useRef, useState, type DragEvent, type ReactNode } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import {
  Archive,
  ArrowDownWideNarrow,
  ArrowLeft,
  ArrowUp,
  Ban,
  Check,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  CircleAlert,
  Clock3,
  Copy,
  DatabaseBackup,
  Download,
  Ellipsis,
  ExternalLink,
  Eye,
  FileDown,
  Flame,
  Forward,
  Globe,
  GripVertical,
  Inbox as InboxIcon,
  Loader2,
  Mail,
  MailOpen,
  Maximize2,
  Paperclip,
  Printer,
  RefreshCw,
  Reply,
  ReplyAll,
  Search,
  ShieldAlert,
  ShieldCheck,
  SlidersHorizontal,
  SquarePen,
  Star,
  Tag,
  Trash2,
  Users,
  X,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import {
  DropdownMenu,
  DropdownMenuTrigger,
  DropdownMenuContent,
  DropdownMenuItem,
} from "@/components/ui/dropdown-menu";
import {
  useAccounts,
  useBlockedSenders,
  useBlockSender,
  useBrowsers,
  useDeleteMessagesForever,
  useDownloadAttachment,
  useDraftDetails,
  useEmptyTrash,
  useHasMoreMessages,
  useLabels,
  useLoadMoreMessages,
  useMessageAction,
  useMessages,
  useMessagesLoading,
  useOpenMessageLink,
  useRefreshMessages,
  useSaveMessageText,
  useSendMessage,
  useSendReports,
  useSetMessageLabel,
  useUnblockSender,
  useUnsubscribe,
} from "@/hooks/use-mail-data";
import { useReconnect } from "@/hooks/use-reconnect";
import type { PreviewRequest } from "@/hooks/use-mail-data";
import {
  markSet,
  useArchiveActions,
  useArchiveMarks,
  useArchiveStatus,
  waitForArchiveJob,
} from "@/hooks/use-archive";
import { isTauri } from "@/services";
import type {
  AttachmentMeta,
  BlockedSender,
  Label,
  Mail as MailMessage,
  MessageAction,
  SendReport,
  SendStatus,
} from "@/types/domain";
import { useMail } from "./mail-context";
import { Avatar, FigmaIcon, IconButton } from "./mail-primitives";
import {
  fileBadge,
  fileLabel,
  folderTag,
  formatReportTime,
  formatSize,
  canPreview,
} from "./attachment-utils";
import { AttachmentPreviewDialog } from "./attachment-preview";
import { BlockAddressDialog, BlockedManageDialog, BlockSenderDialog } from "./block-dialogs";
import { domainOf } from "./block-pattern";
import { EmailListSkeleton } from "./email-list-skeleton";
import { refreshFolderFor } from "./folder-keys";
import { INBOX_TYPES } from "./inbox-types";
import { MessageBody } from "./message-body";
import { usePreferences } from "./preferences";
import { RowActions } from "./row-actions.tsx";
import { rowActionsFor, type RowActionId } from "./row-actions";
import { rowSender } from "./row-sender";
import {
  anchorOf,
  groupBySender,
  groupKeyByMessageId,
  shownMessages,
  MIN_GROUP_SIZE,
  type ListEntry,
} from "./sender-groups";
import { SenderGroupHeader, type SenderGroupAction } from "./sender-group.tsx";
import {
  applyGroupOrder,
  groupKeysOf,
  moveGroupKey,
  readGroupOrder,
  writeGroupOrder,
  type GroupOrder,
} from "./sender-group-order";

const SORT_OPTIONS = [
  { value: "newest", label: "Newest first" },
  { value: "oldest", label: "Oldest first" },
  { value: "unread", label: "Unread first" },
  { value: "starred", label: "Starred first" },
  { value: "sender", label: "Sender A–Z" },
  { value: "subject", label: "Subject A–Z" },
];

const FILTER_OPTIONS = ["All messages", "Unread", "Important", "Starred", "Has attachments"];

/** The two keys the Group menu offers, matching `SenderKeyMode`. */
const GROUP_MODES = [
  { value: "address", label: "By address" },
  { value: "site", label: "By site" },
] as const;

/**
 * Stable partition: matching rows first, both halves keeping their order.
 *
 * Inbox types are a grouping, not a second sort, so the manual sort inside each
 * group stays exactly what the person chose.
 */
function leadWith(items: MailMessage[], matches: (message: MailMessage) => boolean): MailMessage[] {
  const lead: MailMessage[] = [];
  const rest: MailMessage[] = [];

  for (const item of items) {
    (matches(item) ? lead : rest).push(item);
  }

  return [...lead, ...rest];
}

export function InboxView() {
  const {
    search,
    setSearch,
    folder,
    setFolder,
    account,
    openCompose,
    selectedMessageId: selectedId,
    setSelectedMessageId: setSelectedId,
  } = useMail();
  const {
    inboxType,
    setInboxType,
    readingLayout,
    groupBySender: groupBySenderPref,
    setGroupBySender,
    groupMode,
    setGroupMode,
  } = usePreferences();
  const singlePane = readingLayout === "single";
  const folderKey = folder.toLowerCase();
  const labelFilter = folder.startsWith("label:") ? folder.slice("label:".length) : null;
  // `Mail.labelIds` holds provider ids, while a sidebar label id is
  // `account:provider`, so the provider part is what messages are matched on.
  const labelProvider = labelFilter ? labelFilter.slice(labelFilter.indexOf(":") + 1) : null;
  // Trash is the only place where the delete control means "for good".
  const inTrash = folderKey === "trash" && !labelFilter;
  // Blocked is a view over Spam, not a provider folder of its own.
  const isBlockedView = folderKey === "blocked" && !labelFilter;
  // Blocked is a view over Spam, and a label is a view over Inbox; neither is a
  // provider folder of its own, so the sidebar key cannot be synced as-is.
  const refreshFolder = refreshFolderFor(folder);
  const accounts = useAccounts();
  const reconnect = useReconnect();
  const messages = useMessages(account, refreshFolder);
  const loading = useMessagesLoading(account, refreshFolder);
  const hasMore = useHasMoreMessages(account, refreshFolder);
  const loadMore = useLoadMoreMessages(account, refreshFolder);
  const refresh = useRefreshMessages(account, refreshFolder);
  const labels = useLabels(account);
  const reports = useSendReports(account);
  const reportByMessage = new Map<string, SendReport>(
    reports
      .filter((report) => report.messageId)
      .map((report) => [report.messageId, report] as const),
  );
  const messageAction = useMessageAction();
  const setMessageLabel = useSetMessageLabel();
  const blockedRules = useBlockedSenders(account);
  const blockSender = useBlockSender();
  const unblockSender = useUnblockSender();
  // The one sender dialog is shared by the reading pane, a row, and a group; a
  // `site` group asks for the domain instead of one address.
  const [blockSeed, setBlockSeed] = useState<{
    address: string;
    senderName?: string;
    domainOnly: boolean;
  } | null>(null);
  const [blockManualOpen, setBlockManualOpen] = useState(false);
  const [blockManageOpen, setBlockManageOpen] = useState(false);
  const archive = useArchiveActions();
  const archiveStatus = useArchiveStatus();
  const archiveMarks = useArchiveMarks(account);
  const archivedIds = markSet(archiveMarks.data);
  const archivedAtById = new Map(
    (archiveMarks.data ?? []).map((mark) => [mark.messageId, mark.archivedAt] as const),
  );
  const archiveRunning = archiveStatus.data?.job?.status === "running";
  const archiveAvailable = archiveStatus.data?.available ?? false;
  // A delete waits here when the selection is not protected yet.
  const [trashWarning, setTrashWarning] = useState<string[] | null>(null);
  // Permanent deletes always ask first: the provider cannot undo them.
  const [confirmPermanent, setConfirmPermanent] = useState<string[] | null>(null);
  const [confirmEmpty, setConfirmEmpty] = useState(false);
  const deleteForever = useDeleteMessagesForever();
  const emptyTrash = useEmptyTrash();
  const [tab, setTab] = useState("All mail");
  const [filter, setFilter] = useState("All messages");
  const [sort, setSort] = useState("newest");
  const [checkedIds, setCheckedIds] = useState<string[]>([]);
  // Row checkboxes stay out of the way until the master checkbox turns
  // selection mode on, so hovering a message never shifts its layout.
  const [selectionMode, setSelectionMode] = useState(false);
  const [mobileReading, setMobileReading] = useState(false);
  // Which sender groups are expanded. Keys are `scope|sender`, so the same
  // sender is independent in every account, folder, and priority section.
  // The state is in memory only; a launch starts with every group collapsed.
  const [openGroups, setOpenGroups] = useState<Set<string>>(() => new Set());
  // A custom group order is a view preference: it persists per scope but never
  // leaves the frontend. `draggedGroup` and `dropGroup` drive the drag styling.
  const [groupOrder, setGroupOrder] = useState<GroupOrder>(() => readGroupOrder());
  const [draggedGroup, setDraggedGroup] = useState<{ scopeKey: string; key: string } | null>(null);
  // The ref mirrors the state for the drag handlers, which can fire before the
  // render that would expose the new state.
  const draggedGroupRef = useRef<{ scopeKey: string; key: string } | null>(null);
  const [dropGroup, setDropGroup] = useState<{
    scopeKey: string;
    key: string;
    after: boolean;
  } | null>(null);
  // Kept above ReadingPane so moving to the next message keeps the overlay up.
  const [readingFullscreen, setReadingFullscreen] = useState(false);
  const toggleReadingFullscreen = useCallback(() => setReadingFullscreen((open) => !open), []);
  // Closing a message only clears the selection: the folder, account, search,
  // and filters are untouched, so the list returns exactly where it was left.
  const closeMessage = useCallback(() => {
    setSelectedId(null);
    setMobileReading(false);
    setReadingFullscreen(false);
  }, [setSelectedId]);

  // In the Gmail-style one-column view, Escape returns to the list. A full-screen
  // message still consumes Escape first, and an open dialog or menu keeps it.
  useEffect(() => {
    if (!singlePane || !selectedId || readingFullscreen) return;

    function onKeyDown(event: KeyboardEvent) {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      if (
        document.querySelector(
          '[data-state="open"][role="dialog"], [data-state="open"][role="menu"], [data-state="open"][role="listbox"]',
        )
      ) {
        return;
      }
      closeMessage();
    }

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [singlePane, selectedId, readingFullscreen, closeMessage]);

  // Which stored rows belong to the folder or label the sidebar selected.
  //
  // Trash is a place, not a label: Gmail keeps a trashed message's Starred,
  // Important, and user labels, but no view other than Trash shows it. Without
  // this guard a message deleted from Important stays visible there.
  //
  // Blocked is checked before every other view for the same reason, and blocked
  // mail is hidden everywhere else: a rule must not leak rows into Starred,
  // Important, a label, or a search result.
  const inFolder = messages.filter((m) => {
    if (m.accountId !== account) return false;
    if (m.folder === "trash") return folderKey === "trash" && !labelFilter;
    if (folderKey === "blocked") return m.blocked;
    if (m.blocked) return false;
    if (labelProvider) return m.labelIds.includes(labelProvider);
    if (folder === "Starred") return m.starred;
    if (folder === "Important") return m.important;
    return m.folder === folderKey;
  });

  const unreadCount = inFolder.filter((m) => m.unread).length;
  // A bulk importance button flips the whole selection only when every checked
  // row already carries the marker.
  const checkedAllImportant =
    checkedIds.length > 0 &&
    messages.filter((m) => checkedIds.includes(m.id)).every((m) => m.important);
  // One predicate for the tab, filter, and search, so the counts and the rows
  // always agree. `keepOpen` lets the open message stay in the list after it is
  // marked read, so opening an unread message never makes the reading pane
  // vanish from under the person; the counts pass false and follow the tab
  // exactly.
  const inView = (m: MailMessage, keepOpen: boolean) => {
    const open = keepOpen && m.id === selectedId;
    if (tab === "Unread" && !m.unread && !open) return false;
    if (filter === "Unread" && !m.unread && !open) return false;
    if (filter === "Has attachments" && !m.attachment) return false;
    if (filter === "Starred" && !m.starred) return false;
    if (filter === "Important" && !m.important) return false;
    return (
      !search ||
      `${rowSender(m).name} ${m.sender} ${m.recipients ?? ""} ${m.subject} ${m.preview}`
        .toLowerCase()
        .includes(search.toLowerCase())
    );
  };
  const matching = inFolder.filter((m) => inView(m, true));
  const viewCount = inFolder.filter((m) => inView(m, false)).length;

  // The list arrives newest first, so a stable sort keeps that order as the base.
  let visible = [...matching];
  switch (sort) {
    case "oldest":
      visible.reverse();
      break;
    case "unread":
      visible.sort((a, b) => Number(b.unread) - Number(a.unread));
      break;
    case "starred":
      visible.sort((a, b) => Number(b.starred) - Number(a.starred));
      break;
    case "sender":
      visible.sort((a, b) => rowSender(a).name.localeCompare(rowSender(b).name));
      break;
    case "subject":
      visible.sort((a, b) => a.subject.localeCompare(b.subject));
      break;
    default:
      break;
  }

  // Gmail's "Inbox type" applies to the Inbox folder only; a label view or any
  // other folder keeps the plain list. The partition is stable, so the manual
  // sort above still decides the order inside each group.
  const isInbox = folderKey === "inbox" && !labelFilter;
  if (isInbox) {
    if (inboxType === "important") visible = leadWith(visible, (m) => m.important);
    if (inboxType === "unread") visible = leadWith(visible, (m) => m.unread);
    if (inboxType === "starred") visible = leadWith(visible, (m) => m.starred);
    if (inboxType === "attachments") visible = leadWith(visible, (m) => m.attachment);
  }

  // Priority Inbox draws Gmail's three default sections. A message can appear in
  // "Important and unread" and "Starred" at once, exactly as Gmail does.
  const prioritySections =
    isInbox && inboxType === "priority"
      ? [
          {
            title: "Important and unread",
            messages: visible.filter((m) => m.important && m.unread),
          },
          { title: "Starred", messages: visible.filter((m) => m.starred) },
          {
            title: "Everything else",
            messages: visible.filter((m) => !(m.important && m.unread) && !m.starred),
          },
        ].filter((section) => section.messages.length > 0)
      : null;

  const selected = visible.find((m) => m.id === selectedId);

  // Sender grouping. It is a view over the same rows: the sort and the inbox
  // type decide the order first, then a run of two or more messages from one
  // sender becomes one collapsed entry. Search always flattens the list, and
  // Sent/Drafts have the account owner as the sender, so grouping says nothing
  // useful there. `groupMode` chooses the full address or the site.
  // Sent/Drafts belong to the account owner, so their rows lead with the `To`
  // header (see `row-sender.ts`).
  const outgoingList = folderKey === "sent" || folderKey === "drafts";
  const groupingAvailable = !outgoingList;
  const groupingOn = groupBySenderPref && !search && groupingAvailable;
  const groupScope = `${account}|${folderKey}`;
  const listEntries =
    groupingOn && !prioritySections
      ? applyGroupOrder(groupBySender(visible, MIN_GROUP_SIZE, groupMode), groupOrder[groupScope])
      : null;
  const sectionGroups =
    groupingOn && prioritySections
      ? prioritySections.map((section) => {
          const scopeKey = `${groupScope}|${section.title}`;
          return {
            section,
            scopeKey,
            entries: applyGroupOrder(
              groupBySender(section.messages, MIN_GROUP_SIZE, groupMode),
              groupOrder[scopeKey],
            ),
          };
        })
      : null;
  const groupIsOpen = (scopeKey: string, key: string) => openGroups.has(`${scopeKey}|${key}`);
  // Navigation walks only what is on screen, so a collapsed group is one step,
  // never twenty hidden messages.
  const navigable = groupingOn
    ? sectionGroups
      ? sectionGroups.flatMap((item) =>
          shownMessages(item.entries, (key) => groupIsOpen(item.scopeKey, key)),
        )
      : listEntries
        ? shownMessages(listEntries, (key) => groupIsOpen(groupScope, key))
        : visible
    : visible;

  const groupKeyById = new Map<string, string>();
  for (const [id, key] of groupKeyByMessageId(listEntries ?? [])) {
    groupKeyById.set(id, `${groupScope}|${key}`);
  }
  for (const item of sectionGroups ?? []) {
    for (const [id, key] of groupKeyByMessageId(item.entries)) {
      groupKeyById.set(id, `${item.scopeKey}|${key}`);
    }
  }
  // The map is rebuilt every render; the ref lets the selection effect read the
  // newest one without re-running when nothing about the selection changed.
  const groupKeyByIdRef = useRef(groupKeyById);
  groupKeyByIdRef.current = groupKeyById;
  const lastOpenedFor = useRef<string | null>(null);
  useEffect(() => {
    if (!selectedId) {
      lastOpenedFor.current = null;
      return;
    }
    // The marker carries the grouping state too: switching grouping on while a
    // message is open reveals its group, but collapsing that group afterwards
    // stays collapsed because the marker does not change.
    const marker = `${selectedId}|${groupingOn}`;
    if (lastOpenedFor.current === marker) return;
    lastOpenedFor.current = marker;
    const key = groupKeyByIdRef.current.get(selectedId);
    // Opening a message (from the bell, a search, or next/previous) reveals its
    // group once; the person can collapse it again afterwards.
    if (!key) return;
    setOpenGroups((prev) => (prev.has(key) ? prev : new Set(prev).add(key)));
  }, [selectedId, groupingOn]);
  // Opening a message reads it, as in Gmail: the unread dot, the tab count, and
  // the Unread view all change at once through the optimistic cache update, and
  // the provider is told in the background. The ref keeps a manual "mark as
  // unread" on the open message from being undone by the next render.
  const markedRead = useRef<string | null>(null);
  useEffect(() => {
    if (!selectedId) {
      markedRead.current = null;
      return;
    }
    if (markedRead.current === selectedId) return;
    const open = messages.find((m) => m.id === selectedId);
    // Wait for the row itself; a message opened from a notification may be
    // selected a render before its cached row is available.
    if (!open) return;
    markedRead.current = selectedId;
    if (!open.unread) return;
    // A read change needs no unarchived warning or selection clearing, so it
    // talks to the mutation directly instead of going through `applyAction`.
    messageAction.mutate({ messageIds: [open.id], action: "read" });
  }, [selectedId, messages, messageAction]);
  // Archiving, trashing, or a folder change can remove the open message while
  // the overlay is up; a later message must not reopen in full screen by surprise.
  useEffect(() => {
    if (!selected) setReadingFullscreen(false);
  }, [selected]);
  const isAllChecked = visible.length > 0 && visible.every((m) => checkedIds.includes(m.id));
  const activeAccount = accounts.find((a) => a.id === account);
  const syncError = activeAccount?.syncError;
  const currentLabel = labelFilter ? labels.find((label) => label.id === labelFilter) : undefined;
  const title = search
    ? "Search results"
    : (currentLabel?.name ?? (isBlockedView ? "Blocked" : folder));
  const actionError = messageAction.error ?? setMessageLabel.error;
  const reconnectLabel = reconnect.pendingCount === 1 ? "Reconnect" : "Reconnect all";

  function applyAction(ids: string[], action: MessageAction): boolean {
    if (ids.length === 0) return false;

    // A delete is only interrupted when an archive is configured and some of
    // the selection is not in it. A missing archive never blocks a normal
    // delete.
    if (action === "trash" && archiveAvailable) {
      const unprotected = ids.filter((id) => !archivedIds.has(id));
      if (unprotected.length > 0) {
        setTrashWarning(ids);
        return false;
      }
    }

    messageAction.mutate({ messageIds: ids, action });
    if (action === "trash" || action === "archive") {
      // Only the affected message may close; a row action on message B must
      // never take message A out of the reading pane.
      setSelectedId((current) => (current && ids.includes(current) ? null : current));
    }
    return true;
  }

  /** Trashes the pending selection without archiving it first. */
  function trashAnyway(ids: string[]) {
    messageAction.mutate({ messageIds: ids, action: "trash" });
    setSelectedId((current) => (current && ids.includes(current) ? null : current));
    setCheckedIds([]);
    setSelectionMode(false);
    setTrashWarning(null);
  }

  /**
   * Starts the backup, waits for it to finish, then trashes the same rows.
   *
   * Trashing first would leave a failed backup with nothing to copy, so the
   * copy is committed before the provider sees the delete.
   */
  async function backupThenTrash(ids: string[]) {
    setTrashWarning(null);
    try {
      const job = await archive.backupMessages.mutateAsync(ids);
      toast("Backing up before deleting…");
      if (!(await waitForArchiveJob(job.jobId))) {
        toast.error("The backup did not finish, so nothing was deleted.");
        return;
      }
      trashAnyway(ids);
    } catch {
      // The mutation already reported the start failure.
    }
  }

  /** Sends the checked rows to the archive, then clears the selection. */
  function backupSelected() {
    if (checkedIds.length === 0) return;
    archive.backupMessages.mutate(checkedIds, {
      onSuccess: () => {
        setCheckedIds([]);
        setSelectionMode(false);
      },
    });
  }

  function runBulk(action: MessageAction) {
    if (!applyAction(checkedIds, action)) return;
    setCheckedIds([]);
    setSelectionMode(false);
  }

  /**
   * The delete control is one button with two meanings: outside Trash it moves
   * mail to Trash, and inside Trash it deletes for good after a confirmation.
   */
  function deleteMessages(ids: string[]) {
    if (ids.length === 0) return;
    if (inTrash) {
      setConfirmPermanent(ids);
      return;
    }
    applyAction(ids, "trash");
  }

  function runBulkDelete() {
    if (checkedIds.length === 0) return;
    deleteMessages(checkedIds);
    if (!inTrash) {
      setCheckedIds([]);
      setSelectionMode(false);
    }
  }

  /**
   * A missing Gmail permission needs a fresh consent, so the toast carries the
   * reconnect action instead of leaving the person to hunt for it.
   */
  function reportDeleteError(error: unknown) {
    const text = error instanceof Error ? error.message : String(error);
    if (/missing the Gmail permission|keep every permission checked/i.test(text)) {
      toast.error(text, {
        action: {
          label: "Reconnect",
          onClick: () => {
            void reconnect.reconnect(account).then((ok) => {
              if (ok) toast.success("Account reconnected. Try Empty Trash again.");
            });
          },
        },
      });
      return;
    }
    toast.error(text);
  }

  /** Removes the confirmed rows from the provider and the cache for good. */
  function deletePermanently(ids: string[]) {
    deleteForever.mutate(ids, {
      onSuccess: (result) => {
        setConfirmPermanent(null);
        setSelectedId((current) => (current && ids.includes(current) ? null : current));
        setCheckedIds((current) => current.filter((id) => !ids.includes(id)));
        setSelectionMode(false);
        if (result.failed > 0) {
          toast.error(
            result.deleted > 0
              ? `Deleted ${result.deleted}; ${result.failed} could not be deleted.`
              : "Nothing was deleted.",
          );
        } else {
          toast.success(
            `Deleted ${result.deleted} message${result.deleted === 1 ? "" : "s"} for good.`,
          );
        }
      },
      onError: (error) => {
        reportDeleteError(error);
      },
    });
  }

  /** Empties the provider's Trash folder after the confirmation. */
  function emptyTrashNow() {
    emptyTrash.mutate(account, {
      onSuccess: (result) => {
        setConfirmEmpty(false);
        setSelectedId(null);
        setCheckedIds([]);
        setSelectionMode(false);
        if (result.failed > 0) {
          toast.error(`${result.deleted} deleted, ${result.failed} could not be deleted.`);
        } else if (result.deleted === 0) {
          toast("Trash was already empty.");
        } else {
          toast.success(
            `Trash emptied — ${result.deleted} message${result.deleted === 1 ? "" : "s"} deleted for good.`,
          );
        }
      },
      onError: (error) => {
        reportDeleteError(error);
      },
    });
  }

  function toggleStar(message: MailMessage) {
    applyAction([message.id], message.starred ? "unstar" : "star");
  }

  function toggleImportant(message: MailMessage) {
    applyAction([message.id], message.important ? "unimportant" : "important");
  }

  /** The local rules that hide one sender: its address rule and its domain rule. */
  function rulesForSender(address: string): BlockedSender[] {
    const value = address.trim().toLowerCase();
    const domain = domainOf(value);
    return blockedRules.filter((rule) =>
      rule.kind === "address" ? rule.pattern === value : rule.pattern === domain,
    );
  }

  /** Opens the one block dialog, prefilled with this sender. */
  function openBlockDialog(message: MailMessage, domainOnly = false) {
    setBlockSeed({
      address: message.address,
      senderName: message.sender,
      domainOnly,
    });
  }

  /**
   * Removes every rule that hides this sender, so one click really unblocks it.
   * Mail already in Spam stays there, exactly as the Manage dialog says.
   */
  async function unblockMessage(message: MailMessage) {
    const rules = rulesForSender(message.address);
    if (rules.length === 0) {
      toast.error("No rule of this account blocks that sender.");
      return;
    }

    try {
      for (const rule of rules) await unblockSender.mutateAsync(rule.id);
      toast.success("Sender unblocked. Mail already in Spam stays there.");
    } catch (cause) {
      toast.error(cause instanceof Error ? cause.message : String(cause));
    }
  }

  /**
   * One hover-bar button. It always goes through the same paths as the reading
   * pane and the bulk toolbar, so the unarchived warning and the permanent
   * delete confirmation keep working.
   */
  function runRowAction(message: MailMessage, id: RowActionId) {
    switch (id) {
      case "archive":
        applyAction([message.id], "archive");
        break;
      case "delete":
        deleteMessages([message.id]);
        break;
      case "toggleRead":
        applyAction([message.id], message.unread ? "read" : "unread");
        break;
      case "toggleImportant":
        toggleImportant(message);
        break;
      case "toggleStar":
        toggleStar(message);
        break;
      case "backup":
        archive.backupMessages.mutate([message.id]);
        break;
      case "block":
        openBlockDialog(message);
        break;
      case "unblock":
        void unblockMessage(message);
        break;
    }
  }

  function toggleChecked(id: string) {
    const next = checkedIds.includes(id)
      ? checkedIds.filter((value) => value !== id)
      : [...checkedIds, id];
    setCheckedIds(next);
    // The picture in a row is its own checkbox: checking any row enters
    // selection mode, and unchecking the last one leaves it.
    setSelectionMode(next.length > 0);
  }

  /** Selects every member of one sender group, or clears them if all are on. */
  function toggleGroupChecked(ids: string[]) {
    const all = ids.length > 0 && ids.every((id) => checkedIds.includes(id));
    const next = all
      ? checkedIds.filter((id) => !ids.includes(id))
      : Array.from(new Set([...checkedIds, ...ids]));
    setCheckedIds(next);
    if (next.length === 0) setSelectionMode(false);
  }

  /**
   * Runs one whole-group action through the same paths as the bulk toolbar, so
   * the unarchived warning and the Trash confirmation still apply. Members that
   * leave the list drop out of the selection.
   */
  function runGroupAction(ids: string[], action: SenderGroupAction) {
    if (action === "block") {
      // A group has no address of its own; the first member's sender is the one
      // the person sees on the header. A `site` group holds several addresses,
      // so its dialog offers the domain rule instead of one address.
      const first = messages.find((message) => message.id === ids[0]);
      if (first) openBlockDialog(first, groupMode === "site");
      return;
    }
    if (action === "trash") deleteMessages(ids);
    else applyAction(ids, action);
    if (checkedIds.length > 0) {
      const next = checkedIds.filter((id) => !ids.includes(id));
      setCheckedIds(next);
      if (next.length === 0) setSelectionMode(false);
    }
  }

  function assignLabel(labelId: string, ids: string[], clearSelection = false) {
    if (ids.length === 0) return;
    setMessageLabel.mutate({ labelId, messageIds: ids, add: true });
    if (clearSelection) {
      setCheckedIds([]);
      setSelectionMode(false);
    }
  }

  function selectMessage(message: MailMessage) {
    setSelectedId(message.id);
    setMobileReading(true);
  }

  /** One row, shared by the main list, the priority sections, and the extra pane. */
  function renderRow(m: MailMessage) {
    const report = m.folder === "sent" ? reportByMessage.get(m.id) : undefined;
    const isChecked = checkedIds.includes(m.id);
    // Sent mail and drafts lead with the `To` header: the owner is the sender,
    // so repeating their name would tell the list nothing.
    const sender = rowSender(m);
    return (
      <article
        className={`email-row${m.unread ? " unread" : ""}${selectedId === m.id ? " selected" : ""}${isChecked ? " checked" : ""}`}
        role="button"
        tabIndex={0}
        aria-label={`${sender.recipient ? "To" : "From"} ${sender.name}: ${m.subject}${m.starred ? ", starred" : ""}${m.important ? ", important" : ""}`}
        aria-current={selectedId === m.id ? "true" : undefined}
        onClick={() => (selectionMode ? toggleChecked(m.id) : selectMessage(m))}
        onKeyDown={(e) => {
          if (e.target === e.currentTarget && (e.key === "Enter" || e.key === " ")) {
            e.preventDefault();
            if (selectionMode) toggleChecked(m.id);
            else selectMessage(m);
          }
        }}
      >
        {/* The picture is the row's own checkbox, whether or not selection
            mode is on: clicking it flips the avatar to a tick, and the flip
            runs the other way when the row is unchecked again. */}
        <div className="email-row-avatar">
          <label className="row-select" onClick={(event) => event.stopPropagation()}>
            <input
              type="checkbox"
              className="row-select-input"
              aria-label={
                isChecked
                  ? `Deselect email ${sender.recipient ? "to" : "from"} ${sender.name}`
                  : `Select email ${sender.recipient ? "to" : "from"} ${sender.name}`
              }
              checked={isChecked}
              onChange={() => toggleChecked(m.id)}
            />
            <span className="row-select-faces">
              <span className="row-select-face row-select-front">
                <Avatar
                  name={sender.recipient ? sender.initials : m.initials}
                  {...(sender.recipient ? {} : m.avatar ? { src: m.avatar } : {})}
                  {...(sender.recipient ? {} : m.tone ? { tone: m.tone } : {})}
                />
              </span>
              <span className="row-select-face row-select-back" aria-hidden="true">
                <Check />
              </span>
            </span>
          </label>
          {(m.starred || m.important) && (
            <span
              className="row-flags"
              aria-hidden="true"
              title={
                m.starred && m.important
                  ? "Starred and important"
                  : m.starred
                    ? "Starred"
                    : "Important"
              }
            >
              {m.starred && <Star />}
              {m.important && <Flame />}
            </span>
          )}
        </div>
        <div className="email-row-content">
          <div className="email-row-top">
            <span className="sender-name">
              {sender.recipient && <span className="sender-to">To:</span>}
              {sender.name}
              {sender.extra > 0 && <span className="sender-more"> +{sender.extra}</span>}
              {m.unread && <span className="unread-dot" />}
            </span>
            <span className="email-time">{m.time}</span>
          </div>
          <h2 className="email-row-subject">{m.subject}</h2>
          <p className="email-row-preview">{m.preview}</p>
          <div className="email-row-bottom">
            {m.label && <span className={`email-tag ${m.label.toLowerCase()}`}>{m.label}</span>}
            <div className="email-row-end">
              {archivedAtById.has(m.id) && (
                <span
                  className="archive-badge"
                  title={`Archived ${formatReportTime(archivedAtById.get(m.id) as string)}`}
                >
                  <Archive size={11} />
                </span>
              )}
              {report && <SendStatePill report={report} />}
              {m.attachment && <Paperclip size={12} aria-label="Has attachment" />}
            </div>
          </div>
        </div>
        {!selectionMode && (
          <RowActions
            actions={rowActionsFor(m, {
              archiveAvailable,
              archiveRunning,
              archivedAt: archivedAtById.get(m.id),
              formatTime: formatReportTime,
            })}
            ownerLabel={`${sender.recipient ? "To" : "From"} ${sender.name}: ${m.subject}`}
            onRun={(id) => runRowAction(m, id)}
          />
        )}
      </article>
    );
  }

  /** Flips one sender group; the key already carries its account/folder scope. */
  function toggleGroup(key: string) {
    setOpenGroups((prev) => {
      const next = new Set(prev);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  }

  /** Starts dragging one group header; drops only land inside the same scope. */
  function startGroupDrag(scopeKey: string, key: string) {
    draggedGroupRef.current = { scopeKey, key };
    setDraggedGroup({ scopeKey, key });
  }

  function overGroupDrag(scopeKey: string, key: string, event: DragEvent<HTMLDivElement>) {
    const dragged = draggedGroupRef.current;
    if (!dragged || dragged.scopeKey !== scopeKey || dragged.key === key) {
      setDropGroup(null);
      return;
    }
    event.preventDefault();
    event.dataTransfer.dropEffect = "move";
    const rect = event.currentTarget.getBoundingClientRect();
    const after = event.clientY > rect.top + rect.height / 2;
    setDropGroup((current) =>
      current && current.scopeKey === scopeKey && current.key === key && current.after === after
        ? current
        : { scopeKey, key, after },
    );
  }

  /** Saves the new group order for this list scope and persists it. */
  function dropGroupOn(
    scopeKey: string,
    key: string,
    entries: ListEntry[],
    event: DragEvent<HTMLDivElement>,
  ) {
    event.preventDefault();
    const dragged = draggedGroupRef.current;
    if (!dragged || dragged.scopeKey !== scopeKey || dragged.key === key) {
      endGroupDrag();
      return;
    }
    const rect = event.currentTarget.getBoundingClientRect();
    const after = event.clientY > rect.top + rect.height / 2;
    const next = moveGroupKey(groupKeysOf(entries), dragged.key, key, after);
    const updated = { ...groupOrder, [scopeKey]: next };
    setGroupOrder(updated);
    writeGroupOrder(updated);
    endGroupDrag();
  }

  function endGroupDrag() {
    draggedGroupRef.current = null;
    setDraggedGroup(null);
    setDropGroup(null);
  }

  /** The date divider above a grouped entry, using the entry's first message. */
  function renderDivider(entry: ListEntry, index: number, entries: ListEntry[]) {
    if (search) return null;
    const anchor = anchorOf(entry);
    const previous = index > 0 ? entries[index - 1] : null;
    let startsDay = index === 0;
    if (!startsDay && previous && anchor.time === "Yesterday") {
      startsDay = anchorOf(previous).time !== "Yesterday";
    }
    if (!startsDay) return null;
    return (
      <div className="date-divider">
        {anchor.time === "Yesterday"
          ? "Yesterday"
          : anchor.time.includes("AM") || anchor.time.includes("PM")
            ? "Today"
            : "Earlier"}
      </div>
    );
  }

  /** One list entry: a plain row, or a header with its body when it is open. */
  function renderEntry(entry: ListEntry, scopeKey: string, index: number, entries: ListEntry[]) {
    if (entry.kind === "message") {
      return (
        <div key={entry.message.id}>
          {renderDivider(entry, index, entries)}
          {renderRow(entry.message)}
        </div>
      );
    }

    const key = `${scopeKey}|${entry.key}`;
    const open = openGroups.has(key);
    const bodyId = `sender-group-body-${key.replace(/[^a-zA-Z0-9_-]+/g, "-")}`;
    const ids = entry.messages.map((m) => m.id);
    const checkedCount = ids.filter((id) => checkedIds.includes(id)).length;
    const checked: "all" | "some" | "none" =
      checkedCount === 0 ? "none" : checkedCount === ids.length ? "all" : "some";
    const actions: SenderGroupAction[] = [];
    if (entry.unread > 0) actions.push("read");
    if (!inTrash) actions.push("archive");
    actions.push("trash");
    // A blocked group is already blocked, and Trash is not where a block is
    // decided; everywhere else the same sender can be blocked from here.
    const first = entry.messages[0];
    if (first && !first.blocked && !inTrash) actions.push("block");
    return (
      <div key={key} className="sender-group">
        {renderDivider(entry, index, entries)}
        <SenderGroupHeader
          group={entry}
          open={open}
          bodyId={bodyId}
          selectionMode={selectionMode}
          checked={checked}
          onToggleChecked={() => toggleGroupChecked(ids)}
          actions={actions}
          onAction={(action) => runGroupAction(ids, action)}
          inTrash={inTrash}
          dragging={draggedGroup?.scopeKey === scopeKey && draggedGroup.key === entry.key}
          dropTarget={
            dropGroup?.scopeKey === scopeKey && dropGroup.key === entry.key
              ? dropGroup.after
                ? "after"
                : "before"
              : null
          }
          onDragStart={() => startGroupDrag(scopeKey, entry.key)}
          onDragOver={(event) => overGroupDrag(scopeKey, entry.key, event)}
          onDrop={(event) => dropGroupOn(scopeKey, entry.key, entries, event)}
          onDragEnd={endGroupDrag}
          onToggle={() => toggleGroup(key)}
        />
        {open && (
          <div className="sender-group-body" id={bodyId}>
            {entry.messages.map((m) => (
              <div key={m.id}>{renderRow(m)}</div>
            ))}
          </div>
        )}
      </div>
    );
  }
  /** The All mail / Unread tabs, shown beside the title in single mode. */
  const tabs = (
    <div className="mail-tabs" role="tablist" aria-label="Email status">
      {["All mail", "Unread"].map((t) => (
        <Button
          key={t}
          role="tab"
          aria-selected={tab === t}
          variant="toolbar"
          className={`mail-tab${tab === t ? " active" : ""}${
            t === "Unread" && unreadCount > 0 ? " has-unread" : ""
          }`}
          onClick={() => setTab(t)}
        >
          {t}
          <span className="tab-number">{t === "All mail" ? inFolder.length : unreadCount}</span>
        </Button>
      ))}
    </div>
  );
  return (
    <div
      className={`inbox-layout${mobileReading || selected ? " mobile-reading" : ""}${
        singlePane ? " single-pane" : ""
      }${singlePane && selected ? " reading-open" : ""}`}
    >
      <section className="email-list-panel" aria-label="Email list">
        <div className="inbox-heading">
          <div>
            <div className="heading-title">
              <h1>{title}</h1>
              <span className={`heading-count${checkedIds.length > 0 ? " selection" : ""}`}>
                {checkedIds.length > 0 ? `${checkedIds.length} selected` : viewCount}
              </span>
            </div>
            <p>
              {search
                ? `Results for “${search}”`
                : activeAccount
                  ? activeAccount.email
                  : "Wednesday, November 25"}
            </p>
          </div>
          {isBlockedView && (
            <div className="heading-actions">
              <Button
                variant="outline"
                size="sm"
                className="block-email-button"
                onClick={() => setBlockManualOpen(true)}
              >
                <Ban size={12} />
                Block email
              </Button>
              <Button
                variant="toolbar"
                className="block-manage-button"
                onClick={() => setBlockManageOpen(true)}
              >
                <SlidersHorizontal />
                Manage
              </Button>
            </div>
          )}
          {/* The one-column view carries the tabs beside the title, so the list
              starts two compact rows lower instead of three. */}
          {singlePane && <div className="heading-tabs">{tabs}</div>}
          {/* Hidden for now: this button opened an inbox options menu with
              Close message, Show unread, and Reset view. All three duplicate
              controls that already exist (the reading pane's X, the Unread
              tab, and the tab/filter/search controls), so the trigger stays in
              the markup in case an inbox-level action needs it later. */}
          <IconButton label="Inbox options" className="inbox-options">
            <Ellipsis />
          </IconButton>
        </div>
        {reconnect.pendingCount > 0 && (
          <div className="reconnect-banner" role="status">
            <ShieldAlert size={12} />
            <span className="reconnect-copy">
              {reconnect.pendingCount === 1
                ? "One account needs to be reconnected."
                : `${reconnect.pendingCount} accounts need to be reconnected.`}
              {reconnect.error && <span className="reconnect-error">{reconnect.error}</span>}
            </span>
            <Button
              variant="outline"
              size="sm"
              disabled={reconnect.reconnecting !== null}
              onClick={() => void reconnect.reconnectAll()}
            >
              <RefreshCw size={12} className={reconnect.reconnecting ? "animate-spin" : ""} />
              {reconnect.reconnecting ? "Waiting…" : reconnectLabel}
            </Button>
          </div>
        )}
        {syncError && (
          <div className="sync-banner" role="status">
            <ShieldAlert size={12} />
            {syncError}
          </div>
        )}
        {actionError && (
          <div className="sync-banner" role="alert">
            <ShieldAlert size={12} />
            {actionError instanceof Error ? actionError.message : String(actionError)}
          </div>
        )}
        <div className="list-tools">
          <input
            type="checkbox"
            className="mail-check"
            aria-label="Select all emails"
            checked={isAllChecked}
            onChange={() => {
              if (isAllChecked) {
                setCheckedIds([]);
                setSelectionMode(false);
              } else {
                setCheckedIds(visible.map((m) => m.id));
                setSelectionMode(true);
              }
            }}
          />
          <IconButton
            label="Refresh inbox"
            disabled={refresh.isPending}
            onClick={() => refresh.mutate()}
          >
            <RefreshCw className={refresh.isPending ? "animate-spin" : ""} />
          </IconButton>
          {inTrash && inFolder.length > 0 && (
            <Button
              variant="toolbar"
              className="empty-trash"
              disabled={emptyTrash.isPending}
              onClick={() => setConfirmEmpty(true)}
            >
              {emptyTrash.isPending ? <Loader2 className="animate-spin" /> : <Trash2 />}
              <span className="empty-trash-label">Empty trash</span>
            </Button>
          )}
          <span className="tool-divider" />
          {checkedIds.length > 0 ? (
            <div className="bulk-tools">
              <IconButton
                label={
                  archiveRunning
                    ? "A backup is already running"
                    : `Back up ${checkedIds.length} selected message${checkedIds.length === 1 ? "" : "s"}`
                }
                disabled={archiveRunning || !archiveAvailable || archive.backupMessages.isPending}
                onClick={backupSelected}
              >
                <DatabaseBackup />
              </IconButton>
              <IconButton label="Archive selected" onClick={() => runBulk("archive")}>
                <Archive />
              </IconButton>
              <IconButton
                label={inTrash ? "Delete selected permanently" : "Delete selected"}
                onClick={runBulkDelete}
              >
                <Trash2 />
              </IconButton>
              <IconButton label="Mark selected as read" onClick={() => runBulk("read")}>
                <MailOpen />
              </IconButton>
              <IconButton label="Mark selected as unread" onClick={() => runBulk("unread")}>
                <Mail />
              </IconButton>
              <IconButton label="Star selected" onClick={() => runBulk("star")}>
                <Star />
              </IconButton>
              <IconButton
                label={
                  checkedAllImportant
                    ? "Mark selected as not important"
                    : "Mark selected as important"
                }
                onClick={() => runBulk(checkedAllImportant ? "unimportant" : "important")}
              >
                <Flame />
              </IconButton>
              <LabelMenu
                labels={labels}
                onSelect={(labelId) => assignLabel(labelId, checkedIds, true)}
                trigger={<Tag />}
                label="Label selected"
              />
              <IconButton
                label="Clear selection"
                onClick={() => {
                  setCheckedIds([]);
                  setSelectionMode(false);
                }}
              >
                <X />
              </IconButton>
            </div>
          ) : (
            <div className="list-filters">
              {isInbox && (
                <DropdownMenu>
                  <DropdownMenuTrigger asChild>
                    <Button variant="toolbar" className="filter-trigger" title="Inbox type">
                      <InboxIcon />
                      <span className="inbox-type-label">Inbox type</span>
                      <ChevronDown />
                    </Button>
                  </DropdownMenuTrigger>
                  <DropdownMenuContent align="end" className="action-menu">
                    {INBOX_TYPES.map((option) => (
                      <DropdownMenuItem
                        key={option.value}
                        onClick={() => setInboxType(option.value)}
                      >
                        {inboxType === option.value ? <Check /> : <span className="w-4" />}
                        {option.label}
                      </DropdownMenuItem>
                    ))}
                  </DropdownMenuContent>
                </DropdownMenu>
              )}
              {/* Filter menu paused: "All messages", "Unread", "Important", and
                  "Starred" all duplicate controls that already exist (the
                  All mail/Unread tabs and the Important/Starred mailboxes).
                  Restore this block when the unique "Has attachments" filter
                  is built; `filter`, `setFilter`, `FILTER_OPTIONS`, and the
                  SlidersHorizontal import are kept for it. */}
              {/*
              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <Button variant="toolbar" className="filter-trigger">
                    <SlidersHorizontal />
                    {filter === "All messages" ? "Filter" : filter}
                    <ChevronDown />
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end" className="action-menu">
                  {FILTER_OPTIONS.map((option) => (
                    <DropdownMenuItem key={option} onClick={() => setFilter(option)}>
                      {filter === option ? <Check /> : <span className="w-4" />}
                      {option}
                    </DropdownMenuItem>
                  ))}
                </DropdownMenuContent>
              </DropdownMenu>
              */}
              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <Button variant="toolbar" className="filter-trigger">
                    <ArrowDownWideNarrow />
                    Sort
                    <ChevronDown />
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end" className="action-menu">
                  {SORT_OPTIONS.map((option) => (
                    <DropdownMenuItem key={option.value} onClick={() => setSort(option.value)}>
                      {sort === option.value ? <Check /> : <span className="w-4" />}
                      {option.value === "sender" && outgoingList ? "Recipient A–Z" : option.label}
                    </DropdownMenuItem>
                  ))}
                </DropdownMenuContent>
              </DropdownMenu>
              {/* A view toggle, not a menu: the list regroups at once and the
                  pressed state is the only thing that changes. */}
              {groupingAvailable && (
                <Button
                  variant="toolbar"
                  className="filter-trigger group-toggle"
                  aria-pressed={groupBySenderPref}
                  title="Group by sender"
                  onClick={() => setGroupBySender(!groupBySenderPref)}
                >
                  <Users />
                  <span className="group-label">Group</span>
                </Button>
              )}
              {groupingAvailable && groupBySenderPref && (
                <DropdownMenu>
                  <DropdownMenuTrigger asChild>
                    <Button
                      variant="toolbar"
                      className="filter-trigger group-mode"
                      title="Group by"
                    >
                      <Globe />
                      <span className="group-mode-label">
                        {groupMode === "site" ? "By site" : "By address"}
                      </span>
                      <ChevronDown />
                    </Button>
                  </DropdownMenuTrigger>
                  <DropdownMenuContent align="end" className="action-menu">
                    {GROUP_MODES.map((option) => (
                      <DropdownMenuItem
                        key={option.value}
                        onClick={() => setGroupMode(option.value)}
                      >
                        {groupMode === option.value ? <Check /> : <span className="w-4" />}
                        {option.label}
                      </DropdownMenuItem>
                    ))}
                  </DropdownMenuContent>
                </DropdownMenu>
              )}
            </div>
          )}
        </div>
        {!singlePane && tabs}
        <div className="email-list">
          {sectionGroups && sectionGroups.length > 0 ? (
            sectionGroups.map(({ section, scopeKey, entries }) => (
              <section key={section.title} className="mail-section">
                <h3 className="mail-section-title">
                  {section.title}
                  <span className="mail-section-count">{section.messages.length}</span>
                </h3>
                {entries.map((entry, index) => renderEntry(entry, scopeKey, index, entries))}
              </section>
            ))
          ) : prioritySections && prioritySections.length > 0 ? (
            prioritySections.map((section) => (
              <section key={section.title} className="mail-section">
                <h3 className="mail-section-title">
                  {section.title}
                  <span className="mail-section-count">{section.messages.length}</span>
                </h3>
                {section.messages.map((m) => (
                  <div key={m.id}>{renderRow(m)}</div>
                ))}
              </section>
            ))
          ) : visible.length > 0 ? (
            listEntries ? (
              listEntries.map((entry, index) => renderEntry(entry, groupScope, index, listEntries))
            ) : (
              visible.map((m, index) => (
                <div key={m.id}>
                  {!search &&
                    (index === 0 ||
                      (m.time === "Yesterday" && visible[index - 1]?.time !== "Yesterday")) && (
                      <div className="date-divider">
                        {m.time === "Yesterday"
                          ? "Yesterday"
                          : m.time.includes("AM") || m.time.includes("PM")
                            ? "Today"
                            : "Earlier"}
                      </div>
                    )}
                  {renderRow(m)}
                </div>
              ))
            )
          ) : loading ? (
            <EmailListSkeleton />
          ) : (
            <div className="empty-state min-h-96">
              <div className="empty-state-symbol">
                {search ? <Search /> : isBlockedView ? <Ban /> : <InboxIcon />}
              </div>
              <h2>
                {search
                  ? "No matching emails"
                  : isBlockedView
                    ? "No blocked mail"
                    : "A little breathing room"}
              </h2>
              <p>
                {search
                  ? `No messages found for “${search}”.`
                  : isBlockedView
                    ? "Mail from blocked senders is moved to Spam and hidden here."
                    : `Your ${title.toLowerCase()} is empty. Enjoy the quiet.`}
              </p>
              {search && (
                <Button variant="link" className="mt-4 text-xs" onClick={() => setSearch("")}>
                  Clear search
                </Button>
              )}
            </div>
          )}
        </div>
        <div className="list-footer">
          <span>
            {viewCount ? `1–${viewCount} of ${viewCount}` : loading ? "Loading…" : "0 messages"}
          </span>
          <span className="flex items-center gap-2">
            {loadMore.isError && (
              <span
                className="max-w-56 truncate text-[10px] text-destructive"
                title={String(loadMore.error)}
              >
                {String(loadMore.error)}
              </span>
            )}
            {hasMore && !search && (
              <Button
                variant="outline"
                size="sm"
                className="h-7 text-[11px]"
                disabled={loadMore.isPending}
                onClick={() => loadMore.mutate()}
              >
                {loadMore.isPending ? "Loading…" : "Load more"}
                <ChevronDown />
              </Button>
            )}
          </span>
        </div>
      </section>
      {selected ? (
        <ReadingPane
          key={selected.id}
          message={selected}
          report={reportByMessage.get(selected.id)}
          onOpenMessage={(id) => {
            const target = messages.find((m) => m.id === id);
            // A bounce lives in Inbox while the sent message that caused it is
            // in Sent, so open the folder that actually holds it first.
            if (target && target.folder !== folderKey) {
              setFolder(folderTag(target.folder));
            }
            setSelectedId(id);
            setMobileReading(true);
          }}
          starred={selected.starred}
          toggleStar={() => toggleStar(selected)}
          important={selected.important}
          toggleImportant={() => toggleImportant(selected)}
          onAction={(action) =>
            action === "trash" ? deleteMessages([selected.id]) : applyAction([selected.id], action)
          }
          onBlock={() => openBlockDialog(selected)}
          onUnblock={() => void unblockMessage(selected)}
          archivedAt={archivedAtById.get(selected.id)}
          onBackup={() => archive.backupMessages.mutate([selected.id])}
          backupDisabled={archiveRunning || !archiveAvailable}
          labels={labels}
          onLabel={(labelId) => assignLabel(labelId, [selected.id])}
          close={closeMessage}
          back={closeMessage}
          fullscreen={readingFullscreen}
          onToggleFullscreen={toggleReadingFullscreen}
          previous={() => {
            const i = navigable.findIndex((m) => m.id === selected.id);
            const prev = navigable[i - 1];
            if (prev) setSelectedId(prev.id);
          }}
          next={() => {
            const i = navigable.findIndex((m) => m.id === selected.id);
            const next = navigable[i + 1];
            if (next) setSelectedId(next.id);
          }}
          position={navigable.findIndex((m) => m.id === selected.id) + 1}
          total={navigable.length}
        />
      ) : (
        <section className="reading-panel">
          <div className="reading-toolbar">
            <span className="text-[10px] text-muted-foreground">
              {activeAccount?.email || "No account selected"}
            </span>
          </div>
          <div className="empty-state">
            <div className="empty-state-symbol">
              <MailOpen />
            </div>
            <h2>No email selected</h2>
            <p>A fresh perspective starts with a little focus.</p>
            <span className="empty-brand">MADE FOR A CALMER INBOX</span>
          </div>
        </section>
      )}
      <Dialog
        open={trashWarning !== null}
        onOpenChange={(open) => {
          if (!open) setTrashWarning(null);
        }}
      >
        <DialogContent>
          <DialogTitle>Delete unprotected messages?</DialogTitle>
          <DialogDescription>
            {trashWarning
              ? `${trashWarning.filter((id) => !archivedIds.has(id)).length} of ${trashWarning.length} selected message${trashWarning.length === 1 ? " is" : "s are"} not in your local backup. Backing up first keeps a copy that survives Trash.`
              : ""}
          </DialogDescription>
          <div className="label-form-actions">
            <Button
              variant="mail"
              disabled={!archiveAvailable || archive.backupMessages.isPending}
              onClick={() => {
                if (trashWarning) void backupThenTrash(trashWarning);
              }}
            >
              <DatabaseBackup size={13} />
              Back up and delete
            </Button>
            <Button
              variant="outline"
              onClick={() => {
                if (trashWarning) trashAnyway(trashWarning);
              }}
            >
              Delete anyway
            </Button>
            <Button variant="ghost" onClick={() => setTrashWarning(null)}>
              Cancel
            </Button>
          </div>
        </DialogContent>
      </Dialog>
      <Dialog
        open={confirmPermanent !== null}
        onOpenChange={(open) => {
          if (!open && !deleteForever.isPending) setConfirmPermanent(null);
        }}
      >
        <DialogContent>
          <DialogTitle>Delete for good?</DialogTitle>
          <DialogDescription>
            {confirmPermanent
              ? `${confirmPermanent.length} message${confirmPermanent.length === 1 ? " will" : "s will"} be deleted permanently from MailFlow and from ${activeAccount?.email ?? "your provider"}. This cannot be undone.`
              : ""}
          </DialogDescription>
          <div className="label-form-actions">
            <Button
              variant="destructive"
              disabled={deleteForever.isPending}
              onClick={() => {
                if (confirmPermanent) deletePermanently(confirmPermanent);
              }}
            >
              {deleteForever.isPending ? <Loader2 className="animate-spin" /> : <Trash2 />}
              Delete permanently
            </Button>
            <Button
              variant="ghost"
              disabled={deleteForever.isPending}
              onClick={() => setConfirmPermanent(null)}
            >
              Cancel
            </Button>
          </div>
        </DialogContent>
      </Dialog>
      <Dialog
        open={confirmEmpty}
        onOpenChange={(open) => {
          if (!open && !emptyTrash.isPending) setConfirmEmpty(false);
        }}
      >
        <DialogContent>
          <DialogTitle>Empty trash?</DialogTitle>
          <DialogDescription>
            Every message in Trash will be deleted permanently from MailFlow and from{" "}
            {activeAccount?.email ?? "your provider"}. This cannot be undone.
          </DialogDescription>
          <div className="label-form-actions">
            <Button variant="destructive" disabled={emptyTrash.isPending} onClick={emptyTrashNow}>
              {emptyTrash.isPending ? <Loader2 className="animate-spin" /> : <Trash2 />}
              Empty trash
            </Button>
            <Button
              variant="ghost"
              disabled={emptyTrash.isPending}
              onClick={() => setConfirmEmpty(false)}
            >
              Cancel
            </Button>
          </div>
        </DialogContent>
      </Dialog>
      {blockSeed && (
        <BlockSenderDialog
          accountId={account}
          address={blockSeed.address}
          {...(blockSeed.senderName ? { senderName: blockSeed.senderName } : {})}
          domainOnly={blockSeed.domainOnly}
          selfAddress={activeAccount?.email}
          onClose={() => setBlockSeed(null)}
        />
      )}
      {blockManualOpen && (
        <BlockAddressDialog accountId={account} onClose={() => setBlockManualOpen(false)} />
      )}
      {blockManageOpen && (
        <BlockedManageDialog
          accountId={account}
          onClose={() => setBlockManageOpen(false)}
          onAdd={() => {
            setBlockManageOpen(false);
            setBlockManualOpen(true);
          }}
        />
      )}
    </div>
  );
}

function ReadingPane({
  message,
  report,
  onOpenMessage,
  starred,
  toggleStar,
  important,
  toggleImportant,
  onAction,
  onBlock,
  onUnblock,
  archivedAt,
  onBackup,
  backupDisabled,
  labels,
  onLabel,
  close,
  back,
  previous,
  next,
  position,
  total,
  fullscreen,
  onToggleFullscreen,
}: {
  message: MailMessage;
  report: SendReport | undefined;
  onOpenMessage: (id: string) => void;
  starred: boolean;
  toggleStar: () => void;
  important: boolean;
  toggleImportant: () => void;
  onAction: (action: MessageAction) => void;
  /** Hides this sender and moves its Inbox mail to Spam. */
  onBlock: () => void;
  /** Removes the rules that hide this sender. */
  onUnblock: () => void;
  /** When this message is already in the local archive. */
  archivedAt: string | undefined;
  onBackup: () => void;
  backupDisabled: boolean;
  labels: Label[];
  onLabel: (labelId: string) => void;
  close: () => void;
  back: () => void;
  previous: () => void;
  next: () => void;
  position: number;
  total: number;
  fullscreen: boolean;
  onToggleFullscreen: () => void;
}) {
  const { openCompose } = useMail();
  const queryClient = useQueryClient();
  const [reply, setReply] = useState<string | null>(null);
  const [detailsOpen, setDetailsOpen] = useState(false);
  const [reportOpen, setReportOpen] = useState(false);
  const [copied, setCopied] = useState(false);
  const [saveNote, setSaveNote] = useState<{ text: string; error: boolean } | null>(null);
  const saveText = useSaveMessageText();
  const sendReply = useSendMessage();
  const draftDetails = useDraftDetails();
  const [replyBody, setReplyBody] = useState("");
  const [replyError, setReplyError] = useState<string | null>(null);
  const [draftError, setDraftError] = useState<string | null>(null);
  const downloadAttachment = useDownloadAttachment();
  const openLink = useOpenMessageLink();
  const unsubscribe = useUnsubscribe();
  const { confirmLinkOpen, linkBrowser } = usePreferences();
  const browsers = useBrowsers();
  const [pendingLink, setPendingLink] = useState<string | null>(null);
  const [linkCopied, setLinkCopied] = useState(false);
  const [unsubscribeNote, setUnsubscribeNote] = useState<{ text: string; error: boolean } | null>(
    null,
  );
  const [downloading, setDownloading] = useState<string | null>(null);
  const [previewRequest, setPreviewRequest] = useState<PreviewRequest | null>(null);
  const [attachmentNote, setAttachmentNote] = useState<{ text: string; error: boolean } | null>(
    null,
  );
  // Escape leaves the overlay, unless a menu or dialog is the thing that should
  // close first.
  useEffect(() => {
    if (!fullscreen) return;

    function onKeyDown(event: KeyboardEvent) {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      if (
        document.querySelector(
          '[data-state="open"][role="dialog"], [data-state="open"][role="menu"], [data-state="open"][role="listbox"]',
        )
      ) {
        return;
      }
      onToggleFullscreen();
    }

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [fullscreen, onToggleFullscreen]);
  const files = message.attachments ?? [];
  const isSample = message.accountId.startsWith("acc_");
  const isSarah = isSample && message.id === "1";
  const isDraft = message.folder === "drafts";
  const isSent = message.folder === "sent";
  // Sent mail belongs to the account owner in `sender`/`address`; the `To`
  // header is the only place that knows who it actually went to.
  const sentRecipients = isSent ? (message.recipients ?? "").trim() : "";
  const replyTarget = sentRecipients || message.address;
  const replyLabel = sentRecipients || message.sender;
  // A sent message is addressed to a bare email more often than to a name, so
  // the greeting falls back to the local part rather than the whole address.
  const replyName = replyLabel.split("<")[0]?.trim() || replyLabel;
  const replyFirstName = replyName.split("@")[0]?.trim().split(/\s+/)[0] || "there";
  const replySubject = /^re:/i.test(message.subject) ? message.subject : `Re: ${message.subject}`;
  const forwardSubject = /^fwd:/i.test(message.subject)
    ? message.subject
    : `Fwd: ${message.subject}`;
  const forwardedBody = `\n\n---------- Forwarded message ----------\nFrom: ${message.sender} <${message.address}>\nDate: ${message.time}\nSubject: ${message.subject}\n\n${message.body ?? message.preview}`;

  function openForward() {
    openCompose("Forward", {
      accountId: message.accountId,
      subject: forwardSubject,
      body: forwardedBody,
    });
  }

  function sendInlineReply() {
    if (!reply || sendReply.isPending) return;
    setReplyError(null);

    if (!replyBody.trim()) {
      setReplyError("Write your reply first.");
      return;
    }

    sendReply.mutate(
      {
        accountId: message.accountId,
        to: replyTarget,
        cc: "",
        bcc: "",
        subject: replySubject,
        body: replyBody,
      },
      {
        onSuccess: () => {
          setReply(null);
          setReplyBody("");
        },
        onError: (cause) => setReplyError(cause instanceof Error ? cause.message : String(cause)),
      },
    );
  }

  /**
   * Reopens a saved draft in the composer.
   *
   * The native layer now returns the draft's own text and rich text, so the
   * editor shows what the mailbox holds even when the cached row is stale. The
   * cached row stays the fallback: `address` there is the sender, not the
   * recipient, so the recipients still come from the native layer.
   */
  async function editDraft() {
    setDraftError(null);

    try {
      const details = await draftDetails.mutateAsync(message.id);
      const body = details.body?.trim()
        ? details.body
        : message.body?.trim()
          ? message.body
          : message.preview;
      const html = details.bodyHtml || message.bodyHtml;
      openCompose("Edit draft", {
        accountId: message.accountId,
        to: details.to,
        cc: details.cc,
        bcc: details.bcc,
        subject: message.subject,
        body,
        ...(html ? { html } : {}),
        draftMessageId: message.id,
      });
    } catch (cause) {
      setDraftError(cause instanceof Error ? cause.message : String(cause));
    }
  }

  // The plain text that copy and save both work from.
  const plainText = `Subject: ${message.subject}\nFrom: ${message.sender} <${message.address}>\nDate: ${message.time}\n\n${message.body ?? message.preview}`;

  async function copyMessage() {
    await copyText(plainText);
    setCopied(true);
    window.setTimeout(() => setCopied(false), 2000);
  }

  async function copyPendingLink() {
    if (!pendingLink) return;
    await copyText(pendingLink);
    setLinkCopied(true);
    window.setTimeout(() => setLinkCopied(false), 2000);
  }

  function saveMessage() {
    setSaveNote(null);
    if (!isTauri()) {
      setSaveNote({ text: "Saving to a file works in the desktop app.", error: true });
      return;
    }
    saveText.mutate(
      { accountId: message.accountId, messageId: message.id },
      {
        onSuccess: (path) => setSaveNote({ text: `Saved to ${path}`, error: false }),
        onError: (error) =>
          setSaveNote({
            text: error instanceof Error ? error.message : String(error),
            error: true,
          }),
      },
    );
  }

  function launchLink(url: string) {
    openLink.mutate(
      { url, ...(linkBrowser ? { browserPath: linkBrowser } : {}) },
      {
        onError: (cause) =>
          setSaveNote({
            text: cause instanceof Error ? cause.message : String(cause),
            error: true,
          }),
      },
    );
  }

  function openMessageLink(url: string) {
    if (confirmLinkOpen) {
      setLinkCopied(false);
      setPendingLink(url);
      return;
    }

    launchLink(url);
  }

  async function unsubscribeFromSender() {
    setUnsubscribeNote(null);

    try {
      const result = await unsubscribe.mutateAsync(message.id);

      // A mailto unsubscribe is a message the person must send themselves.
      if (result.method === "mailto" && result.mailto) {
        openCompose("New message", {
          accountId: message.accountId,
          to: result.mailto,
          subject: "Unsubscribe",
        });
        setUnsubscribeNote({
          text: "Send this message to finish unsubscribing.",
          error: false,
        });
        return;
      }

      setUnsubscribeNote({
        text:
          result.method === "one-click"
            ? "Unsubscribed. Senders often take a few days to stop."
            : "Opened the sender's unsubscribe page.",
        error: false,
      });
    } catch (cause) {
      setUnsubscribeNote({
        text: cause instanceof Error ? cause.message : String(cause),
        error: true,
      });
    }
  }

  async function downloadFile(file: AttachmentMeta): Promise<boolean> {
    setAttachmentNote(null);
    setDownloading(file.id);

    try {
      const path = await downloadAttachment.mutateAsync({
        messageId: message.id,
        attachmentId: file.id,
      });
      setAttachmentNote(
        path
          ? { text: `Saved to ${path}`, error: false }
          : { text: "Download cancelled.", error: false },
      );
      return Boolean(path);
    } catch (cause) {
      setAttachmentNote({
        text: cause instanceof Error ? cause.message : String(cause),
        error: true,
      });
      return false;
    } finally {
      setDownloading(null);
    }
  }

  async function downloadAllFiles(list: AttachmentMeta[]) {
    for (const file of list) {
      const saved = await downloadFile(file);
      if (!saved) break;
    }
  }

  const linkBrowserLabel = linkBrowser
    ? (browsers.data?.find((item) => item.path === linkBrowser)?.name ??
      linkBrowser.split(/[\\/]/).pop() ??
      linkBrowser)
    : "your default browser";

  const sendMeta = sendStateMeta(report);

  return (
    <section
      className={`reading-panel${fullscreen ? " fullscreen" : ""}`}
      aria-label="Email reading area"
    >
      <div className="reading-toolbar">
        <div className="reading-tools">
          <IconButton label="Back to inbox" className="mobile-back" onClick={back}>
            <ArrowLeft />
          </IconButton>
          <IconButton label="Archive email" onClick={() => onAction("archive")}>
            <Archive />
          </IconButton>
          <IconButton
            label={message.folder === "trash" ? "Delete permanently" : "Delete email"}
            onClick={() => onAction("trash")}
          >
            <Trash2 />
          </IconButton>
          {/* One button, not two: the reading pane offers the sender it already
              shows. A manual address has its own home in the Blocked section. */}
          {!isSent && !isDraft && (
            <IconButton
              label={message.blocked ? "Unblock sender" : "Block sender"}
              onClick={message.blocked ? onUnblock : onBlock}
            >
              {message.blocked ? <ShieldCheck /> : <Ban />}
            </IconButton>
          )}
          <span className="tool-divider" />
          <IconButton
            label={message.unread ? "Mark as read" : "Mark as unread"}
            onClick={() => onAction(message.unread ? "read" : "unread")}
          >
            <Mail />
          </IconButton>
          <span className="tool-divider" />
          <LabelMenu labels={labels} onSelect={onLabel} trigger={<Tag />} label="Add to label" />
          <span className="tool-divider" />
          <IconButton
            label={copied ? "Copied" : "Copy message text"}
            onClick={() => void copyMessage()}
            className={copied ? "text-primary" : ""}
          >
            <Copy />
          </IconButton>
          <IconButton
            label="Save message as text"
            onClick={saveMessage}
            disabled={saveText.isPending}
          >
            <FileDown />
          </IconButton>
          <IconButton label="Print or save as PDF" onClick={() => window.print()}>
            <Printer />
          </IconButton>
          <IconButton
            label={archivedAt ? `Archived ${formatReportTime(archivedAt)}` : "Back up this message"}
            disabled={backupDisabled || Boolean(archivedAt)}
            onClick={onBackup}
          >
            <DatabaseBackup />
          </IconButton>
        </div>
        <div className="reading-position">
          <span>
            {position > 0 ? `${position} of ${total}` : `${total} message${total === 1 ? "" : "s"}`}
          </span>
          <IconButton label="Previous email" onClick={previous} disabled={position === 1}>
            <ChevronLeft />
          </IconButton>
          <IconButton label="Next email" onClick={next} disabled={position === total}>
            <ChevronRight />
          </IconButton>
          <span className="tool-divider reading-close" />
          <IconButton label="Close message" className="reading-close" onClick={close}>
            <X />
          </IconButton>
          <span className="tool-divider reading-expand" />
          <IconButton
            label={fullscreen ? "Exit full screen" : "Read in full screen"}
            className="reading-expand"
            aria-pressed={fullscreen}
            onClick={onToggleFullscreen}
          >
            {fullscreen ? <X /> : <Maximize2 />}
          </IconButton>
        </div>
      </div>
      <div className="reading-content">
        {saveNote && (
          <div className={`save-note${saveNote.error ? " error" : ""}`} role="status">
            <span>{saveNote.text}</span>
            <IconButton label="Dismiss" onClick={() => setSaveNote(null)}>
              <X />
            </IconButton>
          </div>
        )}
        <div className="email-subject-heading">
          <h2>{message.subject}</h2>
          <div className="subject-actions">
            <IconButton
              label={starred ? "Remove star" : "Star message"}
              onClick={toggleStar}
              className={starred ? "starred text-primary" : ""}
            >
              <Star />
            </IconButton>
            <IconButton
              label={important ? "Mark as not important" : "Mark as important"}
              onClick={toggleImportant}
              className={important ? "important" : ""}
              aria-pressed={important}
            >
              <Flame />
            </IconButton>
          </div>
        </div>
        <div className="message-labels">
          <span className="email-tag">{folderTag(message.folder)}</span>
          {labels
            .filter((label) => message.labelIds.includes(label.providerId))
            .map((label) => (
              <span
                key={label.id}
                className="email-tag label-chip"
                style={label.color ? { borderColor: label.color, color: label.color } : undefined}
              >
                {label.name}
              </span>
            ))}
        </div>
        <div className="sender-details">
          <Avatar
            name={message.initials}
            {...(message.avatar ? { src: message.avatar } : {})}
            {...(message.tone ? { tone: message.tone } : {})}
            size="lg"
          />
          <div className="sender-details-main">
            <div className="sender-details-name">
              <strong>{message.sender}</strong>
              <span className="sender-address">&lt;{message.address}&gt;</span>
            </div>
            <div className="recipient-line">
              {isDraft
                ? "Draft"
                : isSent && message.recipients
                  ? `to ${message.recipients}`
                  : "to me"}
              {!isDraft && isSarah && ", Alex Morgan"}
              <IconButton
                label="Message details"
                className="h-3 w-3"
                onClick={() => setDetailsOpen(!detailsOpen)}
              >
                <ChevronDown />
              </IconButton>
            </div>
          </div>
          <div className="sender-date">{message.time}</div>
        </div>
        {isSent && (
          <div className={`delivery-banner ${sendMeta.tone}`}>
            <span className="delivery-banner-icon">
              <SendStateIcon tone={sendMeta.tone} />
            </span>
            <div className="delivery-banner-copy">
              <strong>{sendMeta.label}</strong>
              <span>{sendMeta.banner}</span>
            </div>
            <Button
              variant="outline"
              size="sm"
              onClick={() => {
                // A bounce arrives with the Inbox sync, so ask for the newest
                // report before showing it rather than trusting a stale list.
                void queryClient.invalidateQueries({ queryKey: ["send-reports"] });
                setReportOpen(true);
              }}
            >
              <ShieldCheck size={12} />
              Delivery report
            </Button>
          </div>
        )}
        {detailsOpen && (
          <div className="mt-4 rounded-md border bg-sidebar p-4 text-[10px] leading-7 text-muted-foreground">
            <p>
              <strong>From:</strong> {message.sender} &lt;{message.address}&gt;
            </p>
            <p>
              <strong>To:</strong> {message.recipients || "me"}
            </p>
            {isSarah && (
              <p>
                <strong>Cc:</strong> Alex Morgan &lt;alex@acme.co&gt;
              </p>
            )}
            <p>
              <strong>Date:</strong> {message.time}
            </p>
          </div>
        )}
        {message.unsubscribe && (
          <div className="unsubscribe-bar">
            <div className="unsubscribe-copy">
              <strong>Mailing list</strong>
              <span>This message offers a way to stop receiving it.</span>
            </div>
            <Button
              variant="outline"
              size="sm"
              onClick={() => void unsubscribeFromSender()}
              disabled={unsubscribe.isPending}
            >
              {unsubscribe.isPending ? "Unsubscribing…" : "Unsubscribe"}
            </Button>
          </div>
        )}
        {unsubscribeNote && (
          <div className={`save-note${unsubscribeNote.error ? " error" : ""}`} role="status">
            <span>{unsubscribeNote.text}</span>
            <IconButton label="Dismiss" onClick={() => setUnsubscribeNote(null)}>
              <X />
            </IconButton>
          </div>
        )}
        <div className="message-body">
          {message.body || message.bodyHtml ? (
            <MessageBody
              text={message.body ?? ""}
              {...(message.bodyHtml ? { html: message.bodyHtml } : {})}
              onOpenLink={openMessageLink}
            />
          ) : !isSample ? (
            <p className="text-muted-foreground">This message has no text to display.</p>
          ) : isSarah ? (
            <>
              <p>Hi William,</p>
              <p>
                I’m excited to share the latest round of designs for the website redesign. We’ve
                brought together all the feedback from our last conversation, and things are looking
                really good.
              </p>
              <p>Here’s what’s new in this round:</p>
              <ul>
                <li>
                  <strong>A refreshed homepage</strong> with a clearer story and a more intentional
                  layout.
                </li>
                <li>
                  <strong>Updated product pages</strong> that give the details a little more room to
                  breathe.
                </li>
                <li>
                  <strong>A refined mobile experience</strong> to keep everything feeling seamless.
                </li>
              </ul>
              <p>
                I’ve attached the design overview and the Figma file below. When you have a moment,
                I’d love to hear your thoughts — especially on the new homepage direction.
              </p>
              <p>
                Could you send over your feedback by <strong>Friday, November 27</strong>? That
                should give us plenty of time to make the final refinements before the handoff.
              </p>
              <p>Thanks as always. Looking forward to hearing what you think!</p>
            </>
          ) : (
            <SampleMessage message={message} />
          )}
          {isSample && (
            <div className="signature">
              Best,<strong>{message.sender}</strong>
              <span>{isSarah ? "Senior Product Designer · Form Studio" : message.address}</span>
              {isSarah && (
                <div className="signature-brand">
                  <svg viewBox="0 0 20 20" fill="none" aria-hidden="true">
                    <path
                      d="M3 17V3h14v5H8v3h7v4H8v2"
                      stroke="currentColor"
                      strokeWidth="2.5"
                      strokeLinejoin="round"
                    />
                  </svg>
                  form studio<span className="ml-1">Thoughtful by design.</span>
                </div>
              )}
            </div>
          )}
        </div>
        {!message.bodyHtml && (message.links?.length ?? 0) > 0 && (
          <div className="message-links">
            {(message.links ?? []).map((link) => (
              <button
                key={`${link.label}:${link.url}`}
                type="button"
                className="message-link"
                onClick={() => openMessageLink(link.url)}
              >
                {link.label}
              </button>
            ))}
          </div>
        )}
        {message.attachment &&
          (!isSample ? (
            <div className="attachments-section">
              <div className="attachments-heading">
                <Paperclip size={12} />
                {files.length === 0
                  ? "Attachments"
                  : `${files.length} attachment${files.length === 1 ? "" : "s"}`}
                <span>
                  {files.length === 0
                    ? "Included with this message"
                    : formatSize(files.reduce((total, file) => total + file.size, 0))}
                </span>
                {files.length > 1 && (
                  <Button
                    variant="toolbar"
                    className="download-all"
                    disabled={downloading !== null}
                    onClick={() => void downloadAllFiles(files)}
                  >
                    <Download size={12} />
                    {downloading !== null ? "Downloading…" : "Download all"}
                  </Button>
                )}
              </div>
              {files.length > 0 && (
                <div className="attachment-grid">
                  {files.map((file) => (
                    <div className="attachment-card" key={file.id}>
                      <span className="file-symbol">{fileBadge(file)}</span>
                      <div className="attachment-info">
                        <strong title={file.name}>{file.name}</strong>
                        <span>
                          {formatSize(file.size)} · {fileLabel(file)}
                        </span>
                      </div>
                      {canPreview(file.name) && (
                        <IconButton
                          label={`Preview ${file.name}`}
                          onClick={() =>
                            setPreviewRequest({
                              source: "mail",
                              messageId: message.id,
                              attachmentId: file.id,
                              name: file.name,
                            })
                          }
                        >
                          <Eye />
                        </IconButton>
                      )}
                      <IconButton
                        label={`Download ${file.name}`}
                        disabled={downloading !== null}
                        onClick={() => void downloadFile(file)}
                      >
                        {downloading === file.id ? (
                          <Loader2 className="animate-spin" />
                        ) : (
                          <Download />
                        )}
                      </IconButton>
                    </div>
                  ))}
                </div>
              )}
              {attachmentNote && (
                <div
                  className={`save-note attachment-note${attachmentNote.error ? " error" : ""}`}
                  role="status"
                >
                  <span>{attachmentNote.text}</span>
                  <IconButton label="Dismiss" onClick={() => setAttachmentNote(null)}>
                    <X />
                  </IconButton>
                </div>
              )}
            </div>
          ) : (
            <div className="attachments-section">
              <div className="attachments-heading">
                <Paperclip size={12} /> {isSarah ? "2 attachments" : "1 attachment"}
                <span>{isSarah ? "4.8 MB" : "2.4 MB"}</span>
                <Button variant="toolbar" className="download-all" disabled>
                  <Download size={12} />
                  Download all
                </Button>
              </div>
              <div className="attachment-grid">
                <div className="attachment-card">
                  <span className="file-symbol">PDF</span>
                  <div className="attachment-info">
                    <strong>
                      {isSarah ? "Website_Design_Overview.pdf" : "November_Report.pdf"}
                    </strong>
                    <span>2.4 MB · PDF document</span>
                  </div>
                  <IconButton label="Download PDF" disabled>
                    <Download />
                  </IconButton>
                </div>
                {isSarah && (
                  <div className="attachment-card">
                    <span className="file-symbol figma">
                      <FigmaIcon />
                    </span>
                    <div className="attachment-info">
                      <strong>Website_Redesign_v3.fig</strong>
                      <span>2.4 MB · Figma file</span>
                    </div>
                    <IconButton label="Download Figma file" disabled>
                      <Download />
                    </IconButton>
                  </div>
                )}
              </div>
            </div>
          ))}
        {isDraft ? (
          <div className="reply-actions draft-actions">
            <Button
              variant="mail"
              onClick={() => void editDraft()}
              disabled={draftDetails.isPending}
            >
              <SquarePen />
              {draftDetails.isPending ? "Opening…" : "Edit draft"}
            </Button>
            <Button variant="outline" onClick={() => onAction("trash")}>
              <Trash2 />
              Discard draft
            </Button>
            {draftError && (
              <p className="inline-reply-error" role="alert">
                {draftError}
              </p>
            )}
          </div>
        ) : reply ? (
          <div className="inline-reply">
            <div className="inline-reply-top">
              <Reply size={13} />
              {reply === "Reply all"
                ? `To ${replyLabel}${isSarah ? ", Alex Morgan" : ""}`
                : `To ${replyLabel}`}
              <IconButton
                label="Close reply"
                className="ml-auto h-5 w-5"
                onClick={() => setReply(null)}
              >
                <X />
              </IconButton>
            </div>
            <textarea
              aria-label="Reply message"
              placeholder={`Hi ${replyFirstName},`}
              value={replyBody}
              onChange={(e) => setReplyBody(e.target.value)}
            />
            {replyError && (
              <div className="inline-reply-error" role="alert">
                {replyError}
              </div>
            )}
            <div className="inline-reply-footer">
              <Button
                variant="mail"
                size="sm"
                onClick={sendInlineReply}
                disabled={sendReply.isPending}
              >
                <ArrowUp size={12} />
                {sendReply.isPending ? "Sending…" : "Send"}
              </Button>
              <IconButton label="Discard reply" onClick={() => setReply(null)}>
                <Trash2 />
              </IconButton>
            </div>
          </div>
        ) : (
          <div className="reply-actions">
            <Button variant="outline" onClick={() => setReply("Reply")}>
              <Reply />
              Reply
            </Button>
            <Button variant="outline" onClick={() => setReply("Reply all")}>
              <ReplyAll />
              Reply all
            </Button>
            <Button variant="outline" onClick={openForward}>
              <Forward />
              Forward
            </Button>
            <Button
              variant="outline"
              onClick={() =>
                openCompose("New message", {
                  accountId: message.accountId,
                  to: replyTarget,
                })
              }
            >
              <SquarePen />
              Send new
            </Button>
          </div>
        )}
      </div>

      <Dialog
        open={pendingLink !== null}
        onOpenChange={(open) => {
          if (!open) {
            setPendingLink(null);
            setLinkCopied(false);
          }
        }}
      >
        <DialogContent className="link-confirm">
          <DialogTitle>Open this link?</DialogTitle>
          <DialogDescription>
            This link will open in {linkBrowserLabel}. Check the address before continuing.
          </DialogDescription>
          <p className="link-confirm-url" dir="ltr">
            {pendingLink}
          </p>
          <div className="link-confirm-actions">
            <Button variant="outline" onClick={() => void copyPendingLink()}>
              {linkCopied ? <Check size={13} /> : <Copy size={13} />}
              {linkCopied ? "Copied" : "Copy link"}
            </Button>
            <Button
              variant="mail"
              onClick={() => {
                if (pendingLink) launchLink(pendingLink);
                setPendingLink(null);
              }}
            >
              <ExternalLink size={13} />
              Open link
            </Button>
            <Button variant="ghost" onClick={() => setPendingLink(null)}>
              Cancel
            </Button>
          </div>
        </DialogContent>
      </Dialog>

      <Dialog open={reportOpen} onOpenChange={setReportOpen}>
        <DialogContent className="delivery-report">
          <DialogTitle>Delivery report</DialogTitle>
          <DialogDescription>
            What the provider recorded, and any bounce it reported later.
          </DialogDescription>

          <div className={`delivery-status ${sendMeta.tone}`}>
            <span className="delivery-status-icon">
              <SendStateIcon tone={sendMeta.tone} />
            </span>
            <div>
              <strong>{sendMeta.label}</strong>
              <span>{sendMeta.detail}</span>
            </div>
          </div>

          <dl className="delivery-facts">
            <div>
              <dt>To</dt>
              <dd>{report?.recipients || message.recipients || "me"}</dd>
            </div>
            {report?.cc && (
              <div>
                <dt>Cc</dt>
                <dd>{report.cc}</dd>
              </div>
            )}
            {report?.bcc && (
              <div>
                <dt>Bcc</dt>
                <dd>{report.bcc}</dd>
              </div>
            )}
            <div>
              <dt>Subject</dt>
              <dd>{report?.subject || message.subject}</dd>
            </div>
            <div>
              <dt>Sent</dt>
              <dd>{report ? formatReportTime(report.createdAt) : "Not recorded"}</dd>
            </div>
            {report?.providerId && (
              <div>
                <dt>Message id</dt>
                <dd dir="ltr">{report.providerId}</dd>
              </div>
            )}
            {report?.status === "bounced" && report.bounceRecipients && (
              <div>
                <dt>Failed recipient</dt>
                <dd>{report.bounceRecipients}</dd>
              </div>
            )}
            {report?.status === "bounced" && report.bounceStatus && (
              <div>
                <dt>SMTP status</dt>
                <dd dir="ltr">{report.bounceStatus}</dd>
              </div>
            )}
            {report?.status === "bounced" && report.bounceDetail && (
              <div>
                <dt>Diagnostic</dt>
                <dd dir="ltr">{report.bounceDetail}</dd>
              </div>
            )}
            {report?.status === "failed" && report.error && (
              <div>
                <dt>Error</dt>
                <dd>{report.error}</dd>
              </div>
            )}
          </dl>

          {sendMeta.tone !== "failed" && (
            <p className="delivery-note">
              Acceptance is not delivery. Personal accounts have no read receipt or final-delivery
              confirmation, so a bounce is the only failure signal — and no bounce does not prove
              the message arrived.
            </p>
          )}

          <div className="delivery-actions">
            {report?.bounceMessageId && (
              <Button
                variant="outline"
                onClick={() => {
                  onOpenMessage(report.bounceMessageId);
                  setReportOpen(false);
                }}
              >
                <ExternalLink size={13} />
                Open bounce email
              </Button>
            )}
            <Button variant="mail" onClick={() => setReportOpen(false)}>
              Close
            </Button>
          </div>
        </DialogContent>
      </Dialog>
      <AttachmentPreviewDialog request={previewRequest} onClose={() => setPreviewRequest(null)} />
    </section>
  );
}

type SendStateMeta = {
  tone: SendStatus | "unknown";
  label: string;
  short: string;
  banner: string;
  detail: string;
};

/**
 * The words and colour behind one send state.
 *
 * Gmail's API only confirms that it accepted a message; a delivery failure
 * arrives later as a bounce message, and nothing reports a read. The copy says
 * exactly that instead of promising more than Gmail can.
 */
function sendStateMeta(report?: SendReport): SendStateMeta {
  switch (report?.status) {
    case "accepted":
      return {
        tone: "accepted",
        label: "Accepted",
        short: "Accepted",
        banner: "The provider accepted the message and filed it in Sent.",
        detail: "A delivery failure would arrive later as a bounce email.",
      };
    case "bounced":
      return {
        tone: "bounced",
        label: "Delivery failed",
        short: "Bounced",
        banner: report?.bounceRecipients
          ? `The recipient's server rejected this message for ${report.bounceRecipients}.`
          : "The recipient's server rejected this message.",
        detail: "The bounce email below carries the SMTP status the receiving server returned.",
      };
    case "failed":
      return {
        tone: "failed",
        label: "Send failed",
        short: "Failed",
        banner: report?.error || "The message was not accepted by the provider.",
        detail: "The request never became a sent message, so nothing was delivered.",
      };
    case "pending":
      return {
        tone: "pending",
        label: "Pending",
        short: "Pending",
        banner: "MailFlow is waiting for the provider to confirm this message.",
        detail: "The app may have closed mid-send. Check Sent in Gmail before sending again.",
      };
    default:
      return {
        tone: "unknown",
        label: "No report linked",
        short: "No report",
        banner: "No send record is linked to this message.",
        detail:
          "MailFlow records the sends it performs. Gmail links its Sent copy automatically; Graph does not.",
      };
  }
}

function SendStateIcon({ tone }: { tone: SendStatus | "unknown" }) {
  if (tone === "accepted") return <ShieldCheck size={14} />;
  if (tone === "bounced" || tone === "failed") return <CircleAlert size={14} />;
  if (tone === "pending") return <Clock3 size={14} />;
  return <ShieldAlert size={14} />;
}

/** A compact state pill for a Sent row in the list. */
function SendStatePill({ report }: { report: SendReport }) {
  const meta = sendStateMeta(report);

  return (
    <span className={`send-state ${meta.tone}`} title={`${meta.label}. ${meta.banner}`}>
      <span className="send-state-dot" />
      {meta.short}
    </span>
  );
}

function LabelMenu({
  labels,
  onSelect,
  trigger,
  label,
}: {
  labels: Label[];
  onSelect: (labelId: string) => void;
  trigger: ReactNode;
  label: string;
}) {
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button
          variant="toolbar"
          size="icon"
          className="icon-button"
          aria-label={label}
          title={label}
        >
          {trigger}
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="action-menu">
        {labels.length === 0 ? (
          <div className="label-menu-empty">No labels yet. Create one in the sidebar.</div>
        ) : (
          labels.map((item) => (
            <DropdownMenuItem key={item.id} onClick={() => onSelect(item.id)}>
              <span
                className="label-dot"
                style={item.color ? { background: item.color } : undefined}
              />
              {item.name}
            </DropdownMenuItem>
          ))
        )}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/**
 * Copies text with the async clipboard, falling back to a hidden textarea for
 * older webviews that block `navigator.clipboard` on file:// pages.
 */
async function copyText(value: string) {
  try {
    await navigator.clipboard.writeText(value);
  } catch {
    const area = document.createElement("textarea");
    area.value = value;
    area.style.position = "fixed";
    area.style.opacity = "0";
    document.body.appendChild(area);
    area.select();
    document.execCommand("copy");
    area.remove();
  }
}

function SampleMessage({ message }: { message: MailMessage }) {
  const copy: Record<string, string[]> = {
    2: [
      "Hey William,",
      "Hope your week is off to a great start! I’d love to find a little time to catch up and hear how everything is going with the new website.",
      "Are you free for a coffee on Thursday afternoon? The place around the corner from the studio does a great flat white.",
      "Let me know what works for you. It would be great to reconnect!",
    ],
    3: [
      "Hi William,",
      "Great work happens when everything clicks. This month, we’ve made a few thoughtful updates to help your team stay connected.",
      "Your workspace now brings project updates and team conversations a little closer together, so you can spend more time doing the work that matters.",
      "Here’s to a productive week.",
    ],
    4: [
      "Hi team,",
      "Sharing our performance highlights and key takeaways for Q4. There’s a lot of good progress to celebrate, especially across our latest campaigns.",
      "Organic traffic is up 24%, and the launch campaign exceeded our target by 18%. The full breakdown and recommendations are in the attached report.",
      "Let’s take a look together at our next team meeting. Thanks for all your hard work!",
    ],
    5: [
      "Hey William,",
      "Found a new place downtown. You’ll love the coffee, and there’s a great little bookshop right next door.",
      "Fancy meeting there around 10 on Sunday? I’ll save you a seat by the window.",
    ],
    6: [
      "Hello, William!",
      "Your monthly dose of design inspiration is here. From beautifully simple interfaces to the little details that make a product feel great, there’s plenty to explore.",
      "We’ve also rounded up a few community favorites we think deserve a spot in your next project.",
      "Keep making good things.",
    ],
    7: [
      "Hi William,",
      "Please find the invoice attached for this month’s work. Thank you for another great month of collaboration.",
      "The invoice includes a breakdown of the deliverables and our agreed project milestones. Let me know if you need any additional details.",
      "Looking forward to the next phase!",
    ],
    8: [
      "Your week in review",
      "12 issues completed. 3 projects moved forward. Your team made meaningful progress this week.",
      "The website redesign is on track, with the final review scheduled for Friday. Thanks for keeping the momentum going.",
    ],
    9: [
      "Hi William,",
      "Everything is wrapped up and ready to share. The final brand guidelines include the updated color palette, typography, and all the assets we discussed.",
      "It’s been a pleasure bringing this together. I can’t wait to see the brand out in the world.",
    ],
    10: [
      "Hi William,",
      "A few thoughts ahead of next week’s workshop. I’ve been reflecting on what’s working well and where we might make things a little simpler.",
      "I’d love to hear your perspective before we meet. No rush — whenever you have a quiet moment.",
      "Have a great rest of your week.",
    ],
  };
  return (
    <>
      {(copy[message.id] ?? ["Hi William,", message.preview]).map((p, index) => (
        <p key={index}>{p}</p>
      ))}
    </>
  );
}
