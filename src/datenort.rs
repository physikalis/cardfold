//! Wo Cardfold seine Daten ablegt (Hauptprogramm und `cardfold-browser.exe`).
//! Liegt `cardfold.ini` neben der exe, bleibt alles im Ordner `Daten` daneben (portabel bzw.
//! „AppData nicht verwenden“), sonst im Benutzerprofil.
#![allow(dead_code)]

use std::path::PathBuf;

/// Vom Installer neben die exe gelegt; das bloße Vorhandensein schaltet um.
pub const INI: &str = "cardfold.ini";

/// Ordner `Daten` neben der exe, falls dort `cardfold.ini` liegt.
pub fn portable_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    dir.join(INI).is_file().then(|| dir.join("Daten"))
}

/// `%APPDATA%\Cardfold` (außerhalb von Windows `~/.config/Cardfold`).
pub fn profile_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Cardfold")
}

/// Einstellungen, Hello-Datei und Browser-Anschluss.
pub fn config_dir() -> PathBuf { portable_dir().unwrap_or_else(profile_dir) }

/// Zwischenspeicher (ausgepackte Logos): `%LOCALAPPDATA%\Cardfold` (Linux `~/.cache/Cardfold`) bzw. der Datenordner.
pub fn cache_dir() -> PathBuf {
    portable_dir().unwrap_or_else(|| {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
            .or_else(|| std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from))
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
            .unwrap_or_else(std::env::temp_dir).join("Cardfold")
    })
}
