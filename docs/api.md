# API

The server listens on port `42918`. Request and response bodies are JSON.

Every endpoint except those under `/api/auth` needs the session cookie set by signing in; without it
the server answers `401`.

## Sign-in

| Method | Endpoint | Description |
|---|---|---|
| `GET` | `/api/auth/status` | Whether a login exists and whether you are signed in |
| `POST` | `/api/auth/setup` | Create the login (`username`, `password`); only while none exists |
| `POST` | `/api/auth/login` | Sign in (`username`, `password`) |
| `POST` | `/api/auth/logout` | End the session |
| `POST` | `/api/auth/password` | Change the password (`current_password`, `new_password`); needs a session |

## Stacks

| Method | Endpoint | Description |
|---|---|---|
| `GET` | `/api/stacks` | List stacks with status, VPN IP and containers |
| `POST` | `/api/stacks` | Create a stack |
| `GET` | `/api/stacks/:id` | One stack |
| `PATCH` | `/api/stacks/:id` | Update a stack |
| `DELETE` | `/api/stacks/:id` | Remove a stack and its containers |
| `POST` | `/api/stacks/:id/start` | Start |
| `POST` | `/api/stacks/:id/stop` | Stop |
| `POST` | `/api/stacks/:id/restart` | Restart |
| `GET` | `/api/stacks/:id/logs` | Logs of the access point, gluetun and AdGuard containers |

Radio fields of a stack: `ap_channel` and `ap_channel_width` take `0` for Auto, `ap_hw_mode` takes
`auto`, `a` or `g`, and `ap_security` takes `auto`, `wpa2`, `wpa2-wpa3` or `wpa3`. Auto values are
chosen by the access point on every start; its log has a `RADIO:` line with the choice and why.
A running stack's `radio` field gives the channel and width in use.

## Credentials

| Method | Endpoint | Description |
|---|---|---|
| `GET` | `/api/credentials` | Which credentials are stored (no values) |
| `PATCH` | `/api/credentials` | Save credentials, or a NordVPN access token to fetch the WireGuard key |
| `POST` | `/api/credentials/reveal` | Return one stored value (`field`) |

## Host and network

| Method | Endpoint | Description |
|---|---|---|
| `GET` | `/api/wifi/interfaces` | Wi-Fi adapters and their capabilities |
| `GET` | `/api/wifi/scan?iface=wlan0` | Scan for nearby networks |
| `GET` | `/api/wifi/saved-password?ssid=name` | Whether the host has a saved password for a network |
| `POST` | `/api/rfkill/unblock` | Unblock the radios |
| `GET` | `/api/vpn/locations` | NordVPN countries and cities |
| `GET` | `/api/dns/adguard/detect` | Look for an AdGuard Home instance |
| `GET` | `/api/health` | Service and Docker status |

## Live status

`WS /ws/stacks` sends a snapshot of all stacks on connect and after changes. The handshake needs the
session cookie.
