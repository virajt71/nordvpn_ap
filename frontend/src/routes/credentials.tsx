import { createFileRoute } from "@tanstack/react-router";
import { useEffect, useState, type FormEvent } from "react";
import { Check, Eye, EyeOff, Save } from "lucide-react";
import { Button } from "@/components/ui/button";
import { OfflineNotice, PageHeading } from "@/components/layout/vpn-shell";
import { useVpn } from "@/components/layout/use-vpn";
import type { Credentials } from "@/lib/vpn";
import { copyToClipboard } from "@/lib/clipboard";

export const Route = createFileRoute("/credentials")({
  head: () => ({
    meta: [
      { title: "Credentials | VPN AP Manager" },
      {
        name: "description",
        content: "Manage NordVPN, WireGuard, and OpenVPN credentials for your access points.",
      },
      { property: "og:title", content: "VPN AP Manager Credentials" },
      {
        property: "og:description",
        content: "Manage NordVPN, WireGuard, and OpenVPN credentials for your access points.",
      },
      { property: "og:type", content: "website" },
      { name: "twitter:card", content: "summary_large_image" },
    ],
  }),
  component: CredentialsPage,
});

function CredentialsPage() {
  const { health, request, notify } = useVpn();
  const [status, setStatus] = useState<Credentials | null>(null);
  const [values, setValues] = useState({
    nordvpn_token: "",
    wireguard_private_key: "",
    openvpn_user: "",
    openvpn_password: "",
  });
  const [visible, setVisible] = useState<Record<string, boolean>>({});
  const [busy, setBusy] = useState(false);
  // Stored secrets fetched on demand; dropped again on Hide and after saving.
  const [revealed, setRevealed] = useState<Record<string, string>>({});
  const [copied, setCopied] = useState("");
  const [error, setError] = useState("");

  const healthStatus = health?.status;
  useEffect(() => {
    if (healthStatus !== undefined) {
      void request<Credentials>("/credentials")
        .then(setStatus)
        .catch((caught) =>
          setError(caught instanceof Error ? caught.message : "Could not load credential status."),
        );
    }
  }, [healthStatus, request]);

  const fetchStored = async (field: string) =>
    (
      await request<{ value: string }>("/credentials/reveal", {
        method: "POST",
        body: JSON.stringify({ field }),
      })
    ).value;

  const toggleStored = async (field: string) => {
    if (revealed[field] !== undefined) {
      setRevealed(({ [field]: _, ...rest }) => rest);
      return;
    }
    setError("");
    try {
      const value = await fetchStored(field);
      setRevealed((r) => ({ ...r, [field]: value }));
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Could not show the stored value.");
    }
  };

  const copyStored = async (field: string) => {
    setError("");
    try {
      const ok = await copyToClipboard(revealed[field] ?? (await fetchStored(field)));
      if (!ok) throw new Error("Failed to copy to clipboard.");
      setCopied(field);
      window.setTimeout(() => setCopied(""), 2000);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Could not copy the stored value.");
    }
  };

  const save = async (event: FormEvent) => {
    event.preventDefault();
    setBusy(true);
    setError("");

    const payload = Object.fromEntries(Object.entries(values).filter(([, value]) => value.trim()));
    if (!Object.keys(payload).length) {
      setError("Enter a new value before saving.");
      setBusy(false);
      return;
    }

    try {
      await request("/credentials", { method: "PATCH", body: JSON.stringify(payload) });
      setStatus(await request<Credentials>("/credentials"));
      setValues({
        nordvpn_token: "",
        wireguard_private_key: "",
        openvpn_user: "",
        openvpn_password: "",
      });
      setRevealed({});
      notify("VPN credentials updated successfully.");
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Could not save credentials.");
    } finally {
      setBusy(false);
    }
  };

  // Text input for a new value; the eye only unmasks what is being typed.
  const renderInput = (key: keyof typeof values, label: string, placeholder: string) => (
    <div className="space-y-1.5">
      <label className="block text-[13px] text-muted-foreground" htmlFor={key}>
        {label}
      </label>
      <div className="flex gap-1.5">
        <input
          id={key}
          className="field min-w-0 font-mono"
          autoComplete="off"
          type={visible[key] || key === "openvpn_user" ? "text" : "password"}
          value={values[key]}
          onChange={(e) => setValues((v) => ({ ...v, [key]: e.target.value }))}
          placeholder={placeholder}
        />
        {values[key] && key !== "openvpn_user" && (
          <Button
            type="button"
            variant="outline"
            size="icon"
            aria-label={visible[key] ? `Hide typed ${label}` : `Show typed ${label}`}
            onClick={() => setVisible((v) => ({ ...v, [key]: !v[key] }))}
          >
            {visible[key] ? <EyeOff /> : <Eye />}
          </Button>
        )}
      </div>
    </div>
  );

  const renderStored = (field: keyof typeof values, label: string, configured?: boolean) => (
    <div className="space-y-2">
      <div className="flex items-center justify-between gap-3">
        <span className="text-sm font-semibold">{label}</span>
        <span className={`text-[13px] ${configured ? "text-success" : "text-warning"}`}>
          {status ? (configured ? "Stored" : "Not set") : "—"}
        </span>
      </div>
      {configured && (
        <div className="flex flex-wrap items-center gap-2 rounded-lg bg-background py-2 pl-4 pr-2">
          <span className="min-w-0 flex-1 basis-56 break-all font-mono text-sm">
            {revealed[field] ?? "••••••••••••••••"}
          </span>
          <Button
            type="button"
            variant="outline"
            aria-label={`${revealed[field] === undefined ? "Show" : "Hide"} stored ${label}`}
            onClick={() => void toggleStored(field)}
          >
            {revealed[field] === undefined ? "Show" : "Hide"}
          </Button>
          <Button
            type="button"
            variant="outline"
            aria-label={`Copy stored ${label}`}
            onClick={() => void copyStored(field)}
          >
            {copied === field ? (
              <>
                <Check className="text-success" /> Copied
              </>
            ) : (
              "Copy"
            )}
          </Button>
        </div>
      )}
    </div>
  );

  const hasKey = status?.has_wireguard_private_key;

  return (
    <div className="max-w-5xl space-y-6">
      <PageHeading
        title="VPN credentials"
        description="Used by every access point that tunnels through NordVPN. Stored secrets stay hidden until you press Show."
      />

      <OfflineNotice />

      <form onSubmit={save} className="space-y-6">
        <div className="grid items-start gap-4 lg:grid-cols-2">
          {/* ─── NordVPN & WireGuard ──────────────────────────────────────── */}
          <section className="surface space-y-5 p-6">
            <div>
              <h2 className="text-lg font-semibold">WireGuard</h2>
              <p className="mt-1 text-sm text-muted-foreground">NordLynx. Recommended.</p>
            </div>
            {renderStored("wireguard_private_key", "Private key", hasKey)}
            <div className="space-y-3 border-t border-border pt-4">
              {renderInput(
                "nordvpn_token",
                `${hasKey ? "Replace it with" : "Add it with"} a NordVPN access token (the key is fetched for you)`,
                "Paste access token",
              )}
              <details>
                <summary className="cursor-pointer py-2 text-sm text-primary">
                  Paste a private key instead
                </summary>
                <div className="pt-1">
                  {renderInput("wireguard_private_key", "New private key", "Base64 key")}
                </div>
              </details>
            </div>
          </section>

          {/* ─── OpenVPN Credentials ──────────────────────────────────────── */}
          <section className="surface space-y-5 p-6">
            <div>
              <h2 className="text-lg font-semibold">OpenVPN</h2>
              <p className="mt-1 text-sm text-muted-foreground">
                Fallback. Service credentials from your NordVPN dashboard.
              </p>
            </div>
            {renderStored("openvpn_user", "Service username", status?.has_openvpn_user)}
            {renderStored("openvpn_password", "Service password", status?.has_openvpn_password)}
            <div className="space-y-3 border-t border-border pt-4">
              {renderInput(
                "openvpn_user",
                "New username",
                status?.has_openvpn_user ? "Leave blank to keep" : "Enter service username",
              )}
              {renderInput(
                "openvpn_password",
                "New password",
                status?.has_openvpn_password ? "Leave blank to keep" : "Enter service password",
              )}
            </div>
          </section>
        </div>

        {error && (
          <p role="alert" className="text-sm text-warning">
            {error}
          </p>
        )}

        <div className="flex flex-wrap items-center justify-between gap-3">
          <span className="text-sm text-muted-foreground">Blank fields keep what is stored.</span>
          <Button type="submit" disabled={!health || busy}>
            <Save /> {busy ? "Saving…" : "Save changes"}
          </Button>
        </div>
      </form>
    </div>
  );
}
