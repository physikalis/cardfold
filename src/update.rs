//! Update für den PC: Liegt im Update-Ordner ein neueres, gültig unterschriebenes Setup, bietet Cardfold es an.
//!
//! Cardfold geht dafür nicht ins Internet. Der Ordner ist der, aus dem das Setup zuletzt gestartet wurde (der
//! Installer schreibt ihn in `update-ordner.txt` neben die exe), oder ein selbst gewählter, z. B. in einer Cloud.
//! Neben jedem Setup liegt eine minisign-Unterschrift (`….exe.minisig`). Version und Build stehen im
//! unterschriebenen Kommentar, der Dateiname zählt nicht: Ein altes Setup lässt sich nicht als neues ausgeben.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Öffentliche Schlüssel für Setups. Bewusst andere als für die Datenpakete: Ein Setup führt Programmcode aus.
pub const SCHLUESSEL: &[&str] = &["RWRch/OwDqqQ2b24FtwePZ35drwJvUwfl+DoqgR0H7JcNXzIx/33wZiQ"];

/// Vom Installer geschrieben: Ordner, aus dem das Setup gestartet wurde.
pub const ORDNER_DATEI: &str = "update-ordner.txt";
/// Legt das Setup an, sobald es (mit Admin-Rechten) bereit ist und darauf wartet, dass Cardfold sich beendet.
#[cfg(windows)]
const BEREIT: &str = "CardfoldUpdateBereit";
/// Ein Setup oder die Deinstallation wartet, dass das nur noch im Infobereich laufende Cardfold endet.
#[cfg(windows)]
const BITTE_BEENDEN: &str = "CardfoldBitteBeenden";
/// Kennung des Installers (`AppId` in installer/cardfold.iss)
#[cfg(windows)]
const EINTRAG: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{5B0E6C3B-7A4E-4C0B-9E2C-3F3A1D9B8C41}_is1";
const KOMMENTAR: &str = "cardfold-setup ";
const HOECHSTENS: u64 = 600 * 1024 * 1024;

/// Version und fortlaufende Build-Nummer, vergleichbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Fassung { pub version: [u32; 3], pub build: u32 }

impl Fassung {
    fn lesen(version: &str, build: &str) -> Option<Fassung> {
        let mut t = version.split('.').map(|x| x.parse::<u32>().ok());
        let v = [t.next()??, t.next()??, t.next()??];
        if t.next().is_some() { return None; }
        Some(Fassung { version: v, build: build.trim_end_matches('+').parse().ok()? })
    }

    /// Dieses Programm; `None` ohne Build-Nummer (Bau ohne Git-Verlauf), dann gibt es keine Updates.
    pub fn eigene() -> Option<Fassung> { Fassung::lesen(env!("CARGO_PKG_VERSION"), env!("CARDFOLD_BUILD")) }

    /// „cardfold-setup 0.3.0 198“
    fn aus_kommentar(k: &str) -> Option<Fassung> {
        let (v, b) = k.trim().strip_prefix(KOMMENTAR)?.split_once(' ')?;
        Fassung::lesen(v, b)
    }
}

impl std::fmt::Display for Fassung {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [a, b, c] = self.version;
        write!(f, "{a}.{b}.{c} Build {}", self.build)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Angebot { pub setup: PathBuf, pub fassung: Fassung }

#[derive(Debug, PartialEq)]
pub enum Fehler { Ordner, Signatur(String), Datei(String) }

/// Zum Lesen öffnen, ohne dass jemand die Datei währenddessen ändern oder ersetzen kann.
fn oeffnen(p: &Path) -> std::io::Result<File> {
    let mut o = std::fs::OpenOptions::new();
    o.read(true);
    #[cfg(windows)]
    { use std::os::windows::fs::OpenOptionsExt; o.share_mode(1); }  // FILE_SHARE_READ
    o.open(p)
}

fn signatur_zu(setup: &Path) -> PathBuf { let mut s = setup.as_os_str().to_owned(); s.push(".minisig"); s.into() }

/// Setup und Unterschrift prüfen. Die zurückgegebene Datei hält das Setup gegen Änderungen gesperrt; sie darf erst nach
/// dem Start des Setups geschlossen werden, sonst könnte es zwischen Prüfung und Start vertauscht werden.
fn pruefen_mit(schluessel: &[&str], a: &Angebot) -> Result<File, Fehler> {
    let name = || a.setup.file_name().unwrap_or_default().to_string_lossy().to_string();
    let text = std::fs::read_to_string(signatur_zu(&a.setup)).map_err(|e| Fehler::Datei(e.to_string()))?;
    let sig = minisign_verify::Signature::decode(&text).map_err(|_| Fehler::Signatur(name()))?;
    let mut f = oeffnen(&a.setup).map_err(|e| Fehler::Datei(e.to_string()))?;
    if f.metadata().map_err(|e| Fehler::Datei(e.to_string()))?.len() > HOECHSTENS { return Err(Fehler::Signatur(name())); }
    let mut inhalt = Vec::new();
    f.read_to_end(&mut inhalt).map_err(|e| Fehler::Datei(e.to_string()))?;
    // `verify` prüft auch die Unterschrift über den Kommentar, aus dem die Version stammt.
    let gueltig = schluessel.iter().filter_map(|s| minisign_verify::PublicKey::from_base64(s).ok()).any(|k| k.verify(&inhalt, &sig, false).is_ok());
    if !gueltig || Fassung::aus_kommentar(sig.trusted_comment()) != Some(a.fassung) { return Err(Fehler::Signatur(name())); }
    Ok(f)
}

/// Neuestes gültiges Setup im Ordner, das neuer ist als `eigene`. Ungültige werden übergangen; gibt es sonst keins,
/// wird der erste Fehler gemeldet.
fn suchen_mit(schluessel: &[&str], ordner: &Path, eigene: Fassung) -> Result<Option<Angebot>, Fehler> {
    let mut neu: Vec<Angebot> = std::fs::read_dir(ordner).map_err(|_| Fehler::Ordner)?.flatten().filter_map(|e| {
        let name = e.file_name().to_string_lossy().to_string();
        let setup = name.strip_suffix(".minisig").filter(|n| n.to_lowercase().ends_with(".exe"))?;
        if e.metadata().ok()?.len() > 4096 { return None; }
        // Vorauswahl nach dem noch ungeprüften Kommentar; geprüft wird gleich.
        let sig = minisign_verify::Signature::decode(&std::fs::read_to_string(e.path()).ok()?).ok()?;
        let fassung = Fassung::aus_kommentar(sig.trusted_comment()).filter(|f| *f > eigene)?;
        Some(Angebot { setup: ordner.join(setup), fassung })
    }).filter(|a| a.setup.is_file()).collect();
    neu.sort_by(|a, b| b.fassung.cmp(&a.fassung));
    let mut fehler = None;
    for a in neu {
        match pruefen_mit(schluessel, &a) { Ok(_) => return Ok(Some(a)), Err(e) => { fehler.get_or_insert(e); } }
    }
    fehler.map_or(Ok(None), Err)
}

pub fn suchen(ordner: &Path, eigene: Fassung) -> Result<Option<Angebot>, Fehler> { suchen_mit(SCHLUESSEL, ordner, eigene) }

// ---- Installation --------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Art { Alle, Benutzer, Portabel }

fn programmordner() -> Option<PathBuf> { std::env::current_exe().ok()?.parent().map(PathBuf::from) }

/// Wie dieses Cardfold installiert ist; `None` bei einer losen exe (die ersetzt kein Setup).
pub fn installiert() -> Option<Art> {
    let dir = programmordner()?;
    if !dir.join("unins000.exe").is_file() { return dir.join(crate::datenort::INI).is_file().then_some(Art::Portabel); }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE;
        let hier = |p: String| Path::new(&p).canonicalize().ok().is_some_and(|p| dir.canonicalize().is_ok_and(|d| d == p));
        if registry(HKEY_LOCAL_MACHINE, EINTRAG, "InstallLocation").is_some_and(hier) { return Some(Art::Alle); }
    }
    Some(Art::Benutzer)
}

/// Ordner, aus dem das Setup zuletzt gestartet wurde.
pub fn vorgabe_ordner() -> Option<PathBuf> {
    let t = std::fs::read_to_string(programmordner()?.join(ORDNER_DATEI)).ok()?;
    let t = t.trim_start_matches('\u{feff}').trim();
    (!t.is_empty()).then(|| PathBuf::from(t))
}

#[cfg(windows)]
fn registry(wurzel: windows_sys::Win32::System::Registry::HKEY, key: &str, name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, RRF_RT_REG_SZ};
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let mut buf = [0u16; 1024];
    let mut len = std::mem::size_of_val(&buf) as u32;
    let r = unsafe { RegGetValueW(wurzel, w(key).as_ptr(), w(name).as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len) };
    (r == 0).then(|| String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]))
}

fn argumente(art: Art, dir: &Path, neustart: bool) -> Vec<String> {
    let mut a: Vec<String> = ["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART"].map(String::from).to_vec();
    match art {
        Art::Alle => a.push("/ALLUSERS".into()),
        Art::Benutzer => a.push("/CURRENTUSER".into()),
        Art::Portabel => a.extend(["/CURRENTUSER".into(), "/DATEN=portabel".into()]),
    }
    a.push(format!("/DIR={}", dir.display()));
    if neustart { a.push("/NEUSTART=1".into()); }
    a
}

/// Prüft das Setup noch einmal und startet es. Bei einer Installation für alle Benutzer fragt Windows nach Admin-Rechten.
pub fn starten(a: &Angebot, neustart: bool) -> Result<std::process::Child, Fehler> {
    let (art, dir) = installiert().zip(programmordner()).ok_or(Fehler::Ordner)?;
    let gesperrt = pruefen_mit(SCHLUESSEL, a)?;
    let kind = std::process::Command::new(&a.setup).args(argumente(art, &dir, neustart)).spawn().map_err(|e| Fehler::Datei(e.to_string()));
    drop(gesperrt); // ab hier hält Windows die laufende exe selbst gegen Änderungen gesperrt
    kind
}

/// Wartet, bis das Setup bereit ist (`true`) oder ohne Installation endet, z. B. nach „Nein“ bei der Admin-Abfrage.
pub fn auf_setup_warten(kind: &mut std::process::Child) -> bool {
    for _ in 0..3000 {
        if setup_bereit() { return true; }
        if !matches!(kind.try_wait(), Ok(None)) { return setup_bereit(); }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    false
}

#[cfg(windows)]
fn setup_bereit() -> bool { zeichen(BEREIT) }
#[cfg(windows)]
pub fn bitte_beenden() -> bool { zeichen(BITTE_BEENDEN) }
#[cfg(not(windows))]
pub fn bitte_beenden() -> bool { false }

#[cfg(windows)]
fn zeichen(name: &str) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ACCESS_DENIED};
    use windows_sys::Win32::System::Threading::OpenMutexW;
    let n: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let h = unsafe { OpenMutexW(0x0010_0000, 0, n.as_ptr()) }; // SYNCHRONIZE
    if h.is_null() { return unsafe { GetLastError() } == ERROR_ACCESS_DENIED; }
    unsafe { CloseHandle(h) };
    true
}
#[cfg(not(windows))]
fn setup_bereit() -> bool { false }

/// Fährt Windows gerade herunter? Dann beim Beenden nichts mehr installieren.
pub fn windows_endet() -> bool {
    #[cfg(windows)]
    { use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN}; unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 } }
    #[cfg(not(windows))]
    { false }
}

/// Bei einem Update beiseitegelegte Browser-Helfer entfernen, sobald kein Browser sie mehr benutzt.
pub fn reste_entfernen() {
    let Some(rd) = programmordner().and_then(|d| std::fs::read_dir(d).ok()) else { return };
    for e in rd.flatten() {
        if e.file_name().to_string_lossy().starts_with("cardfold-browser.alt") { let _ = std::fs::remove_file(e.path()); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EIGENE: Fassung = Fassung { version: [0, 3, 0], build: 197 };

    struct Probe { dir: PathBuf, paar: minisign::KeyPair, key: String }

    impl Probe {
        fn neu(name: &str) -> Probe {
            let dir = std::env::temp_dir().join(format!("cardfold-update-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let paar = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
            let key = paar.pk.to_base64();
            Probe { dir, paar, key }
        }
        fn setup(&self, name: &str, inhalt: &[u8], kommentar: &str) {
            std::fs::write(self.dir.join(name), inhalt).unwrap();
            let s = minisign::sign(None, &self.paar.sk, inhalt, Some(kommentar), None).unwrap();
            std::fs::write(self.dir.join(format!("{name}.minisig")), s.to_string()).unwrap();
        }
        fn suchen(&self) -> Result<Option<Angebot>, Fehler> { suchen_mit(&[&self.key], &self.dir, EIGENE) }
    }
    impl Drop for Probe { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); } }

    #[test]
    fn neuestes_gueltiges_setup() {
        let p = Probe::neu("neu");
        assert_eq!(p.suchen(), Ok(None));
        p.setup("Cardfold Setup 0.3.0 Build 197.exe", b"gleich", "cardfold-setup 0.3.0 197");
        p.setup("Cardfold Setup 0.2.0 Build 300.exe", b"alt", "cardfold-setup 0.2.0 300");
        std::fs::write(p.dir.join("Cardfold Setup 0.3.0 Build 999.exe"), b"ohne Unterschrift").unwrap();
        assert_eq!(p.suchen(), Ok(None));
        p.setup("Cardfold Setup 0.3.0 Build 198.exe", b"neu", "cardfold-setup 0.3.0 198");
        p.setup("Cardfold Setup 0.3.0 Build 201.exe", b"neuer", "cardfold-setup 0.3.0 201");
        let a = p.suchen().unwrap().unwrap();
        assert_eq!((a.fassung.build, a.fassung.to_string().as_str()), (201, "0.3.0 Build 201"));
        assert!(pruefen_mit(&[&p.key], &a).is_ok());
        // Das neueste wurde verändert: das nächste gültige nehmen.
        std::fs::write(&a.setup, b"boese").unwrap();
        assert_eq!(p.suchen().unwrap().unwrap().fassung.build, 198);
        assert_eq!(pruefen_mit(&[&p.key], &a).err(), Some(Fehler::Signatur("Cardfold Setup 0.3.0 Build 201.exe".into())));
    }

    #[test]
    fn gefaelschtes_wird_abgelehnt() {
        let p = Probe::neu("falsch");
        p.setup("Setup.exe", b"echt", "cardfold-setup 0.3.0 198");
        let fremd = minisign::KeyPair::generate_unencrypted_keypair().unwrap().pk.to_base64();
        assert_eq!(suchen_mit(&[&fremd], &p.dir, EIGENE), Err(Fehler::Signatur("Setup.exe".into())));
        // Altes Setup als neues ausgeben: der Kommentar ist mit unterschrieben.
        p.setup("Setup.exe", b"echt", "cardfold-setup 0.3.0 100");
        assert_eq!(p.suchen(), Ok(None));
        let s = p.dir.join("Setup.exe.minisig");
        std::fs::write(&s, std::fs::read_to_string(&s).unwrap().replace("0.3.0 100", "0.3.0 500")).unwrap();
        assert_eq!(p.suchen(), Err(Fehler::Signatur("Setup.exe".into())));
        // Mit demselben Schlüssel unterschriebene andere Dateien zählen nicht als Setup.
        p.setup("Setup.exe", b"echt", "timestamp:1");
        assert_eq!(p.suchen(), Ok(None));
        assert_eq!(suchen_mit(&[&p.key], &p.dir.join("fehlt"), EIGENE), Err(Fehler::Ordner));
    }

    /// Während Prüfung und Start kann niemand das Setup austauschen.
    #[cfg(windows)]
    #[test]
    fn gesperrt_bis_zum_start() {
        let p = Probe::neu("sperre");
        p.setup("Setup.exe", b"echt", "cardfold-setup 0.3.0 198");
        let a = p.suchen().unwrap().unwrap();
        let halt = pruefen_mit(&[&p.key], &a).unwrap();
        assert!(std::fs::write(&a.setup, b"boese").is_err() && std::fs::remove_file(&a.setup).is_err());
        drop(halt);
        assert!(std::fs::write(&a.setup, b"boese").is_ok());
    }

    #[test]
    fn fassung_und_argumente() {
        assert_eq!(Fassung::lesen("0.3.0", "198+").unwrap().build, 198);
        assert!(Fassung::lesen("0.3", "198").is_none() && Fassung::lesen("0.3.0", "").is_none() && Fassung::lesen("0.3.0.1", "5").is_none());
        assert!(Fassung::lesen("0.10.0", "1") > Fassung::lesen("0.9.9", "500"));
        let d = Path::new("C:\\Mein Ordner");
        assert_eq!(argumente(Art::Alle, d, true).join("|"), "/SILENT|/SUPPRESSMSGBOXES|/NORESTART|/ALLUSERS|/DIR=C:\\Mein Ordner|/NEUSTART=1");
        assert_eq!(argumente(Art::Portabel, d, false).join("|"), "/SILENT|/SUPPRESSMSGBOXES|/NORESTART|/CURRENTUSER|/DATEN=portabel|/DIR=C:\\Mein Ordner");
        for k in SCHLUESSEL { assert!(minisign_verify::PublicKey::from_base64(k).is_ok(), "{k}"); }
        assert!(SCHLUESSEL.iter().all(|k| !crate::datenpaket::VERTRAUTE_SCHLUESSEL.contains(k)));
    }
}
