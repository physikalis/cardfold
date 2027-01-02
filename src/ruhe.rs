//! Browser-Zugang nach dem Sperren: Die Anzeige ist zu, angemeldete Browser füllen und speichern weiter.
//!
//! Im Speicher bleibt dafür kein offener Tresor, sondern nur das verschlüsselte Hauptpasswort. Fragt ein Browser an,
//! wird der Tresor im Hintergrund kurz geöffnet und nach einer Minute ohne Anfrage wieder verworfen. Zahlungskarten
//! und Anmeldungen mit fremder Adresse gibt es auch dann nur nach Windows Hello oder dem Hauptpasswort.

use crate::browser_ui::{self, Stand};
use crate::vault::{Vault, VaultError};
use crate::{ss, App, ConfirmAct, OV};
use slint::ComponentHandle;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Nach dem Sperren: Browser gleich mitsperren, weiter bis zur Bildschirmsperre, weiter bis zum Beenden
pub const GLEICH: u8 = 0;
pub const BILDSCHIRM: u8 = 1;
pub const BEENDEN: u8 = 2;

/// So lange bleibt ein im Hintergrund geöffneter Tresor nach der letzten Anfrage geladen.
const NACHLAUF: Duration = Duration::from_secs(60);
/// So lange gilt eine Bestätigung für Karten (Kartenfelder liegen oft in mehreren Rahmen, jeder fragt einzeln).
const KARTEN: Duration = Duration::from_secs(60);

/// Hauptpasswort und Schlüsseldatei, im Arbeitsspeicher verschlüsselt.
struct Siegel { daten: Vec<u8>, #[cfg(not(windows))] schluessel: [u8; 32] }

impl Siegel {
    fn neu(passwort: &str, datei: Option<&[u8]>) -> Option<Siegel> {
        let mut d = (passwort.len() as u32).to_le_bytes().to_vec();
        d.extend(passwort.as_bytes());
        d.extend((datei.map_or(0, |f| f.len() as u32 + 1)).to_le_bytes());
        d.extend(datei.unwrap_or_default());
        d.resize(d.len().div_ceil(16) * 16, 0);
        #[cfg(windows)]
        {
            use windows_sys::Win32::Security::Cryptography::{CryptProtectMemory, CRYPTPROTECTMEMORY_SAME_PROCESS};
            if unsafe { CryptProtectMemory(d.as_mut_ptr().cast(), d.len() as u32, CRYPTPROTECTMEMORY_SAME_PROCESS) } == 0 { leeren(&mut d); return None; }
            Some(Siegel { daten: d })
        }
        #[cfg(not(windows))]
        {
            use chacha20poly1305::{aead::Aead, ChaCha20Poly1305, KeyInit};
            let mut k = [0u8; 32];
            getrandom::fill(&mut k).ok()?;
            let c = ChaCha20Poly1305::new((&k).into()).encrypt((&[0u8; 12]).into(), d.as_slice()).ok();
            leeren(&mut d);
            Some(Siegel { daten: c?, schluessel: k })
        }
    }

    fn lesen(&self) -> Option<(String, Option<Vec<u8>>)> {
        #[cfg(windows)]
        let mut d = {
            use windows_sys::Win32::Security::Cryptography::{CryptUnprotectMemory, CRYPTPROTECTMEMORY_SAME_PROCESS};
            let mut d = self.daten.clone();
            if unsafe { CryptUnprotectMemory(d.as_mut_ptr().cast(), d.len() as u32, CRYPTPROTECTMEMORY_SAME_PROCESS) } == 0 { return None; }
            d
        };
        #[cfg(not(windows))]
        let mut d = {
            use chacha20poly1305::{aead::Aead, ChaCha20Poly1305, KeyInit};
            ChaCha20Poly1305::new((&self.schluessel).into()).decrypt((&[0u8; 12]).into(), self.daten.as_slice()).ok()?
        };
        let zahl = |d: &[u8], i: usize| Some(u32::from_le_bytes(d.get(i..i + 4)?.try_into().ok()?) as usize);
        let r = (|| {
            let n = zahl(&d, 0)?;
            let pw = String::from_utf8(d.get(4..4 + n)?.to_vec()).ok()?;
            let m = zahl(&d, 4 + n)?;
            let datei = if m == 0 { None } else { Some(d.get(8 + n..8 + n + m - 1)?.to_vec()) };
            Some((pw, datei))
        })();
        leeren(&mut d);
        r
    }
}

impl Drop for Siegel {
    fn drop(&mut self) {
        leeren(&mut self.daten);
        #[cfg(not(windows))]
        leeren(&mut self.schluessel);
    }
}

fn leeren(d: &mut [u8]) { for b in d.iter_mut() { unsafe { std::ptr::write_volatile(b, 0) } } }

/// Ein gesperrter Tresor, den die Browser weiter benutzen dürfen.
pub struct Ruhend {
    pfad: PathBuf,
    siegel: Siegel,
    pub stand: Stand,
    pub(crate) offen: Option<OV>,
    zuletzt: Instant,
    karten_bis: Option<Instant>,
}

#[cfg(test)]
impl Ruhend {
    pub(crate) fn geladen(&self) -> bool { self.offen.is_some() }
    pub(crate) fn altern(&mut self) { self.zuletzt -= NACHLAUF + Duration::from_secs(1); }
}

/// Darf der Browser diesen Eintrag jetzt haben?
pub enum Freigabe { Ja, Hello(PathBuf), Entsperren(PathBuf) }

impl App {
    fn ruhe_an(&self) -> bool { self.st.browser && self.st.browser_ruhe != GLEICH && browser_ui::running() }

    /// Beim Sperren, solange die Tresore noch offen sind: Zugang für verknüpfte Browser behalten.
    pub(crate) fn ruhe_anlegen(&mut self) { for vi in 0..self.vaults.len() { self.ruhe_anlegen_fuer(vi); } }

    pub(crate) fn ruhe_anlegen_fuer(&mut self, vi: usize) {
        if !self.ruhe_an() { return; }
        let o = &self.vaults[vi];
        let stand = browser_ui::stand(o, None);
        if stand.verknuepft.is_empty() || o.v.ungespeichert() { return; }
        let Some(siegel) = Siegel::neu(o.v.master_password(), o.v.schluesseldatei()) else { return };
        let pfad = o.v.path.clone();
        self.ruhend.retain(|r| r.pfad != pfad);
        self.ruhend.push(Ruhend { pfad, siegel, stand, offen: None, zuletzt: Instant::now(), karten_bis: None });
    }

    /// Ruhende Tresore beenden. Steht in einem noch etwas Ungespeichertes, wird es vorher geschrieben oder gerettet.
    fn ruhe_verwerfen(&mut self, weg: impl Fn(&Ruhend) -> bool) {
        let (fort, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.ruhend).into_iter().partition(|r| weg(r));
        self.ruhend = rest;
        for mut r in fort { if let Some(m) = r.offen.as_mut().and_then(|o| o.v.sichern_oder_retten()) { self.snack(m, None); } }
    }

    /// Der Tresor ist wieder richtig offen.
    pub(crate) fn ruhe_weg(&mut self, p: &Path) { self.ruhe_verwerfen(|r| r.pfad == p); self.ruhe_anzeigen(); }

    /// Auch den Browser sperren.
    pub(crate) fn ruhe_ende(&mut self) {
        self.ruhe_verwerfen(|_| true);
        self.br_stand();
        self.ruhe_anzeigen();
    }

    /// „Beenden“ am Symbol im Infobereich: wie beim Schließen des Fensters erst fragen, wenn etwas nicht gespeichert werden kann.
    pub(crate) fn ruhe_schluss(&mut self) {
        if !self.darf_schliessen() { self.nach_vorn(); return; }
        self.ruhe_ende();
        self.beenden();
    }

    pub(crate) fn ruhe_anzeigen(&self) { self.w().set_ruhe_aktiv(!self.ruhend.is_empty()); self.symbol_texte(); }

    /// Jede Sekunde: Zugang nach Einstellung beenden, unbenutzte Tresore wieder aus dem Speicher nehmen.
    pub(crate) fn ruhe_tick(&mut self, bildschirm_gesperrt: bool) {
        if self.versteckt && crate::update::bitte_beenden() { self.ruhe_schluss(); return; }
        if self.ruhend.is_empty() { return; }
        if !self.ruhe_an() || (self.st.browser_ruhe == BILDSCHIRM && bildschirm_gesperrt) { self.ruhe_ende(); return; }
        let frage = self.br_wartend.is_some() || matches!(self.confirm, Some(ConfirmAct::Browser(_)));
        if frage { return; }
        let meldung = self.ruhend.iter_mut().filter(|r| r.zuletzt.elapsed() > NACHLAUF).filter_map(|r| r.offen.take()).filter_map(|mut o| o.v.sichern_oder_retten()).last();
        if let Some(m) = meldung { self.snack(m, None); }
    }

    /// Tresore, die für eine Anfrage (neu) zu lesen sind: nicht geladen oder die Datei hat sich inzwischen geändert,
    /// etwa durch einen Cloud-Abgleich (Pfad, Passwort, Schlüsseldatei).
    pub(crate) fn ruhe_auftraege(&self) -> Vec<(PathBuf, String, Option<Vec<u8>>)> {
        self.ruhend.iter().filter(|r| r.offen.as_ref().is_none_or(|o| !o.v.ungespeichert() && o.v.datei_geaendert())).filter_map(|r| r.siegel.lesen().map(|(p, d)| (r.pfad.clone(), p, d))).collect()
    }

    pub(crate) fn ruhe_geladen(&mut self, p: &Path, r: Result<Vault, VaultError>) {
        match r {
            Ok(v) => if let Some(r) = self.ruhend.iter_mut().find(|r| r.pfad == p && !r.offen.as_ref().is_some_and(|o| o.v.ungespeichert())) {
                let o = OV::new(v);
                r.stand = browser_ui::stand(&o, None);
                r.offen = Some(o);
                r.zuletzt = Instant::now();
            },
            // Passwort inzwischen geändert (etwa auf einem anderen Gerät): neu entsperren.
            Err(VaultError::WrongPassword) => self.ruhe_weg(p),
            // Datei gerade nicht erreichbar (Stick, Netzlaufwerk): beim nächsten Mal wieder versuchen.
            Err(_) => {}
        }
        self.br_stand();
    }

    /// Browser-Anfrage mit allen zugänglichen Tresoren bearbeiten: Die ruhenden stehen dafür hinter den offenen.
    pub(crate) fn mit_ruhenden<R>(&mut self, f: impl FnOnce(&mut App) -> R) -> R {
        if self.ruhe_ab.is_some() { return f(self); }
        let n = self.vaults.len();
        let mut alle = std::mem::take(&mut self.ruhend);
        let mut wer = vec![];
        for (i, r) in alle.iter_mut().enumerate() { if let Some(o) = r.offen.take() { self.vaults.push(o); wer.push(i); r.zuletzt = Instant::now(); } }
        self.ruhe_ab = Some(n);
        let out = f(self);
        self.ruhe_ab = None;
        for (i, o) in wer.into_iter().zip(self.vaults.split_off(n)) { alle[i].stand = browser_ui::stand(&o, None); alle[i].offen = Some(o); }
        self.ruhend = alle;
        out
    }

    /// Nur im Hintergrund geöffnet?
    pub(crate) fn ruht(&self, vi: usize) -> bool { self.ruhe_ab.is_some_and(|n| vi >= n) }

    pub(crate) fn ruhe_freigabe(&self, uuid: &str) -> Freigabe {
        if self.vaults.iter().any(|o| o.entry(uuid).is_some()) { return Freigabe::Ja; }
        match self.ruhend.iter().find(|r| r.offen.as_ref().is_some_and(|o| o.entry(uuid).is_some())) {
            Some(r) if r.karten_bis.is_some_and(|b| b > Instant::now()) => Freigabe::Ja,
            Some(r) if self.hello_available && crate::hello_enabled(&r.pfad) => Freigabe::Hello(r.pfad.clone()),
            Some(r) => Freigabe::Entsperren(r.pfad.clone()),
            None => Freigabe::Ja,   // unbekannt: die Anfrage selbst meldet das
        }
    }

    pub(crate) fn ruhe_bestaetigt(&mut self, p: &Path) { if let Some(r) = self.ruhend.iter_mut().find(|r| r.pfad == p) { r.karten_bis = Some(Instant::now() + KARTEN); } }

    /// Entsperrseite dieses Tresors nach vorn holen.
    pub(crate) fn ruhe_entsperren(&mut self, p: PathBuf) {
        self.fenster_zeigen();
        if self.vault_index(&p).is_none() { self.tresor_zeigen(p); }
    }

    // ---- Fenster zu, Zugang bleibt: Symbol im Infobereich ---------------------------------------------

    /// Fenster schließen: `true` = Cardfold bleibt für den Browser im Hintergrund (oder fragt gerade danach).
    pub(crate) fn in_den_hintergrund(&mut self) -> bool {
        if !self.ruhe_an() || self.up_beim_beenden().is_some() { return false; }
        if self.ruhend.is_empty() && !self.vaults.iter().any(|o| !browser_ui::stand(o, None).verknuepft.is_empty()) { return false; }
        if !self.st.ruhe_erklaert {
            self.ask(self.t("browserStaysTitle"), self.t("browserStaysText"), self.t("browserStaysOk"), false, ConfirmAct::Hintergrund);
            return true;
        }
        self.hintergrund();
        true
    }

    pub(crate) fn hintergrund(&mut self) {
        self.st.ruhe_erklaert = true;
        self.st.save();
        self.nur_frage = false;
        self.lock();
        if self.ruhend.is_empty() { self.beenden(); return; }
        self.fenster_verstecken();
    }

    fn symbol_texte(&self) {
        let Some(t) = &self.infobereich else { return };
        let offen = !self.vaults.is_empty();
        t.set_name(ss(self.t("appTitle")));
        t.set_hinweis(ss(self.t(if offen { "trayUnlocked" } else if self.ruhend.is_empty() { "trayLocked" } else { "browserStays" })));
        t.set_oeffnen(ss(self.t("trayOpen")));
        t.set_sperren(ss(self.t("lockNow")));
        t.set_offen(offen);
        t.set_beenden(ss(self.t("trayQuit")));
    }

    fn fenster_verstecken(&mut self) {
        self.symbol_texte();
        if let Some(t) = &self.infobereich { let _ = t.show(); }
        self.versteckt = true;
        let w = self.w();
        // Die Lage wird nur jede Sekunde gemerkt; „maximiert“ bleibt auch im minimierten Fenster bekannt.
        let max = w.window().is_maximized();
        if let Some(g) = self.lage.get().or_else(|| max.then_some([0; 5])) { self.lage.set(Some([g[0], g[1], g[2], g[3], max as i64])); }
        let _ = w.hide();
        // Sonst käme ein minimiertes Fenster minimiert wieder.
        w.window().set_minimized(false);
    }

    /// Ist das Symbol neben der Uhr für den Nutzer erreichbar?
    pub(crate) fn symbol_geht(&self) -> bool {
        #[cfg(all(target_os = "linux", not(test)))]
        if !crate::linux::infobereich() { return false; }
        self.infobereich.is_some()
    }

    /// Minimiert: aus der Taskleiste in den Infobereich. Der Tresor bleibt offen, bis die Frist „minimiert“ abläuft.
    pub(crate) fn minimiert_pruefen(&mut self) {
        if !self.versteckt && self.st.tray && self.w().window().is_minimized() && self.symbol_geht() { self.fenster_verstecken(); }
    }

    pub(crate) fn fenster_zeigen(&mut self) {
        let w = self.w();
        if std::mem::take(&mut self.versteckt) {
            // Slint baut das Fenster neu; ohne diese Angabe stünde es dort, wo Windows minimierte Fenster ablegt.
            let g = self.lage.get().or_else(|| (w.window().position().x <= -30000).then_some([0; 5]));
            if let Some(g) = g { crate::lage_setzen(&w, g); }
            let _ = w.show();
            if let Some(t) = &self.infobereich { let _ = t.hide(); }
        }
        // Was geschah, während das Fenster zu war
        if !self.nur_frage && !self.spaeter.is_empty() { let m = std::mem::take(&mut self.spaeter).join("\n"); self.snack(m, None); }
        w.window().set_minimized(false);
        #[cfg(any(windows, target_os = "linux"))]
        crate::autotype::raise_own();
    }

    /// Nur für eine Rückfrage oder Auswahl nach vorn: War das Fenster versteckt, verschwindet es danach wieder.
    pub(crate) fn kurz_zeigen(&mut self) { self.nur_frage |= self.versteckt; self.fenster_zeigen(); }

    pub(crate) fn nach_rueckfrage(&mut self) {
        let wartet = self.vaults.is_empty() && (self.ruhend.is_empty() || self.w().get_start_mode() != "list");
        if std::mem::take(&mut self.nur_frage) && !wartet { self.fenster_verstecken(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn siegel_verbirgt_und_liefert() {
        for (pw, datei) in [("Test-Passwort 123!", None), ("ä€ 長い", Some(vec![0u8, 1, 2, 255])), ("", Some(vec![]))] {
            let s = Siegel::neu(pw, datei.as_deref()).unwrap();
            if pw.len() > 4 { assert!(!s.daten.windows(pw.len()).any(|w| w == pw.as_bytes()), "Passwort steht offen im Speicher"); }
            assert_eq!(s.lesen(), Some((pw.to_string(), datei)));
        }
    }
}
