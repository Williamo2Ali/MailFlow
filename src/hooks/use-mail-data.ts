import { useEffect } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { toast } from "sonner";

import {
  accounts as sampleAccounts,
  messages as sampleMessages,
} from "@/components/mail/mail-data";
import { isTauri, mailService } from "@/services";
import type {
  Account,
  AccountSelection,
  BlockedSender,
  BlockResult,
  Label,
  Mail,
  MessageAction,
  NotificationSettings,
  OutgoingMail,
  ProviderKind,
  SendReport,
} from "@/types/domain";

/** The cache key suffix for rows read without the network. */
const CACHED_SUFFIX = "@cached";

/** Options shared by every reader of the account list. */
function accountsQueryOptions() {
  return {
    queryKey: ["accounts"] as const,
    queryFn: () => mailService.listAccounts(),
  };
}

/** Options shared by the list and the loading state for one account and folder. */
function messagesQueryOptions(accountId: AccountSelection, folder: string) {
  return {
    queryKey: ["messages", accountId, folder] as const,
    queryFn: () => mailService.listMessages({ accountId, folder }),
    // No account is selected until the list resolves, and an empty id must not
    // become a request for every account's mail.
    enabled: accountId !== "",
    staleTime: 15_000,
  };
}

/**
 * Reads accounts through the service boundary.
 *
 * The browser preview falls back to the bundled samples so the UI never flashes
 * empty. The desktop window must not: fake accounts would briefly become the
 * selected account and send a pointless request for mail that cannot exist.
 */
export function useAccounts(): Account[] {
  const { data } = useQuery(accountsQueryOptions());

  return data ?? (isTauri() ? [] : sampleAccounts);
}

/**
 * Reads every cached message for the selection.
 *
 * The native layer refreshes the requested folder first, then returns all rows
 * it has cached, so switching folders never discards another folder's mail.
 * While that sync runs, the rows the last session stored paint at once.
 */
export function useMessages(accountId: AccountSelection, folder = "inbox"): Mail[] {
  const accounts = useAccounts();
  const usingSamples = accounts.length > 0 && accounts.every((a) => a.id.startsWith("acc_"));
  const placeholder = usingSamples
    ? accountId === "all"
      ? sampleMessages
      : sampleMessages.filter((m) => m.accountId === accountId)
    : undefined;

  const fresh = useQuery({
    ...messagesQueryOptions(accountId, folder),
    ...(placeholder ? { placeholderData: placeholder } : {}),
  });

  // What the last session stored, read without the network. Only needed until
  // the sync answers; the data stays in the cache afterwards.
  const cached = useQuery({
    queryKey: ["messages", accountId, CACHED_SUFFIX] as const,
    queryFn: () => mailService.listCachedMessages(accountId),
    enabled: accountId !== "" && fresh.data === undefined,
    staleTime: Infinity,
  });

  return fresh.data ?? cached.data ?? [];
}

/**
 * True while a list has nothing to show yet because the first load is still
 * running (the accounts, or the first sync of this account and folder). Later
 * background refreshes do not count, so the skeleton never flickers.
 */
export function useMessagesLoading(accountId: AccountSelection, folder = "inbox"): boolean {
  const accounts = useQuery(accountsQueryOptions());
  const fresh = useQuery(messagesQueryOptions(accountId, folder));

  return accounts.isPending || (accountId !== "" && fresh.isPending);
}

/** Reports the account the interface shows, so background work follows it. */
export function useReportActiveAccount(accountId: string) {
  useEffect(() => {
    void mailService.setActiveAccount(accountId || null).catch(() => undefined);
  }, [accountId]);
}

/** Refreshes the newest page of a folder now, bypassing the 20 s throttle. */
export function useRefreshMessages(accountId: AccountSelection, folder = "inbox") {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: () => mailService.listMessages({ accountId, folder, refresh: true }),
    onSuccess: (messages) => {
      queryClient.setQueryData(["messages", accountId, folder], messages);
      void queryClient.invalidateQueries({ queryKey: ["messages-more", accountId, folder] });
      void queryClient.invalidateQueries({ queryKey: ["accounts"] });
    },
  });
}

/** Whether Gmail still holds older messages in this folder. */
export function useHasMoreMessages(accountId: AccountSelection, folder = "inbox"): boolean {
  const { data } = useQuery({
    queryKey: ["messages-more", accountId, folder],
    queryFn: () => mailService.hasMoreMessages(accountId, folder),
    staleTime: 15_000,
  });

  return data ?? false;
}

/**
 * Loads the next older page and swaps the full list into the cache.
 *
 * The command returns everything cached, so the list never flickers back to a
 * single page and no extra refresh is triggered.
 */
export function useLoadMoreMessages(accountId: AccountSelection, folder = "inbox") {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: () => mailService.loadMoreMessages(accountId, folder),
    onSuccess: (messages) => {
      queryClient.setQueryData(["messages", accountId, folder], messages);
      void queryClient.invalidateQueries({ queryKey: ["messages-more", accountId, folder] });
      void queryClient.invalidateQueries({ queryKey: ["accounts"] });
    },
  });
}

/** Saves one message as plain text and returns the file path. */
export function useSaveMessageText() {
  return useMutation({
    mutationFn: ({ accountId, messageId }: { accountId: string; messageId: string }) =>
      mailService.saveMessageText(accountId, messageId),
  });
}

/** Downloads one attachment through the native save dialog. */
export function useDownloadAttachment() {
  return useMutation({
    mutationFn: ({ messageId, attachmentId }: { messageId: string; attachmentId: string }) =>
      mailService.downloadAttachment(messageId, attachmentId),
  });
}

/** One attachment preview request; the source picks the mail cache or the archive. */
export type PreviewRequest = {
  source: "mail" | "archive";
  messageId: string;
  attachmentId: string;
  name: string;
};

/**
 * Renders one attachment in Rust and caches the finished HTML.
 *
 * Previews can be several megabytes of base64 images, so they are kept only for
 * a minute after the dialog closes and never refetched while it is open.
 */
export function useAttachmentPreview(request: PreviewRequest | null) {
  return useQuery({
    queryKey: ["attachment-preview", request?.source, request?.messageId, request?.attachmentId],
    queryFn: () => {
      if (!request) throw new Error("No attachment preview was requested.");
      return request.source === "archive"
        ? mailService.archivePreviewAttachment(request.messageId, request.attachmentId)
        : mailService.previewAttachment(request.messageId, request.attachmentId);
    },
    enabled: request !== null,
    staleTime: Infinity,
    gcTime: 60_000,
    retry: false,
  });
}

/** Opens a link from a message body in the chosen browser, or the system default. */
export function useOpenMessageLink() {
  return useMutation({
    mutationFn: ({ url, browserPath }: { url: string; browserPath?: string }) =>
      mailService.openMessageLink(url, browserPath),
  });
}

/** Unsubscribes using the method the message advertised. */
export function useUnsubscribe() {
  return useMutation({
    mutationFn: (messageId: string) => mailService.unsubscribeMessage(messageId),
  });
}

/** Applies an action to the local copy before Gmail answers, then reconciles. */
function optimistic(message: Mail, action: MessageAction): Mail {
  switch (action) {
    case "star":
      return { ...message, starred: true };
    case "unstar":
      return { ...message, starred: false };
    case "important":
      return { ...message, important: true };
    case "unimportant":
      return { ...message, important: false };
    case "read":
      return { ...message, unread: false };
    case "unread":
      return { ...message, unread: true };
    case "archive":
      return { ...message, folder: "archive" };
    case "trash":
      return { ...message, folder: "trash" };
    case "spam":
      return { ...message, folder: "spam" };
  }
}

/** Stars, reads, archives, trashes, or spams one or many messages. */
export function useMessageAction() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({ messageIds, action }: { messageIds: string[]; action: MessageAction }) =>
      mailService.messageAction(messageIds, action),
    onMutate: async ({ messageIds, action }) => {
      await queryClient.cancelQueries({ queryKey: ["messages"] });
      const previous = queryClient.getQueriesData<Mail[]>({ queryKey: ["messages"] });
      const ids = new Set(messageIds);

      queryClient.setQueriesData<Mail[]>({ queryKey: ["messages"] }, (old) =>
        old?.map((message) => (ids.has(message.id) ? optimistic(message, action) : message)),
      );

      return { previous };
    },
    onError: (_error, _variables, context) => {
      for (const [key, data] of context?.previous ?? []) {
        queryClient.setQueryData(key, data);
      }
    },
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: ["messages"] });
      void queryClient.invalidateQueries({ queryKey: ["accounts"] });
      void queryClient.invalidateQueries({ queryKey: ["labels"] });
    },
  });
}

/** Every sender rule of one account, or of the whole selection. */
export function useBlockedSenders(accountId: AccountSelection): BlockedSender[] {
  const { data } = useQuery({
    queryKey: ["blocked-senders", accountId],
    queryFn: () => mailService.listBlockedSenders(accountId === "all" ? undefined : accountId),
    staleTime: 30_000,
  });

  return data ?? [];
}

/** Hides a sender and moves its Inbox mail to Spam. */
export function useBlockSender() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (input: {
      accountId: string;
      address: string;
      blockAddress: boolean;
      blockDomain: boolean;
    }): Promise<BlockResult> => mailService.blockSender(input),
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: ["messages"] });
      void queryClient.invalidateQueries({ queryKey: ["blocked-senders"] });
      void queryClient.invalidateQueries({ queryKey: ["accounts"] });
    },
  });
}

/** Removes one rule; mail already in Spam stays there. */
export function useUnblockSender() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (id: string) => mailService.unblockSender(id),
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: ["messages"] });
      void queryClient.invalidateQueries({ queryKey: ["blocked-senders"] });
      void queryClient.invalidateQueries({ queryKey: ["accounts"] });
    },
  });
}

/**
 * Deletes messages for good, only ever called from the Trash folder.
 *
 * The rows disappear immediately so the list never shows a message the person
 * already confirmed deleting; a failed call puts them back.
 */
export function useDeleteMessagesForever() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (messageIds: string[]) => mailService.deleteMessagesForever(messageIds),
    onMutate: async (messageIds) => {
      await queryClient.cancelQueries({ queryKey: ["messages"] });
      const previous = queryClient.getQueriesData<Mail[]>({ queryKey: ["messages"] });
      const ids = new Set(messageIds);

      queryClient.setQueriesData<Mail[]>({ queryKey: ["messages"] }, (old) =>
        old?.filter((message) => !ids.has(message.id)),
      );

      return { previous };
    },
    onError: (_error, _variables, context) => {
      for (const [key, data] of context?.previous ?? []) {
        queryClient.setQueryData(key, data);
      }
    },
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: ["messages"] });
      void queryClient.invalidateQueries({ queryKey: ["accounts"] });
      void queryClient.invalidateQueries({ queryKey: ["labels"] });
    },
  });
}

/** Empties the provider's Trash folder for good. */
export function useEmptyTrash() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (accountId: string) => mailService.emptyTrash(accountId),
    onMutate: async (accountId) => {
      await queryClient.cancelQueries({ queryKey: ["messages"] });
      const previous = queryClient.getQueriesData<Mail[]>({ queryKey: ["messages"] });

      queryClient.setQueriesData<Mail[]>({ queryKey: ["messages"] }, (old) =>
        old?.filter((message) => !(message.accountId === accountId && message.folder === "trash")),
      );

      return { previous };
    },
    onError: (_error, _variables, context) => {
      for (const [key, data] of context?.previous ?? []) {
        queryClient.setQueryData(key, data);
      }
    },
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: ["messages"] });
      void queryClient.invalidateQueries({ queryKey: ["accounts"] });
      void queryClient.invalidateQueries({ queryKey: ["labels"] });
    },
  });
}

/** User labels for the sidebar, refreshed from Gmail when the desktop allows it. */
export function useLabels(accountId: AccountSelection): Label[] {
  const { data } = useQuery({
    queryKey: ["labels", accountId],
    queryFn: () => mailService.listLabels(accountId),
    staleTime: 60_000,
  });

  return data ?? [];
}

export function useCreateLabel() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({ accountId, name }: { accountId: string; name: string }) =>
      mailService.createLabel(accountId, name),
    onSuccess: (label, { accountId }) => {
      // Show the new group immediately, before the refetch finishes.
      for (const key of [accountId, "all"]) {
        queryClient.setQueryData<Label[]>(["labels", key], (old) =>
          old && !old.some((item) => item.id === label.id) ? [...old, label] : old,
        );
      }
      void queryClient.invalidateQueries({ queryKey: ["labels"] });
      void queryClient.invalidateQueries({ queryKey: ["messages"] });
    },
  });
}

export function useRenameLabel() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({ labelId, name }: { labelId: string; name: string }) =>
      mailService.renameLabel(labelId, name),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ["labels"] });
    },
  });
}

/** Adds or removes one label on the selected messages. */
export function useSetMessageLabel() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({
      labelId,
      messageIds,
      add,
    }: {
      labelId: string;
      messageIds: string[];
      add: boolean;
    }) => mailService.setMessageLabel(labelId, messageIds, add),
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: ["messages"] });
      void queryClient.invalidateQueries({ queryKey: ["labels"] });
    },
  });
}

/** Every send attempt recorded for the selection, newest first. */
export function useSendReports(accountId: AccountSelection): SendReport[] {
  const { data } = useQuery({
    queryKey: ["send-reports", accountId],
    queryFn: () => mailService.listSendReports(accountId),
    staleTime: 15_000,
  });

  return data ?? [];
}

/** Sends a message and refreshes the sent folder. */
export function useSendMessage() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (message: OutgoingMail) => mailService.sendMessage(message),
    onSuccess: (report) => {
      toast.success("Message sent", {
        description: report.recipients ? `To ${report.recipients}` : undefined,
      });
      void queryClient.invalidateQueries({ queryKey: ["messages"] });
      void queryClient.invalidateQueries({ queryKey: ["accounts"] });
      void queryClient.invalidateQueries({ queryKey: ["send-reports"] });
    },
  });
}

/**
 * Saves the composer as a draft.
 *
 * Drafts are also messages, so the Drafts folder and the sidebar count refresh
 * as soon as Gmail accepts the draft.
 */
export function useSaveDraft() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (message: OutgoingMail) => mailService.saveDraft(message),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ["messages"] });
      void queryClient.invalidateQueries({ queryKey: ["accounts"] });
    },
  });
}

/** Looks up the recipients of a cached draft when it is reopened. */
export function useDraftDetails() {
  return useMutation({
    mutationFn: (messageId: string) => mailService.draftDetails(messageId),
  });
}

/** Opens the native picker; the bytes are read only when the message is sent. */
export function usePickAttachments() {
  return useMutation({
    mutationFn: () => mailService.pickAttachments(),
  });
}

/** Browsers installed on this machine, for the add-account dialog. */
export function useBrowsers() {
  return useQuery({
    queryKey: ["browsers"],
    queryFn: () => mailService.listBrowsers(),
    // The list only changes when software is installed, so it is not stale.
    staleTime: Infinity,
  });
}

/** Opens the native picker for a browser outside the usual folders. */
export function usePickBrowser() {
  return useMutation({
    mutationFn: () => mailService.pickBrowser(),
  });
}

/** Starts the native sign-in flow and refreshes both lists on success. */
export function useAddAccount() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({
      kind,
      browserPath,
      emailHint,
    }: {
      kind: ProviderKind;
      browserPath?: string;
      emailHint?: string;
    }) => mailService.addAccount(kind, browserPath, emailHint),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ["accounts"] });
      void queryClient.invalidateQueries({ queryKey: ["messages"] });
    },
  });
}

/** Stops a sign-in that is still waiting, so closing the dialog is instant. */
export function useCancelAddAccount() {
  return useMutation({
    mutationFn: () => mailService.cancelAddAccount(),
  });
}

export function useRemoveAccount() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (accountId: string) => mailService.removeAccount(accountId),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ["accounts"] });
      void queryClient.invalidateQueries({ queryKey: ["messages"] });
    },
  });
}

/** The saved Windows-notification choices; Rust owns the stored values. */
export function useNotificationSettings() {
  return useQuery({
    queryKey: ["notification-settings"],
    queryFn: () => mailService.getNotificationSettings(),
  });
}

/** Saves the choices and keeps the cached copy in step with the database. */
export function useSetNotificationSettings() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (settings: NotificationSettings) => mailService.setNotificationSettings(settings),
    onSuccess: (_, settings) => {
      queryClient.setQueryData(["notification-settings"], settings);
    },
  });
}

/** Asks Rust to show one toast, whatever the switches currently say. */
export function useTestNotification() {
  return useMutation({
    mutationFn: () => mailService.testNotification(),
  });
}

/**
 * Follows the background sync.
 *
 * The event carries no data: it only says that the cache may hold new rows, so
 * the bell count, the account totals, and the open list refresh without a
 * manual click. It is mounted once, in the shell.
 */
export function useMailSyncedEvents() {
  const queryClient = useQueryClient();

  useEffect(() => {
    if (!isTauri()) return;

    let active = true;
    let stop: (() => void) | undefined;

    void listen("mailflow://synced", () => {
      if (!active) return;
      void queryClient.invalidateQueries({ queryKey: ["messages"] });
      void queryClient.invalidateQueries({ queryKey: ["accounts"] });
    }).then((unlisten) => {
      if (active) stop = unlisten;
      else unlisten();
    });

    return () => {
      active = false;
      stop?.();
    };
  }, [queryClient]);
}
