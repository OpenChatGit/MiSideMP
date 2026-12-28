import { marked } from "marked";
import DOMPurify from "dompurify";

function safeUrl(raw, base, image = false) {
  try {
    const url = new URL(raw, base);
    if (url.username || url.password || (image ? url.protocol !== "https:" : !["https:", "http:"].includes(url.protocol))) return null;
    return url.href;
  } catch { return null; }
}
function markdownBody(post, repo, loadImage) {
  const body = document.createElement("div");
  body.className = "markdown";
  const html = marked.parse(post.body || "", { gfm: true, breaks: false });
  body.innerHTML = DOMPurify.sanitize(html, {
    FORBID_TAGS: ["style", "iframe", "form", "video", "audio", "source"],
    FORBID_ATTR: ["style", "srcset", "id", "name", "target"]
  });
  const tag = encodeURIComponent(post.tag_name || "HEAD");
  const imageBase = `https://raw.githubusercontent.com/${repo}/${tag}/`;
  const linkBase = `https://github.com/${repo}/blob/${tag}/`;
  for (const img of body.querySelectorAll("img")) {
    const raw = img.getAttribute("src") || "";
    if (raw && !/^(?:[a-z][a-z\d+.-]*:|\/\/|#)/i.test(raw)) {
      try {
        const path = decodeURIComponent(new URL(raw.replace(/^\//, ""), "https://news.invalid/").pathname.slice(1));
        img.removeAttribute("src"); img.loading = "lazy"; img.decoding = "async";
        void loadImage(post.tag_name, path).then(src => { img.src = src; }).catch(() => {
          img.classList.add("image-failed"); img.alt ||= "Image could not be loaded";
        });
        continue;
      } catch { img.remove(); continue; }
    }
    const src = safeUrl(raw, imageBase, true);
    if (!raw || !src) { img.remove(); continue; }
    img.src = src; img.loading = "lazy"; img.decoding = "async";
    img.addEventListener("error", () => { img.classList.add("image-failed"); img.alt ||= "Image could not be loaded"; });
  }
  const headings = new Map();
  for (const heading of body.querySelectorAll("h1,h2,h3,h4,h5,h6")) {
    const slug = heading.textContent.toLowerCase().trim().replace(/[^\p{L}\p{N}\s-]/gu, "").replace(/\s+/g, "-");
    if (slug && !headings.has(slug)) headings.set(slug, heading);
  }
  for (const link of body.querySelectorAll("a")) {
    const raw = link.getAttribute("href") || "";
    if (raw.startsWith("#")) {
      link.href = "#";
      link.addEventListener("click", e => {
        e.preventDefault();
        let slug; try { slug = decodeURIComponent(raw.slice(1)); } catch { return; }
        headings.get(slug)?.scrollIntoView({ block: "start", behavior: "smooth" });
      });
    } else {
      const href = raw ? safeUrl(raw, linkBase) : null;
      if (href) { link.href = href; link.dataset.external = href; }
      else link.removeAttribute("href");
    }
  }
  return body;
}
function dateLabel(date) {
  const d = new Date(date);
  return date && !Number.isNaN(d.getTime()) ? new Intl.DateTimeFormat("en-US", { day: "numeric", month: "long", year: "numeric" }).format(d) : "";
}
function postElement(post, repo, first, loadImage) {
  const el = document.createElement(first ? "article" : "details");
  el.className = first ? "update-post featured-post" : "update-post older-post";
  const head = document.createElement(first ? "div" : "summary");
  head.className = "post-heading";
  const meta = document.createElement("div"); meta.className = "post-meta";
  const date = document.createElement("span"); date.textContent = dateLabel(post.published_at);
  if (date.textContent) meta.append(date);
  const title = document.createElement("h3"); title.textContent = post.name || post.tag_name;
  if (meta.childElementCount) head.append(meta);
  head.append(title);
  const body = markdownBody(post, repo, loadImage);
  const cover = body.firstElementChild;
  if (first && cover?.tagName === "P" && cover.childElementCount === 1 && cover.firstElementChild?.tagName === "IMG" && cover.textContent.trim() === "") {
    cover.classList.add("post-cover"); el.append(cover);
  }
  const content = first ? document.createElement("div") : el;
  if (first) { content.className = "post-content"; el.append(content); }
  content.append(head, body);
  if (post.html_url && safeUrl(post.html_url, "https://github.com/")) {
    const a = document.createElement("a"); a.className = "release-link";
    a.href = post.html_url; a.dataset.external = a.href; a.textContent = "View on GitHub ↗"; content.append(a);
  }
  return el;
}

export function createUpdates({ call, native, getBackend, openFeed }) {
  const feed = document.getElementById("updateFeed");
  const status = document.getElementById("feedStatus");
  const refresh = document.getElementById("refreshUpdates");
  const errorBox = document.getElementById("feedError");
  let activeBackend = null, inFlight = false;
  const proxy = "/news-api";
  function loadImage(tag, path) {
    if (native) return call("news_image", { backend: getBackend(), tag, path });
    return fetch(`${proxy}/v1/news/image?${new URLSearchParams({ tag, path })}`).then(async response => {
      if (!response.ok) throw Error("Image unavailable.");
      const blob = await response.blob();
      return new Promise((resolve, reject) => {
        const reader = new FileReader(); reader.onload = () => resolve(reader.result); reader.onerror = reject; reader.readAsDataURL(blob);
      });
    });
  }
  function render(posts, repo) {
    feed.replaceChildren();
    if (!posts.length) {
      const p = document.createElement("p"); p.className = "empty-feed";
      p.textContent = "This repository has no published releases yet."; feed.append(p); return;
    }
    feed.append(postElement(posts[0], repo, true, loadImage));
    if (posts.length > 1) {
      const h = document.createElement("h3"); h.className = "older-heading"; h.textContent = "Previous Updates"; feed.append(h);
      for (const post of posts.slice(1)) feed.append(postElement(post, repo, false, loadImage));
    }
  }
  async function load() {
    const backend = getBackend();
    if (inFlight) return;
    errorBox.hidden = true;
    if (activeBackend !== backend) {
      feed.replaceChildren(); activeBackend = backend;
      try {
        const cached = JSON.parse(localStorage.getItem(`misidemp-news:${backend}`) || "null");
        if (cached?.repository && Array.isArray(cached.posts)) render(cached.posts, cached.repository);
      } catch { /* cache unavailable */ }
    }
    inFlight = true; refresh.disabled = true; status.textContent = "Loading updates …";
    try {
      let result;
      if (native) result = await call("news_feed", { backend });
      else {
        const response = await fetch(`${proxy}/v1/news`);
        if (!response.ok) throw Error(`News-Backend: HTTP ${response.status}`);
        result = await response.json();
      }
      if (getBackend() !== backend) return;
      if (!result.repository || !Array.isArray(result.posts)) throw Error("Invalid news response.");
      document.getElementById("newsRepo").textContent = result.repository;
      render(result.posts, result.repository);
      try { localStorage.setItem(`misidemp-news:${backend}`, JSON.stringify(result)); } catch { /* storage full */ }
      status.textContent = `GitHub · ${result.repository} · Updated.`;
    } catch (error) {
      if (getBackend() === backend) {
        status.textContent = `Could not load updates. ${error?.message || String(error || "Unknown error.")}`;
        errorBox.textContent = status.textContent; errorBox.hidden = false;
      }
    } finally {
      inFlight = false; refresh.disabled = false;
      if (getBackend() !== backend) void load();
    }
  }
  refresh.addEventListener("click", () => { openFeed(); void load(); });
  feed.addEventListener("click", e => {
    const a = e.target.closest("a[data-external]");
    if (!a) return;
    e.preventDefault();
    const url = safeUrl(a.dataset.external, "https://github.com/");
    if (!url) return;
    if (native) void call("open_update_link", { url }).catch(() => { status.textContent = "Could not open link."; });
    else window.open(url, "_blank", "noopener,noreferrer");
  });
  const timer = setInterval(() => { if (!document.hidden) void load(); }, 300000);
  return { load, dispose() { clearInterval(timer); } };
}
