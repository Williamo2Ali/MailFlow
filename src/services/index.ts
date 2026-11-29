import type { MailService } from "./contracts";
import { mockMailService } from "./mock-service";
import { tauriMailService } from "./tauri-service";

export type { MailQuery, MailService } from "./contracts";

/** True when the page is running inside a Tauri window. */
export function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/**
 * The single entry point for mail data.
 * Browsers get the mock; the desktop build gets the Rust backend.
 */
export const mailService: MailService = isTauri() ? tauriMailService : mockMailService;
