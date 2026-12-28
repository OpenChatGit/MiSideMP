import ServerStack01 from "@hugeicons/core-free-icons/ServerStack01Icon";
import Home from "@hugeicons/core-free-icons/Home01Icon";
import Play from "@hugeicons/core-free-icons/PlayIcon";
import Settings from "@hugeicons/core-free-icons/Settings02Icon";
import Code from "@hugeicons/core-free-icons/CodeIcon";
import Minus from "@hugeicons/core-free-icons/MinusSignIcon";
import Square from "@hugeicons/core-free-icons/SquareIcon";
import Copy from "@hugeicons/core-free-icons/Copy01Icon";
import Cancel from "@hugeicons/core-free-icons/Cancel01Icon";
import Refresh from "@hugeicons/core-free-icons/RefreshIcon";
import Login from "@hugeicons/core-free-icons/LoginIcon";
import Server from "@hugeicons/core-free-icons/ServerIcon";
import Link from "@hugeicons/core-free-icons/Link01Icon";
import PlayCircle from "@hugeicons/core-free-icons/PlayCircleIcon";
import Save from "@hugeicons/core-free-icons/SaveIcon";
import Activity from "@hugeicons/core-free-icons/Activity01Icon";
import Stop from "@hugeicons/core-free-icons/StopIcon";
import File from "@hugeicons/core-free-icons/File01Icon";

const icons = {
  home: Home, servers: ServerStack01, play: Play, settings: Settings, code: Code,
  min: Minus, max: Square, restore: Copy, close: Cancel, refresh: Refresh,
  login: Login, server: Server, link: Link, "play-circle": PlayCircle,
  save: Save, activity: Activity, stop: Stop, file: File,
};
const ns = "http://www.w3.org/2000/svg";
const attributes = {
  strokeWidth: "stroke-width", strokeLinecap: "stroke-linecap", strokeLinejoin: "stroke-linejoin",
  fillRule: "fill-rule", clipRule: "clip-rule",
};

export function installIcons(library) {
  library.replaceChildren();
  for (const [name, nodes] of Object.entries(icons)) {
    const symbol = document.createElementNS(ns, "symbol");
    symbol.id = "i-" + name;
    symbol.setAttribute("viewBox", "0 0 24 24");
    for (const [tag, props] of nodes) {
      if (!["path", "circle", "ellipse", "rect", "line", "polyline", "polygon"].includes(tag)) continue;
      const element = document.createElementNS(ns, tag);
      for (const [key, value] of Object.entries(props)) {
        if (key !== "key") element.setAttribute(attributes[key] || key, String(value));
      }
      symbol.append(element);
    }
    library.append(symbol);
  }
  for (const button of document.querySelectorAll("button[data-icon]")) {
    button.querySelector(".button-icon")?.remove();
    const svg = document.createElementNS(ns, "svg");
    svg.classList.add("button-icon");
    svg.setAttribute("aria-hidden", "true");
    const use = document.createElementNS(ns, "use");
    use.setAttribute("href", "#i-" + button.dataset.icon);
    svg.append(use);
    button.prepend(svg);
  }
}
