import { useState, type ReactNode } from "react";
import { Link, Outlet, useRouterState } from "@tanstack/react-router";
import {
  CircleHelp,
  KeyRound,
  LayoutDashboard,
  LockKeyhole,
  LogOut,
  Menu,
  PanelLeft,
  RadioTower,
  RefreshCw,
  Wifi,
  X,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { useVpn } from "./use-vpn";
import { VpnProvider } from "./vpn-provider";
import { useAccount } from "@/components/auth/use-account";
import { AuthGate, ChangePasswordDialog } from "@/components/auth/auth-gate";

const nav = [
  { to: "/" as const, label: "Access points", Icon: LayoutDashboard },
  { to: "/interfaces" as const, label: "Wi-Fi radios", Icon: Wifi },
  { to: "/credentials" as const, label: "VPN credentials", Icon: KeyRound },
];

function ShellContent() {
  const { health, stacks, interfaces, error, loading, refresh, notify, notice } = useVpn();
  const { username, signOut } = useAccount();
  const [collapsed, setCollapsed] = useState(false);
  const [mobileOpen, setMobileOpen] = useState(false);
  const [changingPassword, setChangingPassword] = useState(false);
  const path = useRouterState({ select: (state) => state.location.pathname });
  const live = !!health && !error;
  const counts: Record<string, number | undefined> = live
    ? { "/": stacks.length, "/interfaces": interfaces.length }
    : {};
  // Collapsing only applies to the desktop rail; the phone drawer always shows labels.
  const hideWhenCollapsed = collapsed ? "lg:hidden" : "";

  return (
    <div className="vpn-app min-h-screen bg-background text-foreground">
      {mobileOpen && (
        <div
          className="fixed inset-0 z-30 bg-background/80 lg:hidden"
          onClick={() => setMobileOpen(false)}
        />
      )}
      <div className="flex min-h-screen">
        <aside
          className={`z-40 flex shrink-0 flex-col gap-1 overflow-y-auto border-r border-border bg-sidebar px-3 py-5 transition-[width,transform] duration-200 ${collapsed ? "lg:w-[68px]" : "lg:w-[248px]"} fixed inset-y-0 left-0 w-[248px] lg:sticky lg:top-0 lg:h-screen ${mobileOpen ? "translate-x-0" : "-translate-x-full lg:translate-x-0"}`}
        >
          <div className="flex items-center justify-between gap-2 pb-5">
            <span className={`whitespace-nowrap pl-3 text-lg font-bold ${hideWhenCollapsed}`}>
              VPN AP <span className="font-normal text-muted-foreground">Manager</span>
            </span>
            <Button
              variant="ghost"
              size="icon"
              className="hidden shrink-0 lg:inline-flex"
              aria-label={collapsed ? "Expand menu" : "Collapse menu"}
              title={collapsed ? "Expand menu" : "Collapse menu"}
              onClick={() => setCollapsed((value) => !value)}
            >
              <PanelLeft />
            </Button>
            <Button
              variant="ghost"
              size="icon"
              className="shrink-0 lg:hidden"
              aria-label="Close menu"
              onClick={() => setMobileOpen(false)}
            >
              <X />
            </Button>
          </div>

          <nav className="space-y-1" aria-label="Main navigation">
            {nav.map(({ to, label, Icon }) => (
              <Link
                to={to}
                key={to}
                onClick={() => setMobileOpen(false)}
                title={collapsed ? label : undefined}
                aria-label={label}
                aria-current={path === to ? "page" : undefined}
                className={`flex h-11 items-center gap-3 rounded-lg px-3 text-sm ${path === to ? "bg-accent font-semibold text-foreground" : "text-muted-foreground hover:bg-accent hover:text-foreground"}`}
              >
                <Icon className="size-5 shrink-0" />
                <span className={`flex-1 whitespace-nowrap ${hideWhenCollapsed}`}>{label}</span>
                <span
                  className={`font-mono text-xs font-normal text-muted-foreground ${hideWhenCollapsed}`}
                >
                  {counts[to]}
                </span>
              </Link>
            ))}
          </nav>

          <div className="mt-auto space-y-2 pt-5">
            <div
              className={`space-y-2.5 rounded-lg bg-background p-3.5 text-[13px] ${hideWhenCollapsed}`}
            >
              <div className="flex justify-between gap-2">
                <span className="text-muted-foreground">Rust service</span>
                <span className={live ? "text-success" : "text-warning"}>
                  {live ? "Connected" : loading ? "Connecting…" : "Disconnected"}
                </span>
              </div>
              {live && (
                <div className="flex justify-between gap-2">
                  <span className="text-muted-foreground">Docker socket</span>
                  <span
                    className={health.docker_socket_reachable ? "text-success" : "text-warning"}
                  >
                    {health.docker_socket_reachable ? "Reachable" : "Unavailable"}
                  </span>
                </div>
              )}
              {live && !health.docker_socket_reachable && (
                <p className="text-xs text-warning">Stack controls may fail.</p>
              )}
              {live && health.host_project_dir_defaulted && (
                <p className="text-xs text-warning">HOST_PROJECT_DIR is not set on the host.</p>
              )}
              <Button variant="outline" size="sm" className="w-full" onClick={() => void refresh()}>
                <RefreshCw /> Refresh status
              </Button>
            </div>
            {collapsed && (
              <Button
                variant="ghost"
                size="icon"
                className="hidden lg:inline-flex"
                aria-label="Refresh status"
                title={live ? "Connected. Refresh status" : "Disconnected. Retry"}
                onClick={() => void refresh()}
              >
                <RefreshCw className={live ? "text-success" : "text-warning"} />
              </Button>
            )}
            <p className={`truncate px-3 pt-1 text-xs text-muted-foreground ${hideWhenCollapsed}`}>
              Signed in as {username}
            </p>
            {[
              {
                label: "Change password",
                Icon: LockKeyhole,
                run: () => {
                  setMobileOpen(false);
                  setChangingPassword(true);
                },
              },
              { label: "Sign out", Icon: LogOut, run: () => void signOut() },
            ].map(({ label, Icon, run }) => (
              <button
                key={label}
                type="button"
                aria-label={label}
                title={label}
                onClick={run}
                className="flex h-11 w-full cursor-pointer items-center gap-3 rounded-lg px-3 text-sm text-muted-foreground hover:bg-accent hover:text-foreground"
              >
                <Icon className="size-5 shrink-0" />
                <span className={hideWhenCollapsed}>{label}</span>
              </button>
            ))}
          </div>
        </aside>

        <div className="min-w-0 flex-1 flex flex-col min-h-screen">
          <div className="mx-auto w-full max-w-[1480px] flex-1 flex flex-col justify-between">
            <div>
              <div className="flex items-center justify-between border-b border-border px-5 py-3 lg:hidden">
                <Button
                  variant="ghost"
                  size="icon"
                  aria-label="Open menu"
                  onClick={() => setMobileOpen(true)}
                >
                  <Menu className="size-4" />
                </Button>
                <span className="font-mono text-sm font-bold">VPN AP</span>
                <span className={`size-2 rounded-full ${live ? "bg-success" : "bg-warning"}`} />
              </div>
              <main className="px-5 py-7 md:px-8 lg:px-10 lg:py-9">
                <Outlet />
              </main>
            </div>
          </div>
        </div>
      </div>

      {notice && (
        <div
          role="status"
          className="fixed bottom-5 right-5 z-50 max-w-sm rounded-md border border-primary/40 bg-card px-4 py-3 text-sm shadow-lg"
        >
          {notice}
        </div>
      )}
      {changingPassword && (
        <ChangePasswordDialog
          onClose={() => setChangingPassword(false)}
          onChanged={() => notify("Password changed.")}
        />
      )}
    </div>
  );
}

export function VpnShell() {
  return (
    <AuthGate>
      <VpnProvider>
        <ShellContent />
      </VpnProvider>
    </AuthGate>
  );
}
export function OfflineNotice() {
  const { error, loading, refresh } = useVpn();
  if (loading)
    return (
      <div className="border border-border bg-card/50 p-5 text-sm text-muted-foreground">
        Connecting to your Rust service…
      </div>
    );
  if (!error) return null;
  return (
    <div
      role="alert"
      className="flex flex-wrap items-center justify-between gap-4 rounded-md border border-warning/30 bg-warning/10 px-5 py-4"
    >
      <div className="flex items-start gap-3">
        <CircleHelp className="mt-0.5 size-5 shrink-0 text-warning" />
        <div>
          <strong className="text-sm text-foreground">Rust service not connected</strong>
          <p className="mt-1 text-sm text-muted-foreground">{error}</p>
        </div>
      </div>
      <Button variant="outline" size="sm" onClick={() => void refresh()}>
        <RefreshCw /> Retry
      </Button>
    </div>
  );
}
export function PageHeading({
  title,
  description,
  action,
}: {
  eyebrow?: string;
  title: string;
  description: string;
  action?: ReactNode;
}) {
  return (
    <header className="flex flex-wrap items-center justify-between gap-4">
      <div>
        <h1 className="text-2xl font-bold tracking-tight md:text-[28px]">{title}</h1>
        <p className="mt-1.5 text-sm text-muted-foreground">{description}</p>
      </div>
      {action}
    </header>
  );
}
export function StatusDot({ active }: { active: boolean }) {
  return (
    <span
      className={`inline-block size-2 shrink-0 rounded-full ${active ? "bg-success" : "bg-muted-foreground"}`}
    />
  );
}
export function SectionTitle({
  icon: Icon,
  children,
  detail,
}: {
  icon: typeof RadioTower;
  children: ReactNode;
  detail?: string | undefined;
}) {
  return (
    <div className="mb-4 flex items-center justify-between gap-3">
      <h2 className="flex items-center gap-2 text-base font-semibold">
        <Icon className="size-4 text-primary" />
        {children}
      </h2>
      {detail && <span className="font-mono text-xs text-muted-foreground">{detail}</span>}
    </div>
  );
}
