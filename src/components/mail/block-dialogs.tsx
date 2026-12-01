import { useState } from "react";
import { Ban, Loader2, ShieldCheck, Trash2 } from "lucide-react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import {
  useAccounts,
  useBlockedSenders,
  useBlockSender,
  useUnblockSender,
} from "@/hooks/use-mail-data";
import type { BlockResult } from "@/types/domain";
import { formatReportTime } from "./attachment-utils";
import {
  domainOf,
  isPublicMailDomain,
  isValidAddress,
  normalizeAddress,
  parseBlockInput,
} from "./block-pattern";

/**
 * The three block dialogs.
 *
 * Presentation only: `block-pattern.ts` answers whether the text is usable and
 * Rust is the authority for the stored rule, so no screen re-implements
 * matching. A rule is always local first; the provider move is best effort.
 */

function labelFor(kind: "address" | "domain", pattern: string): string {
  return kind === "domain" ? `@${pattern}` : pattern;
}

/** What one block request did, in one sentence. */
function summarize(address: string, result: BlockResult): string | null {
  if (result.blocked === 0 && result.moved === 0 && result.pending === 0) {
    return `${address} is already blocked.`;
  }

  const parts = [`Blocked ${address}.`];
  if (result.moved > 0) {
    parts.push(`${result.moved} message${result.moved === 1 ? "" : "s"} moved to Spam.`);
  }
  if (result.blocked > 0 && result.moved < result.blocked) {
    parts.push(`${result.blocked} hidden here.`);
  }
  if (result.failed > 0) {
    parts.push(`${result.failed} could not be moved to Spam; the next refresh retries.`);
  }
  if (result.pending > 0) {
    parts.push(`${result.pending} more will move on the next refresh.`);
  }

  return parts.join(" ");
}

function reportBlock(address: string, result: BlockResult) {
  const text = summarize(address, result);
  if (!text) return;

  if (result.blocked === 0 && result.moved === 0 && result.pending === 0) {
    toast.message(text);
  } else {
    toast.success(text);
  }
}

/** The note every block dialog shows, so the provider-side behaviour is never a surprise. */
function BlockNote() {
  return (
    <p className="block-dialog-note">
      Blocked mail moves to Spam at your provider and is hidden from Spam here; it appears under{" "}
      <strong>Blocked</strong>. New mail from this sender is moved the next time MailFlow syncs, and
      Gmail deletes Spam after 30 days.
    </p>
  );
}

/**
 * Blocks the sender of one message: the address, the whole domain, or both.
 *
 * A `site` sender group holds several addresses, so it opens with the domain
 * only; blocking one member's address there would be misleading.
 */
export function BlockSenderDialog({
  accountId,
  address,
  senderName,
  domainOnly = false,
  selfAddress,
  onClose,
}: {
  accountId: string;
  address: string;
  senderName?: string;
  domainOnly?: boolean;
  selfAddress?: string | undefined;
  onClose: () => void;
}) {
  const normalized = normalizeAddress(address) ?? address.trim().toLowerCase();
  const domain = domainOf(normalized);
  const valid = isValidAddress(normalized);
  const isSelf = Boolean(selfAddress && selfAddress.toLowerCase() === normalized);
  const publicDomain = domain !== "" && isPublicMailDomain(domain);
  const domainBlocked = !publicDomain && domain !== "";

  // A `site` group blocks its domain; when that site is a public provider the
  // domain option is refused, so the address stays available instead of leaving
  // the dialog with no usable choice.
  const addressOnly = domainOnly && !domainBlocked;
  const [blockAddress, setBlockAddress] = useState(!domainOnly || !domainBlocked);
  const [blockDomain, setBlockDomain] = useState(true);
  const block = useBlockSender();

  const canSubmit =
    valid && !isSelf && !block.isPending && (blockAddress || (blockDomain && domainBlocked));

  async function submit() {
    if (!canSubmit) return;

    try {
      const result = await block.mutateAsync({
        accountId,
        address: normalized,
        blockAddress,
        blockDomain: blockDomain && domainBlocked,
      });
      reportBlock(normalized, result);
      onClose();
    } catch {
      // `block.error` is rendered inside the dialog while it stays open.
    }
  }

  return (
    <Dialog open onOpenChange={(open) => !open && !block.isPending && onClose()}>
      <DialogContent>
        <DialogTitle>Block sender</DialogTitle>
        <DialogDescription>
          Block mail from{" "}
          <strong>{senderName ? `${senderName} <${normalized}>` : normalized}</strong>?
        </DialogDescription>
        <label className="block-dialog-check">
          <input
            type="checkbox"
            className="mail-check"
            checked={blockAddress}
            disabled={addressOnly || block.isPending}
            onChange={(event) => setBlockAddress(event.target.checked)}
          />
          <span>
            Block <strong>{normalized}</strong>
            {addressOnly && (
              <em> — this group holds several addresses, so only the domain covers them.</em>
            )}
          </span>
        </label>
        <label className="block-dialog-check">
          <input
            type="checkbox"
            className="mail-check"
            checked={blockDomain && domainBlocked}
            disabled={!domainBlocked || block.isPending}
            onChange={(event) => setBlockDomain(event.target.checked)}
          />
          <span>
            Block the whole <strong>@{domain}</strong>
          </span>
        </label>
        {publicDomain && (
          <p className="block-dialog-note error">
            {domain} is a public mailbox provider. Blocking it would hide mail from everyone who
            uses it, so block this sender&apos;s address instead.
          </p>
        )}
        {!valid && (
          <p className="block-dialog-note error">
            That message does not carry a usable address, so only a whole domain can be blocked. Use{" "}
            <strong>Block email</strong> instead.
          </p>
        )}
        {isSelf && <p className="block-dialog-note error">You cannot block your own address.</p>}
        <BlockNote />
        {block.error && (
          <p className="block-dialog-note error">
            {block.error instanceof Error ? block.error.message : String(block.error)}
          </p>
        )}
        <div className="label-form-actions">
          <Button variant="mail" disabled={!canSubmit} onClick={() => void submit()}>
            {block.isPending ? <Loader2 className="animate-spin" /> : <Ban />}
            Block
          </Button>
          <Button variant="ghost" disabled={block.isPending} onClick={onClose}>
            Cancel
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}

/** Blocks any address or domain the person types. */
export function BlockAddressDialog({
  accountId,
  onClose,
}: {
  accountId: string;
  onClose: () => void;
}) {
  const accounts = useAccounts();
  const [value, setValue] = useState("");
  const block = useBlockSender();
  const selfAddress = accounts.find((account) => account.id === accountId)?.email;

  const rule = parseBlockInput(value);
  const typed = value.trim().length > 0;
  const isSelf =
    rule?.kind === "address" && selfAddress ? rule.pattern === selfAddress.toLowerCase() : false;
  const publicDomain = rule?.kind === "domain" ? isPublicMailDomain(rule.pattern) : false;
  const canSubmit = Boolean(rule) && !isSelf && !publicDomain && !block.isPending;

  async function submit() {
    if (!rule || !canSubmit) return;

    try {
      const result = await block.mutateAsync({
        accountId,
        address: rule.kind === "address" ? rule.pattern : `block@${rule.pattern}`,
        blockAddress: rule.kind === "address",
        blockDomain: rule.kind === "domain",
      });
      reportBlock(rule.pattern, result);
      onClose();
    } catch {
      // `block.error` stays visible inside the dialog.
    }
  }

  return (
    <Dialog open onOpenChange={(open) => !open && !block.isPending && onClose()}>
      <DialogContent>
        <DialogTitle>Block email</DialogTitle>
        <DialogDescription>
          Enter an address like <strong>name@example.com</strong>, or a whole domain like{" "}
          <strong>@example.com</strong>.
        </DialogDescription>
        <Input
          autoFocus
          value={value}
          placeholder="name@example.com or @example.com"
          disabled={block.isPending}
          onChange={(event) => setValue(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              event.preventDefault();
              void submit();
            }
          }}
        />
        {typed && !rule && (
          <p className="block-dialog-note error">
            That is not an address or a domain yet. Use name@example.com, @example.com, or
            example.com.
          </p>
        )}
        {rule && publicDomain && (
          <p className="block-dialog-note error">
            {rule.pattern} is a public mailbox provider. Blocking it would hide mail from everyone
            who uses it; block one address instead.
          </p>
        )}
        {isSelf && <p className="block-dialog-note error">You cannot block your own address.</p>}
        <BlockNote />
        {block.error && (
          <p className="block-dialog-note error">
            {block.error instanceof Error ? block.error.message : String(block.error)}
          </p>
        )}
        <div className="label-form-actions">
          <Button variant="mail" disabled={!canSubmit} onClick={() => void submit()}>
            {block.isPending ? <Loader2 className="animate-spin" /> : <Ban />}
            Block
          </Button>
          <Button variant="ghost" disabled={block.isPending} onClick={onClose}>
            Cancel
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}

/** Every rule of one account, with removal and a way to add another. */
export function BlockedManageDialog({
  accountId,
  onClose,
  onAdd,
}: {
  accountId: string;
  onClose: () => void;
  onAdd: () => void;
}) {
  const rules = useBlockedSenders(accountId);
  const unblock = useUnblockSender();
  const [removing, setRemoving] = useState<string | null>(null);

  async function remove(id: string) {
    setRemoving(id);
    try {
      await unblock.mutateAsync(id);
      toast.success("Sender unblocked. Mail already in Spam stays there.");
    } catch (cause) {
      toast.error(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setRemoving(null);
    }
  }

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent>
        <DialogTitle>Blocked senders</DialogTitle>
        <DialogDescription>
          One list per account. Removing a rule stops hiding that sender; mail it already sent stays
          in Spam.
        </DialogDescription>
        {rules.length === 0 ? (
          <div className="empty-state block-rule-empty">
            <div className="empty-state-symbol">
              <ShieldCheck />
            </div>
            <h2>Nothing blocked</h2>
            <p>Use Block sender on a message, or add an address here.</p>
          </div>
        ) : (
          <ul className="block-rule-list">
            {rules.map((rule) => (
              <li key={rule.id} className="block-rule-row">
                <span className={`block-rule-kind ${rule.kind}`}>
                  {rule.kind === "domain" ? "Domain" : "Address"}
                </span>
                <span className="block-rule-pattern" title={labelFor(rule.kind, rule.pattern)}>
                  {labelFor(rule.kind, rule.pattern)}
                </span>
                <span className="block-rule-date">{formatReportTime(rule.createdAt)}</span>
                <Button
                  variant="outline"
                  size="sm"
                  disabled={removing !== null}
                  onClick={() => void remove(rule.id)}
                >
                  {removing === rule.id ? <Loader2 className="animate-spin" /> : <Trash2 />}
                  Remove
                </Button>
              </li>
            ))}
          </ul>
        )}
        <div className="label-form-actions">
          <Button variant="mail" onClick={onAdd}>
            <Ban />
            Add address
          </Button>
          <Button variant="ghost" onClick={onClose}>
            Close
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
