use serde::{Deserialize, Serialize};
use reqwest::Url;

#[derive(Deserialize, Serialize)]
pub struct Release {
    id: u64,
    name: Option<String>,
    tag_name: String,
    body: Option<String>,
    html_url: String,
    published_at: Option<String>,
    draft: bool,
    prerelease: bool,
}

fn valid_repo(repo: &str) -> bool {
    let Some((owner, name)) = repo.split_once('/') else { return false };
    !owner.is_empty() && owner.len() <= 39 && !owner.starts_with('-') && !owner.ends_with('-') &&
        owner.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') &&
        !name.is_empty() && name.len() <= 100 && name != "." && name != ".." &&
        name.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
}

#[tauri::command]
pub async fn github_updates(repo: String) -> Result<Vec<Release>, String> {
    let repo = repo.trim();
    if !valid_repo(repo) { return Err("GitHub-Repository als owner/repository angeben.".into()); }
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(15))
        .user_agent("MiSideMP-Launcher").build().map_err(|e| e.to_string())?;
    let response = client.get(format!("https://api.github.com/repos/{repo}/releases?per_page=20"))
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send().await.map_err(|_| "GitHub ist derzeit nicht erreichbar.".to_string())?;
    let status = response.status();
    if status.as_u16() == 404 { return Err("Repository nicht gefunden oder nicht öffentlich.".into()); }
    if status.as_u16() == 403 || status.as_u16() == 429 { return Err("GitHub-Anfragelimit erreicht. Später erneut versuchen.".into()); }
    if !status.is_success() { return Err(format!("GitHub antwortet mit HTTP {status}.")); }
    if response.content_length().is_some_and(|n| n > 8_000_000) { return Err("GitHub-Antwort ist zu groß.".into()); }
    let releases: Vec<Release> = response.json().await.map_err(|_| "Ungültige GitHub-Antwort.".to_string())?;
    Ok(releases.into_iter().filter(|r| !r.draft && !r.prerelease).collect())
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repository_validation() {
        assert!(valid_repo("MiSideMP/launcher.rs"));
        for invalid in ["", "a/..", "a/b/c", "a/b?x", "-a/b", "a/", "https://github.com/a/b"] {
            assert!(!valid_repo(invalid), "{invalid}");
        }
    }
}
