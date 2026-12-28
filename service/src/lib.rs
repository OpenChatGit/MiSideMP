use axum::{
    extract::{Path, State, WebSocketUpgrade, ws::{Message, WebSocket}},
    http::{HeaderMap, StatusCode},
    routing::{get, post}, Json, Router,
};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::Arc, time::{Duration, Instant}};
use tokio::sync::{mpsc, Mutex};
use uuid::Uuid;

mod news;

const PROTOCOL: u32 = 5;
const MAX_ROOMS: usize = 256;
type Registry = Arc<Mutex<HashMap<Uuid, Room>>>;
type Tx = mpsc::Sender<Message>;
struct Room {
    name: String, host_token: Uuid, guest_token: Option<Uuid>, created: Instant,
    reserved: Option<Instant>, host: Option<Tx>, guest: Option<Tx>,
    buffered: Vec<Message>, buffered_bytes: usize,
}
#[derive(Deserialize)]
struct Create { name: String, protocol: u32 }
#[derive(Serialize)]
struct Ticket { id: Uuid, token: Uuid }
#[derive(Serialize)]
struct Listing { id: Uuid, name: String, protocol: u32, full: bool }
type Error = (StatusCode, &'static str);

fn clean(rooms: &mut HashMap<Uuid, Room>) {
    rooms.retain(|_, r| {
        if r.host.is_none() && r.created.elapsed() > Duration::from_secs(60) { return false; }
        if r.guest.is_none() && r.reserved.is_some_and(|t| t.elapsed() > Duration::from_secs(30)) {
            r.guest_token = None; r.reserved = None;
        }
        true
    });
}
async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({"service":"MiSideMP","protocol":PROTOCOL}))
}
async fn list(State(reg): State<Registry>) -> Json<Vec<Listing>> {
    let mut rooms = reg.lock().await; clean(&mut rooms);
    Json(rooms.iter().filter(|(_,r)| r.host.is_some()).map(|(id,r)| Listing {
        id: *id, name: r.name.clone(), protocol: PROTOCOL, full: r.guest_token.is_some()
    }).collect())
}
async fn create(State(reg): State<Registry>, Json(req): Json<Create>) -> Result<Json<Ticket>, Error> {
    let name: String = req.name.trim().chars().take(48).filter(|c| !c.is_control()).collect();
    if name.is_empty() || req.protocol != PROTOCOL { return Err((StatusCode::BAD_REQUEST, "Invalid name or protocol")); }
    let mut rooms = reg.lock().await; clean(&mut rooms);
    if rooms.len() >= MAX_ROOMS { return Err((StatusCode::SERVICE_UNAVAILABLE, "Room limit reached")); }
    let id = Uuid::new_v4(); let token = Uuid::new_v4();
    rooms.insert(id, Room { name, host_token: token, guest_token: None, created: Instant::now(),
        reserved: None, host: None, guest: None, buffered: Vec::new(), buffered_bytes: 0 });
    Ok(Json(Ticket { id, token }))
}
async fn join(State(reg): State<Registry>, Path(id): Path<Uuid>) -> Result<Json<Ticket>, Error> {
    let mut rooms = reg.lock().await; clean(&mut rooms);
    let room = rooms.get_mut(&id).ok_or((StatusCode::NOT_FOUND, "Room not found"))?;
    if room.host.is_none() || room.guest_token.is_some() { return Err((StatusCode::CONFLICT, "Room unavailable")); }
    let token = Uuid::new_v4();
    room.guest_token = Some(token); room.reserved = Some(Instant::now());
    Ok(Json(Ticket { id, token }))
}
async fn tunnel(State(reg): State<Registry>, Path(id): Path<Uuid>, headers: HeaderMap, ws: WebSocketUpgrade)
    -> Result<axum::response::Response, Error> {
    let token = headers.get("authorization").and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer ")).and_then(|s| Uuid::parse_str(s).ok())
        .ok_or((StatusCode::UNAUTHORIZED, "Missing token"))?;
    let host = {
        let mut rooms = reg.lock().await; clean(&mut rooms);
        let r = rooms.get(&id).ok_or((StatusCode::NOT_FOUND, "Room not found"))?;
        if token == r.host_token && r.host.is_none() { true }
        else if Some(token) == r.guest_token && r.guest.is_none() { false }
        else { return Err((StatusCode::UNAUTHORIZED, "Invalid token")); }
    };
    Ok(ws.max_message_size(65536).on_upgrade(move |socket| bridge(socket, reg, id, token, host)))
}
async fn bridge(socket: WebSocket, reg: Registry, id: Uuid, token: Uuid, host: bool) {
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = mpsc::channel::<Message>(64);
    {
        let mut rooms = reg.lock().await;
        let Some(r) = rooms.get_mut(&id) else { return };
        if host {
            if token != r.host_token || r.host.is_some() { return; }
            r.host = Some(tx);
        } else {
            if Some(token) != r.guest_token || r.guest.is_some() { return; }
            r.guest = Some(tx.clone());
            for msg in r.buffered.drain(..) { if tx.try_send(msg).is_err() { return; } }
            r.buffered_bytes = 0;
        }
    }
    let writer = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await { if sink.send(msg).await.is_err() { break; } }
    });
    tokio::pin!(writer);
    loop {
        tokio::select! {
            _ = &mut writer => break,
            incoming = stream.next() => {
                match incoming {
                    Some(Ok(Message::Binary(data))) => {
                        let mut rooms = reg.lock().await;
                        let Some(r) = rooms.get_mut(&id) else { break };
                        let msg = Message::Binary(data.clone());
                        let target = if host { &r.guest } else { &r.host };
                        if let Some(tx) = target {
                            if tx.try_send(msg).is_err() { break; }
                        } else if host && r.buffered.len() < 32 && r.buffered_bytes + data.len() <= 65536 {
                            r.buffered_bytes += data.len(); r.buffered.push(msg);
                        } else { break; }
                    }
                    Some(Ok(Message::Ping(_))) | Some(Ok(Message::Pong(_))) => {}
                    _ => break,
                }
            }
        }
    }
    reg.lock().await.remove(&id); // Dropping both senders closes the other socket's writer.
    writer.abort();
}
pub async fn serve(listener: tokio::net::TcpListener, shutdown: impl std::future::Future<Output = ()> + Send + 'static)
    -> std::io::Result<()> {
    let reg: Registry = Arc::new(Mutex::new(HashMap::new()));
    let app = Router::new().route("/health", get(health)).route("/v1/rooms", get(list).post(create))
        .route("/v1/rooms/{id}/join", post(join)).route("/v1/tunnel/{id}", get(tunnel))
        .route("/v1/news", get(news::releases)).route("/v1/news/image", get(news::image))
        .layer(axum::Extension(Arc::new(news::News::from_env()))).with_state(reg);
    axum::serve(listener, app).with_graceful_shutdown(shutdown).await
}
