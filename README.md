# MiSideMP Platform

Der Tauri-2-Launcher verwendet Vite für die Oberfläche und Rust für lokale Funktionen. Der separate Rust-Dienst stellt Serverliste und WebSocket-Relay bereit. Die Spielmod läuft weiterhin mit BepInEx auf Windows.

Die Oberfläche verwendet eine Sidebar und eine eigene Titelleiste. Die Titelleiste unterstützt Ziehen und Doppelklick zum Maximieren sowie die Fensterknöpfe zum Minimieren, Maximieren und Schließen.

## Steam-P2P

Steam-P2P ist für einen späteren Schritt vorgesehen. Launcher und Mod sollen beim Beitritt dieselbe Steam-Lobby-ID erhalten. Die Mod soll die Steam-Verbindung im Spiel öffnen und erst nach erfolgreichem Handshake den Verbindungsstatus setzen. Derzeit funktionieren LAN und das bestehende WebSocket-Relay.

## Updates auf Home

Unter **Einstellungen** das öffentliche GitHub-Repository als `owner/repository` eintragen und speichern. Home lädt die veröffentlichten, stabilen GitHub-Releases als Beiträge. Der Launcher prüft beim Start und anschließend alle fünf Minuten auf neue Beiträge. Über „Aktualisieren“ lässt sich die Abfrage sofort auslösen. Zuletzt geladene Beiträge bleiben bei einem Verbindungsfehler verfügbar.

Der Titel stammt aus dem Release-Namen, das Datum aus dem Veröffentlichungszeitpunkt und der Inhalt aus den Release-Notizen. Entwürfe und Vorabversionen werden ausgefiltert. Die neuesten 20 Releases werden abgefragt.

GitHub-Flavored Markdown unterstützt Überschriften, Listen, Tabellen, Checklisten, Codeblöcke und Bilder. Bilder können per HTTPS oder relativ zum Repository am Release-Tag eingebunden werden, etwa `![Vorschau](assets/update.png)`. Das Bild muss am jeweiligen Tag vorhanden sein. GitHub-Release-Assets können über ihre vollständige HTTPS-Adresse eingebunden werden.

```markdown
## Neue Funktionen

![Vorschau](assets/update.png)

- Serverbrowser verbessert
- Fehler beim Verbinden behoben
```

## Entwicklung

Im Ordner `launcher` einmal `npm install` ausführen. Für die Desktop-App anschließend `npm run dev:desktop` starten. Tauri startet Vite automatisch. Änderungen an CSS und JavaScript werden per HMR übernommen. Änderungen an Rust lösen einen nativen Neubau aus.

Mit `npm run dev` läuft die UI-Vorschau unter `http://127.0.0.1:1420`. Ohne Tauri werden native Aktionen simuliert. Der Dev Mode im Launcher bietet den lokalen Hosting-Dienst, einen Health Check und den Zugriff auf das Spielprotokoll.

Für Tauri werden Rust und die jeweiligen Plattformvoraussetzungen benötigt. Windows verwendet WebView2. Linux benötigt die Tauri-Systembibliotheken und macOS die Xcode Command Line Tools.

## Hosting

Im Plattformordner startet `cargo run -p misidemp-service` den Dienst auf `127.0.0.1:8080`. Über `MISIDEMP_BIND` lässt sich die Bind-Adresse ändern. Ein Container kann mit `docker build -f service/Dockerfile -t misidemp-service .` gebaut werden.

Für entfernte Verbindungen einen HTTPS-Reverse-Proxy mit WebSocket-Unterstützung vor den Dienst setzen und seine HTTPS-Adresse im Launcher eintragen. Der Dienst verwaltet zwei Spieler je Raum. Die eigentliche Spielwelt läuft auf den Spielerrechnern. Der Dienst leitet die Daten über das Relay weiter.

Der Dienst ist ein Entwicklungsprototyp. Vor öffentlichem Betrieb sind insbesondere Rate-Limits, Missbrauchsschutz, Monitoring und TLS am Proxy einzurichten. Räume liegen im Arbeitsspeicher und gehen beim Neustart verloren.

## Builds und Tests

Mit `npm run tauri -- build` im Ordner `launcher` lassen sich plattformspezifische Pakete bauen. Die Windows-Einzeldatei lässt sich auch mit `npm run tauri -- build --no-bundle` erzeugen.

Der Netzwerktest liegt in `../MultiplayerTests`. Bei laufendem Dienst kann `MISIDEMP_TEST_BACKEND=http://127.0.0.1:8080` gesetzt werden. Anschließend `dotnet run --project ../MultiplayerTests/MultiplayerTests.csproj -c Release` ausführen.
