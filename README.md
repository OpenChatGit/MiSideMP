# MiSideMP Platform

The Tauri 2 launcher uses Vite for its interface and Rust for local operations. The separate Rust service provides the server list and WebSocket relay. The game mod runs with BepInEx on Windows.

The interface includes a sidebar and custom title bar. The title bar supports dragging, double-clicking to maximize, and window controls for minimizing, maximizing, and closing. The sidebar's Play button launches MiSide in singleplayer without creating a multiplayer session.

## Steam P2P

Steam P2P is planned for a later stage. The launcher and mod should receive the same Steam lobby ID when joining. The mod should open the Steam connection in-game and set the connection status after a successful handshake. LAN and the existing WebSocket relay are currently available.

## Home News

The hosting service defaults to `OpenChatGit/MiSideMP`. Set `MISIDEMP_NEWS_REPO=owner/repository` to use another repository. Home loads published releases and the repository name through `/v1/news`. The launcher checks on startup and every five minutes. The refresh icon triggers an immediate check. Previously loaded text remains available when the connection fails.

The default repository is public. If the hosting service is unavailable, the launcher fetches public releases directly from GitHub. For a private repository, set `MISIDEMP_GITHUB_TOKEN` on the hosting service to a repository-scoped GitHub token with **Contents** read access. Keep the token in the server environment. It is never sent to the launcher. The news endpoints expose published release notes and referenced images to clients that can reach the service.

The release name supplies the title, the publication time supplies the date, and the release notes supply the body. Drafts and prereleases are filtered out. The launcher requests the 20 most recent releases.

GitHub-Flavored Markdown supports headings, lists, tables, checklists, code blocks, and images. Images can use HTTPS or a repository-relative path at the release tag, such as `![Image](assets/update.png)`. The image must exist at that tag. Relative images can be loaded through the service for private repositories. The first standalone image becomes the post banner.

```markdown
## New Features

![Image](assets/update.png)

- Improved server browser
- Fixed connection issues
```

## Development

Run `npm install` once in `launcher`. Then run `npm run dev:desktop` for the desktop app. Tauri starts Vite automatically. CSS and JavaScript changes use hot module replacement. Rust changes trigger a native rebuild.

Run `npm run dev` for the browser preview at `http://127.0.0.1:1420`. Native actions are simulated outside Tauri. The hosting service can be started separately with Cargo, as described below.

Tauri requires Rust and the platform prerequisites. Windows uses WebView2. Linux requires the Tauri system libraries, and macOS requires the Xcode Command Line Tools.

## Hosting

Run `cargo run -p misidemp-service` from the platform directory to start the service on `127.0.0.1:8080`. Set `MISIDEMP_BIND` to change the bind address. Build a container with `docker build -f service/Dockerfile -t misidemp-service .`.

For remote connections, place an HTTPS reverse proxy with WebSocket support in front of the service and enter its HTTPS address in the launcher. The service manages two players per room. The game world runs on the players' computers, and the service relays their data.

The service is a development prototype. Before public operation, configure rate limits, abuse protection, monitoring, and TLS at the proxy. Rooms are stored in memory and disappear on restart.

## Builds and Tests

Run `npm run tauri -- build` in `launcher` to build platform packages. For a standalone Windows executable, run `npm run tauri -- build --no-bundle`.

The network test is in `../MultiplayerTests`. With the service running, set `MISIDEMP_TEST_BACKEND=http://127.0.0.1:8080`, then run `dotnet run --project ../MultiplayerTests/MultiplayerTests.csproj -c Release`.
