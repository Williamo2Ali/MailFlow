import { Skeleton } from "@/components/ui/skeleton";

/** Widths vary a little so the rows read as mail, not as a test pattern. Fixed, not random. */
const ROWS = [
  { sender: "w-28", subject: "w-3/4", preview: "w-full" },
  { sender: "w-20", subject: "w-2/3", preview: "w-11/12" },
  { sender: "w-32", subject: "w-4/5", preview: "w-5/6" },
  { sender: "w-24", subject: "w-1/2", preview: "w-full" },
  { sender: "w-28", subject: "w-3/5", preview: "w-4/5" },
  { sender: "w-20", subject: "w-3/4", preview: "w-10/12" },
  { sender: "w-36", subject: "w-2/3", preview: "w-full" },
];

/** Stands in for the message list until the first load finishes. */
export function EmailListSkeleton() {
  return (
    <div className="email-skeleton" role="status" aria-busy="true" aria-live="polite">
      <span className="sr-only">Loading messages…</span>
      {ROWS.map((row, index) => (
        <div key={index} className="email-skeleton-row" aria-hidden="true">
          <Skeleton className="email-skeleton-avatar" />
          <div className="email-skeleton-content">
            <div className="email-skeleton-top">
              <Skeleton className={`h-3 ${row.sender}`} />
              <Skeleton className="h-2.5 w-12" />
            </div>
            <Skeleton className={`h-3.5 ${row.subject}`} />
            <Skeleton className={`h-3 ${row.preview}`} />
          </div>
        </div>
      ))}
    </div>
  );
}
