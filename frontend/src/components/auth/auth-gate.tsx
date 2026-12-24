import { useCallback, useEffect, useState, type FormEvent, type ReactNode } from "react";
import { X } from "lucide-react";
import { AccountContext } from "@/components/auth/use-account";
import { Button } from "@/components/ui/button";
import { UNAUTHORIZED_EVENT, vpnRequest } from "@/lib/vpn";

type Status = { configured: boolean; authenticated: boolean; username: string | null };
const post = (path: string, body: object = {}) =>
  vpnRequest(path, { method: "POST", body: JSON.stringify(body) });
const message = (caught: unknown) =>
  caught instanceof Error ? caught.message : "Something went wrong.";

// Mirrors check_password_rule in src/auth.rs; the server is the one that enforces it.
const PASSWORD_RULES: [string, RegExp][] = [
  ["8 characters or more", /^.{8,}$/u],
  ["A capital letter", /\p{Lu}/u],
  ["A number", /\p{N}/u],
  ["A symbol, such as ! @ # ?", /[^\p{L}\p{N}\s]/u],
];
const meetsRules = (password: string) => PASSWORD_RULES.every(([, rule]) => rule.test(password));
const RULE_ERROR = "The password does not meet all the requirements.";

function PasswordRules({ value }: { value: string }) {
  return (
    <ul aria-label="Password requirements" className="space-y-0.5 text-xs">
      {PASSWORD_RULES.map(([label, rule]) => (
        <li key={label} className={rule.test(value) ? "text-success" : "text-muted-foreground"}>
          {rule.test(value) ? "✓" : "•"} {label}
        </li>
      ))}
    </ul>
  );
}

function PasswordField({
  id,
  label,
  value,
  onChange,
  autoComplete,
}: {
  id: string;
  label: string;
  value: string;
  onChange: (v: string) => void;
  autoComplete: "current-password" | "new-password";
}) {
  return (
    <div className="space-y-1.5">
      <label className="label" htmlFor={id}>
        {label}
      </label>
      <input
        id={id}
        type="password"
        required
        minLength={autoComplete === "new-password" ? 8 : undefined}
        autoComplete={autoComplete}
        className="field"
        value={value}
        onChange={(e) => onChange(e.target.value)}
      />
    </div>
  );
}

/** Shows the app only to a signed-in user; otherwise the create-login or sign-in screen. */
export function AuthGate({ children }: { children: ReactNode }) {
  const [status, setStatus] = useState<Status | null>(null);
  const [error, setError] = useState("");

  const check = useCallback(
    () =>
      vpnRequest<Status>("/auth/status")
        .then((next) => {
          setStatus(next);
          setError("");
        })
        .catch((caught) => setError(message(caught))),
    [],
  );

  useEffect(() => {
    void check();
    const onUnauthorized = () => void check();
    window.addEventListener(UNAUTHORIZED_EVENT, onUnauthorized);
    return () => window.removeEventListener(UNAUTHORIZED_EVENT, onUnauthorized);
  }, [check]);

  if (!status) {
    return (
      <div className="grid min-h-screen place-items-center bg-background p-4 text-center text-sm text-muted-foreground">
        {error ? (
          <div className="space-y-3">
            <p role="alert">{error}</p>
            <Button variant="outline" onClick={() => void check()}>
              Retry
            </Button>
          </div>
        ) : (
          "Connecting…"
        )}
      </div>
    );
  }

  if (!status.authenticated)
    return <SignIn key={String(status.configured)} isNew={!status.configured} onDone={check} />;

  const signOut = async () => {
    await post("/auth/logout").catch(() => undefined);
    await check();
  };

  return (
    <AccountContext.Provider value={{ username: status.username ?? "", signOut }}>
      {children}
    </AccountContext.Provider>
  );
}

function SignIn({ isNew, onDone }: { isNew: boolean; onDone: () => Promise<void> }) {
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [repeat, setRepeat] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (isNew && !meetsRules(password)) return setError(RULE_ERROR);
    if (isNew && password !== repeat) return setError("The passwords do not match.");
    setBusy(true);
    setError("");
    try {
      await post(isNew ? "/auth/setup" : "/auth/login", { username, password });
      await onDone();
    } catch (caught) {
      setError(message(caught));
      setBusy(false);
    }
  };

  return (
    <div className="grid min-h-screen place-items-center bg-background p-4 text-foreground">
      <main className="surface w-full max-w-sm p-6">
        <p className="text-sm font-semibold text-muted-foreground">VPN AP Manager</p>
        <h1 className="mt-1 text-2xl font-bold">{isNew ? "Create your login" : "Sign in"}</h1>
        {isNew && (
          <p className="mt-2 text-sm text-muted-foreground">
            This protects the manager from others on your network.
          </p>
        )}
        <form onSubmit={submit} className="mt-5 space-y-4">
          <div className="space-y-1.5">
            <label className="label" htmlFor="username">
              Username
            </label>
            <input
              id="username"
              className="field"
              required
              autoFocus
              autoComplete="username"
              value={username}
              onChange={(e) => setUsername(e.target.value)}
            />
          </div>
          <PasswordField
            id="password"
            label="Password"
            value={password}
            onChange={setPassword}
            autoComplete={isNew ? "new-password" : "current-password"}
          />
          {isNew && <PasswordRules value={password} />}
          {isNew && (
            <PasswordField
              id="repeat"
              label="Repeat password"
              value={repeat}
              onChange={setRepeat}
              autoComplete="new-password"
            />
          )}
          {error && (
            <p role="alert" className="text-sm text-warning">
              {error}
            </p>
          )}
          <Button type="submit" className="w-full" disabled={busy}>
            {busy ? "Please wait…" : isNew ? "Create login" : "Sign in"}
          </Button>
        </form>
        {!isNew && (
          <details className="mt-4 text-sm text-muted-foreground">
            <summary className="cursor-pointer py-1 text-primary">Forgot your password?</summary>
            <p className="mt-2">
              On the computer that runs the manager, in the project folder, run:
            </p>
            <code className="mt-2 block break-all rounded-md bg-background p-3 font-mono text-xs text-foreground">
              docker compose exec ap-manager ap-manager reset-password
            </code>
            <p className="mt-2">Then reload this page and create a new login.</p>
          </details>
        )}
      </main>
    </div>
  );
}

export function ChangePasswordDialog({
  onClose,
  onChanged,
}: {
  onClose: () => void;
  onChanged: () => void;
}) {
  const [current, setCurrent] = useState("");
  const [next, setNext] = useState("");
  const [repeat, setRepeat] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!meetsRules(next)) return setError(RULE_ERROR);
    if (next !== repeat) return setError("The new passwords do not match.");
    setBusy(true);
    setError("");
    try {
      await post("/auth/password", { current_password: current, new_password: next });
      onChanged();
      onClose();
    } catch (caught) {
      setError(message(caught));
      setBusy(false);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 grid place-items-center bg-background/80 p-4"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <section
        role="dialog"
        aria-modal="true"
        aria-label="Change password"
        className="w-full max-w-sm rounded-xl border border-border bg-card p-6 shadow-xl"
      >
        <div className="flex items-center justify-between">
          <h2 className="text-lg font-bold">Change password</h2>
          <Button variant="ghost" size="icon" aria-label="Close" onClick={onClose}>
            <X />
          </Button>
        </div>
        <form onSubmit={submit} className="mt-4 space-y-4">
          <PasswordField
            id="current-password"
            label="Current password"
            value={current}
            onChange={setCurrent}
            autoComplete="current-password"
          />
          <PasswordField
            id="new-password"
            label="New password"
            value={next}
            onChange={setNext}
            autoComplete="new-password"
          />
          <PasswordRules value={next} />
          <PasswordField
            id="repeat-password"
            label="Repeat new password"
            value={repeat}
            onChange={setRepeat}
            autoComplete="new-password"
          />
          {error && (
            <p role="alert" className="text-sm text-warning">
              {error}
            </p>
          )}
          <Button type="submit" className="w-full" disabled={busy}>
            {busy ? "Saving…" : "Change password"}
          </Button>
        </form>
      </section>
    </div>
  );
}
