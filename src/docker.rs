use crate::config::{Credentials, Stack};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tracing::{info, error, warn};

pub struct DockerManager {
    project_root: PathBuf,
    host_project_dir: String,
}

impl DockerManager {
    pub fn new(project_root: &Path, host_project_dir: &str) -> Self {
        Self {
            project_root: project_root.to_path_buf(),
            host_project_dir: host_project_dir.to_string(),
        }
    }

    pub fn get_stack_dir(&self, id: &str) -> PathBuf {
        self.project_root.join("country").join(id)
    }

    pub fn generate_compose_file(&self, stack: &Stack, creds: &Credentials) -> Result<(), String> {
        if !is_valid_stack_id(&stack.id) {
            return Err("Stack ID may only contain letters, numbers, - and _".to_string());
        }
        let stack_dir = self.get_stack_dir(&stack.id);
        
        // Ensure directories exist
        fs::create_dir_all(stack_dir.join("gluetun-state"))
            .map_err(|e| format!("Failed to create gluetun-state dir: {}", e))?;
        fs::create_dir_all(stack_dir.join("adguard-work"))
            .map_err(|e| format!("Failed to create adguard-work dir: {}", e))?;
        
        let adguard_conf_dir = stack_dir.join("adguard-conf");
        fs::create_dir_all(&adguard_conf_dir)
            .map_err(|e| format!("Failed to create adguard-conf dir: {}", e))?;

        // Copy default AdGuardHome.yaml if missing
        let dest_adguard_yaml = adguard_conf_dir.join("AdGuardHome.yaml");
        if !dest_adguard_yaml.exists() {
            let src_adguard_yaml = self.project_root.join("access_point").join("AdGuardHome.yaml");
            if src_adguard_yaml.exists() {
                let _ = fs::copy(src_adguard_yaml, dest_adguard_yaml);
            }
        }

        // Host paths to use for compose mounts
        let host_stack_dir = format!("{}/country/{}", self.host_project_dir, stack.id);

        let vpn_user = creds.openvpn_user.as_deref().unwrap_or("");
        let vpn_pass = creds.openvpn_password.as_deref().unwrap_or("");
        let wg_key = creds.wireguard_private_key.as_deref().unwrap_or("");

        // Subnet calculation: find outbound subnet or default to 0.0.0.0/0
        let firewall_outbound_subnets = &stack.subnet;

        let location_env = resolve_location_env(stack);

        let mut services = String::new();

        if stack.vpn_enabled {
            services.push_str(&format!(
                r#"  gluetun:
    image: qmcgaw/gluetun
    container_name: gluetun-{id}
    cap_add:
      - NET_ADMIN
    devices:
      - /dev/net/tun:/dev/net/tun
    volumes:
      - {host_stack_dir}/gluetun-state:/gluetun
    environment:
      - VPN_SERVICE_PROVIDER=nordvpn
      - "VPN_TYPE={vpn_type}"
      - "OPENVPN_USER={vpn_user}"
      - "OPENVPN_PASSWORD={vpn_pass}"
      - "WIREGUARD_PRIVATE_KEY={wg_key}"
      - "{location_env}"
      - "FIREWALL_OUTBOUND_SUBNETS={firewall_outbound_subnets}"
      - DNS_SERVER=off
      - DNS_UPSTREAM_RESOLVER_TYPE=plain
      - DNS_UPSTREAM_PLAIN_ADDRESSES=127.0.0.1:53
    sysctls:
      - net.ipv4.ip_forward=1
    healthcheck:
      test: ["CMD", "sh", "-c", "ip link show tun0 2>/dev/null || exit 1"]
      interval: 10s
      timeout: 5s
      retries: 12
      start_period: 30s
    restart: unless-stopped

"#,
                id = stack.id,
                host_stack_dir = host_stack_dir,
                vpn_type = escape_env(&stack.vpn_type),
                vpn_user = escape_env(&vpn_user),
                vpn_pass = escape_env(&vpn_pass),
                wg_key = escape_env(&wg_key),
                location_env = escape_env(&location_env),
                firewall_outbound_subnets = escape_env(&firewall_outbound_subnets),
            ));

            if stack.adguard_dns.trim().is_empty() {
                services.push_str(&format!(
                    r#"  adguard:
    image: adguard/adguardhome
    container_name: adguard-{id}
    network_mode: service:gluetun
    volumes:
      - {host_stack_dir}/adguard-work:/opt/adguardhome/work
      - {host_stack_dir}/adguard-conf:/opt/adguardhome/conf
    depends_on:
      gluetun:
        condition: service_started
    restart: unless-stopped

"#,
                    id = stack.id,
                    host_stack_dir = host_stack_dir,
                ));
            }
        }

        let wifi_ap_dep = if stack.vpn_enabled {
            let dep_cond = if stack.mode == "repeater" { "service_started" } else { "service_healthy" };
            format!("    depends_on:\n      gluetun:\n        condition: {}\n", dep_cond)
        } else {
            String::new()
        };

        let uplink_env = format!(
            "      - \"MODE={mode}\"\n      - \"VPN_ENABLED={vpn_enabled}\"\n      - \"NORDVPN_ENABLED={vpn_enabled}\"\n      - \"UPLINK_IFACE={ul_iface}\"\n      - \"UPLINK_SSID={ul_ssid}\"\n      - \"UPLINK_PASSWORD={ul_pass}\"\n      - \"ADGUARD_DNS={adguard_dns}\"\n      - \"ADGUARD_DNS_PORT={adguard_dns_port}\"\n",
            mode = escape_env(&stack.mode),
            vpn_enabled = stack.vpn_enabled,
            ul_iface = escape_env(&stack.uplink_iface),
            ul_ssid = escape_env(&stack.uplink_ssid),
            ul_pass = escape_env(&stack.uplink_password),
            adguard_dns = escape_env(&stack.adguard_dns),
            adguard_dns_port = stack.adguard_dns_port,
        );

        // Normalize ap_hw_mode to ensure frequency consistency
        let normalized_hw_mode = if stack.ap_channel > 14 {
            if stack.ap_hw_mode == "g" || stack.ap_hw_mode == "b" || stack.ap_hw_mode.is_empty() {
                "a".to_string()
            } else {
                stack.ap_hw_mode.clone()
            }
        } else if stack.ap_channel > 0 {
            if stack.ap_hw_mode == "a" || stack.ap_hw_mode == "ac" {
                "g".to_string()
            } else {
                stack.ap_hw_mode.clone()
            }
        } else {
            stack.ap_hw_mode.clone()
        };

        services.push_str(&format!(
            r#"  wifi-ap:
    build:
      context: ../..
      dockerfile: access_point/Dockerfile.wifi-ap
    image: wifi-ap-image-{id}
    container_name: wifi-ap-{id}
    network_mode: host
    pid: host
    privileged: true
    environment:
      - "AP_IFACE={ap_iface}"
      - "AP_SSID={ssid}"
      - "AP_PASSWORD={password}"
      - "AP_CHANNEL={ap_channel}"
      - "AP_HW_MODE={ap_hw_mode}"
      - "AP_CHANNEL_WIDTH={ap_channel_width}"
      - "AP_IP={ap_ip}"
      - "AP_SUBNET={ap_subnet}"
      - "AP_SECURITY={ap_security}"
      - "ROUTING_TABLE={routing_table}"
      - "COUNTRY={id}"
{uplink_env}{wifi_ap_dep}    restart: unless-stopped
"#,
            id = stack.id,
            ap_iface = escape_env(&stack.ap_iface),
            ssid = escape_env(&stack.ssid),
            password = escape_env(&stack.password),
            ap_channel = stack.ap_channel,
            ap_hw_mode = escape_env(&normalized_hw_mode),
            ap_channel_width = stack.ap_channel_width,
            ap_ip = escape_env(&get_gateway_ip(&stack.subnet)),
            ap_subnet = escape_env(&stack.subnet),
            ap_security = escape_env(&stack.ap_security),
            routing_table = stack.routing_table,
            uplink_env = uplink_env,
            wifi_ap_dep = wifi_ap_dep,
        ));

        let compose_content = format!("services:\n{}", services);

        let compose_path = stack_dir.join("docker-compose.yaml");
        fs::write(compose_path, compose_content)
            .map_err(|e| format!("Failed to write docker-compose.yaml: {}", e))
    }

    pub fn start_stack(&self, id: &str) -> Result<String, String> {
        let compose_path = self.get_stack_dir(id).join("docker-compose.yaml");
        if !compose_path.exists() {
            return Err("docker-compose.yaml not found. Generate it first.".to_string());
        }

        info!("Starting docker compose for stack {}", id);
        let output = Command::new("docker")
            .args(["compose", "-f", &compose_path.to_string_lossy(), "up", "-d", "--build"])
            .output()
            .map_err(|e| format!("Failed to run docker compose: {}", e))?;

        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

        if !output.status.success() {
            error!(
                "Docker compose up failed for stack {}:\nSTDOUT:\n{}\nSTDERR:\n{}",
                id, stdout, stderr
            );
            return Err(format!("Docker Compose up failed: {}", stderr));
        }

        Ok(stdout)
    }

    pub fn stop_stack(&self, id: &str) -> Result<String, String> {
        let compose_path = self.get_stack_dir(id).join("docker-compose.yaml");
        if !compose_path.exists() {
            return Err("docker-compose.yaml not found.".to_string());
        }

        info!("Stopping docker compose for stack {}", id);
        let output = Command::new("docker")
            .args(["compose", "-f", &compose_path.to_string_lossy(), "stop"])
            .output()
            .map_err(|e| format!("Failed to run docker compose stop: {}", e))?;

        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

        if !output.status.success() {
            error!(
                "Docker compose stop failed for stack {}:\nSTDOUT:\n{}\nSTDERR:\n{}",
                id, stdout, stderr
            );
            return Err(format!("Docker Compose stop failed: {}", stderr));
        }

        self.cleanup_stack_interfaces(id);
        Ok(stdout)
    }

    pub fn cleanup_stack_interfaces(&self, id: &str) {
        let compose_path = self.get_stack_dir(id).join("docker-compose.yaml");
        if let Ok(content) = fs::read_to_string(&compose_path) {
            let mut uplink_iface = None;
            let mut ap_iface = None;
            for line in content.lines() {
                let trimmed = line.trim();
                if let Some(val) = trimmed.strip_prefix("- UPLINK_IFACE=") {
                    let s = val.trim();
                    if !s.is_empty() { uplink_iface = Some(s.to_string()); }
                } else if let Some(val) = trimmed.strip_prefix("- AP_IFACE=") {
                    let s = val.trim();
                    if !s.is_empty() { ap_iface = Some(s.to_string()); }
                }
            }

            if let Some(iface) = uplink_iface {
                info!("Host safeguard: disconnecting uplink interface {} for stack {}", iface, id);
                let _ = Command::new("pkill").args(["-9", "-f", &format!("dhclient.*{}", iface)]).output();
                let _ = Command::new("pkill").args(["-9", "-f", &format!("udhcpc.*{}", iface)]).output();
                let _ = Command::new("wpa_cli").args(["-i", &iface, "disconnect"]).output();
                let _ = Command::new("wpa_cli").args(["-i", &iface, "terminate"]).output();
                let _ = Command::new("iw").args(["dev", &iface, "disconnect"]).output();
                let _ = Command::new("pkill").args(["-9", "-f", &format!("wpa_supplicant.*{}", iface)]).output();
                let _ = Command::new("ip").args(["route", "del", "default", "dev", &iface, "metric", "200"]).output();
                let _ = Command::new("ip").args(["route", "flush", "dev", &iface]).output();
                let _ = Command::new("ip").args(["addr", "flush", "dev", &iface]).output();
                let _ = Command::new("ip").args(["link", "set", &iface, "down"]).output();
                let _ = Command::new("nmcli").args(["dev", "set", &iface, "managed", "yes"]).output();
                let _ = Command::new("nmcli").args(["dev", "disconnect", &iface]).output();
            }

            if let Some(iface) = ap_iface {
                let _ = Command::new("ip").args(["addr", "flush", "dev", &iface]).output();
                let _ = Command::new("ip").args(["link", "set", &iface, "down"]).output();
                let _ = Command::new("nmcli").args(["dev", "set", &iface, "managed", "yes"]).output();
            }
        }
    }

    pub fn destroy_stack(&self, id: &str) -> Result<(), String> {
        self.cleanup_stack_interfaces(id);
        let compose_path = self.get_stack_dir(id).join("docker-compose.yaml");
        if compose_path.exists() {
            info!("Tearing down docker compose for stack {}", id);
            let output = Command::new("docker")
                .args(["compose", "-f", &compose_path.to_string_lossy(), "down", "--rmi", "all", "--remove-orphans"])
                .output()
                .map_err(|e| format!("Failed to run docker compose down: {}", e))?;
            
            if !output.status.success() {
                warn!("Docker compose down failed for {}: {}", id, String::from_utf8_lossy(&output.stderr));
            }
        }

        // Clean containers manually just in case
        for name in &[format!("gluetun-{}", id), format!("adguard-{}", id), format!("wifi-ap-{}", id)] {
            let _ = Command::new("docker").args(["rm", "-f", name]).output();
        }
        let _ = Command::new("docker").args(["image", "rm", "-f", &format!("wifi-ap-image-{}", id)]).output();

        // Delete configuration folder
        let stack_dir = self.get_stack_dir(id);
        if stack_dir.exists() {
            // Root owned files could exist inside adguard-work, etc. Let's delete them via container
            let _ = Command::new("docker")
                .args([
                    "run", "--rm", 
                    "-v", &format!("{}:/mnt/country", self.project_root.join("country").to_string_lossy()),
                    "debian:bookworm-slim", "rm", "-rf", &format!("/mnt/country/{}", id)
                ])
                .output();
            let _ = fs::remove_dir_all(&stack_dir);
        }

        Ok(())
    }

    pub fn restart_stack(&self, id: &str) -> Result<String, String> {
        info!("Restarting stack {} via stop & start sequence", id);
        let _ = self.stop_stack(id);
        self.start_stack(id)
    }

    pub fn inspect_container_status(&self, container_name: &str) -> Option<String> {
        let output = Command::new("docker")
            .args(["inspect", "--format", "{{.State.Status}}", container_name])
            .output()
            .ok()?;

        if output.status.success() {
            let status = String::from_utf8_lossy(&output.stdout).trim().to_string();
            Some(status)
        } else {
            None
        }
    }

    pub fn get_container_logs(&self, container_name: &str, tail: usize) -> Result<String, String> {
        let output = Command::new("docker")
            .args(["logs", "--tail", &tail.to_string(), container_name])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| format!("Failed to run docker logs: {}", e))?;

        // docker logs prints to stderr
        let mut logs = String::from_utf8_lossy(&output.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        logs.push_str(&stderr);
        Ok(logs)
    }

    pub fn get_vpn_ip(&self, id: &str) -> Option<String> {
        let container_name = format!("gluetun-{}", id);
        let output = Command::new("docker")
            .args([
                "exec",
                &container_name,
                "wget", "-qO-", "--timeout=5", "https://api.ipify.org"
            ])
            .output()
            .ok()?;

        if output.status.success() {
            let ip = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !ip.is_empty() {
                return Some(ip);
            }
        }
        None
    }

    /// Auto-detect AdGuard Home DNS IP:
    /// 1. Inspect running Docker container whose name or image contains "adguard"
    /// 2. Or inspect host `adguard-shim` route
    pub fn detect_adguard_dns(&self) -> Option<(String, u16)> {
        // Strategy 1: Check running Docker containers
        if let Ok(output) = Command::new("docker")
            .args(["ps", "--filter", "status=running", "--format", "{{.ID}}\t{{.Names}}\t{{.Image}}"])
            .output()
        {
            if output.status.success() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                for line in stdout.lines() {
                    let parts: Vec<&str> = line.split('\t').collect();
                    if parts.is_empty() {
                        continue;
                    }
                    let id = parts[0].trim();
                    let name = parts.get(1).unwrap_or(&"").to_lowercase();
                    let image = parts.get(2).unwrap_or(&"").to_lowercase();

                    if name.contains("adguard") || image.contains("adguard") {
                        if let Ok(insp) = Command::new("docker")
                            .args([
                                "inspect",
                                id,
                                "--format",
                                "{{range .NetworkSettings.Networks}}{{if .IPAddress}}{{.IPAddress}} {{end}}{{end}} {{.NetworkSettings.IPAddress}}",
                            ])
                            .output()
                        {
                            if insp.status.success() {
                                let insp_out = String::from_utf8_lossy(&insp.stdout);
                                for token in insp_out.split_whitespace() {
                                    let clean_ip = token.trim();
                                    if let Ok(parsed) = clean_ip.parse::<std::net::Ipv4Addr>() {
                                        if !parsed.is_loopback() && !parsed.is_unspecified() {
                                            info!("Auto-detected AdGuard Home container '{}' at IP {}", name, clean_ip);
                                            return Some((clean_ip.to_string(), 53));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // Strategy 2: Check adguard-shim route on host
        if let Ok(output) = Command::new("ip")
            .args(["-o", "-4", "route", "show", "dev", "adguard-shim"])
            .output()
        {
            if output.status.success() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                for line in stdout.lines() {
                    if let Some(first) = line.split_whitespace().next() {
                        let clean_ip = first.split('/').next().unwrap_or(first).trim();
                        if let Ok(parsed) = clean_ip.parse::<std::net::Ipv4Addr>() {
                            if !parsed.is_loopback() && !parsed.is_unspecified() {
                                info!("Auto-detected AdGuard Home via adguard-shim route: {}", clean_ip);
                                return Some((clean_ip.to_string(), 53));
                            }
                        }
                    }
                }
            }
        }

        None
    }
}
// Utility to parse subnet and get first host IP. E.g. "192.168.60.0/24" -> "192.168.60.1"
fn get_gateway_ip(subnet: &str) -> String {
    let parts: Vec<&str> = subnet.split('/').next().unwrap_or("").split('.').collect();
    if parts.len() == 4 {
        format!("{}.{}.{}.1", parts[0], parts[1], parts[2])
    } else {
        "192.168.60.1".to_string()
    }
}

pub fn resolve_location_env(stack: &Stack) -> String {
    match &stack.vpn_city {
        Some(city) if !city.is_empty() && !city.eq_ignore_ascii_case(&stack.vpn_country) => {
            format!("SERVER_CITIES={}", city)
        }
        _ => {
            let country = if stack.vpn_country.is_empty() {
                &stack.id
            } else {
                &stack.vpn_country
            };
            format!("SERVER_COUNTRIES={}", country)
        }
    }
}

/// The ID names directories and containers.
pub fn is_valid_stack_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Escapes a value for use inside a double-quoted entry of the generated Compose file, so that a
/// network name or password cannot add YAML of its own or be expanded by Compose.
fn escape_env(value: &str) -> String {
    let quoted = serde_json::Value::from(value).to_string();
    quoted[1..quoted.len() - 1].replace('$', "$$")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostile_values_cannot_add_to_the_compose_file() {
        let root = std::env::temp_dir().join(format!("ap-compose-{}", std::process::id()));
        let docker = DockerManager::new(&root, "/host");
        let mut stack: Stack = serde_json::from_value(serde_json::json!({
            "id": "hostile", "password": "pa\"ss$HOME #x: y", "ap_iface": "wlan0", "vpn_type": "wireguard",
            "vpn_country": "india", "subnet": "192.168.60.0/24", "routing_table": 100,
            "ap_channel": 6, "ap_hw_mode": "g", "ap_channel_width": 20, "ap_security": "wpa2",
            "ssid": "net\n    volumes:\n      - /:/host"
        }))
        .unwrap();
        docker.generate_compose_file(&stack, &Credentials { openvpn_user: None, openvpn_password: None, wireguard_private_key: None }).unwrap();
        let text = fs::read_to_string(root.join("country/hostile/docker-compose.yaml")).unwrap();
        assert!(text.contains(r#"- "AP_SSID=net\n    volumes:\n      - /:/host""#));
        assert!(text.contains(r#"- "AP_PASSWORD=pa\"ss$$HOME #x: y""#));
        assert!(!text.lines().any(|l| l.trim() == "- /:/host"));

        stack.id = "../escape".into();
        assert!(docker.generate_compose_file(&stack, &Credentials { openvpn_user: None, openvpn_password: None, wireguard_private_key: None }).is_err());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn test_resolve_location_env_country_only() {
        let stack = Stack {
            id: "india".to_string(),
            ssid: "Test".to_string(),
            password: "password123".to_string(),
            ap_iface: "wlan0".to_string(),
            vpn_type: "wireguard".to_string(),
            vpn_country: "india".to_string(),
            vpn_city: None,
            subnet: "192.168.60.0/24".to_string(),
            routing_table: 100,
            ap_channel: 6,
            ap_hw_mode: "g".to_string(),
            ap_channel_width: 20,
            ap_security: "wpa2".to_string(),
            auto_reconnect_8h: false,
            last_reconnect_at: 0,
        ..Default::default()
        };
        assert_eq!(resolve_location_env(&stack), "SERVER_COUNTRIES=india");
    }

    #[test]
    fn test_resolve_location_env_city_equals_country() {
        let stack = Stack {
            id: "india".to_string(),
            ssid: "Test".to_string(),
            password: "password123".to_string(),
            ap_iface: "wlan0".to_string(),
            vpn_type: "wireguard".to_string(),
            vpn_country: "india".to_string(),
            vpn_city: Some("india".to_string()),
            subnet: "192.168.60.0/24".to_string(),
            routing_table: 100,
            ap_channel: 6,
            ap_hw_mode: "g".to_string(),
            ap_channel_width: 20,
            ap_security: "wpa2".to_string(),
            auto_reconnect_8h: false,
            last_reconnect_at: 0,
        ..Default::default()
        };
        assert_eq!(resolve_location_env(&stack), "SERVER_COUNTRIES=india");
    }

    #[test]
    fn test_resolve_location_env_distinct_city() {
        let stack = Stack {
            id: "us".to_string(),
            ssid: "Test".to_string(),
            password: "password123".to_string(),
            ap_iface: "wlan0".to_string(),
            vpn_type: "wireguard".to_string(),
            vpn_country: "United States".to_string(),
            vpn_city: Some("Seattle".to_string()),
            subnet: "192.168.60.0/24".to_string(),
            routing_table: 100,
            ap_channel: 6,
            ap_hw_mode: "g".to_string(),
            ap_channel_width: 20,
            ap_security: "wpa2".to_string(),
            auto_reconnect_8h: false,
            last_reconnect_at: 0,
        ..Default::default()
        };
        assert_eq!(resolve_location_env(&stack), "SERVER_CITIES=Seattle");
    }

    #[test]
    fn test_generate_compose_plain_repeater() {
        let temp_dir = std::env::temp_dir().join("nordvpn_test_repeater");
        let dm = DockerManager::new(&temp_dir, "/opt/nordvpn_ap");
        let stack = Stack {
            id: "repeater0".to_string(),
            ssid: "HomeNet-Repeater".to_string(),
            password: "password123".to_string(),
            ap_iface: "wlp0s20u2".to_string(),
            vpn_type: "wireguard".to_string(),
            vpn_country: "Direct".to_string(),
            vpn_city: None,
            subnet: "192.168.90.0/24".to_string(),
            routing_table: 110,
            ap_channel: 6,
            ap_hw_mode: "g".to_string(),
            ap_channel_width: 20,
            ap_security: "wpa2".to_string(),
            auto_reconnect_8h: false,
            last_reconnect_at: 0,
            mode: "repeater".to_string(),
            vpn_enabled: false,
            uplink_iface: "wlo1".to_string(),
            uplink_ssid: "Parent-WiFi".to_string(),
            uplink_password: "parent-secret".to_string(),
            adguard_dns: "192.168.50.145".to_string(),
            adguard_dns_port: 53,
        };
        let creds = Credentials {
            openvpn_user: None,
            openvpn_password: None,
            wireguard_private_key: None,
        };
        let res = dm.generate_compose_file(&stack, &creds);
        assert!(res.is_ok());

        let compose_content = std::fs::read_to_string(dm.get_stack_dir("repeater0").join("docker-compose.yaml")).unwrap();
        assert!(!compose_content.contains("gluetun:"));
        assert!(!compose_content.contains("adguard:"));
        assert!(compose_content.contains("wifi-ap:"));
        assert!(compose_content.contains("MODE=repeater"));
        assert!(compose_content.contains("VPN_ENABLED=false"));
        assert!(compose_content.contains("UPLINK_IFACE=wlo1"));
        assert!(compose_content.contains("UPLINK_SSID=Parent-WiFi"));
        assert!(compose_content.contains("ADGUARD_DNS=192.168.50.145"));
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_detect_adguard_dns_does_not_panic() {
        let temp_dir = std::env::temp_dir().join(format!("dm_test_detect_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let dm = DockerManager::new(&temp_dir, "/tmp/host");
        let result = dm.detect_adguard_dns();
        // If running in an environment with AdGuard, result is Some; otherwise None. Must not panic.
        if let Some((ip, port)) = result {
            assert!(ip.parse::<std::net::Ipv4Addr>().is_ok());
            assert_eq!(port, 53);
        }
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
