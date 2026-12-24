# Architecture

The manager (`ap-manager`) writes a Compose file for each access point into `country/<id>/` and runs
it through the Docker socket. Names and addresses below are examples.

## Containers per stack

| Container | When it runs | Role |
|---|---|---|
| `wifi-ap-<id>` | Always | `hostapd`, `dnsmasq` and routing, on the host network |
| `gluetun-<id>` | VPN enabled | NordVPN tunnel |
| `adguard-<id>` | VPN enabled and no custom DNS server set | AdGuard Home inside the gluetun network |

## VPN access point

```mermaid
graph LR
    C[Client device] --> AP["wifi-ap<br/>hostapd, dnsmasq"]
    AP -- "DNS, port 53" --> AGH["AdGuard Home<br/>built-in or your own"]
    AP -- "traffic from the stack subnet" --> GT[gluetun]
    GT -- "WireGuard or OpenVPN" --> I((Internet))
```

## Repeater

```mermaid
graph LR
    C[Client device] --> AP["AP adapter (wlan1)<br/>192.168.61.1/24"]
    AP -- "NAT" --> UL["Uplink adapter (wlan0)"]
    UL --> P((Parent Wi-Fi))
    P --> I((Internet))
```

The dashboard always uses the VPN for an access point and never for a repeater.

## Several stacks

Unless you set them, each new stack gets the next free subnet from `192.168.60.0/24` and the next free
routing table from `100`. An adapter can belong to only one stack.

## DNS

- **Your own DNS server:** all client DNS on port 53 is redirected to it. If it stops responding, the
  access point temporarily forwards DNS to the uplink's resolver (or `1.1.1.1`).
- **Built-in AdGuard Home:** queries sent to NordVPN's DNS servers, which clients receive by default,
  are redirected to it. A device with its own DNS server configured is not redirected.

In both cases port 853 is rejected, so private DNS (DNS-over-TLS) cannot be used to skip filtering.

## Recovery

- A channel the adapter cannot use is replaced: 5 GHz falls back to channel 6, 2.4 GHz to channel 36
  on 5 GHz-only adapters.
- If `hostapd` fails to start, radios are unblocked and it is retried on a 2.4 GHz channel.
- A dead `hostapd` is restarted, a missing default route is restored, and routing is re-applied after
  the VPN reconnects.
- **Reconnect every 8 hours** restarts the tunnel on a schedule.

## Repository layout

| Path | Contents |
|---|---|
| `src/main.rs` | Server entry point |
| `src/api/` | Routes and handlers: `stacks`, `credentials`, `system`, `status` (live feed), `scheduler` |
| `src/host/` | What touches the host: `docker.rs`, `wifi.rs` |
| `src/auth.rs`, `src/config.rs` | Login and sessions; saved settings |
| `access_point/` | Access point image and its entrypoint script |
| `frontend/` | React dashboard, built into `static/`; components are grouped into `auth/`, `layout/`, `stacks/` and `ui/` |
| `scripts/` | Host pre-flight check |
