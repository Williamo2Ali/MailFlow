import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";

import { mailService } from "@/services";
import type { ArchivedMessageDetail } from "@/types/domain";

const BROWSER_KEY = ["archive-browser"] as const;

/**
 * One page of saved mail for the local archive screen.
 *
 * The count shares the same filters, so the header can say "12 saved" even
 * when the page only holds the first hundred.
 */
export function useArchivedMessages(
  accountId: string | undefined,
  folder: string,
  search: string,
  limit = 100,
) {
  const list = useQuery({
    queryKey: [...BROWSER_KEY, accountId ?? "", folder, search, limit],
    queryFn: () =>
      mailService.archiveListMessages({
        accountId: accountId as string,
        ...(folder ? { folder } : {}),
        ...(search ? { search } : {}),
        limit,
      }),
    enabled: Boolean(accountId),
    staleTime: 10_000,
    placeholderData: keepPreviousData,
  });

  const count = useQuery({
    queryKey: [...BROWSER_KEY, "count", accountId ?? "", folder, search],
    queryFn: () =>
      mailService.archiveCountMessages({
        accountId: accountId as string,
        ...(folder ? { folder } : {}),
        ...(search ? { search } : {}),
      }),
    enabled: Boolean(accountId),
    staleTime: 10_000,
    placeholderData: keepPreviousData,
  });

  return {
    messages: list.data ?? [],
    count: count.data ?? list.data?.length ?? 0,
    isLoading: list.isLoading,
    error: list.error,
    refetch: list.refetch,
  };
}

/** One saved message with its body and attachments. */
export function useArchivedMessage(messageId: string | null) {
  return useQuery<ArchivedMessageDetail | null>({
    queryKey: ["archive-message", messageId ?? ""],
    queryFn: () => mailService.archiveGetMessage(messageId as string),
    enabled: Boolean(messageId),
    staleTime: 30_000,
  });
}

/** Deletes saved copies and refreshes every view that counted them. */
export function useArchiveBrowserActions() {
  const queryClient = useQueryClient();

  const refresh = () => {
    void queryClient.invalidateQueries({ queryKey: BROWSER_KEY });
    void queryClient.invalidateQueries({ queryKey: ["archive-message"] });
    void queryClient.invalidateQueries({ queryKey: ["archive-marks"] });
    void queryClient.invalidateQueries({ queryKey: ["archive-status"] });
  };

  const saveAttachment = useMutation({
    mutationFn: ({ messageId, attachmentId }: { messageId: string; attachmentId: string }) =>
      mailService.archiveSaveAttachment(messageId, attachmentId),
    onSuccess: (path) => {
      if (path) toast.success(`Saved to ${path}`);
    },
    onError: (error) => toast.error(messageOf(error)),
  });

  const deleteMessage = useMutation({
    mutationFn: (messageId: string) => mailService.archiveDeleteMessage(messageId),
    onSuccess: (removed) => {
      if (removed) toast.success("Removed the saved copy.");
      refresh();
    },
    onError: (error) => toast.error(messageOf(error)),
  });

  const clear = useMutation({
    mutationFn: (accountId: string) => mailService.archiveClear(accountId),
    onSuccess: (result) => {
      toast.success(`Deleted ${result.messages} saved message${result.messages === 1 ? "" : "s"}.`);
      refresh();
    },
    onError: (error) => toast.error(messageOf(error)),
  });

  const deleteBackup = useMutation({
    mutationFn: () => mailService.archiveDeleteBackup(),
    onSuccess: () => {
      toast.success("The local backup was deleted.");
      refresh();
    },
    onError: (error) => toast.error(messageOf(error)),
  });

  return { saveAttachment, deleteMessage, clear, deleteBackup };
}

function messageOf(error: unknown): string {
  if (error instanceof Error) return error.message;
  return String(error);
}
