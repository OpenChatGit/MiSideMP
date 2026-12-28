#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod updates;

use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{path::{Path, PathBuf}, sync::Mutex, time::{Duration, SystemTime, UNIX_EPOCH}};
use tokio::sync::oneshot;
use uuid::Uuid;

const PROTOCOL: u32 = 5;
struct LocalService(Mutex<Option<oneshot::Sender<()>>>);
#[derive(Deserialize)]
struct Ticket { id: Uuid, token: Uuid }
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct LaunchOptions {
    mode: String, game_path: String, address: String, port: u16, name: String,
    backend: String, room_id: String,
}
#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct LaunchRequest {
    token: String, mode: String, address: String, port: u16, name: String,
    expires: u64, game_path: String, relay_url: Option<String>, room_id: Option<String>, relay_token: Option<String>,
}

fn backend_url(raw: &str) -> Result<Url, String> {
    let url = Url::parse(raw.trim()).map_err(|e| e.to_string())?;
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]" | "::1"));
    if !(url.scheme() == "https" || (url.scheme() == "http" && local)) ||
        !url.username().is_empty() || url.password().is_some() || url.query().is_some() ||
        url.fragment().is_some() || url.path() != "/" {
        return Err("The backend requires HTTPS or HTTP on localhost, without a path or credentials.".into());
    }
    Ok(url)
}
fn client() -> Result<Client, String> {
    Client::builder().timeout(Duration::from_secs(8)).build().map_err(|e| e.to_string())
}
async fn request(base: &str, path: &str, body: Option<Value>) -> Result<Value, String> {
    let url = backend_url(base)?.join(path).map_err(|e| e.to_string())?;
    let c = client()?;
    let req = match body { Some(b) => c.post(url).json(&b), None => c.get(url) };
    let response = req.send().await.map_err(|e| e.to_string())?;
    let status = response.status();
    if !status.is_success() { return Err(format!("Backend: HTTP {}", status)); }
    response.json().await.map_err(|e| e.to_string())
}
#[tauri::command]
async fn backend_health(backend: String) -> Result<Value, String> { request(&backend, "/health", None).await }
#[tauri::command]
async fn list_rooms(backend: String) -> Result<Value, String> { request(&backend, "/v1/rooms", None).await }

#[derive(Deserialize, Serialize)]
struct LanInfo { #[serde(rename = "Name")] name: String, #[serde(rename = "Port")] port: u16,
    #[serde(rename = "Scene")] scene: String, #[serde(rename = "Full")] full: bool,
    #[serde(rename = "Protocol")] protocol: u32 }
#[derive(Deserialize)]
struct LanReply { #[serde(rename = "Type")] kind: String, #[serde(rename = "Nonce")] nonce: String,
    #[serde(rename = "Info")] info: LanInfo }
#[derive(Serialize)]
struct LanServer { address: String, info: LanInfo }
#[tauri::command]
async fn scan_lan(port: u16) -> Result<Vec<LanServer>, String> {
    if !(1024..65535).contains(&port) { return Err("Invalid port.".into()); }
    let udp = tokio::net::UdpSocket::bind("0.0.0.0:0").await.map_err(|e| e.to_string())?;
    udp.set_broadcast(true).map_err(|e| e.to_string())?;
    let nonce = Uuid::new_v4().simple().to_string();
    let query = format!("MISIDEMP_DISCOVER_1:{}", nonce);
    for ip in ["127.0.0.1", "255.255.255.255"] {
        let _ = udp.send_to(query.as_bytes(), format!("{}:{}", ip, port + 1)).await;
    }
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    let mut found = std::collections::BTreeMap::new();
    let mut buf = [0u8; 1024];
    while let Ok(Ok((n, addr))) = tokio::time::timeout_at(deadline, udp.recv_from(&mut buf)).await {
        if let Ok(reply) = serde_json::from_slice::<LanReply>(&buf[..n]) {
            if reply.kind == "MISIDEMP_SERVER_1" && reply.nonce == nonce &&
                reply.info.port > 0 && reply.info.port < 65535 && reply.info.name.len() <= 192 && reply.info.scene.len() <= 512 {
                let ip = addr.ip().to_string();
                found.insert(format!("{}:{}", ip, reply.info.port), LanServer { address: ip, info: reply.info });
            }
        }
    }
    Ok(found.into_values().collect())
}
fn find_game() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    for dir in exe.ancestors().skip(1).chain(std::env::current_dir().ok().iter().flat_map(|p| p.ancestors())) {
        let candidate = dir.join("MiSideFull.exe");
        if candidate.is_file() { return Some(candidate.to_string_lossy().into_owned()); }
    }
    None
}
#[tauri::command]
fn default_game_path() -> String { find_game().unwrap_or_default() }
fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() }
fn pending_path() -> Result<PathBuf, String> {
    Ok(dirs::data_local_dir().ok_or("Local data directory not found.")?.join("MiSideMP").join("launch").join("pending.json"))
}
fn validate_game_executable(raw: &str) -> Result<PathBuf, String> {
    if raw.trim().is_empty() { return Err("Set the game path in Settings first.".into()); }
    let path = std::path::absolute(raw).map_err(|e| e.to_string())?;
    if !path.is_file() || !path.file_name().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case("MiSideFull.exe")) {
        return Err("Please select MiSideFull.exe as the game path.".into());
    }
    Ok(path)
}
fn validate_game(raw: &str) -> Result<PathBuf, String> {
    let path = validate_game_executable(raw)?;
    if !path.parent().unwrap().join("BepInEx/plugins/MiSideMP/MiSideMP.dll").is_file() {
        return Err("MiSideMP is missing from the selected game folder.".into());
    }
    Ok(path)
}
fn game_running() -> bool {
    #[cfg(windows)] {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("tasklist").args(["/FI", "IMAGENAME eq MiSideFull.exe", "/NH"])
            .creation_flags(0x08000000).output().ok().is_some_and(|o|
                String::from_utf8_lossy(&o.stdout).to_lowercase().contains("misidefull.exe"))
    }
    #[cfg(not(windows))] { false }
}
#[tauri::command]
fn launch_vanilla(game_path: String) -> Result<String, String> {
    if !cfg!(windows) { return Err("Launching the game requires Windows.".into()); }
    let game = validate_game_executable(&game_path)?;
    if game_running() { return Err("MiSide is already running. Please close it first.".into()); }
    let pending = pending_path()?;
    if pending.exists() {
        // Cancel an outstanding multiplayer launch for this game before starting singleplayer.
        let metadata = std::fs::metadata(&pending).map_err(|e| e.to_string())?;
        if metadata.len() > 4096 { return Err("Invalid pending launch request.".into()); }
        let request: Value = serde_json::from_slice(&std::fs::read(&pending).map_err(|e| e.to_string())?)
            .map_err(|_| "Invalid pending launch request.".to_string())?;
        let requested_game = request.get("GamePath").and_then(Value::as_str)
            .ok_or("Invalid pending launch request.")?;
        if requested_game.eq_ignore_ascii_case(&game.to_string_lossy()) {
            std::fs::remove_file(&pending).map_err(|e| e.to_string())?;
        }
    }
    std::process::Command::new(&game).current_dir(game.parent().unwrap()).spawn().map_err(|e| e.to_string())?;
    Ok("MiSide launched in singleplayer.".into())
}
#[tauri::command]
async fn launch_game(options: LaunchOptions) -> Result<String, String> {
    if !cfg!(windows) { return Err("Launching the game requires Windows. Browsing and hosting are cross-platform.".into()); }
    let game = validate_game(&options.game_path)?;
    if game_running() { return Err("MiSide is already running. Please close it first.".into()); }
    if !(1024..65535).contains(&options.port) { return Err("Invalid port.".into()); }
    let name: String = options.name.trim().chars().filter(|c| !c.is_control()).take(48).collect();
    let name = if name.is_empty() { "MiSideMP Server".into() } else { name };
    let mut req = LaunchRequest { token: Uuid::new_v4().simple().to_string(), mode: options.mode.clone(),
        address: options.address.trim().into(), port: options.port, name: name.clone(), expires: now() + 120,
        game_path: game.to_string_lossy().into_owned(), relay_url: None, room_id: None, relay_token: None };
    match options.mode.as_str() {
        "solo" | "host" => {}
        "join" if !req.address.is_empty() && req.address.len() <= 253 && !req.address.chars().any(char::is_whitespace) => {}
        "relay-host" | "relay-join" => {
            let base = backend_url(&options.backend)?;
            let ticket: Ticket = if options.mode == "relay-host" {
                serde_json::from_value(request(base.as_str(), "/v1/rooms", Some(json!({"name": name, "protocol": PROTOCOL}))).await?)
                    .map_err(|e| e.to_string())?
            } else {
                let id = Uuid::parse_str(&options.room_id).map_err(|_| "Invalid room ID.")?;
                serde_json::from_value(request(base.as_str(), &format!("/v1/rooms/{}/join", id), Some(json!({}))).await?)
                    .map_err(|e| e.to_string())?
            };
            req.relay_url = Some(base.to_string()); req.room_id = Some(ticket.id.to_string());
            req.relay_token = Some(ticket.token.to_string());
        }
        _ => return Err("Invalid launch mode or server address.".into()),
    }
    let pending = pending_path()?;
    std::fs::create_dir_all(pending.parent().unwrap()).map_err(|e| e.to_string())?;
    if pending.exists() {
        let expires = std::fs::read(&pending).ok().and_then(|v| serde_json::from_slice::<Value>(&v).ok())
            .and_then(|v| v.get("Expires").and_then(Value::as_u64)).unwrap_or(u64::MAX);
        if expires >= now() { return Err("A game launch is already pending.".into()); }
        std::fs::remove_file(&pending).map_err(|e| e.to_string())?;
    }
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&pending).map_err(|e| e.to_string())?;
    let result = (|| -> Result<(), String> {
        file.write_all(&serde_json::to_vec(&req).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        drop(file);
        std::process::Command::new(&game).current_dir(game.parent().unwrap()).spawn().map_err(|e| e.to_string())?;
        Ok(())
    })();
    if result.is_err() { let _ = std::fs::remove_file(&pending); }
    result.map(|_| "MiSide has been launched.".into())
}
#[tauri::command]
fn read_game_log(game_path: String) -> Result<String, String> {
    let path = Path::new(&game_path);
    if !path.file_name().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case("MiSideFull.exe")) {
        return Err("Invalid game path.".into());
    }
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path.parent().ok_or("Game directory not found.")?.join("BepInEx/LogOutput.log"))
        .map_err(|e| e.to_string())?;
    let len = file.metadata().map_err(|e| e.to_string())?.len();
    file.seek(SeekFrom::Start(len.saturating_sub(65536))).map_err(|e| e.to_string())?;
    let mut data = Vec::new(); file.read_to_end(&mut data).map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&data).into_owned())
}
#[tauri::command]
async fn start_local_service(port: u16, state: tauri::State<'_, LocalService>) -> Result<String, String> {
    if port < 1024 { return Err("Port must be at least 1024.".into()); }
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.map_err(|e| e.to_string())?;
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    if guard.is_some() { return Err("The local service is already running.".into()); }
    let (tx, rx) = oneshot::channel(); *guard = Some(tx);
    tauri::async_runtime::spawn(async move {
        let _ = misidemp_service::serve(listener, async { let _ = rx.await; }).await;
    });
    Ok(format!("Local service running at http://127.0.0.1:{}", port))
}
#[tauri::command]
fn stop_local_service(state: tauri::State<'_, LocalService>) -> Result<(), String> {
    if let Some(tx) = state.0.lock().map_err(|e| e.to_string())?.take() { let _ = tx.send(()); }
    Ok(())
}
fn main() {
    tauri::Builder::default().manage(LocalService(Mutex::new(None)))
        .invoke_handler(tauri::generate_handler![default_game_path, scan_lan, backend_health, list_rooms,
            launch_game, launch_vanilla, read_game_log, start_local_service, stop_local_service,
            updates::news_feed, updates::news_image, updates::open_update_link])
        .run(tauri::generate_context!()).expect("MiSideMP launcher failed");
}
