use axum::{extract::{Extension, Query}, http::{header, StatusCode}, response::{IntoResponse, Response}, Json};
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use std::{sync::Arc, time::{Duration, Instant}};
use tokio::sync::Mutex;

const DEFAULT_REPO: &str = "OpenChatGit/MiSideMP";
const MAX_IMAGE: usize = 5 * 1024 * 1024;

#[derive(Clone, Deserialize, Serialize)]
pub struct Release {
    id: u64, name: Option<String>, tag_name: String, body: Option<String>,
    html_url: String, published_at: Option<String>, draft: bool, prerelease: bool,
}
pub struct News {
    repo: String, token: Option<String>, client: Client,
    cache: Mutex<Option<(Instant, Vec<Release>)>>,
}
#[derive(Serialize)]
pub struct Feed { repository: String, posts: Vec<Release> }
type Error = (StatusCode, &'static str);

fn valid_repo(repo: &str) -> bool {
    let Some((owner, name)) = repo.split_once('/') else { return false };
    !owner.is_empty() && owner.len() <= 39 && !owner.starts_with('-') && !owner.ends_with('-') &&
        owner.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') &&
        !name.is_empty() && name.len() <= 100 && name != "." && name != ".." &&
        name.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
}
impl News {
    pub fn from_env() -> Self {
        Self {
            repo: std::env::var("MISIDEMP_NEWS_REPO").unwrap_or_else(|_| DEFAULT_REPO.into()),
            token: std::env::var("MISIDEMP_GITHUB_TOKEN").ok().filter(|s| !s.trim().is_empty()),
            client: Client::builder().user_agent("MiSideMP-News").timeout(Duration::from_secs(15))
                .build().expect("GitHub HTTP client"),
            cache: Mutex::new(None),
        }
    }
    fn request(&self, url: Url) -> reqwest::RequestBuilder {
        let req = self.client.get(url).header("X-GitHub-Api-Version", "2022-11-28");
        if let Some(token) = &self.token { req.bearer_auth(token.trim()) } else { req }
    }
    fn api_url(&self, endpoint: &[&str]) -> Result<Url, Error> {
        if !valid_repo(&self.repo) { return Err((StatusCode::INTERNAL_SERVER_ERROR, "Invalid news repository")); }
        let (owner, repo) = self.repo.split_once('/').unwrap();
        let mut url = Url::parse("https://api.github.com/").unwrap();
        url.path_segments_mut().unwrap().extend(["repos", owner, repo]).extend(endpoint.iter().copied());
        Ok(url)
    }
    async fn posts(&self) -> Result<Vec<Release>, Error> {
        let mut cache = self.cache.lock().await;
        if let Some((time, posts)) = &*cache {
            if time.elapsed() < Duration::from_secs(60) { return Ok(posts.clone()); }
        }
        let mut url = self.api_url(&["releases"])?;
        url.query_pairs_mut().append_pair("per_page", "20");
        let response = self.request(url).header(header::ACCEPT, "application/vnd.github+json")
            .send().await.map_err(|_| (StatusCode::BAD_GATEWAY, "GitHub unavailable"))?;
        if response.status() == StatusCode::NOT_FOUND {
            return Err((StatusCode::BAD_GATEWAY, "News repository unavailable; check MISIDEMP_GITHUB_TOKEN for private repositories"));
        }
        if !response.status().is_success() { return Err((StatusCode::BAD_GATEWAY, "GitHub news request failed")); }
        let posts: Vec<Release> = response.json().await.map_err(|_| (StatusCode::BAD_GATEWAY, "Invalid GitHub response"))?;
        let posts: Vec<_> = posts.into_iter().filter(|p| !p.draft && !p.prerelease).collect();
        *cache = Some((Instant::now(), posts.clone()));
        Ok(posts)
    }
}
pub async fn releases(Extension(news): Extension<Arc<News>>) -> Result<Json<Feed>, Error> {
    Ok(Json(Feed { repository: news.repo.clone(), posts: news.posts().await? }))
}

#[derive(Deserialize)]
pub struct ImageQuery { tag: String, path: String }
fn image_type(path: &str) -> Option<&'static str> {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".png") { Some("image/png") }
    else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") { Some("image/jpeg") }
    else if lower.ends_with(".webp") { Some("image/webp") }
    else if lower.ends_with(".gif") { Some("image/gif") }
    else if lower.ends_with(".avif") { Some("image/avif") }
    else if lower.ends_with(".svg") { Some("image/svg+xml") }
    else { None }
}
fn valid_path(path: &str) -> bool {
    !path.is_empty() && path.len() <= 512 && path.split('/').all(|s| !s.is_empty() && s != "." && s != ".." && !s.contains('\\') && !s.chars().any(char::is_control))
}
pub async fn image(Extension(news): Extension<Arc<News>>, Query(q): Query<ImageQuery>) -> Result<Response, Error> {
    let mime = image_type(&q.path).filter(|_| valid_path(&q.path)).ok_or((StatusCode::BAD_REQUEST, "Invalid image path"))?;
    let posts = news.posts().await?;
    if !posts.iter().any(|p| p.tag_name == q.tag && p.body.as_ref().is_some_and(|b| b.contains(&q.path))) {
        return Err((StatusCode::NOT_FOUND, "Image not referenced by a published news post"));
    }
    let mut segments = vec!["contents"];
    segments.extend(q.path.split('/'));
    let mut url = news.api_url(&segments)?;
    url.query_pairs_mut().append_pair("ref", &q.tag);
    let response = news.request(url).header(header::ACCEPT, "application/vnd.github.raw+json")
        .send().await.map_err(|_| (StatusCode::BAD_GATEWAY, "GitHub unavailable"))?;
    if !response.status().is_success() { return Err((StatusCode::NOT_FOUND, "News image unavailable")); }
    if response.content_length().is_some_and(|n| n > MAX_IMAGE as u64) { return Err((StatusCode::PAYLOAD_TOO_LARGE, "Image too large")); }
    let bytes = response.bytes().await.map_err(|_| (StatusCode::BAD_GATEWAY, "Image download failed"))?;
    if bytes.len() > MAX_IMAGE { return Err((StatusCode::PAYLOAD_TOO_LARGE, "Image too large")); }
    Ok(([(header::CONTENT_TYPE, mime), (header::X_CONTENT_TYPE_OPTIONS, "nosniff"), (header::CACHE_CONTROL, "private, max-age=300")], bytes).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_paths_and_repositories() {
        assert!(valid_repo(DEFAULT_REPO));
        let news = News { repo: DEFAULT_REPO.into(), token: None, client: Client::new(), cache: Mutex::new(None) };
        assert_eq!(news.api_url(&["releases"]).unwrap().as_str(), "https://api.github.com/repos/OpenChatGit/MiSideMP/releases");
        assert!(!valid_repo("a/../b"));
        assert!(valid_path("assets/banner.png"));
        for path in ["../secret.png", "/a.png", "a\\b.png", "a//b.png"] { assert!(!valid_path(path)); }
        assert_eq!(image_type("banner.PNG"), Some("image/png"));
    }
}
