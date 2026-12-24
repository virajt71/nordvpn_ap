import { createFileRoute } from "@tanstack/react-router";
import { useState } from "react";
import { RadioTower, RefreshCw, Wifi } from "lucide-react";
import { Button } from "@/components/ui/button";
import { OfflineNotice, PageHeading } from "@/components/layout/vpn-shell";
import { useVpn } from "@/components/layout/use-vpn";
import type { Stack, WifiInterface } from "@/lib/vpn";

export const Route = createFileRoute("/interfaces")({
  head: () => ({
    meta: [
      { title: "WiFi Interfaces | VPN AP Manager" },
      {
        name: "description",
        content: "Inspect wireless interface capabilities and access-point readiness.",
      },
      { property: "og:title", content: "VPN AP Manager WiFi Interfaces" },
      {
        property: "og:description",
        content: "Inspect wireless interface capabilities and access-point readiness.",
      },
      { property: "og:type", content: "website" },
      { name: "twitter:card", content: "summary_large_image" },
    ],
  }),
  component: InterfacesPage,
});

function InterfacesPage() {
  const { interfaces, stacks, health, refresh, request, notify } = useVpn();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  const unblock = async () => {
    setBusy(true);
    setError("");
    try {
      await request("/rfkill/unblock", { method: "POST" });
      await refresh();
      notify("Wireless radio unblock requested.");
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Could not unblock radio.");
    } finally {
      setBusy(false);
    }
  };

  const rolesOf = (iface: WifiInterface) => ({
    ap: stacks.filter((s) => s.ap_iface === iface.name),
    uplink: stacks.filter((s) => s.mode !== "ap" && s.uplink_iface === iface.name),
  });
  const unused = interfaces.filter((i) => {
    const r = rolesOf(i);
    return !r.ap.length && !r.uplink.length;
  });
  const free = unused.filter((i) => i.supports_ap);
  const groups = [
    { title: "Free to use", radios: free },
    { title: "In use", radios: interfaces.filter((i) => !unused.includes(i)) },
    { title: "Cannot host an access point", radios: unused.filter((i) => !i.supports_ap) },
  ].filter((g) => g.radios.length);

  return (
    <div className="space-y-6">
      <PageHeading
        title="Wi-Fi radios"
        description={
          health
            ? `${interfaces.length} detected · ${free.length} free for a new access point`
            : "Wireless adapters on this machine."
        }
        action={
          <div className="flex flex-wrap gap-2">
            <Button variant="outline" disabled={!health || busy} onClick={() => void unblock()}>
              <RadioTower /> {busy ? "Unblocking…" : "Unblock radios"}
            </Button>
            <Button variant="outline" onClick={() => void refresh()}>
              <RefreshCw /> Refresh
            </Button>
          </div>
        }
      />

      <OfflineNotice />
      {error && (
        <p
          role="alert"
          className="rounded-md border border-warning/30 bg-warning/10 px-4 py-3 text-sm text-warning"
        >
          {error}
        </p>
      )}

      {health && !interfaces.length && (
        <div className="rounded-xl border border-dashed border-border px-6 py-14 text-center">
          <Wifi className="mx-auto size-8 text-muted-foreground" />
          <h2 className="mt-4 text-base font-semibold">No wireless interfaces detected</h2>
          <p className="mt-2 text-sm text-muted-foreground">
            Connect an AP-capable adapter to the host and refresh.
          </p>
        </div>
      )}

      {groups.map((group) => (
        <section key={group.title} className="space-y-3">
          <h2 className="text-base font-semibold">{group.title}</h2>
          <div className="grid gap-3 [grid-template-columns:repeat(auto-fill,minmax(min(100%,340px),1fr))]">
            {group.radios.map((iface) => (
              <RadioCard key={iface.name} iface={iface} {...rolesOf(iface)} />
            ))}
          </div>
        </section>
      ))}
    </div>
  );
}

function RadioCard({ iface, ap, uplink }: { iface: WifiInterface; ap: Stack[]; uplink: Stack[] }) {
  const names = (list: Stack[]) => list.map((s) => s.ssid).join(", ");
  const live = ap.filter((s) => s.status === "running");
  const [role, tone] = live.length
    ? [`Broadcasting ${names(live)}`, "text-primary"]
    : ap.length
      ? [`Held by ${names(ap)} (not running)`, "text-warning"]
      : uplink.length
        ? [`Uplink for ${names(uplink)}`, "text-primary"]
        : iface.supports_ap
          ? ["Free", "text-success"]
          : ["Station only", "text-muted-foreground"];
  const features: [string, boolean][] = [
    ["2.4 GHz", iface.supports_2_4ghz],
    ["5 GHz", iface.supports_5ghz],
    iface.supports_ax
      ? ["Wi-Fi 6", true]
      : iface.supports_ac
        ? ["Wi-Fi 5", true]
        : ["Wi-Fi 4", iface.supports_n],
    ["WPA3", iface.supports_wpa3],
  ];
  const facts = [
    ["Default channel", iface.default_channel],
    ["Width", `${iface.default_width} MHz`],
    ["Access point mode", iface.supports_ap ? "Supported" : "Not supported"],
  ] as const;

  return (
    <article className={`surface space-y-3.5 p-5 ${role === "Free" ? "!border-success/50" : ""}`}>
      <div className="flex items-baseline justify-between gap-3">
        <h3 className="font-mono text-xl font-semibold">{iface.name}</h3>
        <span className={`min-w-0 break-words text-right text-[13px] font-semibold ${tone}`}>
          {role}
        </span>
      </div>
      <p className="text-sm text-muted-foreground">
        {iface.vendor_model || "Wireless network adapter"}
      </p>
      <ul aria-label="Bands and features" className="flex flex-wrap gap-2">
        {features.map(([label, has]) => (
          <li
            key={label}
            className={`rounded-md px-2.5 py-1 text-xs ${has ? "bg-secondary" : "text-muted-foreground line-through"}`}
          >
            {label}
            {!has && <span className="sr-only"> not supported</span>}
          </li>
        ))}
      </ul>
      <dl className="flex flex-wrap gap-6 border-t border-border pt-3 text-[13px]">
        {facts.map(([term, value]) => (
          <div key={term}>
            <dt className="text-muted-foreground">{term}</dt>
            <dd className="mt-0.5 font-mono">{value}</dd>
          </div>
        ))}
      </dl>
    </article>
  );
}
