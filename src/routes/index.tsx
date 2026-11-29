import { createFileRoute } from "@tanstack/react-router";
import { InboxView } from "@/components/mail/inbox";

// The home route ships no og:image, so serve-time hosting can inject the
// project's social preview (explicit og:image or latest screenshot).
export const Route = createFileRoute("/")({
  head: () => ({
    meta: [
      { title: "Inbox · MailFlow" },
      {
        name: "description",
        content:
          "A calmer inbox. Your conversations from Gmail, Outlook, and Hotmail, thoughtfully together in MailFlow.",
      },
      { property: "og:title", content: "Inbox · MailFlow" },
      {
        property: "og:description",
        content: "A little more focus. A little less noise. Your email, thoughtfully together.",
      },
      { property: "og:type", content: "website" },
      { name: "twitter:card", content: "summary_large_image" },
    ],
  }),
  component: InboxView,
});
