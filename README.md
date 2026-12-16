<p align="center"><img src="branding/snapr-schriftzug-hell.png" alt="Snapr" width="320"></p>

# Snapr

**[Webseite & Download](https://molulrr.github.io/snapr/)** · **[Neueste Version](https://github.com/Molulrr/snapr/releases/latest)**

Schlanke, moderne Screenshot-App für Windows. Rust-Kern mit **Tauri 2**, Oberfläche in **Vanilla JS/HTML/CSS** – kein Node, kein Framework, kein Build-Schritt fürs Frontend.

## Funktionen (Version 1.1)

**Aufnahme**
- **Hotkeys:** `Druck` = Bereich · `Strg+Druck` = ganzer Monitor · `Shift+Druck` = letzten Bereich wiederholen (alle frei belegbar)
- **Win+Shift+S** öffnet Snapr direkt, ohne Rückfrage von Windows (abschaltbar unter Einstellungen › Tastenkürzel)
- **Immer kopiert und gespeichert:** jede Aufnahme liegt in der Zwischenablage und als Datei in `Bilder\Snapr` (Ordner änderbar)
- **Overlay** über alle Monitore, Bildschirm wird eingefroren, gemischte Skalierung pro Monitor
- **Fenster-Erkennung:** pixelgenaue Fensterränder über die Windows-API, auch kleine Fenster und Dialoge. Das Fenster unter dem Mauszeiger ist sofort markiert, ein Klick nimmt es auf. Mausrad oder Tab wechselt zwischen Bereichen im Fenster, dem Fenster und dem ganzen Bildschirm. Wird nichts erkannt, nimmt ein Klick den ganzen Bildschirm auf
- **Aktives Fenster** per Alt+Druck, ohne Auswahl
- **Lupe** mit Pixel-Raster, Koordinaten und Farbwert · `C` kopiert die Farbe als HEX, `Shift+C` als RGB
- **Pixelgenau:** Pfeiltasten verschieben, `Shift`+Pfeil ändert die Größe, `Alt` = 10 px
- **Selbstauslöser** 3 / 5 / 10 s (Tray-Menü)
- **Scroll-Aufnahme:** Bereich wählen → Scroll-Button. Snapr scrollt selbst und setzt die Bilder zusammen. Maus bewegen = Stopp.

**Bearbeiten**
- **Annotation direkt in der Auswahl:** Rechteck, Ellipse, Pfeil, Linie, Stift, Textmarker, Text, Verpixeln, Nummern · 8 Farben · 3 Stärken · Undo/Redo · `Shift` = Quadrat/45°
- **Sensible Daten schwärzen** (`X`): erkennt E-Mails, IBANs, Telefonnummern, IP-Adressen, Kartennummern und API-Schlüssel per Texterkennung und verpixelt sie
- **Editor-Fenster:** alle Werkzeuge plus **Zuschneiden**, **Rahmen & Hintergrund** (10 Verläufe/Farben, Abstand, Ecken, Schatten), Zoom
- **Texterkennung (OCR)** mit der eingebauten Windows-Texterkennung – offline: `O` im Overlay oder Editor kopiert den Text

**Ausgabe**
- Kopieren, Speichern (**PNG, JPG, WebP**), „Speichern unter …“, Anpinnen, im Editor öffnen
- **Quick-Access-Karte** unten rechts: Kopieren, Speichern, Bearbeiten, Anpinnen, Im Ordner zeigen
- **Pins:** Screenshot schwebt über allem · Ziehen = verschieben · Mausrad = Zoom · `Strg`+Mausrad = Transparenz · `E` = bearbeiten · Doppelklick/`Esc` = schließen

**Organisieren & Automatisieren**
- **Verlauf** mit Vorschaubildern, Favoriten und **Volltextsuche im Bildinhalt** (Text wird im Hintergrund erkannt)
- **Workflows:** eigene Hotkeys mit festem Ablauf (Bereich/Bildschirm/letzter Bereich → kopieren, speichern, anpinnen, Editor, Text erkennen). Vorinstalliert: `Strg+Shift+Druck` = Text erkennen
- **Tray-App:** Linksklick = Aufnahme, Rechtsklick = Menü · Autostart · Hell/Dunkel/System

## Starten (Entwicklung)

Einmalig installieren:

1. [Rust](https://rustup.rs) (stable)
2. Visual Studio **C++ Build Tools** („Desktopentwicklung mit C++“)
3. WebView2 ist in Windows 11 schon dabei
4. Tauri-CLI: `cargo install tauri-cli --version "^2" --locked`

Dann im Projektordner:

```powershell
cargo tauri dev
```

Der erste Build lädt alle Crates und dauert ein paar Minuten, danach geht es schnell. Beim ersten Start öffnen sich die Einstellungen, danach lebt Snapr im Tray.

## Installer bauen

**Am einfachsten:** Doppelklick auf `Installer-bauen.bat`. Das Skript prüft Rust, die C++ Build Tools und die Tauri-CLI, installiert Fehlendes auf Nachfrage per `winget` und baut den Installer. Fertig liegt er in `dist\Snapr_1.1.0_x64-setup.exe`, der Explorer öffnet sich mit der Datei.

Von Hand geht es mit:

```powershell
cargo tauri build --bundles nsis
```

**Ohne lokale Einrichtung:** Projekt auf GitHub hochladen, dann *Actions › Installer bauen › Run workflow*. Nach etwa 10 Minuten liegt der Installer unter *Artifacts*. Ein Git-Tag wie `v1.0.0` veröffentlicht ihn zusätzlich als Release.

**Der Installer**
- deutsch, mit Snapr-Kopfgrafik und -Seitenleiste
- installiert nur für den aktuellen Benutzer, ohne Admin-Rechte, Startmenü-Eintrag „Snapr“
- lädt WebView2 bei Bedarf automatisch nach (unter Windows 11 schon vorhanden)
- Deinstallation entfernt auch Win+Shift+S-Übernahme und Autostart; auf Wunsch auch den Verlauf
- nicht signiert: SmartScreen zeigt beim ersten Start „Weitere Informationen › Trotzdem ausführen“

## Logo

Alle Dateien liegen in `branding/`: `snapr-logo.svg` (Hauptlogo), `snapr-logo-klein.svg` (für 16–24 px), `snapr-zeichen-weiss.svg` (nur das Zeichen für farbige Flächen), Schriftzug hell/dunkel sowie PNGs in 512 und 1024 px. Die App-Icons in `src-tauri/icons/` sind daraus erzeugt; `icon.ico` enthält jede Größe von 16 bis 256 px als eigenes, scharfes Bild.

## Win+Shift+S

Ab Version 1.1 fängt Snapr Win+Shift+S selbst ab (ein Tastatur-Hook wie bei PowerToys). Windows fragt dabei nicht nach einer App, und das Startmenü bleibt zu. Der Schalter liegt unter Einstellungen › Tastenkürzel.

Einschränkung: Solange ein Programm mit Administratorrechten im Vordergrund ist, sieht Snapr die Tasten nicht, dann öffnet Windows sein eigenes Werkzeug. Für diesen Fall gibt es weiterhin den Weg über die Windows-Standard-Apps:

1. Einstellungen › Tastenkürzel › *Andere Methode* › **Eintragen**
2. Windows öffnet „Standard-Apps“ → bei **MS-SCREENCLIP** „Snapr“ wählen.
3. Zurück geht es mit **Zurück zum Snipping Tool**.

Hinweis: Im Entwicklungsmodus zeigt der Eintrag auf `target/debug/snapr.exe`. Nach der Installation den Knopf einmal erneut drücken, damit die installierte Version eingetragen wird. Falls Windows Snapr in der Liste nicht anbietet, hilft `installer/screenclip-alle-benutzer.reg` (Pfad anpassen, braucht Admin-Rechte).

Damit die **Druck-Taste** bei Snapr ankommt, in Windows unter *Barrierefreiheit › Tastatur* „Druck-Taste zum Öffnen der Bildschirmaufnahme verwenden“ ausschalten (Link in den Einstellungen).

## Aufbau

```
snapr/
├─ src-tauri/                  Rust-Kern
│  ├─ src/main.rs              Start, Plugins, Befehle, Startparameter
│  ├─ src/state.rs             Gemeinsamer Zustand (Frames, Screenshots, Pins)
│  ├─ src/capture.rs           Monitore einfrieren (xcap), Fenster zuordnen
│  ├─ src/win32.rs             Fenster per Windows-API, Win+Shift+S-Hook
│  ├─ src/overlay.rs           Overlay-Fenster pro Monitor, Aufnahme-Ablauf
│  ├─ src/output.rs            Zwischenablage, PNG/JPG/WebP, Workflows ausführen, Quick-Access-Karte
│  ├─ src/ocr.rs               Texterkennung (Windows.Media.Ocr)
│  ├─ src/scroll.rs            Scroll-Aufnahme: automatisch scrollen und zusammensetzen
│  ├─ src/editor.rs            Editor-Fenster und Export
│  ├─ src/history.rs           Verlauf mit Vorschau, Favoriten und Suche
│  ├─ src/pins.rs              Schwebende Pins
│  ├─ src/hotkeys.rs           Globale Tastenkürzel und Workflows
│  ├─ src/screenclip.rs        Win+Shift+S (ms-screenclip) übernehmen
│  ├─ src/settings.rs          Einstellungen laden/speichern/anwenden
│  └─ src/tray.rs              Tray-Icon, Menü, Einstellungsfenster
├─ src/                        Oberfläche (Vanilla JS, ES-Module)
│  ├─ overlay.*                Auswahl, Lupe, Werkzeugleiste
│  ├─ editor.*                 Editor mit Zuschneiden und Rahmen
│  ├─ history.*                Verlauf
│  ├─ quick.*                  Vorschau-Karte
│  ├─ pin.*                    Pin-Fenster
│  ├─ settings.*               Einstellungen
│  └─ shared/
│     ├─ tokens.css            Farben, Radien, Schrift (Hell/Dunkel)
│     ├─ annotate.js           Annotation-Engine (Formen als Daten) + Erkennung sensibler Daten
│     ├─ icons.js              Linien-Icons
│     └─ tauri.js              Einzige Schnittstelle zum Rust-Kern
├─ src-tauri/windows/          Installer-Grafiken und Hooks (Aufräumen bei Deinstallation)
├─ branding/                   Logo, Schriftzug, Installer-Grafiken
├─ build-installer.ps1         Installer bauen (Doppelklick: Installer-bauen.bat)
├─ .github/workflows/          Installer in der Cloud bauen
└─ installer/                  Optionaler Registry-Eintrag für alle Benutzer
```

**Ablauf einer Aufnahme:** Hotkey → Rust friert alle Monitore ein → vorgeladene Overlay-Fenster werden positioniert → die UI holt den Frame als Binärdaten (kein Base64) und meldet „bereit“ → Fenster erscheint. Nach Enter schickt die UI den fertigen Ausschnitt (RGBA) zurück, Rust kopiert/speichert und zeigt die Vorschau-Karte. Die Frames werden danach sofort freigegeben.

## Gut zu wissen

- **Texterkennung** nutzt die Sprachpakete von Windows (Einstellungen › Zeit und Sprache). Deutsch und Englisch sind meist schon da.
- **Scroll-Aufnahme** funktioniert am besten in Browsern, Chats und Code-Editoren. Feste Kopfzeilen werden erkannt; feste Fußzeilen können doppelt erscheinen. Maximal 30 000 px Höhe.
- **Verlauf** liegt unter `%APPDATA%\dev.mo.snapr\history` und ist unabhängig vom Speicherordner.
- Eine Auswahl über zwei Monitore hinweg ist nicht möglich (je Monitor ein Overlay).
- Geschützte Inhalte (DRM-Videos) erscheinen schwarz – Windows-Grenze.
- Win+Shift+**R** (Bildschirmvideo) läuft möglicherweise über dasselbe Protokoll und landet nach der Übernahme dann ebenfalls bei Snapr (noch nicht geprüft).
