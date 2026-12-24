//! Creating, editing and controlling access point stacks.

use super::status::{aggregate_status, build_snapshot, publish_stacks, StackStatusDto};
use super::AppState;
use crate::config::Stack;
use crate::host::wifi;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use serde::Deserialize;
use serde_json::json;

#[derive(Debug, Deserialize)]
pub struct CreateStackInput {
    pub id: String,
    pub ssid: String,
    pub password: String,
    pub ap_iface: String,
    pub vpn_type: String, // "wireguard" or "openvpn"
    pub vpn_country: Option<String>,
    pub vpn_city: Option<String>,
    pub subnet: Option<String>,
    pub routing_table: Option<u8>,
    pub ap_channel: Option<u8>,
    pub ap_hw_mode: Option<String>,
    pub ap_channel_width: Option<u8>,
    pub ap_security: Option<String>,
    #[serde(default)]
    pub auto_reconnect_8h: Option<bool>,
    #[serde(default)]
    pub auto_reconnect_12h: Option<bool>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub vpn_enabled: Option<bool>,
    #[serde(default)]
    pub uplink_iface: Option<String>,
    #[serde(default)]
    pub uplink_ssid: Option<String>,
    #[serde(default)]
    pub uplink_password: Option<String>,
    #[serde(default)]
    pub adguard_dns: Option<String>,
    #[serde(default)]
    pub adguard_dns_port: Option<u16>,
}

// Returns the first collision error against an existing stack, if any.
fn collision_error(existing: &Stack, candidate: &Stack) -> Option<String> {
    if candidate.mode == "repeater"
        && !candidate.uplink_iface.is_empty()
        && candidate.uplink_iface == candidate.ap_iface
    {
        return Some("Uplink interface cannot be the same as the AP interface".to_string());
    }

    // Lock check: AP interface cannot be used by another stack as AP or Uplink
    if existing.ap_iface == candidate.ap_iface {
        return Some(format!("WiFi Interface '{}' is already in use by stack '{}'", candidate.ap_iface, existing.id));
    }
    if !existing.uplink_iface.is_empty() && existing.uplink_iface == candidate.ap_iface {
        return Some(format!("WiFi Interface '{}' is already in use as uplink by stack '{}'", candidate.ap_iface, existing.id));
    }

    // Lock check: Candidate Uplink interface cannot be used by another stack as AP or Uplink
    if !candidate.uplink_iface.is_empty() {
        if existing.ap_iface == candidate.uplink_iface {
            return Some(format!("Uplink interface '{}' is already in use as AP by stack '{}'", candidate.uplink_iface, existing.id));
        }
        if !existing.uplink_iface.is_empty() && existing.uplink_iface == candidate.uplink_iface {
            return Some(format!("Uplink interface '{}' is already in use as uplink by stack '{}'", candidate.uplink_iface, existing.id));
        }
    }

    if existing.subnet == candidate.subnet {
        Some(format!("Subnet '{}' is already allocated", candidate.subnet))
    } else if existing.routing_table == candidate.routing_table {
        Some(format!("Routing table '{}' is already allocated", candidate.routing_table))
    } else if existing.ssid == candidate.ssid {
        Some(format!("SSID '{}' is already in use", candidate.ssid))
    } else {
        None
    }
}

// ─── Stack Handlers ──────────────────────────────────────────────────────────

pub(super) async fn list_stacks(State(state): State<AppState>) -> impl IntoResponse {
    // Touch the config so a bad path surfaces as 500 rather than an empty list.
    if let Err(e) = state.config_manager.load_stacks() {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e }))).into_response();
    }

    let dtos = build_snapshot(&state);
    Json(dtos).into_response()
}

pub(super) async fn create_stack(
    State(state): State<AppState>,
    Json(input): Json<CreateStackInput>,
) -> impl IntoResponse {
    let mut stacks = match state.config_manager.load_stacks() {
        Ok(s) => s,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e }))).into_response(),
    };

    if !crate::host::docker::is_valid_stack_id(&input.id) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Stack ID may only contain letters, numbers, - and _" }))).into_response();
    }

    // Check if ID already exists
    if stacks.iter().any(|s| s.id == input.id) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": format!("Stack ID '{}' already exists", input.id) }))).into_response();
    }

    // Allocate resource if missing
    let (subnet, routing_table) = match (input.subnet, input.routing_table) {
        (Some(sub), Some(rt)) => (sub, rt),
        _ => state.config_manager.allocate_resources(&stacks),
    };

    // Audit interface defaults if channel is missing
    let mut ap_channel = input.ap_channel.unwrap_or(0);
    let mut ap_hw_mode = input.ap_hw_mode.unwrap_or_else(|| "g".to_string());
    let mut ap_channel_width = input.ap_channel_width.unwrap_or(20);

    if ap_channel == 0 {
        // Query wifi auditor for recommendations
        let wifis = wifi::list_wifi_interfaces();
        if let Some(w) = wifis.iter().find(|w| w.name == input.ap_iface) {
            ap_channel = w.default_channel;
            ap_hw_mode = w.default_hw_mode.clone();
            ap_channel_width = w.default_width;
        } else {
            ap_channel = 6;
            ap_hw_mode = "g".to_string();
            ap_channel_width = 20;
        }
    }

    // Auto-normalize hw_mode based on channel band
    if ap_channel > 14 {
        if ap_hw_mode == "g" || ap_hw_mode == "b" || ap_hw_mode.is_empty() {
            ap_hw_mode = "a".to_string();
        }
    } else if ap_channel > 0
        && (ap_hw_mode == "a" || ap_hw_mode == "ac") {
            ap_hw_mode = "g".to_string();
        }

    let mode = input.mode.unwrap_or_else(|| "ap".to_string());
    let mut vpn_enabled = input.vpn_enabled.unwrap_or(true);
    if mode == "repeater" {
        vpn_enabled = false;
    }
    let uplink_iface = input.uplink_iface.unwrap_or_default();
    let uplink_ssid = input.uplink_ssid.unwrap_or_default();
    let mut uplink_password = input.uplink_password.unwrap_or_default();

    // If repeater mode, manage saved Wi-Fi password
    if mode == "repeater" {
        if uplink_password.trim().is_empty() && !uplink_ssid.trim().is_empty() {
            if let Some(saved) = wifi::get_saved_wifi_password(&uplink_ssid) {
                tracing::info!("Auto-populated saved password from host for SSID '{}'", uplink_ssid);
                uplink_password = saved;
            } else {
                // If scanned network is not open, require password
                let aps = wifi::scan_access_points(if uplink_iface.is_empty() { None } else { Some(&uplink_iface) });
                let is_open = aps.iter().any(|a| a.ssid == uplink_ssid && a.security.eq_ignore_ascii_case("Open"));
                if !is_open && !aps.is_empty() {
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(json!({
                            "error": format!("Parent Wi-Fi network '{}' is password protected and no saved password was found on this laptop. Please provide the Wi-Fi password.", uplink_ssid)
                        }))
                    ).into_response();
                }
            }
        } else if !uplink_password.trim().is_empty() && !uplink_ssid.trim().is_empty() {
            // Save entered password to host NetworkManager so future stacks or reconnects can use it without prompting
            wifi::save_wifi_password_to_host(&uplink_ssid, &uplink_password);
        }
    }

    let mut adguard_dns = input.adguard_dns.unwrap_or_default();
    let mut adguard_dns_port = input.adguard_dns_port.unwrap_or(53);

    // If repeater mode and adguard_dns is not explicitly provided, attempt to auto-detect running AdGuard Home
    if mode == "repeater" && adguard_dns.trim().is_empty() {
        if let Some((detected_ip, detected_port)) = state.docker_manager.detect_adguard_dns() {
            adguard_dns = detected_ip;
            adguard_dns_port = detected_port;
        }
    }

    // Validation for repeater mode
    if mode == "repeater" {
        if uplink_iface.trim().is_empty() {
            return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Uplink interface is required for repeater mode" }))).into_response();
        }
        if uplink_ssid.trim().is_empty() {
            return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Uplink SSID is required for repeater mode" }))).into_response();
        }
    }

    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);

    let vpn_country = input
        .vpn_country
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| {
            input.vpn_city.clone().unwrap_or_else(|| {
                if vpn_enabled { input.id.clone() } else { "Direct".to_string() }
            })
        });

    let vpn_city = input
        .vpn_city
        .filter(|c| !c.is_empty() && !c.eq_ignore_ascii_case(&vpn_country));

    let new_stack = Stack {
        id: input.id,
        ssid: input.ssid,
        password: input.password,
        ap_iface: input.ap_iface,
        vpn_type: input.vpn_type,
        vpn_country,
        vpn_city,
        subnet,
        routing_table,
        ap_channel,
        ap_hw_mode,
        ap_channel_width,
        ap_security: input.ap_security.unwrap_or_else(|| "wpa2".to_string()),
        auto_reconnect_8h: input.auto_reconnect_8h.or(input.auto_reconnect_12h).unwrap_or(false),
        last_reconnect_at: now,
        mode,
        vpn_enabled,
        uplink_iface,
        uplink_ssid,
        uplink_password,
        adguard_dns,
        adguard_dns_port,
    };

    // Check collisions
    for s in &stacks {
        if let Some(err) = collision_error(s, &new_stack) {
            return (StatusCode::BAD_REQUEST, Json(json!({ "error": err }))).into_response();
        }
    }

    // Generate docker-compose config
    let creds = state.config_manager.load_credentials();
    if let Err(e) = state.docker_manager.generate_compose_file(&new_stack, &creds) {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": format!("Compose generation failed: {}", e) }))).into_response();
    }

    stacks.push(new_stack.clone());
    if let Err(e) = state.config_manager.save_stacks(&stacks) {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e }))).into_response();
    }

    publish_stacks(&state);
    (StatusCode::CREATED, Json(new_stack)).into_response()
}

pub(super) async fn get_stack(Path(id): Path<String>, State(state): State<AppState>) -> impl IntoResponse {
    let stacks = match state.config_manager.load_stacks() {
        Ok(s) => s,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e }))).into_response(),
    };

    let stack = match stacks.into_iter().find(|s| s.id == id) {
        Some(s) => s,
        None => return (StatusCode::NOT_FOUND, Json(json!({ "error": "Stack not found" }))).into_response(),
    };

    let (containers, status) = aggregate_status(&state, &stack);
    let vpn_ip = if status == "running" && stack.vpn_enabled {
        state.docker_manager.get_vpn_ip(&id)
    } else {
        None
    };

    Json(StackStatusDto {
        stack,
        status,
        vpn_ip,
        containers,
    }).into_response()
}

pub(super) async fn update_stack(
    Path(id): Path<String>,
    State(state): State<AppState>,
    Json(input): Json<CreateStackInput>,
) -> impl IntoResponse {
    let mut stacks = match state.config_manager.load_stacks() {
        Ok(s) => s,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e }))).into_response(),
    };

    let idx = match stacks.iter().position(|s| s.id == id) {
        Some(i) => i,
        None => return (StatusCode::NOT_FOUND, Json(json!({ "error": "Stack not found" }))).into_response(),
    };

    let mut updated = stacks[idx].clone();
    
    // Update config fields
    updated.ssid = input.ssid;
    updated.password = input.password;
    updated.ap_iface = input.ap_iface;
    updated.vpn_type = input.vpn_type;
    if let Some(country) = input.vpn_country { updated.vpn_country = country; }
    if input.vpn_city.is_some() {
        updated.vpn_city = input.vpn_city.filter(|c| !c.is_empty() && !c.eq_ignore_ascii_case(&updated.vpn_country));
    }
    if let Some(sub) = input.subnet { updated.subnet = sub; }
    if let Some(rt) = input.routing_table { updated.routing_table = rt; }
    if let Some(ch) = input.ap_channel { updated.ap_channel = ch; }
    if let Some(hw) = input.ap_hw_mode { updated.ap_hw_mode = hw; }
    if let Some(width) = input.ap_channel_width { updated.ap_channel_width = width; }
    if let Some(sec) = input.ap_security { updated.ap_security = sec; }
    if let Some(auto_rec) = input.auto_reconnect_8h.or(input.auto_reconnect_12h) { updated.auto_reconnect_8h = auto_rec; }
    if let Some(m) = input.mode { updated.mode = m; }
    if let Some(v) = input.vpn_enabled { updated.vpn_enabled = v; }
    if let Some(u) = input.uplink_iface { updated.uplink_iface = u; }
    if let Some(u) = input.uplink_ssid { updated.uplink_ssid = u; }
    if let Some(u) = input.uplink_password {
        if !u.trim().is_empty() {
            updated.uplink_password = u;
        }
    }
    if updated.mode == "repeater" {
        if updated.uplink_password.trim().is_empty() && !updated.uplink_ssid.trim().is_empty() {
            if let Some(saved) = wifi::get_saved_wifi_password(&updated.uplink_ssid) {
                tracing::info!("Auto-populated saved password from host for SSID '{}'", updated.uplink_ssid);
                updated.uplink_password = saved;
            } else {
                let aps = wifi::scan_access_points(if updated.uplink_iface.is_empty() { None } else { Some(&updated.uplink_iface) });
                let is_open = aps.iter().any(|a| a.ssid == updated.uplink_ssid && a.security.eq_ignore_ascii_case("Open"));
                if !is_open && !aps.is_empty() {
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(json!({
                            "error": format!("Parent Wi-Fi network '{}' is password protected and no saved password was found on this laptop. Please provide the Wi-Fi password.", updated.uplink_ssid)
                        }))
                    ).into_response();
                }
            }
        } else if !updated.uplink_password.trim().is_empty() && !updated.uplink_ssid.trim().is_empty() {
            wifi::save_wifi_password_to_host(&updated.uplink_ssid, &updated.uplink_password);
        }
    }
    if let Some(a) = input.adguard_dns { updated.adguard_dns = a; }
    if let Some(p) = input.adguard_dns_port { updated.adguard_dns_port = p; }

    // Auto-normalize hw_mode based on channel band
    if updated.ap_channel > 14 {
        if updated.ap_hw_mode == "g" || updated.ap_hw_mode == "b" || updated.ap_hw_mode.is_empty() {
            updated.ap_hw_mode = "a".to_string();
        }
    } else if updated.ap_channel > 0
        && (updated.ap_hw_mode == "a" || updated.ap_hw_mode == "ac") {
            updated.ap_hw_mode = "g".to_string();
        }

    if updated.mode == "repeater" {
        updated.vpn_enabled = false;
        updated.auto_reconnect_8h = false;
    }

    if updated.mode == "repeater" {
        if updated.uplink_iface.trim().is_empty() {
            return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Uplink interface is required for repeater mode" }))).into_response();
        }
        if updated.uplink_ssid.trim().is_empty() {
            return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Uplink SSID is required for repeater mode" }))).into_response();
        }
    }

    // Re-verify collisions (excluding itself)
    for (i, s) in stacks.iter().enumerate() {
        if i == idx { continue; }
        if let Some(err) = collision_error(s, &updated) {
            return (StatusCode::BAD_REQUEST, Json(json!({ "error": err }))).into_response();
        }
    }

    // Regenerate compose config
    let creds = state.config_manager.load_credentials();
    if let Err(e) = state.docker_manager.generate_compose_file(&updated, &creds) {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": format!("Compose generation failed: {}", e) }))).into_response();
    }

    stacks[idx] = updated.clone();
    if let Err(e) = state.config_manager.save_stacks(&stacks) {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e }))).into_response();
    }

    // If stack was running, restart containers to apply new config
    let (_, status) = aggregate_status(&state, &updated);
    if status == "running" {
        let _ = state.docker_manager.restart_stack(&id);
    }

    publish_stacks(&state);
    Json(updated).into_response()
}

pub(super) async fn delete_stack(Path(id): Path<String>, State(state): State<AppState>) -> impl IntoResponse {
    let mut stacks = match state.config_manager.load_stacks() {
        Ok(s) => s,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e }))).into_response(),
    };

    let idx = match stacks.iter().position(|s| s.id == id) {
        Some(i) => i,
        None => return (StatusCode::NOT_FOUND, Json(json!({ "error": "Stack not found" }))).into_response(),
    };

    // Down containers and clean files
    if let Err(e) = state.docker_manager.destroy_stack(&id) {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e }))).into_response();
    }

    stacks.remove(idx);
    if let Err(e) = state.config_manager.save_stacks(&stacks) {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e }))).into_response();
    }

    publish_stacks(&state);
    Json(json!({ "success": true })).into_response()
}

// ─── Stack Actions ───────────────────────────────────────────────────────────

pub(super) async fn start_stack(Path(id): Path<String>, State(state): State<AppState>) -> impl IntoResponse {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);

    // Regenerate compose config on start to pick up template or credential updates & update timestamp
    if let Ok(mut stacks) = state.config_manager.load_stacks() {
        if let Some(s) = stacks.iter_mut().find(|x| x.id == id) {
            s.last_reconnect_at = now;
            let creds = state.config_manager.load_credentials();
            let _ = state.docker_manager.generate_compose_file(s, &creds);
            let _ = state.config_manager.save_stacks(&stacks);
        }
    }

    match state.docker_manager.start_stack(&id) {
        Ok(out) => {
            publish_stacks(&state);
            Json(json!({ "success": true, "output": out })).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e }))).into_response(),
    }
}

pub(super) async fn stop_stack(Path(id): Path<String>, State(state): State<AppState>) -> impl IntoResponse {
    match state.docker_manager.stop_stack(&id) {
        Ok(out) => {
            publish_stacks(&state);
            Json(json!({ "success": true, "output": out })).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e }))).into_response(),
    }
}

pub(super) async fn restart_stack(Path(id): Path<String>, State(state): State<AppState>) -> impl IntoResponse {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    if let Ok(mut stacks) = state.config_manager.load_stacks() {
        if let Some(s) = stacks.iter_mut().find(|x| x.id == id) {
            s.last_reconnect_at = now;
            let _ = state.config_manager.save_stacks(&stacks);
        }
    }

    match state.docker_manager.restart_stack(&id) {
        Ok(out) => {
            publish_stacks(&state);
            Json(json!({ "success": true, "output": out })).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e }))).into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct LogsQuery {
    pub tail: Option<usize>,
}

pub(super) async fn get_stack_logs(
    Path(id): Path<String>,
    Query(query): Query<LogsQuery>,
    State(state): State<AppState>,
) -> impl IntoResponse {
    let tail = query.tail.unwrap_or(100);

    let gluetun_logs = state.docker_manager.get_container_logs(&format!("gluetun-{}", id), tail).unwrap_or_default();
    let adguard_logs = state.docker_manager.get_container_logs(&format!("adguard-{}", id), tail).unwrap_or_default();
    let wifiap_logs = state.docker_manager.get_container_logs(&format!("wifi-ap-{}", id), tail).unwrap_or_default();

    Json(json!({
        "gluetun": gluetun_logs,
        "adguard": adguard_logs,
        "wifi_ap": wifiap_logs,
    })).into_response()
}
