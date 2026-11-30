import type { AttachmentMeta } from "@/types/domain";

const FOLDER_TAGS: Record<string, string> = {
  inbox: "Inbox",
  sent: "Sent",
  drafts: "Drafts",
  spam: "Spam",
  trash: "Trash",
  archive: "Archive",
};

export function folderTag(folder: string): string {
  return FOLDER_TAGS[folder] ?? "Mail";
}

const MIME_LABELS: Record<string, string> = {
  "application/pdf": "PDF document",
  "application/zip": "ZIP archive",
  "application/json": "JSON file",
  "text/plain": "Text file",
  "text/csv": "CSV file",
  "text/html": "HTML file",
  "image/png": "PNG image",
  "image/jpeg": "JPEG image",
  "image/gif": "GIF image",
  "image/webp": "WebP image",
  "audio/mpeg": "Audio file",
  "video/mp4": "Video file",
};

/** Human-readable file size; providers report bytes, not megabytes. */
export function formatSize(bytes: number): string {
  if (!bytes) return "Unknown size";

  const units = ["B", "KB", "MB", "GB"];
  let value = bytes;
  let unit = 0;

  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }

  const rounded = value >= 10 || unit === 0 ? Math.round(value) : Math.round(value * 10) / 10;
  return `${rounded} ${units[unit]}`;
}

/** A short badge for the attachment card, e.g. "PDF" or "XLSX". */
export function fileBadge(file: Pick<AttachmentMeta, "name" | "mimeType">): string {
  const extension = file.name.split(".").pop()?.toUpperCase() ?? "";
  if (extension && extension.length <= 5) return extension;

  const known: Record<string, string> = {
    "application/pdf": "PDF",
    "application/zip": "ZIP",
    "text/plain": "TXT",
    "image/png": "PNG",
    "image/jpeg": "JPG",
  };
  return known[file.mimeType] ?? "FILE";
}

/** The long form under the file name, e.g. "PDF document". */
export function fileLabel(file: Pick<AttachmentMeta, "mimeType">): string {
  return MIME_LABELS[file.mimeType] ?? file.mimeType.split("/").pop()?.toUpperCase() ?? "File";
}

/** Extensions the Rust previewer accepts, minus the blocked and unsupported kinds. */
const PREVIEWABLE = new Set([
  "png",
  "jpg",
  "jpeg",
  "gif",
  "webp",
  "bmp",
  "svg",
  "pdf",
  "txt",
  "log",
  "json",
  "xml",
  "csv",
  "tsv",
  "eml",
  "ini",
  "yaml",
  "yml",
  "md",
  "markdown",
  "doc",
  "docx",
  "odt",
  "rtf",
  "xls",
  "xlsx",
  "xlsm",
  "ods",
  "ppt",
  "pptx",
  "odp",
  "zip",
  "rar",
  "7z",
  "tar",
  "gz",
  "tgz",
  "bz2",
  "xz",
]);

/** Whether the attachment card should offer a preview at all. */
export function canPreview(name: string): boolean {
  const extension = name.split(".").pop()?.toLowerCase() ?? "";
  return PREVIEWABLE.has(extension);
}

export function formatReportTime(value: string): string {
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? value : date.toLocaleString();
}
