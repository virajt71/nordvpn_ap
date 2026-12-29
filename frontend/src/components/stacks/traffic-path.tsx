import type { Stack } from "@/lib/vpn";

/** How a client's traffic leaves through this stack: clients → radio → tunnel/uplink → internet. */
export function TrafficPath({ stack }: { stack: Stack }) {
  const up = stack.status === "running";
  const waiting = up && stack.vpn_enabled && !stack.vpn_ip;
  const degraded = stack.status === "starting" || stack.status === "error" || waiting;
  const line = degraded
    ? "bg-warning"
    : up
      ? stack.vpn_enabled
        ? "bg-success"
        : "bg-primary"
      : "bg-secondary";

  const route = stack.vpn_enabled
    ? {
        role: "VPN tunnel",
        name: `NordVPN, ${stack.vpn_city || stack.vpn_country || "auto"}`,
        detail: (up && stack.vpn_ip) || "not connected",
      }
    : stack.mode === "repeater"
      ? {
          role: "Uplink",
          name: stack.uplink_ssid || "Parent Wi-Fi",
          detail: stack.uplink_iface || "direct NAT",
        }
      : { role: "Routing", name: "Direct NAT", detail: "no tunnel" };

  const hops = [
    { role: "Wi-Fi clients", name: stack.ssid, detail: stack.subnet },
    {
      role: "Access point radio",
      name: stack.ap_iface,
      detail:
        (up && stack.radio) ||
        (stack.ap_channel
          ? `${stack.ap_channel > 14 ? "5 GHz" : "2.4 GHz"} · ch ${stack.ap_channel}`
          : "auto channel"),
    },
    route,
    {
      role: "Internet",
      name: !up
        ? "Unreachable"
        : waiting
          ? "Waiting for tunnel"
          : stack.vpn_enabled
            ? "Encrypted exit"
            : "Direct exit",
      detail: stack.adguard_dns ? `AdGuard ${stack.adguard_dns}` : "default DNS",
    },
  ];

  return (
    <ol
      aria-label="Traffic path"
      className="grid gap-y-1 rounded-lg bg-background p-1 sm:grid-cols-2 xl:grid-cols-4"
    >
      {hops.map((hop) => (
        <li key={hop.role} className="flex min-w-0 flex-col gap-1 pt-3">
          <span className="px-3.5 text-xs text-muted-foreground">{hop.role}</span>
          <span className="truncate px-3.5 text-sm font-semibold" title={hop.name}>
            {hop.name}
          </span>
          <span
            className="truncate px-3.5 font-mono text-xs text-muted-foreground"
            title={hop.detail}
          >
            {hop.detail}
          </span>
          <span aria-hidden="true" className={`mb-2 mt-2 block h-[3px] ${line}`} />
        </li>
      ))}
    </ol>
  );
}
