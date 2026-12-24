//! Host information: Wi-Fi adapters, DNS, VPN locations, rfkill and health.

use super::status::aggregate_status;
use super::AppState;
use crate::host::wifi;
use axum::{
    extract::{Query, State},
    response::IntoResponse,
    Json,
};
use serde::Deserialize;
use serde_json::json;
use std::process::Command;

// ─── Utils Handlers ──────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct ScanWifiQuery {
    pub iface: Option<String>,
}

pub(super) async fn scan_wifi_networks(
    Query(query): Query<ScanWifiQuery>,
) -> impl IntoResponse {
    let iface = query.iface.as_deref();
    let aps = wifi::scan_access_points(iface);
    Json(aps)
}

#[derive(Debug, Deserialize)]
pub struct SavedPasswordQuery {
    pub ssid: String,
}

pub(super) async fn check_saved_wifi_password(
    Query(query): Query<SavedPasswordQuery>,
) -> impl IntoResponse {
    // Only report whether one exists: the stored Wi-Fi password never leaves the server.
    let is_saved = wifi::get_saved_wifi_password(&query.ssid).is_some();
    Json(json!({ "ssid": query.ssid, "is_saved": is_saved }))
}

pub(super) async fn list_wifi_interfaces() -> impl IntoResponse {
    Json(wifi::list_wifi_interfaces())
}

pub(super) async fn detect_adguard_dns(State(state): State<AppState>) -> impl IntoResponse {
    match state.docker_manager.detect_adguard_dns() {
        Some((ip, port)) => Json(json!({
            "detected": true,
            "ip": ip,
            "port": port
        })),
        None => Json(json!({
            "detected": false,
            "ip": serde_json::Value::Null,
            "port": 53
        })),
    }
}

pub(super) async fn list_vpn_locations() -> impl IntoResponse {
    // Attempt to download countries from NordVPN API
    let output = Command::new("curl")
        .args(["-s", "--max-time", "5", "https://api.nordvpn.com/v1/servers/countries"])
        .output();

    if let Ok(out) = output {
        if out.status.success() {
            if let Ok(json_val) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                return Json(json_val).into_response();
            }
        }
    }

    // Static fallback countries list if curl fails
    let fallback = json!([
        { "name": "United States", "code": "US" },
        { "name": "Germany", "code": "DE" },
        { "name": "United Kingdom", "code": "GB" },
        { "name": "Canada", "code": "CA" },
        { "name": "France", "code": "FR" },
        { "name": "Netherlands", "code": "NL" },
        { "name": "Switzerland", "code": "CH" },
        { "name": "Japan", "code": "JP" },
        { "name": "Australia", "code": "AU" }
    ]);
    Json(fallback).into_response()
}

pub(super) async fn unblock_rfkill() -> impl IntoResponse {
    // wifi-ap runs `privileged: true` + `pid: host`, so rfkill here already reaches the host RF
    // subsystem. No nsenter into init's namespaces — that's a needless container->host pivot surface.
    let output = Command::new("rfkill").args(["unblock", "wifi"]).output();
    let output_all = Command::new("rfkill").args(["unblock", "all"]).output();

    let success = output.map(|o| o.status.success()).unwrap_or(false)
        || output_all.map(|o| o.status.success()).unwrap_or(false);

    Json(json!({
        "success": success,
        "message": if success { "Issued RF-kill unblock command successfully." } else { "Attempted RF-kill unblock command." }
    }))
}

pub(super) async fn get_health(State(state): State<AppState>) -> impl IntoResponse {
    let docker_output = Command::new("docker").arg("ps").output();
    let docker_ok = docker_output.is_ok() && docker_output.unwrap().status.success();

    let (total_stacks, active_stacks) = match state.config_manager.load_stacks() {
        Ok(stacks) => {
            let total = stacks.len();
            let active = stacks.iter().filter(|s| {
                let (_, status) = aggregate_status(&state, s);
                status == "running"
            }).count();
            (total, active)
        }
        Err(_) => (0, 0),
    };

    Json(json!({
        "status": "healthy",
        "docker_socket_reachable": docker_ok,
        "host_project_dir_defaulted": state.host_project_dir_defaulted,
        "total_stacks": total_stacks,
        "active_stacks": active_stacks
    }))
}
