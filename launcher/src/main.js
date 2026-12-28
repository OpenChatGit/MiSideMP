import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { installIcons } from "./icons.js";
import { createUpdates } from "./updates.js";
import "./style.css";

const controller = new AbortController();
const $ = id => document.getElementById(id);
installIcons($("iconLibrary"));
const on = (el, event, fn) => el.addEventListener(event, fn, { signal: controller.signal });
const native = Boolean(window.__TAURI_INTERNALS__);
const appWindow = native ? getCurrentWindow() : null;
const defaults = { gamePath: "", backend: "http://127.0.0.1:8080", devMode: false, serverName: "MiSideMP Server", scanPort: 27846 };
let saved;
try { saved = JSON.parse(localStorage.getItem("misidemp-settings") || "{}"); } catch { saved = {}; }
const settings = { ...defaults, ...saved };
let selected = null;
let currentTab = "home";
let busy = false;
let previewService = false;
const previewRooms = [{ id: "00000000-0000-4000-8000-000000000001", name: "Development Server", protocol: 5, full: false }];
async function call(command, args = {}) {
  if (native) return invoke(command, args);
  switch (command) {
    case "default_game_path": return "";
    case "scan_lan": return [];
    case "list_rooms": return previewRooms;
    case "backend_health": return { service: "MiSideMP", protocol: 5, preview: true };
    case "start_local_service": previewService = true; return "Preview: local service simulated.";
    case "stop_local_service": previewService = false; return null;
    case "read_game_log": return "UI preview. No game log available.";
    case "launch_game": return "UI preview. Game launch simulated.";
    default: throw Error("Unknown command.");
  }
}
let notificationTimer;
function status(message, notify = true) {
  $("status").textContent = String(message);
  if (!notify) return;
  const notification = $("notification");
  notification.textContent = String(message); notification.hidden = false;
  clearTimeout(notificationTimer);
  notificationTimer = setTimeout(() => { notification.hidden = true; }, 4000);
}
function log(message) {
  $("console").textContent = "[" + new Date().toLocaleTimeString() + "] " + message + "\n" + $("console").textContent.slice(0, 40000);
}
function persist() {
  for (const id of ["gamePath", "backend", "serverName", "scanPort"]) settings[id] = $(id).value;
  delete settings.updatesRepo;
  settings.devMode = $("devMode").checked;
  localStorage.setItem("misidemp-settings", JSON.stringify(settings));
}
function tab(name) {
  if (name === "dev" && !$("devMode").checked) name = "settings";
  currentTab = name;
  document.querySelectorAll(".page").forEach(el => { el.hidden = el.id !== name; });
  document.querySelectorAll(".tab").forEach(el => {
    const active = el.dataset.tab === name;
    el.classList.toggle("active", active);
    if (active) el.setAttribute("aria-current", "page");
    else el.removeAttribute("aria-current");
  });
}
async function syncWindowState() {
  if (!appWindow) return;
  const maximized = await appWindow.isMaximized();
  $("maxIcon").setAttribute("href", maximized ? "#i-restore" : "#i-max");
  $("winMax").setAttribute("aria-label", maximized ? "Restore" : "Maximize");
  $("winMax").title = maximized ? "Restore" : "Maximize";
}
if (appWindow) {
  on($("titleDrag"), "mousedown", e => {
    if (e.button !== 0) return;
    guarded(async () => {
      if (e.detail === 2) { await appWindow.toggleMaximize(); await syncWindowState(); }
      else if (e.detail === 1) await appWindow.startDragging();
    });
  });
  on($("winMin"), "click", () => guarded(() => appWindow.minimize()));
  on($("winMax"), "click", () => guarded(async () => { await appWindow.toggleMaximize(); await syncWindowState(); }));
  on($("winClose"), "click", () => guarded(() => appWindow.close()));
  on(window, "resize", () => guarded(syncWindowState));
  guarded(syncWindowState);
} else {
  for (const id of ["winMin", "winMax", "winClose"]) $(id).disabled = true;
}
function devToggle() {
  $("devTab").hidden = !$("devMode").checked;
  if (!$("devMode").checked && currentTab === "dev") tab("settings");
  persist();
}
function port(id) {
  const value = Number($(id).value);
  if (!Number.isInteger(value) || value < 1024 || value > 65534) throw Error("Port must be between 1024 and 65534.");
  return value;
}
function render(servers) {
  selected = null;
  $("joinSelected").disabled = true;
  $("selection").textContent = "No server selected";
  const rows = $("rows"); rows.replaceChildren();
  if (!servers.length) {
    const p = document.createElement("p"); p.className = "empty"; p.textContent = "No servers found."; rows.append(p); return;
  }
  for (const server of servers) {
    const button = document.createElement("button"); button.className = "server-row";
    for (const text of [server.name, server.protocol !== 5 ? "Incompatible" : server.full ? "Full" : "Available", server.endpoint]) {
      const span = document.createElement("span"); span.textContent = text; button.append(span);
    }
    on(button, "click", () => {
      rows.querySelectorAll(".server-row").forEach(el => el.classList.remove("selected"));
      button.classList.add("selected"); selected = server;
      $("joinSelected").disabled = server.full || server.protocol !== 5;
      $("selection").textContent = server.name;
    });
    rows.append(button);
  }
}
async function guarded(fn) {
  try { await fn(); } catch (e) { status(e.message || e); log(String(e.message || e)); }
}
async function refresh() {
  if (busy) return;
  busy = true; $("refresh").disabled = true; status("Searching for servers …");
  try {
    if ($("source").value === "lan") {
      const found = await call("scan_lan", { port: port("scanPort") });
      render(found.map(s => ({ name: s.info.Name, full: s.info.Full, protocol: s.info.Protocol,
        endpoint: s.address + ":" + s.info.Port, address: s.address, port: s.info.Port, mode: "join" })));
    } else {
      const found = await call("list_rooms", { backend: $("backend").value });
      render(found.map(s => ({ ...s, endpoint: s.id.slice(0, 8), roomId: s.id, mode: "relay-join" })));
    }
    status("Server list refreshed.");
  } finally { busy = false; $("refresh").disabled = false; }
}
async function launch(mode, extra = {}) {
  persist(); status("Launching game …");
  const options = { mode, gamePath: $("gamePath").value, address: $("address").value,
    port: port("directPort"), name: $("serverName").value, backend: $("backend").value, roomId: "", ...extra };
  status(await call("launch_game", { options }));
}
async function health() {
  const result = await call("backend_health", { backend: $("backend").value });
  status("Backend reachable."); log(JSON.stringify(result, null, 2));
}
for (const el of document.querySelectorAll(".tab")) on(el, "click", () => tab(el.dataset.tab));
for (const el of document.querySelectorAll("[data-go]")) on(el, "click", () => tab(el.dataset.go));
on($("devMode"), "change", devToggle);
on($("refresh"), "click", () => guarded(refresh));
on($("source"), "change", () => guarded(refresh));
on($("joinSelected"), "click", () => guarded(async () => {
  if (!selected) return;
  await launch(selected.mode, { address: selected.address || "", port: selected.port || 27846, roomId: selected.roomId || "" });
}));
on($("host"), "click", () => guarded(() => launch($("hostMode").value)));
on($("direct"), "click", () => guarded(() => launch("join")));
on($("solo"), "click", () => guarded(() => launch("solo")));
on($("save"), "click", () => { persist(); status("Settings saved."); void updates.load(); });
for (const id of ["health", "devHealth"]) on($(id), "click", () => guarded(health));
on($("logs"), "click", () => guarded(async () => { $("console").textContent = await call("read_game_log", { gamePath: $("gamePath").value }); status("Game log loaded."); }));
on($("startService"), "click", () => guarded(async () => {
  const p = port("servicePort"); const result = await call("start_local_service", { port: p });
  $("backend").value = "http://127.0.0.1:" + p; persist(); status(result); log(result);
}));
on($("stopService"), "click", () => guarded(async () => { await call("stop_local_service"); status("Local service stopped."); log("Service stopped."); }));
for (const id of ["gamePath", "backend", "serverName", "scanPort"]) $(id).value = settings[id];
const updates = createUpdates({ call, native, getBackend: () => settings.backend, openFeed: () => tab("home") });
void updates.load();
$("devMode").checked = settings.devMode;
$("devTab").hidden = !settings.devMode;
tab("home");
render([]);
if (!settings.gamePath) guarded(async () => { $("gamePath").value = await call("default_game_path"); persist(); });
if (!native) status("UI preview · Actions are simulated.", false);
if (import.meta.hot) {
  import.meta.hot.accept();
  import.meta.hot.dispose(() => { controller.abort(); updates.dispose(); clearTimeout(notificationTimer); });
}
