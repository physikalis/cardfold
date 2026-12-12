# Stand Android 11+ (gesichert am 11.12.2026)

Kopie der Android-Probe **vor** der Absenkung auf Android 9 (Wiko View 3 Pro, Helio P60, arm64).
Enthält: Kartenansicht mit Umdreh-Animation, Antippen kopiert Feld, Einstellungen (Darstellung,
Zwischenablage 10 s … nur „Vergessen“, Sperre sofort … nie, Bildschirm aus), Hilfe mit Vor-/Nachteilen,
feste Benachrichtigung „Vergessen“, Fingerabdruck, Abgleich, QR-Scan, Autofill.

## Was für Android 9 geändert wurde (alle Stellen tragen den Marker `ANDROID9`)

| Datei | Änderung |
|---|---|
| `app/build.gradle.kts` | `minSdk = 28` statt 30 |
| `AndroidManifest.xml` | `USE_FINGERPRINT` (maxSdkVersion 28) |
| `Bio.kt` | Schlüssel: unter API 30 `setUserAuthenticationValidityDurationSeconds(-1)` statt `setUserAuthenticationParameters`; Prompt ohne `setAllowedAuthenticators` |
| `MainActivity.kt` | `bioAvailable()`: API 29 `canAuthenticate()`, API 28 `FingerprintManager`; `insets()`: `systemWindowInsetTop/Bottom`; neue `sdkInt()` |
| `rust/src/lib.rs` | `sdk_int()`, Hilfe-Absatz „Android 9 oder älter“, `set_old_android` |
| `rust/ui/android.slint` | `old-android` und Hinweis unter „Kopierte Daten löschen nach“ |

Die Rust-Bibliothek war schon immer für API 28 gebaut (`build-rust.sh`: `aarch64-linux-android28-clang`).

## Rückbau auf modernes Android

1. `grep -rn ANDROID9 app rust/src rust/ui` – jede Fundstelle entfernen bzw. nur den Zweig `>= 30` behalten.
2. `minSdk = 30`, `USE_FINGERPRINT` aus dem Manifest.
3. Vergleich mit den Dateien in diesem Ordner (`kotlin/`, `rust/`, Manifest, Gradle); spätere Änderungen
   an anderen Stellen dabei nicht überschreiben – nur die ANDROID9-Stellen zurücknehmen.
4. Lint: `./gradlew --offline lintRelease` muss ohne `NewApi`-Fehler laufen.

## Nachtrag 11.12.2026 (Wiko-Test)
Beim Rückbau auf Android 11 zusätzlich zurückstellen bzw. vereinfachen:
- `testform/build.gradle.kts`: `minSdk = 28` wieder auf 30.
- `MainActivity.insets()`: der Zweig `SDK_INT < 30` (stableInset…) entfällt.
- `CardfoldAutofillService`: `focusedIn()` entfällt, nur noch `fillContexts.last().focusedId`.
Bleiben sollen (gelten für alle Versionen): `onBackPressed` → `moveTaskToBack`, die Einmal-Antwort in `Bio.prompt` und das verzögerte `ask()` in `Unlock`.
