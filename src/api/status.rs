//! Stack status snapshots and the live WebSocket feed.

use super::AppState;
use crate::config::Stack;
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        State,
    },
    response::IntoResponse,
};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

/// Channel carrying the latest full stack-status snapshot for all WS subscribers.
pub type StackSnapshotTx = broadcast::Sender<Vec<StackStatusDto>>;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ContainerStatusDto {
    pub name: String,
    pub status: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct StackStatusDto {
    #[serde(flatten)]
    pub stack: Stack,
    pub status: String, // "stopped", "starting", "running", "error"
    pub vpn_ip: Option<String>,
    pub containers: Vec<ContainerStatusDto>,
    /// Channel and width the hotspot is broadcasting on, while it runs.
    pub radio: Option<String>,
}

pub(super) fn live_radio_for(stack: &Stack, status: &str) -> Option<String> {
    if status == "running" {
        crate::host::wifi::live_radio(&stack.ap_iface)
    } else {
        None
    }
}

// Inspect stack containers dynamically based on stack features and derive aggregate status.
pub(super) fn aggregate_status(state: &AppState, stack: &Stack) -> (Vec<ContainerStatusDto>, String) {
    let mut expected_roles = vec!["wifi-ap"];
    if stack.vpn_enabled {
        expected_roles.push("gluetun");
        if stack.adguard_dns.trim().is_empty() {
            expected_roles.push("adguard");
        }
    }

    let mut containers = Vec::new();
    let mut running = 0;
    for role in &expected_roles {
        if let Some(st) = state.docker_manager.inspect_container_status(&format!("{}-{}", role, stack.id)) {
            if st == "running" { running += 1; }
            containers.push(ContainerStatusDto { name: role.to_string(), status: st });
        }
    }
    let status = if running == expected_roles.len() {
        "running"
    } else if running == 0 {
        "stopped"
    } else {
        "starting"
    };
    (containers, status.to_string())
}

// Build the full stack-status list for every configured stack.
pub(super) fn build_snapshot(state: &AppState) -> Vec<StackStatusDto> {
    let Ok(stacks) = state.config_manager.load_stacks() else {
        return Vec::new();
    };
    stacks
        .into_iter()
        .map(|s| {
            let (containers, status) = aggregate_status(state, &s);
            let vpn_ip = if status == "running" && s.vpn_enabled {
                state.docker_manager.get_vpn_ip(&s.id)
            } else {
                None
            };
            let radio = live_radio_for(&s, &status);
            StackStatusDto { stack: s, status, vpn_ip, containers, radio }
        })
        .collect()
}

/// Recompute and broadcast the latest snapshot to all WS subscribers.
// ponytail: global broadcast, one snapshot for all clients; per-client filtering if needed later.
pub fn publish_stacks(state: &AppState) {
    let _ = state.stack_tx.send(build_snapshot(state));
}

pub(super) async fn stream_stacks(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(mut socket: WebSocket, state: AppState) {
    // Send current snapshot immediately on connect.
    let snap = build_snapshot(&state);
    if let Ok(msg) = serde_json::to_string(&snap) {
        let _ = socket.send(Message::Text(msg)).await;
    }

    let mut rx = state.stack_tx.subscribe();
    let mut ping_interval = tokio::time::interval(std::time::Duration::from_secs(30));

    loop {
        tokio::select! {
            result = rx.recv() => {
                match result {
                    Ok(snap) => {
                        let msg = match serde_json::to_string(&snap) {
                            Ok(m) => m,
                            Err(_) => continue,
                        };
                        if socket.send(Message::Text(msg)).await.is_err() {
                            break; // client gone
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            _ = ping_interval.tick() => {
                if socket.send(Message::Ping(vec![])).await.is_err() {
                    break; // client gone
                }
            }
            msg = socket.recv() => {
                if msg.is_none() {
                    break; // client closed socket
                }
            }
        }
    }
}
