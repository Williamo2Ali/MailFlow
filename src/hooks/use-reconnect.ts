import { useState } from "react";

import { useAccounts, useAddAccount } from "@/hooks/use-mail-data";

/**
 * Re-authorises accounts through the same native flow that added them.
 *
 * A Google consent issued while the OAuth app is in Testing mode expires after
 * seven days, so this is the usual reason a working account starts asking for
 * permission again. The email hint makes the provider preselect the account
 * being repaired, so one of several accounts is never replaced by another.
 */
export function useReconnect() {
  const accounts = useAccounts();
  const addAccount = useAddAccount();
  const [reconnecting, setReconnecting] = useState<string | null>(null);
  const [error, setError] = useState("");
  const pendingCount = accounts.filter((account) => account.needsReconnect).length;

  async function reconnect(accountId: string): Promise<boolean> {
    const target = accounts.find((account) => account.id === accountId);
    if (!target) return false;

    setError("");
    setReconnecting(accountId);

    try {
      await addAccount.mutateAsync({
        kind: target.kind,
        ...(target.email ? { emailHint: target.email } : {}),
      });
      return true;
    } catch (cause) {
      setError(message(cause));
      return false;
    } finally {
      setReconnecting(null);
    }
  }

  /**
   * Repairs every flagged account, one after another. The native flow owns one
   * loopback listener and one browser window at a time, so parallel sign-ins
   * would collide on the redirect. A failure stops the run so the person sees
   * the reason instead of a chain of identical errors.
   */
  async function reconnectAll(): Promise<boolean> {
    const pending = accounts.filter((account) => account.needsReconnect);

    for (const account of pending) {
      const repaired = await reconnect(account.id);
      if (!repaired) return false;
    }

    return true;
  }

  return {
    reconnect,
    reconnectAll,
    reconnecting,
    pendingCount,
    error,
  };
}

function message(cause: unknown): string {
  if (typeof cause === "string") return cause;
  if (cause instanceof Error) return cause.message;
  return "The request did not finish. Please try again.";
}
