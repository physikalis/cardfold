//! `Cardfold.exe --aufraeumen`: ruft die Deinstallation auf, bevor sie die Programmdateien löscht.
//!
//! Entfernt nur, was Cardfold selbst angelegt hat: Browser-Anschluss (alter Zustand zurück),
//! Windows-Hello-Schlüssel, Einstellungen, ausgepackte Logos und liegengebliebene Notfallblätter.
//! Gelöscht wird ausschließlich nach bekannten Dateinamen, Ordner nur, wenn sie danach leer sind.
//! So bleiben Tresore, Schlüsseldateien und `Cardfold-Sicherungen` auch dann erhalten, wenn sie
//! im Datenordner liegen. **Neue Dateien im Datenordner hier nachtragen.**

use crate::datenort;
use std::fs;
use std::path::Path;

const DATEIEN: [&str; 11] = ["einstellungen.json", "hello.json", "browser.json", "cardfold-browser-chrome.json", "cardfold-browser-firefox.json", "cardfold-eigen-chrome.json", "cardfold-eigen-firefox.json",
    // nachgeladene Bankdaten samt Zwischendateien
    "bankdaten.paket", "bankdaten.paket.minisig", "bankdaten.neu", "bankdaten.paket.neu"];

pub fn run() {
    let data = datenort::config_dir();
    let _ = crate::browser_ui::unregister();
    if hello_key_is_ours(&data, &datenort::profile_dir()) { crate::hello::delete_key(); }
    remove_data(&data, &datenort::cache_dir());
    remove_sheets(&std::env::temp_dir());
}

/// Alle Cardfold-Fassungen eines Windows-Benutzers teilen sich den Hello-Schlüssel. Löschen nur, wenn
/// diese Installation ihn benutzt hat und (bei eigenem Datenordner) die Profil-Fassung ihn nicht braucht.
fn hello_key_is_ours(data: &Path, profile: &Path) -> bool {
    data.join("hello.json").is_file() && (data == profile || !profile.join("hello.json").is_file())
}

fn remove_data(data: &Path, cache: &Path) {
    // Ausgepackte Logos aller Versionen (nur die SVG-Dateien).
    for dir in entries(cache).filter(|p| p.is_dir() && name_of(p).starts_with("logos-")) {
        for f in entries(&dir).filter(|p| p.extension().is_some_and(|x| x == "svg")) { let _ = fs::remove_file(f); }
        let _ = fs::remove_dir(dir);
    }
    for name in DATEIEN { let _ = fs::remove_file(data.join(name)); }
    let backups = data.join("browser-vorher");
    for f in entries(&backups).filter(|p| p.extension().is_some_and(|x| x == "reg" || x == "fehlte" || x == "json")) { let _ = fs::remove_file(f); }
    for dir in [backups.as_path(), data, cache] { let _ = fs::remove_dir(dir); }
}

/// Das Notfallblatt liegt zum Drucken im Temp-Ordner.
fn remove_sheets(temp: &Path) {
    for f in entries(temp).filter(|p| name_of(p).starts_with("Cardfold Notfallblatt ") && name_of(p).ends_with(".html")) {
        let _ = fs::remove_file(f);
    }
}

fn entries(dir: &Path) -> impl Iterator<Item = std::path::PathBuf> {
    fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path())
}

fn name_of(p: &Path) -> String { p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() }

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cardfold-aufraeumen-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(p: PathBuf) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, "x").unwrap();
    }

    #[test]
    fn tresore_und_sicherungen_bleiben() {
        let root = tmp("behalten");
        let (data, cache) = (root.join("daten"), root.join("cache"));
        for f in DATEIEN { put(data.join(f)); }
        put(data.join("browser-vorher/0.reg"));
        put(data.join("Mein Tresor.kdbx"));
        put(data.join("Schlüssel.keyx"));
        put(data.join("Cardfold-Sicherungen/alt.kdbx"));
        put(cache.join("logos-0.1.0/dkb.svg"));
        remove_data(&data, &cache);
        let mut left: Vec<String> = entries(&data).map(|p| name_of(&p)).collect();
        left.sort();
        assert_eq!(left, ["Cardfold-Sicherungen", "Mein Tresor.kdbx", "Schlüssel.keyx"]);
        assert!(data.join("Cardfold-Sicherungen/alt.kdbx").is_file());
        assert!(!cache.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn ohne_fremde_dateien_bleibt_nichts() {
        // Portabel: Daten und Zwischenspeicher sind derselbe Ordner.
        let data = tmp("leer").join("Daten");
        for f in DATEIEN { put(data.join(f)); }
        put(data.join("logos-0.0.9/a.svg"));
        remove_data(&data, &data);
        assert!(!data.exists());
        fs::remove_dir_all(data.parent().unwrap()).unwrap();
    }

    #[test]
    fn hello_schluessel_nur_wenn_eigener() {
        let root = tmp("hello");
        let (own, profile) = (root.join("Daten"), root.join("Profil"));
        assert!(!hello_key_is_ours(&own, &profile), "nie benutzt");
        put(own.join("hello.json"));
        assert!(hello_key_is_ours(&own, &profile));
        put(profile.join("hello.json"));
        assert!(!hello_key_is_ours(&own, &profile), "die Profil-Fassung braucht ihn noch");
        assert!(hello_key_is_ours(&profile, &profile));
        fs::remove_dir_all(root).unwrap();
    }
}
