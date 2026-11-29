import type { ComponentProps, ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";
import type { ProviderBrand } from "@/types/domain";

export function IconButton({
  label,
  children,
  className,
  ...props
}: Omit<ComponentProps<typeof Button>, "variant" | "size"> & {
  label: string;
  children: ReactNode;
}) {
  return (
    <Button
      variant="toolbar"
      size="icon"
      aria-label={label}
      title={label}
      className={cn("icon-button", className)}
      {...props}
    >
      {children}
    </Button>
  );
}

export function Avatar({
  name,
  src,
  tone = "green",
  size = "default",
}: {
  name: string;
  src?: string;
  tone?: string;
  size?: "default" | "lg" | "sm";
}) {
  return (
    <span className={cn("avatar", `avatar-${tone}`, size !== "default" && `avatar-${size}`)}>
      {src ? <img src={src} alt={name} /> : name}
    </span>
  );
}

export function MailFlowMark() {
  return (
    <span className="brand-mark">
      <img src="/Email.png" alt="" aria-hidden="true" draggable={false} />
    </span>
  );
}

export function ProviderIcon({ provider }: { provider: ProviderBrand }) {
  if (provider === "gmail")
    return (
      <svg className="provider-icon" viewBox="0 0 24 24" aria-label="Gmail">
        <path className="provider-blue" d="M2 6.5 6 9.6V20H3a1 1 0 0 1-1-1Z" />
        <path className="provider-green" d="m18 9.6 4-3.1V19a1 1 0 0 1-1 1h-3Z" />
        <path className="provider-yellow" d="M18 9.6V4.3l4 2.2Z" />
        <path
          className="provider-red"
          d="M2 6.5V5a2 2 0 0 1 3.2-1.6L12 8.5l6.8-5.1A2 2 0 0 1 22 5v1.5L12 14Z"
        />
      </svg>
    );
  if (provider === "microsoft")
    return (
      <svg className="provider-icon" viewBox="0 0 24 24" aria-label="Microsoft 365">
        <path className="provider-red" d="M2 2h9v9H2z" />
        <path className="provider-green" d="M13 2h9v9h-9z" />
        <path className="provider-blue" d="M2 13h9v9H2z" />
        <path className="provider-yellow" d="M13 13h9v9h-9z" />
      </svg>
    );
  return (
    <svg
      className="provider-icon"
      viewBox="0 0 24 24"
      aria-label={provider === "hotmail" ? "Hotmail" : "Outlook"}
    >
      <path className="provider-blue-light" d="M9 3h12v17H9z" />
      <path className="provider-blue" d="m8 10 7 5 8-5v10a1 1 0 0 1-1 1H8Z" />
      <path className="provider-blue-light" d="m8 10 7 5 8-5Z" />
      <path className="provider-blue" d="M1 5.5 13 3v19L1 19.5Z" />
      <path
        className="provider-paper"
        d="M7 8.5c-2.1 0-3.5 1.7-3.5 4s1.4 4 3.5 4 3.5-1.7 3.5-4-1.4-4-3.5-4Zm0 1.6c1.1 0 1.7.9 1.7 2.4S8.1 15 7 15s-1.7-1-1.7-2.5.6-2.4 1.7-2.4Z"
      />
    </svg>
  );
}

export function FigmaIcon() {
  return (
    <svg width="17" height="24" viewBox="0 0 18 27" fill="none" aria-label="Figma">
      <path className="provider-red" d="M4.5 0H9v9H4.5a4.5 4.5 0 0 1 0-9Z" />
      <path className="provider-yellow" d="M9 0h4.5a4.5 4.5 0 0 1 0 9H9Z" />
      <path className="provider-blue-light" d="M9 13.5a4.5 4.5 0 1 1 9 0 4.5 4.5 0 0 1-9 0Z" />
      <path fill="var(--avatar-lilac-ink)" d="M4.5 9H9v9H4.5a4.5 4.5 0 0 1 0-9Z" />
      <path className="provider-green" d="M4.5 18H9v4.5A4.5 4.5 0 1 1 4.5 18Z" />
    </svg>
  );
}
