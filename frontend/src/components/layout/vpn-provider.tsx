import { useCallback, useEffect, useState, type ReactNode } from "react";
import { VpnContext } from "@/components/layout/use-vpn";
import { vpnRequest, type Health, type Stack, type WifiInterface } from "@/lib/vpn";

export function VpnProvider({ children }: { children: ReactNode }) {
  const [stacks, setStacks] = useState<Stack[]>([]);
  const [interfaces, setInterfaces] = useState<WifiInterface[]>([]);
  const [health, setHealth] = useState<Health | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const request = useCallback(
    <T,>(path: string, options: RequestInit = {}) => vpnRequest<T>(path, options),
    [],
  );
  const notify = useCallback((message: string) => {
    setNotice(message);
    window.setTimeout(() => setNotice(""), 5500);
  }, []);
  const refresh = useCallback(
    () =>
      request<Health>("/health")
        .then((nextHealth) => {
          setHealth(nextHealth);
          return Promise.all([
            request<Stack[]>("/stacks"),
            request<WifiInterface[]>("/wifi/interfaces"),
          ]);
        })
        .then(([nextStacks, nextInterfaces]) => {
          setStacks(nextStacks);
          setInterfaces(nextInterfaces);
          setError("");
        })
        .catch((caught) => {
          setHealth(null);
          setStacks([]);
          setInterfaces([]);
          setError(
            caught instanceof Error ? caught.message : "Could not connect to the Rust service.",
          );
        })
        .finally(() => setLoading(false)),
    [request],
  );
  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => void refresh(), 30000);
    return () => window.clearInterval(timer);
  }, [refresh]);
  const failed = Boolean(error);
  const healthStatus = health?.status;
  useEffect(() => {
    if (!failed) return;
    const timer = window.setInterval(() => void refresh(), 3000);
    return () => window.clearInterval(timer);
  }, [failed, refresh]);
  useEffect(() => {
    if (healthStatus === undefined) return;
    let socket: WebSocket | null = null;
    try {
      const protocol = window.location.protocol === "https:" ? "wss:" : "ws:";
      socket = new WebSocket(`${protocol}//${window.location.host}/ws/stacks`);
      socket.onmessage = (event) => {
        try {
          const snapshot = JSON.parse(event.data);
          if (Array.isArray(snapshot)) setStacks(snapshot);
        } catch {
          /* ignore malformed snapshots */
        }
      };
      socket.onerror = () => {
        /* ignore socket errors */
      };
    } catch {
      /* ignore socket initialization failures */
    }
    return () => {
      if (socket) {
        try {
          socket.close();
        } catch {
          /* ignore */
        }
      }
    };
  }, [healthStatus]);
  return (
    <VpnContext.Provider
      value={{ stacks, interfaces, health, loading, error, refresh, notify, notice, request }}
    >
      {children}
    </VpnContext.Provider>
  );
}
