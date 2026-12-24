//! HTTP API: shared state, routes and response headers.

mod credentials;
mod scheduler;
mod stacks;
mod status;
mod system;

use crate::auth::{self, Auth};
use crate::config::ConfigManager;
use crate::host::docker::DockerManager;
use axum::{
    middleware,
    routing::{get, post},
    Router,
};
use std::sync::Arc;

use credentials::{get_credentials, reveal_credential, update_credentials};
use scheduler::start_8h_reconnect_scheduler;
use stacks::{
    create_stack, delete_stack, get_stack, get_stack_logs, list_stacks, restart_stack,
    start_stack, stop_stack, update_stack,
};
use status::{stream_stacks, StackSnapshotTx};
use system::{
    check_saved_wifi_password, detect_adguard_dns, get_health, list_vpn_locations,
    list_wifi_interfaces, scan_wifi_networks, unblock_rfkill,
};

#[derive(Clone)]
pub struct AppState {
    pub config_manager: Arc<ConfigManager>,
    pub docker_manager: Arc<DockerManager>,
    pub host_project_dir_defaulted: bool,
    pub stack_tx: StackSnapshotTx,
}

pub async fn add_security_headers(
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    let mut response = next.run(req).await;
    let headers = response.headers_mut();
    headers.insert("X-Content-Type-Options", axum::http::HeaderValue::from_static("nosniff"));
    headers.insert("X-Frame-Options", axum::http::HeaderValue::from_static("DENY"));
    headers.insert("X-XSS-Protection", axum::http::HeaderValue::from_static("1; mode=block"));
    headers.insert("Content-Security-Policy", axum::http::HeaderValue::from_static("default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline' https://fonts.googleapis.com; font-src 'self' https://fonts.gstatic.com; img-src 'self' data:; connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'"));
    headers.insert("Permissions-Policy", axum::http::HeaderValue::from_static("geolocation=(), microphone=(), camera=()"));
    headers.insert("Referrer-Policy", axum::http::HeaderValue::from_static("strict-origin-when-cross-origin"));
    response
}

pub fn create_router(state: AppState, auth: Arc<Auth>) -> Router {
    start_8h_reconnect_scheduler(state.clone());

    let api_routes = Router::new()
        // Stack routes
        .route("/stacks", get(list_stacks).post(create_stack))
        .route("/stacks/:id", get(get_stack).patch(update_stack).delete(delete_stack))
        .route("/stacks/:id/start", post(start_stack))
        .route("/stacks/:id/stop", post(stop_stack))
        .route("/stacks/:id/restart", post(restart_stack))
        .route("/stacks/:id/logs", get(get_stack_logs))
        // Credentials routes
        .route("/credentials", get(get_credentials).patch(update_credentials))
        .route("/credentials/reveal", post(reveal_credential))
        // Utils routes
        .route("/wifi/interfaces", get(list_wifi_interfaces))
        .route("/wifi/scan", get(scan_wifi_networks))
        .route("/wifi/saved-password", get(check_saved_wifi_password))
        .route("/vpn/locations", get(list_vpn_locations))
        .route("/dns/adguard/detect", get(detect_adguard_dns))
        .route("/rfkill/unblock", post(unblock_rfkill))
        .route("/health", get(get_health));

    let api_routes = api_routes
        .layer(middleware::from_fn_with_state(auth.clone(), auth::require_session))
        .nest("/auth", auth::routes(auth.clone()));

    Router::new()
        // The browser sends the session cookie with the WebSocket handshake.
        .route(
            "/ws/stacks",
            get(stream_stacks).layer(middleware::from_fn_with_state(auth, auth::require_session)),
        )
        .nest("/api", api_routes)
        .with_state(state)
}
