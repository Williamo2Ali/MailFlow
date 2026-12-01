import { useEffect, useRef, type DragEvent } from "react";
import { Archive, Ban, ChevronRight, Ellipsis, GripVertical, MailOpen, Trash2 } from "lucide-react";
import type { SenderGroup } from "./sender-groups";
import { Avatar, IconButton } from "./mail-primitives";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";

/** The whole-group actions the header offers; the inbox owns their behaviour. */
export type SenderGroupAction = "read" | "archive" | "trash" | "block";

function groupActionIcon(action: SenderGroupAction) {
  switch (action) {
    case "read":
      return <MailOpen />;
    case "archive":
      return <Archive />;
    case "trash":
      return <Trash2 />;
    case "block":
      return <Ban />;
  }
}

function groupActionLabel(action: SenderGroupAction, inTrash: boolean): string {
  switch (action) {
    case "read":
      return "Mark all as read";
    case "archive":
      return "Archive all";
    case "trash":
      return inTrash ? "Delete all permanently" : "Move all to Trash";
    case "block":
      return "Block sender";
  }
}

/**
 * The collapsible header of one sender group.
 *
 * The header is a single native button, so Enter and Space toggle it and
 * `aria-expanded` is always correct. Everything that acts on the whole group
 * (the selection checkbox, the actions menu) is a sibling of this button, never
 * a child: a button inside a button is invalid HTML and breaks keyboard use.
 *
 * The checkbox shows in selection mode only, reports "some" through the DOM's
 * `indeterminate` flag, and never toggles the group.
 */
export function SenderGroupHeader({
  group,
  open,
  onToggle,
  bodyId,
  selectionMode = false,
  checked = "none",
  onToggleChecked,
  actions = [],
  onAction,
  inTrash = false,
  dragging = false,
  dropTarget = null,
  onDragStart,
  onDragOver,
  onDrop,
  onDragEnd,
}: {
  group: SenderGroup;
  open: boolean;
  onToggle: () => void;
  bodyId: string;
  selectionMode?: boolean;
  checked?: "all" | "some" | "none";
  onToggleChecked?: () => void;
  actions?: SenderGroupAction[];
  onAction?: (action: SenderGroupAction) => void;
  inTrash?: boolean;
  dragging?: boolean;
  dropTarget?: "before" | "after" | null;
  onDragStart?: () => void;
  onDragOver?: (event: DragEvent<HTMLDivElement>) => void;
  onDrop?: (event: DragEvent<HTMLDivElement>) => void;
  onDragEnd?: () => void;
}) {
  const newest = group.messages[0];
  const checkboxRef = useRef<HTMLInputElement>(null);

  // `indeterminate` is a DOM property, not an attribute, so React cannot set it
  // from props. The flag follows the checked state on every render.
  useEffect(() => {
    if (checkboxRef.current) checkboxRef.current.indeterminate = checked === "some";
  }, [checked]);

  if (!newest) return null;

  const dragClass = `${dragging ? " dragging" : ""}${dropTarget ? ` drop-${dropTarget}` : ""}`;

  return (
    <div
      className={`sender-group-head${dragClass}`}
      draggable
      onDragStart={(event) => {
        event.dataTransfer.effectAllowed = "move";
        event.dataTransfer.setData("text/plain", group.key);
        onDragStart?.();
      }}
      onDragOver={(event) => onDragOver?.(event)}
      onDrop={(event) => onDrop?.(event)}
      onDragEnd={() => onDragEnd?.()}
    >
      {selectionMode && (
        <input
          ref={checkboxRef}
          type="checkbox"
          className="mail-check sender-group-check"
          aria-label={`Select all messages from ${newest.sender}`}
          checked={checked === "all"}
          onClick={(event) => event.stopPropagation()}
          onChange={() => onToggleChecked?.()}
        />
      )}
      <button
        type="button"
        className="sender-group-toggle"
        aria-expanded={open}
        {...(open ? { "aria-controls": bodyId } : {})}
        onClick={onToggle}
      >
        <ChevronRight className="sender-group-chevron" aria-hidden="true" />
        <Avatar
          name={newest.initials}
          {...(newest.avatar ? { src: newest.avatar } : {})}
          {...(newest.tone ? { tone: newest.tone } : {})}
        />
        <span className="sender-group-content">
          <span className="sender-group-top">
            <span className="sender-group-name">{newest.sender}</span>
            <span className="sender-group-count" title={`${group.messages.length} messages`}>
              {group.messages.length}
            </span>
            {group.unread > 0 && <span className="sender-group-unread">{group.unread} unread</span>}
            <span className="sender-group-time">{newest.time}</span>
          </span>
          <span className="sender-group-subject">{newest.subject}</span>
        </span>
      </button>
      <span className="sender-group-grip" title="Drag to reorder" aria-hidden="true">
        <GripVertical />
      </span>
      {actions.length > 0 && onAction && (
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <IconButton label={`Actions for ${newest.sender}`} className="sender-group-menu">
              <Ellipsis />
            </IconButton>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" className="action-menu">
            {actions.map((action) => (
              <DropdownMenuItem key={action} onClick={() => onAction(action)}>
                {groupActionIcon(action)}
                {groupActionLabel(action, inTrash)}
              </DropdownMenuItem>
            ))}
          </DropdownMenuContent>
        </DropdownMenu>
      )}
    </div>
  );
}
