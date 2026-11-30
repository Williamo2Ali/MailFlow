import { Loader2 } from "lucide-react";

import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { useAttachmentPreview, type PreviewRequest } from "@/hooks/use-mail-data";

/** Tauri rejects with the serialized error itself, so a string is expected. */
function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return "Preview failed.";
}

/**
 * Shows one attachment exactly as Rust rendered it.
 *
 * The HTML is a complete document and goes into a frame with an empty sandbox,
 * so no script, form, popup, or navigation can run, whatever the file held.
 */
export function AttachmentPreviewDialog({
  request,
  onClose,
}: {
  request: PreviewRequest | null;
  onClose: () => void;
}) {
  const preview = useAttachmentPreview(request);

  return (
    <Dialog
      open={request !== null}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
    >
      <DialogContent className="attachment-preview-dialog">
        <div className="attachment-preview-head">
          <DialogTitle className="attachment-preview-title" title={request?.name}>
            {request?.name ?? "Attachment preview"}
          </DialogTitle>
          <DialogDescription>
            Rendered inside MailFlow. Links and scripts are not active here.
          </DialogDescription>
        </div>
        <div className="attachment-preview-body">
          {preview.isPending ? (
            <div className="attachment-preview-state">
              <Loader2 className="animate-spin" size={16} />
              Preparing preview…
            </div>
          ) : preview.isError ? (
            <p className="attachment-preview-state error">{errorText(preview.error)}</p>
          ) : preview.data ? (
            <iframe
              title={`Preview of ${request?.name ?? "attachment"}`}
              className="attachment-preview-frame"
              // Never add allow-scripts or allow-same-origin: the document is
              // untrusted output, even though Rust sanitized it first.
              sandbox=""
              srcDoc={preview.data.html}
            />
          ) : null}
        </div>
        {preview.data?.note && <p className="attachment-preview-note">{preview.data.note}</p>}
      </DialogContent>
    </Dialog>
  );
}
