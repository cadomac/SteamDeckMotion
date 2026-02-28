//! Steam Deck Motion Service
//!
//! Reads IMU data from Steam Deck via HID and serves it over HTTP/WebSocket and optional UDP.

mod config;
mod frame;
mod hid;
mod motion;
mod pipeline;
mod serve;

use std::sync::Arc;
use tracing::{info, Level};

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive(Level::INFO.into()),
        )
        .init();

    let config = config::Config::from_env().map_err(|e| {
        eprintln!("Config error: {}", e);
        e
    })?;

    info!("SteamDeck Motion Service v{}", VERSION);
    info!("Serving HTTP/WebSocket at {}", config.bind_addr);
    if config.udp_enabled() {
        info!("UDP broadcast enabled on port {}", config.udp_port);
    }

    // Open HID device
    let hid_device = hid::open_steam_deck_hid()?;
    let hid_device = Arc::new(hid_device);

    // Shared state: latest motion data
    let state = Arc::new(pipeline::MotionState::new());

    // Spawn HID reader task
    let state_clone = Arc::clone(&state);
    let hid_clone = Arc::clone(&hid_device);
    let hid_handle = tokio::spawn(async move {
        if let Err(e) = pipeline::hid_read_loop(hid_clone, state_clone).await {
            tracing::error!("HID read loop error: {}", e);
        }
    });

    // Spawn HTTP/WS server
    let app_state = serve::AppState {
        motion: Arc::clone(&state),
    };
    let listener = tokio::net::TcpListener::bind(config.bind_addr).await?;
    let server_handle = tokio::spawn(async move {
        serve::run_server(listener, app_state).await
    });

    // Spawn UDP broadcaster if enabled
    let udp_handle = if config.udp_enabled() {
        let state_clone = Arc::clone(&state);
        Some(tokio::spawn(async move {
            serve::udp_broadcast_loop(config.udp_port, state_clone).await
        }))
    } else {
        None
    };

    // Wait for shutdown signal
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {
            info!("Received shutdown signal");
        }
        r = hid_handle => {
            if let Err(e) = r {
                tracing::error!("HID task panicked: {:?}", e);
            }
        }
        r = server_handle => {
            if let Err(e) = r {
                tracing::error!("Server task panicked: {:?}", e);
            }
        }
        r = async {
            if let Some(h) = udp_handle {
                h.await
            } else {
                std::future::pending().await
            }
        } => {
            if let Ok(Err(e)) = r {
                tracing::error!("UDP task error: {:?}", e);
            }
        }
    }

    info!("SteamDeck Motion Service exiting.");
    Ok(())
}
