import { Link, createFileRoute } from "@tanstack/react-router";
import { useEffect, useState } from "react";
import {
  AlertTriangle,
  Check,
  Copy,
  Eye,
  EyeOff,
  FileText,
  Play,
  Plus,
  RadioTower,
  RotateCcw,
  ShieldCheck,
  Square,
  Trash2,
  Wifi,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { OfflineNotice, PageHeading, StatusDot } from "@/components/layout/vpn-shell";
import { useVpn } from "@/components/layout/use-vpn";
import { StackForm } from "@/components/stacks/stack-form";
import { StackLogs } from "@/components/stacks/stack-logs";
import { TrafficPath } from "@/components/stacks/traffic-path";
import { ConnectionError, type Location, type Stack } from "@/lib/vpn";
import { copyToClipboard } from "@/lib/clipboard";

export const Route = createFileRoute("/")({
  head: () => ({
    meta: [
      { title: "Dashboard | VPN AP Manager" },
      {
        name: "description",
        content: "Monitor VPN access points, tunnel status, wireless hardware, and live logs.",
      },
      { property: "og:title", content: "VPN AP Manager Dashboard" },
      {
        property: "og:description",
        content: "Monitor VPN access points, tunnel status, wireless hardware, and live logs.",
      },
      { property: "og:type", content: "website" },
      { name: "twitter:card", content: "summary_large_image" },
    ],
  }),
  component: Dashboard,
});

function Dashboard() {
  const { stacks, interfaces, health, loading, request, refresh, notify } = useVpn();
  const [formStack, setFormStack] = useState<Stack | "new" | null>(null);
  const [logsId, setLogsId] = useState<string | null>(null);
  const [deleteConfirmStack, setDeleteConfirmStack] = useState<Stack | null>(null);
  const [locations, setLocations] = useState<Location[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [actionError, setActionError] = useState("");
  const [showPassword, setShowPassword] = useState<Record<string, boolean>>({});
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [filter, setFilter] = useState<"all" | "running" | "stopped">("all");

  const healthStatus = health?.status;
  useEffect(() => {
    if (healthStatus !== undefined)
      void request<Location[]>("/vpn/locations")
        .then(setLocations)
        .catch(() => setLocations([]));
  }, [healthStatus, request]);

  const copyPassword = async (id: string, pwd: string) => {
    const ok = await copyToClipboard(pwd);
    if (ok) {
      setCopiedId(id);
      notify("Wi-Fi password copied to clipboard.");
      window.setTimeout(() => setCopiedId(null), 2000);
    } else {
      notify("Failed to copy to clipboard.");
    }
  };

  const run = async (id: string, action: "start" | "stop" | "restart" | "delete") => {
    setBusy(id);
    setActionError("");
    try {
      await request(`/stacks/${encodeURIComponent(id)}${action === "delete" ? "" : `/${action}`}`, {
        method: action === "delete" ? "DELETE" : "POST",
      });
      await refresh();
      notify(`${id} ${action === "delete" ? "deleted" : `${action} request completed`}.`);
    } catch (caught) {
      if (caught instanceof ConnectionError) {
        // Starting or stopping a stack changes network interfaces, which can make the
        // browser drop this request although the server carries on. Reload the real state.
        await new Promise((resolve) => window.setTimeout(resolve, 2000));
        await refresh();
        notify(`Connection dropped during ${action}. Check the status of ${id}.`);
      } else {
        setActionError(caught instanceof Error ? caught.message : "Action failed.");
      }
    } finally {
      setBusy(null);
    }
  };

  const active = stacks.filter((s) => s.status === "running");
  const partial = stacks.filter((s) => s.status === "starting" || s.status === "error");
  const repeaters = stacks.filter((s) => s.mode === "repeater");
  const tunnels = active.filter((s) => s.vpn_enabled && s.vpn_ip);
  const visible = stacks.filter(
    (s) => filter === "all" || (filter === "running") === (s.status === "running"),
  );
  const summary = health
    ? `${active.length} of ${stacks.length} running · ${tunnels.length} VPN tunnel${tunnels.length === 1 ? "" : "s"} up · ${repeaters.length} repeater${repeaters.length === 1 ? "" : "s"}`
    : "Monitor and control your VPN network gateways.";

  return (
    <div className="space-y-6">
      <PageHeading
        title="Access points"
        description={summary}
        action={
          <Button onClick={() => setFormStack("new")} disabled={!health}>
            <Plus className="size-4" /> New access point
          </Button>
        }
      />

      <OfflineNotice />
      {actionError && (
        <div
          role="alert"
          className="rounded-md border border-warning/30 bg-warning/10 px-4 py-3 text-sm text-warning"
        >
          {actionError}
        </div>
      )}
      {health?.host_project_dir_defaulted && (
        <div
          role="alert"
          className="rounded-md border border-warning/30 bg-warning/10 px-4 py-3 text-sm text-warning"
        >
          HOST_PROJECT_DIR is not set on the host. New access points may fail to build or mount
          volumes.
        </div>
      )}
      {!!partial.length && (
        <p className="text-sm text-warning">
          {partial.length} stack{partial.length === 1 ? "" : "s"} not fully running.
        </p>
      )}

      {health && stacks.length > 0 && (
        <div role="group" aria-label="Filter access points" className="flex flex-wrap gap-2">
          {(["all", "running", "stopped"] as const).map((key) => (
            <button
              key={key}
              type="button"
              aria-pressed={filter === key}
              onClick={() => setFilter(key)}
              className={`h-10 cursor-pointer rounded-full border px-4 text-sm ${filter === key ? "border-primary bg-accent" : "border-input hover:bg-accent"}`}
            >
              {{ all: "All", running: "Running", stopped: "Not running" }[key]}
            </button>
          ))}
        </div>
      )}

      {health && stacks.length === 0 ? (
        <div className="rounded-xl border border-dashed border-border px-6 py-12 text-center">
          <RadioTower className="mx-auto size-7 text-primary" />
          <h2 className="mt-3 text-base font-semibold">No access points yet</h2>
          <p className="mt-2 text-sm text-muted-foreground">
            Create an access point to start routing Wi-Fi through your VPN.
          </p>
          <Button className="mt-5" onClick={() => setFormStack("new")}>
            <Plus className="size-4" /> New access point
          </Button>
        </div>
      ) : !health ? (
        <div className="rounded-xl border border-dashed border-border px-6 py-10 text-sm text-muted-foreground">
          {loading ? "Loading access points…" : "Connect your Rust service to view access points."}
        </div>
      ) : (
        <div className="space-y-4">
          {visible.length === 0 && (
            <p className="text-sm text-muted-foreground">No access points match this filter.</p>
          )}
          {visible.map((stack) => {
            const isRunning = stack.status === "running";
            const isBusy = busy === stack.id;

            return (
              <article key={stack.id} className="surface space-y-5 p-5 md:p-6">
                <div className="flex flex-wrap items-start justify-between gap-3">
                  <div className="min-w-0">
                    <div className="flex flex-wrap items-center gap-3">
                      <h2 className="break-all text-xl font-semibold">{stack.ssid}</h2>
                      <span
                        className={`rounded-full px-3 py-0.5 text-[13px] font-semibold capitalize ${
                          isRunning
                            ? "bg-success/15 text-success"
                            : stack.status === "stopped"
                              ? "bg-secondary text-muted-foreground"
                              : "bg-warning/15 text-warning"
                        }`}
                      >
                        {stack.status}
                      </span>
                    </div>
                    <p className="mt-1.5 text-[13px] text-muted-foreground">
                      {stack.mode === "repeater" ? "Repeater" : "Access point"}
                      {" · "}
                      {stack.vpn_enabled
                        ? stack.vpn_type === "wireguard"
                          ? "WireGuard"
                          : "OpenVPN"
                        : "Local routing, no VPN"}
                      {stack.vpn_enabled &&
                        (stack.auto_reconnect_8h || stack.auto_reconnect_12h) &&
                        " · reconnects every 8 h"}
                      {" · "}
                      <span className="font-mono">{stack.id}</span>
                    </p>
                  </div>

                  <div className="flex flex-wrap items-center gap-2 text-[13px]">
                    <span className="text-muted-foreground">Password</span>
                    <span className="min-w-28 break-all font-mono text-sm">
                      {showPassword[stack.id] ? stack.password : "••••••••"}
                    </span>
                    <Button
                      size="icon"
                      variant="outline"
                      onClick={() => setShowPassword((p) => ({ ...p, [stack.id]: !p[stack.id] }))}
                      title={showPassword[stack.id] ? "Hide password" : "Show password"}
                      aria-label={showPassword[stack.id] ? "Hide password" : "Show password"}
                    >
                      {showPassword[stack.id] ? <EyeOff /> : <Eye />}
                    </Button>
                    <Button
                      size="icon"
                      variant="outline"
                      onClick={() => copyPassword(stack.id, stack.password)}
                      title="Copy password"
                      aria-label="Copy password"
                    >
                      {copiedId === stack.id ? <Check className="text-success" /> : <Copy />}
                    </Button>
                  </div>
                </div>

                <TrafficPath stack={stack} />

                <div className="flex flex-wrap items-center gap-2">
                  {isRunning ? (
                    <Button
                      variant="outline"
                      disabled={isBusy}
                      onClick={() => void run(stack.id, "stop")}
                    >
                      <Square className="fill-current" /> Stop
                    </Button>
                  ) : (
                    <Button disabled={isBusy} onClick={() => void run(stack.id, "start")}>
                      <Play className="fill-current" /> Start
                    </Button>
                  )}
                  {isRunning && (
                    <Button
                      variant="outline"
                      disabled={isBusy}
                      onClick={() => void run(stack.id, "restart")}
                    >
                      <RotateCcw /> Restart
                    </Button>
                  )}
                  <Button variant="outline" onClick={() => setLogsId(stack.id)}>
                    <FileText /> Logs
                  </Button>
                  <Button variant="outline" onClick={() => setFormStack(stack)}>
                    Edit
                  </Button>

                  {!!stack.containers?.length && (
                    <div className="ml-2 flex flex-wrap items-center gap-3 text-[13px] text-muted-foreground">
                      {stack.containers.map((c) => (
                        <span
                          key={c.name}
                          className="flex items-center gap-1.5"
                          title={`${c.name}: ${c.status}`}
                        >
                          <StatusDot active={c.status === "running"} />
                          {c.name}
                        </span>
                      ))}
                    </div>
                  )}

                  <Button
                    variant="ghost"
                    disabled={isBusy}
                    aria-label={`Delete ${stack.id}`}
                    onClick={() => setDeleteConfirmStack(stack)}
                    className="ml-auto text-destructive hover:bg-destructive/10 hover:text-destructive"
                  >
                    <Trash2 /> Delete
                  </Button>
                </div>
              </article>
            );
          })}
        </div>
      )}

      <div className="grid gap-4 lg:grid-cols-3">
        <section className="surface p-5 lg:col-span-2">
          <div className="flex items-center justify-between gap-3">
            <h2 className="flex items-center gap-2 text-base font-semibold">
              <Wifi className="size-4 text-primary" /> Wi-Fi radios
            </h2>
            <Link to="/interfaces" className="text-sm text-primary hover:underline">
              Manage radios
            </Link>
          </div>
          <div className="mt-2 divide-y divide-border">
            {interfaces.length === 0 && (
              <p className="py-3 text-sm text-muted-foreground">No radios detected.</p>
            )}
            {interfaces.map((iface) => {
              const boundStack = stacks.find((s) => s.ap_iface === iface.name);
              const uplinkStack = stacks.find(
                (s) => s.mode !== "ap" && s.uplink_iface === iface.name,
              );
              return (
                <div
                  key={iface.name}
                  className="flex flex-wrap items-center justify-between gap-2 py-3 text-sm"
                >
                  <div className="flex min-w-0 items-center gap-3">
                    <span className="font-mono font-semibold">{iface.name}</span>
                    <span className="truncate text-muted-foreground">{iface.vendor_model}</span>
                  </div>
                  <span
                    className={
                      boundStack || uplinkStack || !iface.supports_ap ? "" : "text-success"
                    }
                  >
                    {boundStack
                      ? boundStack.ssid
                      : uplinkStack
                        ? `Uplink for ${uplinkStack.ssid}`
                        : iface.supports_ap
                          ? "Free to use"
                          : "Station only"}
                  </span>
                </div>
              );
            })}
          </div>
        </section>

        <section className="surface p-5">
          <div className="flex items-center justify-between gap-3">
            <h2 className="flex items-center gap-2 text-base font-semibold">
              <ShieldCheck className="size-4 text-success" /> Gateway
            </h2>
            <Link to="/credentials" className="text-sm text-primary hover:underline">
              VPN settings
            </Link>
          </div>
          <dl className="mt-3 space-y-3 text-sm">
            <div>
              <dt className="text-muted-foreground">Docker socket</dt>
              <dd className={health?.docker_socket_reachable ? "text-success" : "text-warning"}>
                {health?.docker_socket_reachable ? "Connected" : "Unreachable"}
              </dd>
            </div>
            <div>
              <dt className="text-muted-foreground">VPN tunnels</dt>
              <dd>NordLynx / WireGuard and OpenVPN</dd>
            </div>
            <div>
              <dt className="text-muted-foreground">DNS filtering</dt>
              <dd>Port 53 redirect, port 853 TCP reset</dd>
            </div>
          </dl>
        </section>
      </div>

      {formStack && (
        <StackForm
          stack={formStack === "new" ? undefined : formStack}
          locations={locations}
          onClose={() => setFormStack(null)}
        />
      )}
      {logsId && <StackLogs id={logsId} onClose={() => setLogsId(null)} />}

      {deleteConfirmStack && (
        <AlertDialog
          open={!!deleteConfirmStack}
          onOpenChange={(open) => {
            if (!open) setDeleteConfirmStack(null);
          }}
        >
          <AlertDialogContent className="border border-border bg-card p-6 shadow-2xl">
            <AlertDialogHeader>
              <div className="flex items-center gap-3">
                <div className="grid size-10 shrink-0 place-items-center rounded-full bg-destructive/15 text-destructive">
                  <AlertTriangle className="size-5" />
                </div>
                <div>
                  <AlertDialogTitle className="font-mono text-lg font-bold">
                    Delete Access Point?
                  </AlertDialogTitle>
                  <AlertDialogDescription className="mt-1 text-sm text-muted-foreground">
                    This action cannot be undone.
                  </AlertDialogDescription>
                </div>
              </div>
            </AlertDialogHeader>

            <div className="my-2 rounded-md border border-border bg-background/50 p-4 text-xs">
              <p className="font-mono text-sm font-semibold text-foreground">
                {deleteConfirmStack.ssid}
              </p>
              <p className="mt-1 font-mono text-muted-foreground">
                ID: {deleteConfirmStack.id} · Interface: {deleteConfirmStack.ap_iface}
              </p>
            </div>

            <p className="text-xs text-muted-foreground">
              Deleting this access point will remove its configuration files and terminate all
              associated Docker containers.
            </p>

            <AlertDialogFooter className="mt-4 flex gap-2 sm:justify-end">
              <AlertDialogCancel onClick={() => setDeleteConfirmStack(null)}>
                Cancel
              </AlertDialogCancel>
              <AlertDialogAction
                className="bg-destructive text-destructive-foreground hover:bg-destructive/90"
                disabled={busy === deleteConfirmStack.id}
                onClick={() => {
                  const targetId = deleteConfirmStack.id;
                  setDeleteConfirmStack(null);
                  void run(targetId, "delete");
                }}
              >
                {busy === deleteConfirmStack.id ? "Deleting…" : "Delete Access Point"}
              </AlertDialogAction>
            </AlertDialogFooter>
          </AlertDialogContent>
        </AlertDialog>
      )}
    </div>
  );
}
