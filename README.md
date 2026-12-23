# nordvpn_ap (AP Manager)

Turn a Linux machine into Wi-Fi hotspots that send their traffic through NordVPN, or into a repeater
for an existing network. TVs, consoles, projectors and other devices without a VPN app only need to
join the Wi-Fi. A Rust server manages the Docker containers, and you control it from a web dashboard.

![Dashboard showing three access points and the path their traffic takes](docs/images/dashboard.jpg)

## Features

- **Access point:** a new hotspot tunnelled through NordVPN (WireGuard/NordLynx or OpenVPN).
- **Repeater:** joins a parent Wi-Fi network and rebroadcasts it over a second adapter, without VPN.
- **Several at once:** each stack has its own adapter, subnet and routing table.
- **Ad-blocking DNS:** VPN access points run their own AdGuard Home, or point any stack at yours.
- **Recovery:** restarts `hostapd` if it dies, restores routes, and can reconnect the VPN every 8 hours.
- **Dashboard:** live status and logs, Wi-Fi adapter overview, sign-in with a username and password.

## Requirements

- Linux with Docker and Docker Compose
- A Wi-Fi adapter that supports AP mode (a repeater needs a second adapter for the uplink)
- A NordVPN account, for VPN access points

## Quick start

```bash
git clone https://github.com/virajt71/nordvpn_ap.git
cd nordvpn_ap
```

Check your adapters. Pass the uplink interface, then the access point interface (`ip link` lists them):

```bash
./scripts/check-interfaces.sh wlan0 wlan1
```

Start the manager:

```bash
docker compose up -d --build
```

Open `http://localhost:42918/`, or `http://<host-ip>:42918/` from another device.

> **Create your login straight away.** The first visitor chooses the username and password. The
> password needs at least 8 characters with a capital letter, a number and a symbol.

## Using it

1. **Add credentials** under **VPN credentials**. For WireGuard, paste a NordVPN access token and
   press **Save changes**; the private key is fetched for you. For OpenVPN, enter the service username
   and password from your NordVPN dashboard.
2. **Press New access point.** Choose **Access point** or **Repeater**, pick a free radio, and set the
   network name and password. **Advanced settings** holds channel, subnet, security and DNS.
3. **Press Start** on the dashboard.

![New access point window with a preview of the traffic path](docs/images/new-access-point.jpg)

## Sign-in and security

- **Change password:** **Change password** in the side menu.
- **Forgot password:** run this on the host, then reload the page and create a new login:

  ```bash
  docker compose exec ap-manager ap-manager reset-password
  ```

- The password is stored as an Argon2 hash. Sessions end when the manager restarts.
- **The dashboard uses plain HTTP.** Use it only on a network you trust, and do not expose it to the
  internet.
- The manager runs as a **privileged container with the Docker socket**, so anyone who can sign in
  effectively controls the host. Use a strong password.

## Configuration

Set these under `environment` in [`docker-compose.yml`](docker-compose.yml).

| Variable | Default | Purpose |
|---|---|---|
| `API_PORT` | `42918` | Port for the dashboard and API. If you change it, update the health checks in `docker-compose.yml` and `Dockerfile` too. |
| `HOST_PROJECT_DIR` | `${PWD}` | Path of this folder on the host, used to mount files into stack containers. Run Compose from the project folder. |
| `AP_CORS_ORIGINS` | unset | Extra browser origins allowed to call the API. The bundled dashboard does not need it. |

Your data stays in the project folder, outside Git: `data/` holds the login, VPN credentials and
access point settings in files readable only by their owner; `country/` holds each stack's containers
and state.

## Updating

```bash
git pull
docker compose up -d --build
```

## Troubleshooting

| Problem | What to try |
|---|---|
| Adapter is blocked or a hotspot does not appear | **Wi-Fi radios → Unblock radios**, then check the stack's **Logs**. |
| No free radio | Each adapter serves one stack. Delete a stack or add a USB Wi-Fi adapter. |
| Docker socket unavailable | Check that `/var/run/docker.sock` is mounted in `docker-compose.yml`. |
| 5 GHz does not work | The adapter or driver may not allow it; the hotspot falls back to 2.4 GHz. |
| Forgotten password | See [Sign-in and security](#sign-in-and-security). |

## Development

The Docker image builds only the Rust server. The dashboard is served from the committed `static/`
folder, so rebuild it after changing anything in `frontend/`:

```bash
cd frontend && npm ci && npm run build
```

```bash
cargo test
```

Turn on the secret checks once per clone. They need [gitleaks](https://github.com/gitleaks/gitleaks):

```bash
git config core.hooksPath .githooks
```

A commit or push that contains a password, key, `.env` or credentials file is then refused.

- [Architecture](docs/architecture.md): containers, traffic flow, DNS and recovery
- [API](docs/api.md): HTTP and WebSocket endpoints

## Credits

- [gluetun](https://github.com/qdm12/gluetun): VPN client container
- [hostapd](https://w1.fi/hostapd/): Wi-Fi access point daemon
- [AdGuard Home](https://github.com/AdguardTeam/AdGuardHome): ad and tracker blocking DNS server
- Tunnel sharing inspired by [dannypv05261/docker-vpn-ap](https://github.com/dannypv05261/docker-vpn-ap)

## License

[MIT](LICENSE)
