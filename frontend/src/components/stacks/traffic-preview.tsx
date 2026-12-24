type Props = {
  ssid: string;
  subnet: string;
  radio: string;
  band: string;
  channel: string;
  vpn: boolean;
  country: string;
  protocol: string;
  uplinkSsid: string;
  uplinkIface: string;
  dns: string;
};

/** Side panel of the access point form: where client traffic will go with the current choices. */
export function TrafficPreview(p: Props) {
  const hops = [
    {
      role: "Wi-Fi clients",
      name: p.ssid || "Unnamed network",
      detail: p.subnet || "subnet: auto",
    },
    {
      role: "Access point radio",
      name: p.radio || "No radio selected",
      detail: `${p.band} · ch ${p.channel || "auto"}`,
    },
    p.vpn
      ? { role: "VPN tunnel", name: `NordVPN, ${p.country || "no country"}`, detail: p.protocol }
      : {
          role: "Uplink",
          name: p.uplinkSsid || "No parent network",
          detail: p.uplinkIface || "no radio",
        },
    {
      role: "Internet",
      name: p.vpn ? "Encrypted exit" : "Direct exit",
      detail: p.dns ? `DNS ${p.dns}` : "default DNS",
    },
  ];
  const color = p.vpn ? "bg-success" : "bg-primary";

  return (
    <aside
      aria-label="Traffic preview"
      className="hidden w-[280px] shrink-0 overflow-y-auto border-l border-border bg-background/60 p-6 lg:block"
    >
      <h3 className="mb-4 text-[15px] font-semibold">How traffic will flow</h3>
      <ol>
        {hops.map((hop, i) => (
          <li key={hop.role} className="flex gap-3.5">
            <span aria-hidden="true" className="flex w-3 shrink-0 flex-col items-center">
              <span className={`mt-1 size-3 rounded-full ${color}`} />
              {i < hops.length - 1 && <span className={`w-[3px] flex-1 ${color}`} />}
            </span>
            <span className="flex min-w-0 flex-col gap-0.5 pb-6">
              <span className="text-xs text-muted-foreground">{hop.role}</span>
              <span className="break-words font-semibold">{hop.name}</span>
              <span className="break-all font-mono text-xs text-muted-foreground">
                {hop.detail}
              </span>
            </span>
          </li>
        ))}
      </ol>
    </aside>
  );
}
