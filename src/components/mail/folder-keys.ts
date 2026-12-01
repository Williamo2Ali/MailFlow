/**
 * Which provider folder a sidebar entry refreshes.
 *
 * Labels are views over Inbox, and Blocked is a view over Spam: blocked mail is
 * moved to Spam at the provider, so that is the folder to page and to sync.
 * The Rust side only accepts real folder keys, so passing the sidebar key
 * through unchanged would sync nothing and page the wrong cursor.
 */
export function refreshFolderFor(folder: string): string {
  if (folder.startsWith("label:")) return "inbox";

  const key = folder.toLowerCase();
  // Blocked mail has been moved to Spam at the provider, so that is the folder
  // to page; Inbox would fetch the wrong older page.
  return key === "blocked" ? "spam" : key;
}
