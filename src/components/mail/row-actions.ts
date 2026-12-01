/**
 * Which actions the hover bar offers for one message.
 *
 * Pure and provider-neutral: the inbox only supplies the current state, and
 * `row-actions.tsx` turns the result into buttons. Keeping the matrix here
 * means the rules are testable without rendering, and `inbox.tsx` never grows
 * a second copy of them.
 *
 * The message's own folder decides the buttons, never the folder on screen:
 * a starred Inbox message still gets Archive while it is listed under Starred.
 */
import type { Mail } from "@/types/domain";

export type RowActionId =
  | "archive"
  | "delete"
  | "toggleRead"
  | "toggleImportant"
  | "toggleStar"
  | "backup"
  | "block"
  | "unblock";

/** The icon the row bar draws; the component maps it to a lucide icon. */
export type RowActionIcon =
  | "archive"
  | "delete"
  | "markRead"
  | "markUnread"
  | "important"
  | "star"
  | "backup"
  | "block"
  | "unblock";

export type RowActionSpec = {
  id: RowActionId;
  label: string;
  icon: RowActionIcon;
  /** For the two toggles: the current on/off state, exposed as aria-pressed. */
  pressed?: boolean;
  disabled?: boolean;
  /** The colour class the button already wears elsewhere (star and flame). */
  stateClass?: "starred" | "important";
  /** Draw a vertical divider before this action. */
  separated?: boolean;
};

export type RowActionContext = {
  /** The local archive is configured. */
  archiveAvailable: boolean;
  /** A backup job is running. */
  archiveRunning: boolean;
  /** When this message was backed up, if it was. */
  archivedAt?: string | undefined;
  /** `formatReportTime` from attachment-utils. */
  formatTime: (value: string) => string;
};

/** The buttons each folder gets, in display order. */
const MATRIX: Record<string, RowActionId[]> = {
  inbox: ["archive", "delete", "toggleRead", "toggleImportant", "toggleStar", "block", "backup"],
  archive: ["delete", "toggleRead", "toggleImportant", "toggleStar", "block", "backup"],
  spam: ["delete", "toggleRead", "block", "backup"],
  sent: ["delete", "toggleStar", "backup"],
  drafts: ["delete"],
  trash: ["delete", "backup"],
};

/** A blocked message can only be unblocked, read, or thrown away. */
const BLOCKED_MATRIX: RowActionId[] = ["unblock", "delete", "toggleRead"];

function backupAction(ctx: RowActionContext): RowActionSpec {
  if (ctx.archiveRunning) {
    return {
      id: "backup",
      label: "A backup is already running",
      icon: "backup",
      disabled: true,
      separated: true,
    };
  }
  if (!ctx.archiveAvailable) {
    return {
      id: "backup",
      label: "Set up the archive first",
      icon: "backup",
      disabled: true,
      separated: true,
    };
  }
  if (ctx.archivedAt) {
    return {
      id: "backup",
      label: `Backed up ${ctx.formatTime(ctx.archivedAt)}`,
      icon: "backup",
      disabled: true,
      separated: true,
    };
  }
  return {
    id: "backup",
    label: "Back up message",
    icon: "backup",
    separated: true,
  };
}

function specFor(id: RowActionId, message: Mail, ctx: RowActionContext): RowActionSpec {
  switch (id) {
    case "archive":
      return { id, label: "Archive", icon: "archive" };
    case "delete":
      return {
        id,
        label: message.folder === "trash" ? "Delete permanently" : "Delete",
        icon: "delete",
      };
    case "toggleRead":
      return message.unread
        ? { id, label: "Mark as read", icon: "markRead" }
        : { id, label: "Mark as unread", icon: "markUnread" };
    case "toggleImportant": {
      const pressed = message.important;
      return {
        id,
        label: pressed ? "Remove importance" : "Mark as important",
        icon: "important",
        pressed,
        ...(pressed ? { stateClass: "important" as const } : {}),
      };
    }
    case "toggleStar": {
      const pressed = message.starred;
      return {
        id,
        label: pressed ? "Unstar" : "Star",
        icon: "star",
        pressed,
        ...(pressed ? { stateClass: "starred" as const } : {}),
      };
    }
    case "backup":
      return backupAction(ctx);
    case "block":
      return { id, label: "Block sender", icon: "block" };
    case "unblock":
      return { id, label: "Unblock sender", icon: "unblock" };
  }
}

/** Which hover buttons a message gets. Decided by the message's own folder. */
export function rowActionsFor(message: Mail, ctx: RowActionContext): RowActionSpec[] {
  // A blocked message usually sits in Spam, where the folder alone would offer
  // Block again; Trash keeps its own matrix because Trash wins over Blocked.
  if (message.blocked && message.folder !== "trash") {
    return BLOCKED_MATRIX.map((id) => specFor(id, message, ctx));
  }
  const ids = MATRIX[message.folder];
  if (!ids) return [];
  return ids.map((id) => specFor(id, message, ctx));
}
