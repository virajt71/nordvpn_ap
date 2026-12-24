//! Restarts VPN stacks that asked for a periodic reconnect.

use super::status::{aggregate_status, publish_stacks};
use super::AppState;

pub fn start_8h_reconnect_scheduler(state: AppState) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(60));
        loop {
            interval.tick().await;
            let now = match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
                Ok(d) => d.as_secs(),
                Err(_) => continue,
            };

            let mut stacks_to_restart = Vec::new();
            if let Ok(stacks) = state.config_manager.load_stacks() {
                for stack in stacks {
                    if stack.auto_reconnect_8h && stack.vpn_enabled {
                        let (_, status) = aggregate_status(&state, &stack);
                        if status == "running" {
                            if stack.last_reconnect_at == 0 {
                                // Baseline timestamp was uninitialized; record current start time
                                if let Ok(mut s_list) = state.config_manager.load_stacks() {
                                    if let Some(s) = s_list.iter_mut().find(|x| x.id == stack.id) {
                                        s.last_reconnect_at = now;
                                        let _ = state.config_manager.save_stacks(&s_list);
                                    }
                                }
                            } else {
                                let elapsed = now.saturating_sub(stack.last_reconnect_at);
                                if elapsed >= 8 * 3600 {
                                    stacks_to_restart.push(stack.id);
                                }
                            }
                        }
                    }
                }
            }

            for id in stacks_to_restart {
                tracing::info!("8-hour auto-reconnect triggering for stack: {}", id);
                let _ = state.docker_manager.restart_stack(&id);
                if let Ok(mut stacks) = state.config_manager.load_stacks() {
                    if let Some(s) = stacks.iter_mut().find(|x| x.id == id) {
                        s.last_reconnect_at = now;
                        let _ = state.config_manager.save_stacks(&stacks);
                    }
                }
                publish_stacks(&state);
            }
        }
    });
}
