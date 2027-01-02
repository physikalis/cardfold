//! Linux: Leerlauf und Bildschirmsperre für die automatische Sperre. Ein eigener Faden fragt alle zwei Sekunden über
//! D-Bus nach; die Oberfläche liest nur die Merkwerte. Kennt der Desktop keinen Leerlauf, zählt die Zeit seit der
//! letzten Bedienung von Cardfold selbst: Dann sperrt es eher zu früh als nie.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use zbus::blocking::Connection;

const UNBEKANNT: u64 = u64::MAX;
static LEERLAUF: AtomicU64 = AtomicU64::new(UNBEKANNT);
static GESPERRT: AtomicBool = AtomicBool::new(false);
static INFOBEREICH: AtomicBool = AtomicBool::new(false);
static BEDIENT: Mutex<Option<Instant>> = Mutex::new(None);

/// Cardfold wurde bedient (jeder Rückruf der Oberfläche).
pub fn bedient() { *BEDIENT.lock().unwrap() = Some(Instant::now()); }

pub fn leerlauf() -> u64 {
    starten();
    match LEERLAUF.load(Ordering::Relaxed) {
        UNBEKANNT => BEDIENT.lock().unwrap().get_or_insert_with(Instant::now).elapsed().as_secs(),
        s => s,
    }
}

pub fn gesperrt() -> bool { starten(); GESPERRT.load(Ordering::Relaxed) }

/// Zeigt die Arbeitsumgebung Symbole im Infobereich an? (GNOME nur mit einer Erweiterung)
#[cfg_attr(test, allow(dead_code))]
pub fn infobereich() -> bool { starten(); INFOBEREICH.load(Ordering::Relaxed) }

fn starten() {
    static LAEUFT: OnceLock<()> = OnceLock::new();
    LAEUFT.get_or_init(|| { std::thread::spawn(|| {
        let (sitzung, system) = (Connection::session().ok(), Connection::system().ok());
        loop {
            LEERLAUF.store(sitzung.as_ref().and_then(gnome_leerlauf).unwrap_or(UNBEKANNT), Ordering::Relaxed);
            let zu = sitzung.as_ref().is_some_and(|c| schoner(c, "org.freedesktop.ScreenSaver", "/org/freedesktop/ScreenSaver") || schoner(c, "org.gnome.ScreenSaver", "/org/gnome/ScreenSaver"))
                || system.as_ref().is_some_and(anmeldung_gesperrt);
            GESPERRT.store(zu, Ordering::Relaxed);
            INFOBEREICH.store(sitzung.as_ref().is_some_and(symbole), Ordering::Relaxed);
            std::thread::sleep(Duration::from_secs(2));
        }
    }); });
}

/// Sekunden ohne Maus und Tastatur (GNOME und verwandte Oberflächen).
fn gnome_leerlauf(c: &Connection) -> Option<u64> {
    let r = c.call_method(Some("org.gnome.Mutter.IdleMonitor"), "/org/gnome/Mutter/IdleMonitor/Core", Some("org.gnome.Mutter.IdleMonitor"), "GetIdletime", &()).ok()?;
    r.body().deserialize::<u64>().ok().map(|ms| ms / 1000)
}

fn schoner(c: &Connection, dienst: &str, pfad: &str) -> bool {
    c.call_method(Some(dienst), pfad, Some(dienst), "GetActive", &()).is_ok_and(|r| r.body().deserialize::<bool>().unwrap_or(false))
}

fn symbole(c: &Connection) -> bool {
    c.call_method(Some("org.kde.StatusNotifierWatcher"), "/StatusNotifierWatcher", Some("org.freedesktop.DBus.Properties"), "Get", &("org.kde.StatusNotifierWatcher", "IsStatusNotifierHostRegistered"))
        .is_ok_and(|r| r.body().deserialize::<zbus::zvariant::OwnedValue>().is_ok_and(|v| bool::try_from(v).unwrap_or(false)))
}

fn anmeldung_gesperrt(c: &Connection) -> bool {
    c.call_method(Some("org.freedesktop.login1"), "/org/freedesktop/login1/session/auto", Some("org.freedesktop.DBus.Properties"), "Get", &("org.freedesktop.login1.Session", "LockedHint"))
        .is_ok_and(|r| r.body().deserialize::<zbus::zvariant::OwnedValue>().is_ok_and(|v| bool::try_from(v).unwrap_or(false)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ohne Desktop (Bauserver) gilt die eigene Bedienung, und nichts bleibt hängen.
    #[test]
    fn ohne_desktop() {
        bedient();
        assert!(leerlauf() < 2 && !gesperrt() && !infobereich());
    }
}
