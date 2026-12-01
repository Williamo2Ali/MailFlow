import { Fragment } from "react";
import {
  Archive,
  Ban,
  DatabaseBackup,
  Flame,
  Mail,
  MailOpen,
  ShieldCheck,
  Star,
  Trash2,
} from "lucide-react";
import { IconButton } from "./mail-primitives";
import type { RowActionIcon, RowActionId, RowActionSpec } from "./row-actions";

function iconFor(icon: RowActionIcon) {
  switch (icon) {
    case "archive":
      return <Archive />;
    case "delete":
      return <Trash2 />;
    case "markRead":
      return <MailOpen />;
    case "markUnread":
      return <Mail />;
    case "important":
      return <Flame />;
    case "star":
      return <Star />;
    case "backup":
      return <DatabaseBackup />;
    case "block":
      return <Ban />;
    case "unblock":
      return <ShieldCheck />;
  }
}

/**
 * The hover bar on one message row.
 *
 * Presentation only: `row-actions.ts` decides which buttons exist, and
 * `onRun` lets the inbox reuse its existing action paths. The bar is drawn
 * inside the row, so every click and key press stops here instead of opening
 * the message behind it.
 */
export function RowActions({
  actions,
  ownerLabel,
  onRun,
}: {
  actions: RowActionSpec[];
  ownerLabel: string;
  onRun: (id: RowActionId) => void;
}) {
  if (actions.length === 0) return null;

  return (
    <div
      className="row-actions"
      role="toolbar"
      aria-label={`Actions for ${ownerLabel}`}
      onClick={(event) => event.stopPropagation()}
      onKeyDown={(event) => event.stopPropagation()}
    >
      {actions.map((spec) => (
        <Fragment key={spec.id}>
          {spec.separated && <span className="tool-divider row-actions-divider" />}
          <IconButton
            label={spec.label}
            disabled={spec.disabled}
            aria-pressed={spec.pressed}
            className={spec.stateClass ?? ""}
            onClick={(event) => {
              event.stopPropagation();
              onRun(spec.id);
            }}
          >
            {iconFor(spec.icon)}
          </IconButton>
        </Fragment>
      ))}
    </div>
  );
}
