//! HTTP/WebSocket and UDP servers for motion data.

use crate::motion::SimpleMotionData;
use crate::pipeline::MotionState;
use axum::{
    extract::{
        ws::{Message, WebSocket},
        State,
    },
    response::sse::{Event, Sse},
    routing::get,
    Json, Router,
};
use futures_util::StreamExt;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tracing::{debug, info};

pub struct AppState {
    pub motion: Arc<MotionState>,
}

/// GET /api/motion - returns latest motion JSON
async fn get_motion(State(state): State<AppState>) -> Json<Option<SimpleMotionData>> {
    Json(state.motion.get())
}

/// GET /api/stream - SSE stream of motion at ~60Hz
async fn get_stream(
    State(state): State<AppState>,
) -> Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>> {
    let interval = tokio::time::interval(Duration::from_micros(1_000_000 / 60));
    let stream = async_stream::stream! {
        interval.tick().await;
        loop {
            interval.tick().await;
            if let Some(data) = state.motion.get() {
                let json = serde_json::to_string(&data).unwrap_or_default();
                yield Ok(Event::default().data(json));
            }
        }
    };
    Sse::new(stream)
}

/// WebSocket handler - sends motion JSON at ~60Hz
async fn ws_handler(
    ws: axum::extract::WebSocketUpgrade,
    State(state): State<AppState>,
) -> axum::response::Response {
    ws.on_upgrade(move |socket| ws_motion_stream(socket, state))
}

async fn ws_motion_stream(socket: WebSocket, state: AppState) {
    let (mut sender, mut receiver) = socket.split();
    let mut interval = tokio::time::interval(Duration::from_micros(1_000_000 / 60));

    loop {
        tokio::select! {
            _ = interval.tick() => {
                if let Some(data) = state.motion.get() {
                    let json = serde_json::to_string(&data).unwrap_or_default();
                    if sender.send(Message::Text(json.into())).await.is_err() {
                        break;
                    }
                }
            }
            msg = receiver.next() => {
                if msg.is_none() {
                    break;
                }
            }
        }
    }
}

pub async fn run_server(
    listener: tokio::net::TcpListener,
    state: AppState,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let app = Router::new()
        .route("/api/motion", get(get_motion))
        .route("/api/stream", get(get_stream))
        .route("/ws", get(ws_handler))
        .with_state(state);

    axum::serve(listener, app).await?;
    Ok(())
}

/// UDP broadcast loop: listen for registration packets, broadcast motion at 60Hz.
/// Uses HashMap for O(1) client lookup, tokio::time::interval for precise 60Hz.
pub async fn udp_broadcast_loop(
    port: u16,
    state: Arc<MotionState>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let bind_addr: SocketAddr = format!("127.0.0.1:{}", port).parse()?;
    let socket = Arc::new(tokio::net::UdpSocket::bind(bind_addr).await?);
    socket.set_broadcast(false)?;

    info!("UDP server listening on {}", bind_addr);

    let clients: Arc<std::sync::RwLock<std::collections::HashMap<(std::net::IpAddr, u16), std::time::Instant>>> =
        Arc::new(std::sync::RwLock::new(std::collections::HashMap::new()));
    let client_timeout = Duration::from_secs(30);

    // Spawn task to receive registration packets
    let recv_socket = Arc::clone(&socket);
    let recv_clients = Arc::clone(&clients);
    tokio::spawn(async move {
        let mut recv_buf = [0u8; 512];
        loop {
            if let Ok((len, addr)) = recv_socket.recv_from(&mut recv_buf).await {
                if len > 0 {
                    recv_clients
                        .write()
                        .unwrap()
                        .insert((addr.ip(), addr.port()), std::time::Instant::now());
                    debug!("UDP client registered: {}:{}", addr.ip(), addr.port());
                }
            }
        }
    });

    // Broadcast loop at 60Hz
    let mut interval = tokio::time::interval(Duration::from_micros(1_000_000 / 60));
    loop {
        interval.tick().await;

        if let Some(data) = state.get() {
            let json = serde_json::to_string(&data).unwrap_or_default();
            let bytes = json.as_bytes();

            let addrs: Vec<SocketAddr> = {
                let mut guard = clients.write().unwrap();
                let now = std::time::Instant::now();
                guard.retain(|_, last_seen| now.duration_since(*last_seen) < client_timeout);
                guard.keys().map(|(ip, port)| SocketAddr::new(*ip, *port)).collect()
            };

            for addr in addrs {
                if let Err(e) = socket.send_to(bytes, addr).await {
                    tracing::warn!("UDP send failed to {}: {}", addr, e);
                }
            }
        }
    }
}
