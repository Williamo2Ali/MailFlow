import { useEffect, useRef, useState } from "react";
import {
  AlertCircle,
  ArrowLeft,
  Check,
  ChevronRight,
  Globe,
  Loader2,
  MousePointerClick,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogTitle, DialogDescription } from "@/components/ui/dialog";
import {
  useAddAccount,
  useBrowsers,
  useCancelAddAccount,
  usePickBrowser,
} from "@/hooks/use-mail-data";
import { useMail } from "./mail-context";
import { ProviderIcon } from "./mail-primitives";
import type { ProviderBrand, ProviderKind } from "@/types/domain";

type ProviderOption = {
  brand: ProviderBrand;
  kind: ProviderKind;
  name: string;
  /** The service name used in copy: "Google" or "Microsoft". */
  service: string;
  emailPlaceholder: string;
};

const providers: ProviderOption[] = [
  {
    brand: "gmail",
    kind: "google",
    name: "Google / Gmail",
    service: "Google",
    emailPlaceholder: "name@gmail.com",
  },
  {
    brand: "outlook",
    kind: "microsoft",
    name: "Microsoft Outlook",
    service: "Microsoft",
    emailPlaceholder: "name@outlook.com",
  },
  {
    brand: "hotmail",
    kind: "microsoft",
    name: "Hotmail",
    service: "Microsoft",
    emailPlaceholder: "name@hotmail.com",
  },
  {
    brand: "microsoft",
    kind: "microsoft",
    name: "Microsoft 365",
    service: "Microsoft",
    emailPlaceholder: "name@company.com",
  },
];

export function AddAccountDialog() {
  const { addAccountOpen, setAddAccountOpen } = useMail();
  const addAccount = useAddAccount();
  const cancelAccount = useCancelAddAccount();
  const browsers = useBrowsers();
  const pickBrowser = usePickBrowser();

  const [provider, setProvider] = useState<ProviderOption | null>(null);
  const [browser, setBrowser] = useState("");
  const [customBrowser, setCustomBrowser] = useState("");
  const [email, setEmail] = useState("");
  const [connecting, setConnecting] = useState(false);
  const [error, setError] = useState("");
  // Each attempt gets a number, so a cancelled flow that settles late can never
  // write into the attempt that replaced it.
  const attempt = useRef(0);

  // Every opening starts clean, so a previous attempt never leaks into the next.
  useEffect(() => {
    if (!addAccountOpen) return;

    setProvider(null);
    setBrowser("");
    setCustomBrowser("");
    setEmail("");
    setConnecting(false);
    setError("");
  }, [addAccountOpen]);

  const installed = browsers.data ?? [];
  const chosenBrowser = browser === "custom" ? customBrowser : browser;

  async function connect() {
    if (!provider) return;

    const current = ++attempt.current;
    setError("");
    setConnecting(true);

    try {
      await addAccount.mutateAsync({
        kind: provider.kind,
        ...(chosenBrowser ? { browserPath: chosenBrowser } : {}),
        ...(email.trim() ? { emailHint: email.trim() } : {}),
      });
      if (current === attempt.current) setAddAccountOpen(false);
    } catch (cause) {
      // A cancel is not a failure: the person closed the flow on purpose.
      if (current === attempt.current) setError(message(cause));
    } finally {
      if (current === attempt.current) setConnecting(false);
    }
  }

  /** Closing the dialog while waiting also stops the native listener. */
  function cancel() {
    attempt.current += 1;
    void cancelAccount.mutateAsync().catch(() => undefined);
    setConnecting(false);
    setAddAccountOpen(false);
  }

  async function chooseBrowserFile() {
    setError("");

    try {
      const path = await pickBrowser.mutateAsync();
      if (!path) return;
      setCustomBrowser(path);
      setBrowser("custom");
    } catch (cause) {
      setError(message(cause));
    }
  }

  return (
    <Dialog
      open={addAccountOpen}
      onOpenChange={(open) => {
        if (open) {
          setAddAccountOpen(true);
          return;
        }

        // Closing is a cancel: the native listener stops at once instead of
        // sitting on a dead browser tab until the timeout.
        if (connecting) {
          cancel();
          return;
        }

        setAddAccountOpen(false);
        setError("");
      }}
    >
      <DialogContent>
        <DialogTitle>Add an account</DialogTitle>
        <DialogDescription className="provider-dialog-copy">
          {connecting
            ? `Finish signing in with ${provider?.service ?? "your provider"} in your browser.`
            : provider
              ? "Choose the browser that is already signed in to the account you want to add."
              : "Choose your email provider."}
        </DialogDescription>

        {connecting ? (
          <div className="provider-waiting">
            <Loader2 className="animate-spin" size={18} />
            <div>
              <strong>Waiting for {provider?.service ?? "your provider"}…</strong>
              <p>
                Sign in, approve access, then come back here. If the browser opens with a different
                account, choose “Use another account”.
              </p>
              <p className="provider-waiting-hint">Closed the browser? Cancel and start again.</p>
              <Button variant="outline" size="sm" className="provider-cancel" onClick={cancel}>
                Cancel sign-in
              </Button>
            </div>
          </div>
        ) : provider ? (
          <div className="signin-setup">
            <div className="signin-provider">
              <ProviderIcon provider={provider.brand} />
              <strong>{provider.name}</strong>
              <Button variant="ghost" size="sm" onClick={() => setProvider(null)}>
                <ArrowLeft size={12} />
                Change
              </Button>
            </div>

            <label className="signin-field">
              <span>Open the sign-in page in</span>
              <select value={browser} onChange={(event) => setBrowser(event.target.value)}>
                <option value="">System default browser</option>
                {installed.map((item) => (
                  <option key={item.path} value={item.path}>
                    {item.name}
                  </option>
                ))}
                {customBrowser && <option value="custom">{fileName(customBrowser)}</option>}
              </select>
            </label>

            <div className="signin-browse">
              <Button
                variant="outline"
                size="sm"
                onClick={() => void chooseBrowserFile()}
                disabled={pickBrowser.isPending}
              >
                <Globe size={13} />
                {pickBrowser.isPending ? "Opening…" : "Other browser…"}
              </Button>
              <p>
                Every browser keeps its own {provider.service} session. Pick the one where this
                account is signed in; a browser already running simply opens a new window.
              </p>
            </div>

            <label className="signin-field">
              <span>{provider.service} account (optional)</span>
              <input
                type="email"
                dir="ltr"
                autoComplete="off"
                spellCheck={false}
                value={email}
                placeholder={provider.emailPlaceholder}
                onChange={(event) => setEmail(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter") {
                    event.preventDefault();
                    void connect();
                  }
                }}
              />
            </label>

            <p className="signin-hint">
              <MousePointerClick size={12} />
              {provider.service} still shows its account chooser; the email only preselects the
              right one.
            </p>

            <Button variant="mail" onClick={() => void connect()} disabled={addAccount.isPending}>
              Continue with {provider.service}
              <ChevronRight size={14} />
            </Button>
          </div>
        ) : (
          <div className="provider-options">
            {providers.map((item) => (
              <Button
                variant="outline"
                className="provider-option"
                key={item.brand}
                onClick={() => setProvider(item)}
              >
                <ProviderIcon provider={item.brand} />
                {item.name}
                <ChevronRight />
              </Button>
            ))}
          </div>
        )}

        {error && (
          <p className="provider-error" role="alert">
            <AlertCircle size={12} />
            {error}
          </p>
        )}

        <p className="text-[10px] text-muted-foreground flex items-center gap-2 mt-2">
          <Check size={12} />
          Your email stays yours. Always.
        </p>
      </DialogContent>
    </Dialog>
  );
}

function fileName(path: string): string {
  return path.split(/[\\/]/).pop() || path;
}

function message(cause: unknown): string {
  if (typeof cause === "string") return cause;
  if (cause instanceof Error) return cause.message;
  return "Sign-in did not finish. Please try again.";
}
