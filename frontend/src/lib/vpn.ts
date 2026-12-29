export type Stack = {
  id: string;
  ssid: string;
  password: string;
  ap_iface: string;
  vpn_type: string;
  vpn_country: string;
  vpn_city?: string | null;
  subnet: string;
  routing_table: number;
  ap_channel: number;
  ap_hw_mode: string;
  ap_channel_width: number;
  ap_security: string;
  auto_reconnect_8h?: boolean;
  auto_reconnect_12h?: boolean;
  last_reconnect_at?: number;
  mode: "ap" | "repeater";
  vpn_enabled: boolean;
  uplink_iface?: string;
  uplink_ssid?: string;
  uplink_password?: string;
  adguard_dns?: string;
  adguard_dns_port?: number;
  status: "running" | "stopped" | "starting" | "error";
  vpn_ip: string | null;
  containers: { name: string; status: string }[];
  /** Channel and width in use, while running. */
  radio?: string | null;
};
export type WifiInterface = {
  name: string;
  vendor_model: string;
  supports_ap: boolean;
  supports_2_4ghz: boolean;
  supports_5ghz: boolean;
  supports_n: boolean;
  supports_ac: boolean;
  supports_ax: boolean;
  supports_wpa3: boolean;
  default_channel: number;
  default_hw_mode: string;
  default_width: number;
};
export type Health = {
  status: string;
  docker_socket_reachable: boolean;
  host_project_dir_defaulted: boolean;
  total_stacks: number;
  active_stacks: number;
};
export type Credentials = {
  has_openvpn_user: boolean;
  has_openvpn_password: boolean;
  has_wireguard_private_key: boolean;
};
export type Logs = { gluetun: string; adguard: string; wifi_ap: string };
export type Location = { name: string; code: string; cities?: { name: string }[] };
export type AdGuardDetectResult = {
  detected: boolean;
  ip: string | null;
  port: number;
};
export type ScannedAccessPoint = {
  ssid: string;
  bssid: string;
  signal_dbm: number;
  signal_percent: number;
  frequency: number;
  channel: number;
  security: string;
  is_saved?: boolean;
};

/** Fired when the server rejects the session, so the sign-in screen can take over. */
export const UNAUTHORIZED_EVENT = "ap-unauthorized";

/** The browser never got a response: the request was dropped or the service is down. */
export class ConnectionError extends Error {}

export async function vpnRequest<T>(path: string, options: RequestInit = {}): Promise<T> {
  let response: Response;
  try {
    response = await fetch(`/api${path}`, {
      ...options,
      cache: "no-store",
      headers: {
        ...(options.body ? { "Content-Type": "application/json" } : {}),
        ...options.headers,
      },
    });
  } catch {
    throw new ConnectionError(
      "Cannot reach the Rust service. Open this interface from your Rust server.",
    );
  }
  if (response.status === 401) {
    window.dispatchEvent(new Event(UNAUTHORIZED_EVENT));
    throw new Error("Sign in required.");
  }
  const contentType = response.headers.get("content-type") || "";
  if (!contentType.includes("application/json"))
    throw new Error(
      "Rust API unavailable at this address. Serve this interface from the Rust server.",
    );
  const data = await response.json();
  if (!response.ok) throw new Error(data?.error || `Request failed (${response.status})`);
  return data as T;
}
