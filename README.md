# Cardfold

**Wallet und Passwortmanager in Kartenoptik – offline, KeePass-kompatibel.**
Auf Spanisch heißt die App **Tarjetero**.

Cardfold bewahrt Zugangsdaten, Bank- und Kundenkarten, Ausweise, WLAN-Zugänge, Zwei-Faktor-Codes und Notizen in
einem verschlüsselten Tresor auf und zeigt sie als Karten, wie sie im Portemonnaie stecken.

- **Offline:** kein Konto, keine Cloud, keine Werbung, keine Tracker. Abgleich zwischen PC und Handy nur direkt im
  WLAN oder über das USB-Kabel, Ende-zu-Ende-verschlüsselt. Trennt ein WLAN die Geräte (Hotel, Schule), öffnet der PC ein eigenes.
- **Offenes Format:** Der Tresor ist eine KeePass-Datei (KDBX 4) und lässt sich mit KeePassXC, KeePass oder KeePassDX
  öffnen. Verweise, Platzhalter und Passkeys aus KeePass bleiben erhalten.
- **Ausfüllen:** Anmeldungen, Zwei-Faktor-Codes und Kartendaten in Apps und auf Webseiten, unter Windows und Linux über
  eine Browser-Erweiterung und Auto-Type, auf Android und iOS über das Ausfüllen des Systems und eine eigene Tastatur.
- **Plattformen:** Windows, Linux, Android (ab 9), iPhone und iPad sowie ein Leser im Browser (nur lesen, läuft
  vollständig lokal).
- **Sprachen:** Deutsch, Englisch, Spanisch, Französisch, Italienisch, Portugiesisch, Niederländisch, Polnisch,
  Japanisch und Koreanisch; weitere Sprachdateien lassen sich nachladen.

## Herunterladen

Alle Fassungen stehen unter [Releases](https://github.com/physikalis/cardfold/releases), jeweils mit Prüfsummen.

| System | Datei | Hinweis |
|---|---|---|
| Windows 10/11 | `Cardfold Setup ….exe` | für einen oder alle Benutzer oder portabel |
| Linux (64 Bit) | `….deb` oder `….tar.gz` | ab Ubuntu 22.04, Debian 12, Mint 21 |
| Android ab 9 | `….apk` | 64 Bit |
| iPhone, iPad | `….ipa` | unsigniert, zum Selbstsignieren, z. B. mit AltStore oder SideStore |
| Browser | [Leser](https://cardfold.physikalis.de) | öffnet den Tresor nur zum Lesen |

Unter Linux mit Wayland gibt es kein Auto-Type, weil Wayland das Eintippen in fremde Fenster nicht zulässt; die
Browser-Erweiterung funktioniert trotzdem. Windows Hello und das eigene WLAN des PCs gibt es nur unter Windows.

## Wappen für Pass und Ausweis

Fehlt für ein Land das Wappen oder willst du eine andere Fassung, erzeugst du es selbst in der
[Wappen-Werkstatt](https://physikalis.github.io/wappen-werkstatt/)
([Quelltext](https://github.com/physikalis/wappen-werkstatt)): Länder anhaken, einsammeln, als SVG speichern und in
Cardfold unter Einstellungen → Wappen importieren (Windows, Android und iOS). Staatswappen sind geschützte Hoheitszeichen.

## English

**Cardfold** is a wallet and password manager that shows logins, bank and loyalty cards, IDs, Wi-Fi networks and
two-factor codes as cards. It works offline, stores everything in a KeePass vault (KDBX 4) and syncs PC and phone only
directly over Wi-Fi or a USB cable, end-to-end encrypted. In Spanish the app is called **Tarjetero**.

Downloads for Windows, Linux (.deb, .tar.gz), Android (.apk) and iOS (unsigned .ipa for self-signing) are on the
[releases page](https://github.com/physikalis/cardfold/releases), each with checksums. The browser extension fills
logins, two-factor codes and card details. The interface is available in ten languages.

If a coat of arms is missing in the passport view, create it in the
[coat of arms workshop](https://physikalis.github.io/wappen-werkstatt/) and import the file in the settings.

## Aufbau

| Ordner | Inhalt |
|---|---|
| `src`, `ui` | Programm für Windows und Linux (Rust, Slint) |
| `android` | Android-App: Rust-Kern (`android/rust`), Kotlin-Hülle (`android/app`) |
| `ios` | iOS-App: Hülle um denselben Rust-Kern, Tastatur, Safari-Erweiterung, Widget |
| `browser` | Browser-Erweiterung für Firefox und Chromium |
| `linux` | Startmenüeintrag und Paketbau |
| `web` | Leser im Browser (WebAssembly) |
| `data/l10n` | Sprachdateien (ARB) |
| `fastlane` | Store-Texte und Bildschirmfotos für F-Droid |

## Bauen

- **Windows:** `cargo build --release` (Rust stable, Edition 2024). Installer: `installer/bauen.ps1` (Inno Setup).
- **Linux:** `libfontconfig1-dev` und `libxkbcommon-dev` installieren, `cargo build --release`, dann
  `bash linux/packen.sh target/release pakete`.
- **Android:** NDK 28.2.13676358 und Rust-Ziel `aarch64-linux-android`, dann
  `android/build-rust-linux.sh` und `./gradlew assembleRelease` im Ordner `android`.
- **Leser:** `python web/bauen.py`.

**Updates unter Windows:** Cardfold sucht neue Setups in dem Ordner, aus dem das Setup gestartet wurde (oder in einem
selbst gewählten), und geht dafür nicht ins Internet. Neben dem Setup muss eine gültige minisign-Unterschrift liegen;
eigene Fassungen tragen ihren Schlüssel in `src/update.rs` ein und unterschreiben mit `examples/setup_signieren.rs`.

## Lizenz

GPL-3.0-or-later, siehe [`LICENSE`](LICENSE) und [`HINWEIS-LIZENZ.md`](HINWEIS-LIZENZ.md). Logos von Banken und
Kartennetzen sind nicht Teil des Repositorys; öffentliche Fassungen enthalten nur freie Logos aus `data/logos-frei`.

Die Namen Cardfold und Tarjetero und das Symbol sind von der GPL ausgenommen (Abschnitt 7 e): Geänderte Fassungen
brauchen einen eigenen Namen. Beiträge sind willkommen, Bedingungen in [`CONTRIBUTING.md`](CONTRIBUTING.md).

*The names Cardfold and Tarjetero and the icon are excluded from the GPL (section 7 e): modified versions need their
own name. Contributions are welcome, see [`CONTRIBUTING.md`](CONTRIBUTING.md).*
