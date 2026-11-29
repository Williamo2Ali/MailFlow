import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Copy, Minus, Square, X } from "lucide-react";

import { isTauri } from "@/services";

/**
 * The window frame MailFlow draws itself.
 *
 * Windows paints its own title bar in a colour the app cannot choose, so the
 * window is created undecorated and this bar supplies dragging plus the three
 * standard controls. In a plain browser it renders nothing.
 */
export function TitleBar() {
  if (!isTauri()) return null;

  return <DesktopTitleBar />;
}

function DesktopTitleBar() {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    const window = getCurrentWindow();
    let active = true;
    let stop: (() => void) | undefined;

    const readState = () => {
      void window.isMaximized().then((value) => {
        if (active) setMaximized(value);
      });
    };

    readState();
    void window
      .onResized(readState)
      .then((unlisten) => {
        if (active) stop = unlisten;
        else unlisten();
      })
      .catch(() => undefined);

    return () => {
      active = false;
      stop?.();
    };
  }, []);

  const window = getCurrentWindow();

  return (
    <div className="titlebar" data-tauri-drag-region>
      <span className="titlebar-brand" data-tauri-drag-region>
        MailFlow
      </span>
      <div className="titlebar-controls">
        <button
          type="button"
          aria-label="Minimize window"
          title="Minimize"
          onClick={() => void window.minimize()}
        >
          <Minus />
        </button>
        <button
          type="button"
          aria-label={maximized ? "Restore window" : "Maximize window"}
          title={maximized ? "Restore" : "Maximize"}
          onClick={() => void window.toggleMaximize()}
        >
          {maximized ? <Copy /> : <Square />}
        </button>
        <button
          type="button"
          aria-label="Close window"
          title="Close"
          className="titlebar-close"
          onClick={() => void window.close()}
        >
          <X />
        </button>
      </div>
    </div>
  );
}
