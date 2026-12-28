use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::Url;
use serde_json::Value;

fn news_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder().timeout(std::time::Duration::from_secs(25)).build().map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn news_feed(backend: String) -> Result<Value, String> {
    let url = super::backend_url(&backend)?.join("/v1/news").map_err(|e| e.to_string())?;
    let response = news_client()?.get(url).send().await.map_err(|_| "News-Backend nicht erreichbar.".to_string())?;
    if !response.status().is_success() {
        return Err(format!("News-Backend: HTTP {}. Bei privatem GitHub-Repository MISIDEMP_GITHUB_TOKEN prüfen.", response.status()));
    }
    response.json().await.map_err(|_| "Ungültige News-Antwort.".to_string())
}
#[tauri::command]
pub async fn news_image(backend: String, tag: String, path: String) -> Result<String, String> {
    let url = super::backend_url(&backend)?.join("/v1/news/image").map_err(|e| e.to_string())?;
    let response = news_client()?.get(url).query(&[("tag", tag), ("path", path)]).send().await
        .map_err(|_| "News-Bild nicht erreichbar.".to_string())?;
    if !response.status().is_success() { return Err("News-Bild nicht verfügbar.".into()); }
    let mime = response.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    if !matches!(mime.as_str(), "image/png" | "image/jpeg" | "image/webp" | "image/gif" | "image/avif" | "image/svg+xml") ||
        response.content_length().is_some_and(|n| n > 5 * 1024 * 1024) { return Err("Ungültiges News-Bild.".into()); }
    let bytes = response.bytes().await.map_err(|_| "News-Bild konnte nicht geladen werden.".to_string())?;
    if bytes.len() > 5 * 1024 * 1024 { return Err("News-Bild ist zu groß.".into()); }
    Ok(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}
#[tauri::command]
pub fn open_update_link(url: String) -> Result<(), String> {
    let parsed = Url::parse(&url).map_err(|_| "Ungültiger Link.".to_string())?;
    if !matches!(parsed.scheme(), "https" | "http") || parsed.host_str().is_none() ||
        !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Nur HTTP- und HTTPS-Links sind erlaubt.".into());
    }
    #[cfg(target_os = "windows")]
    let mut command = { let mut c = std::process::Command::new("rundll32.exe"); c.arg("url.dll,FileProtocolHandler"); c };
    #[cfg(target_os = "macos")]
    let mut command = std::process::Command::new("open");
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = std::process::Command::new("xdg-open");
    command.arg(parsed.as_str()).spawn().map_err(|e| e.to_string())?;
    Ok(())
}
