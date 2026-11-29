import { useEffect } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { toast } from "sonner";

import { isTauri, mailService } from "@/services";
import type {
  ArchiveJob,
  ArchiveJobStarted,
  ArchiveMark,
  ArchiveMoveMode,
  ArchiveOptions,
  ArchiveProgress,
  ArchiveStatus,
} from "@/types/domain";

const STATUS_KEY = ["archive-status"] as const;
const RULES_KEY = ["archive-rules"] as const;

/**
 * Callers waiting for one job's `archive://finished` event.
 *
 * "Back up and delete" must not trash a message before its copy exists, and the
 * start command returns as soon as the job is claimed.
 */
const jobWaiters = new Map<string, Array<(finished: boolean) => void>>();
/** The last few finished job ids, so a fast job is never missed by a waiter. */
const finishedJobs = new Map<string, string>();

/** Resolves true when the job finished cleanly, false on failure or timeout. */
export function waitForArchiveJob(jobId: string, timeoutMs = 10 * 60_000): Promise<boolean> {
  // The preview's jobs are synchronous and never emit a native event.
  if (!isTauri()) return Promise.resolve(true);

  const known = finishedJobs.get(jobId);
  if (known) return Promise.resolve(known === "done");

  return new Promise((resolve) => {
    let settled = false;
    const settle = (finished: boolean) => {
      if (settled) return;
      settled = true;
      resolve(finished);
    };

    const list = jobWaiters.get(jobId) ?? [];
    list.push(settle);
    jobWaiters.set(jobId, list);
    window.setTimeout(() => settle(false), timeoutMs);
  });
}

/** The query key the inbox row badge reads for one account. */
function marksKey(accountId: string) {
  return ["archive-marks", accountId] as const;
}

/**
 * The local backup as Settings describes it.
 *
 * One query backs the whole Backup section, so a folder change, an option, or a
 * finished job updates every control at once.
 */
export function useArchiveStatus() {
  return useQuery({
    queryKey: STATUS_KEY,
    queryFn: () => mailService.archiveStatus(),
    staleTime: 5_000,
  });
}

/**
 * The provider ids already archived for one account.
 *
 * The badge is decoration: a failed or missing archive query leaves the inbox
 * untouched rather than surfacing an error the person cannot act on.
 */
export function useArchiveMarks(accountId: string | undefined) {
  return useQuery({
    queryKey: marksKey(accountId ?? ""),
    queryFn: () => mailService.archiveMarks(accountId as string),
    enabled: Boolean(accountId),
    staleTime: 60_000,
    retry: false,
  });
}

/** Every sender rule, with its last run. */
export function useArchiveRules() {
  return useQuery({
    queryKey: RULES_KEY,
    queryFn: () => mailService.archiveListRules(),
    staleTime: 5_000,
    retry: false,
  });
}

/**
 * Follows a running backup from the native events.
 *
 * Mounted once in the shell: the progress event keeps the status cache warm so
 * Settings shows live counts, and the finished event refreshes the inbox, the
 * badges, and the rule list that the job may have changed.
 */
export function useArchiveEvents() {
  const queryClient = useQueryClient();

  useEffect(() => {
    if (!isTauri()) return;

    let active = true;
    const stops: Array<() => void> = [];

    void listen<ArchiveProgress>("archive://progress", (event) => {
      if (!active) return;
      const progress = event.payload;

      queryClient.setQueryData<ArchiveStatus>(STATUS_KEY, (status) => {
        if (!status) return status;
        const job: ArchiveJob = {
          id: progress.jobId,
          kind: progress.kind,
          status: "running",
          accountId: status.job?.id === progress.jobId ? status.job.accountId : "",
          target: progress.target,
          processed: progress.processed,
          archived: progress.archived,
          skipped: progress.skipped,
          current: progress.current,
          startedAt: status.job?.startedAt ?? new Date().toISOString(),
        };
        return { ...status, job };
      });
    }).then((stop) => {
      if (active) stops.push(stop);
      else stop();
    });

    void listen<{ job: ArchiveJob; message: string }>("archive://finished", (event) => {
      if (!active) return;
      const { job, message } = event.payload;

      const waiters = jobWaiters.get(job.id);
      if (waiters) {
        jobWaiters.delete(job.id);
        for (const waiter of waiters) waiter(job.status === "done");
      }

      finishedJobs.set(job.id, job.status);
      if (finishedJobs.size > 20) {
        const oldest = finishedJobs.keys().next().value;
        if (oldest) finishedJobs.delete(oldest);
      }

      queryClient.setQueryData<ArchiveStatus>(STATUS_KEY, (status) =>
        status ? { ...status, job } : status,
      );
      void queryClient.invalidateQueries({ queryKey: STATUS_KEY });
      void queryClient.invalidateQueries({ queryKey: RULES_KEY });
      void queryClient.invalidateQueries({ queryKey: ["messages"] });
      void queryClient.invalidateQueries({ queryKey: ["archive-marks"] });
      void queryClient.invalidateQueries({ queryKey: ["archive-browser"] });
      void queryClient.invalidateQueries({ queryKey: ["archive-message"] });

      if (job.status === "failed") toast.error(message || "The backup stopped.");
      else if (job.status === "cancelled") toast(message || "The backup was cancelled.");
      else toast.success(message || "The backup finished.");
    }).then((stop) => {
      if (active) stops.push(stop);
      else stop();
    });

    return () => {
      active = false;
      for (const stop of stops) stop();
    };
  }, [queryClient]);
}

/** Every action the backup can take, with its error surfaced as a toast. */
export function useArchiveActions() {
  const queryClient = useQueryClient();

  const refresh = (status: ArchiveStatus) => queryClient.setQueryData(STATUS_KEY, status);
  const report = (error: unknown) => toast.error(messageOf(error));
  const invalidateRules = () => queryClient.invalidateQueries({ queryKey: RULES_KEY });
  const invalidateMarks = () => queryClient.invalidateQueries({ queryKey: ["archive-marks"] });

  const setOptions = useMutation({
    mutationFn: (options: ArchiveOptions) => mailService.archiveSetOptions(options),
    onSuccess: refresh,
    onError: report,
  });

  const pickFolder = useMutation({
    mutationFn: () => mailService.archivePickFolder(),
    onError: report,
  });

  const move = useMutation({
    mutationFn: ({ path, mode }: { path: string; mode: ArchiveMoveMode }) =>
      mailService.archiveMove(path, mode),
    onSuccess: refresh,
    onError: report,
  });

  const openFolder = useMutation({
    mutationFn: () => mailService.archiveOpenFolder(),
    onError: report,
  });

  const verify = useMutation({
    mutationFn: () => mailService.archiveVerify(),
    onError: report,
  });

  /** Both backup starters share the same follow-up work. */
  const started = (job: ArchiveJobStarted) => {
    void queryClient.invalidateQueries({ queryKey: STATUS_KEY });
    void invalidateMarks();
    return job;
  };

  const backupMessages = useMutation({
    mutationFn: (messageIds: string[]) => mailService.archiveBackupMessages(messageIds),
    onSuccess: started,
    onError: report,
  });

  const backupFolder = useMutation({
    mutationFn: ({
      accountId,
      folder,
      full,
    }: {
      accountId: string;
      folder: string;
      full?: boolean;
    }) => mailService.archiveBackupFolder(accountId, folder, full),
    onSuccess: started,
    onError: report,
  });

  const addRule = useMutation({
    mutationFn: ({ accountId, pattern }: { accountId: string; pattern: string }) =>
      mailService.archiveAddRule(accountId, pattern),
    onSuccess: () => void invalidateRules(),
    onError: report,
  });

  const deleteRule = useMutation({
    mutationFn: (ruleId: string) => mailService.archiveDeleteRule(ruleId),
    onSuccess: () => void invalidateRules(),
    onError: report,
  });

  const runRule = useMutation({
    mutationFn: ({ ruleId, full }: { ruleId: string; full?: boolean }) =>
      mailService.archiveRunRule(ruleId, full),
    onSuccess: started,
    onError: report,
  });

  const cancel = useMutation({
    mutationFn: () => mailService.archiveCancel(),
    onSuccess: () => void queryClient.invalidateQueries({ queryKey: STATUS_KEY }),
    onError: report,
  });

  const exportMbox = useMutation({
    mutationFn: (path?: string) => mailService.archiveExportMbox(path),
    onSuccess: (report) => {
      if (report) {
        toast.success(
          `Exported ${report.messages} message${report.messages === 1 ? "" : "s"} to ${report.path}`,
        );
      }
      void queryClient.invalidateQueries({ queryKey: STATUS_KEY });
    },
    onError: report,
  });

  return {
    setOptions,
    pickFolder,
    move,
    openFolder,
    verify,
    backupMessages,
    backupFolder,
    addRule,
    deleteRule,
    runRule,
    cancel,
    exportMbox,
  };
}

/** The archived ids of one account, as a set the inbox rows can test. */
export function markSet(marks: ArchiveMark[] | undefined): Set<string> {
  return new Set((marks ?? []).map((mark) => mark.messageId));
}

/** Tauri rejects with the plain string an `AppError` serializes to. */
function messageOf(error: unknown): string {
  if (error instanceof Error) return error.message;
  return String(error);
}
