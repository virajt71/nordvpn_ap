import { createContext, useContext } from "react";
import type { Health, Stack, WifiInterface } from "@/lib/vpn";

type VpnContextValue = {
  stacks: Stack[];
  interfaces: WifiInterface[];
  health: Health | null;
  loading: boolean;
  error: string;
  refresh: () => Promise<void>;
  notify: (message: string) => void;
  notice: string;
  request: <T>(path: string, options?: RequestInit) => Promise<T>;
};
export const VpnContext = createContext<VpnContextValue | null>(null);

export function useVpn() {
  const context = useContext(VpnContext);
  if (!context) throw new Error("VPN context missing");
  return context;
}
