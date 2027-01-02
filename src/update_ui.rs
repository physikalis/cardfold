//! Update in der Oberfläche: im Hintergrund suchen, anbieten, auf Klick oder beim Beenden installieren.

use super::*;
use crate::update::{self, Angebot, Fassung, Fehler};

/// Abstand der Suche im Update-Ordner; dazu beim Start und bei jedem Sperren.
const ABSTAND: Duration = Duration::from_secs(15 * 60);

#[derive(Default)]
pub struct UpdateStand {
    pub angebot: Option<Angebot>,
    zuletzt: Option<Instant>,
    uhrzeit: String,
    fehler: Option<Fehler>,
    sucht: bool,
    /// Setup gestartet, Cardfold beendet sich gleich.
    pub laeuft: bool,
}

impl App {
    fn up_ordner(&self) -> Option<PathBuf> { self.st.update_ordner.clone().map(PathBuf::from).or_else(update::vorgabe_ordner) }

    pub(crate) fn up_tick(&mut self) {
        if self.up.zuletzt.is_none_or(|t| t.elapsed() >= ABSTAND) { self.up_suchen(); }
    }

    /// Im Hintergrund suchen: Der Ordner liegt vielleicht in einer Cloud und wird erst beim Lesen geladen.
    pub(crate) fn up_suchen(&mut self) {
        self.up.zuletzt = Some(Instant::now());
        if self.up.sucht || self.up.laeuft { return; }
        let (Some(ordner), Some(eigene), Some(_)) = (self.up_ordner(), Fassung::eigene(), update::installiert()) else { self.up_anzeigen(); return };
        self.up.sucht = true;
        std::thread::spawn(move || {
            let r = update::suchen(&ordner, eigene);
            let _ = slint::invoke_from_event_loop(move || with_app(move |a| a.up_ergebnis(r)));
        });
    }

    pub(crate) fn up_ergebnis(&mut self, r: Result<Option<Angebot>, Fehler>) {
        self.up.sucht = false;
        self.up.uhrzeit = chrono::Local::now().format("%H:%M").to_string();
        (self.up.angebot, self.up.fehler) = match r { Ok(a) => (a, None), Err(e) => (None, Some(e)) };
        self.up_anzeigen();
    }

    fn up_fehlertext(&self, e: &Fehler) -> String {
        match e {
            Fehler::Ordner => self.t("updFolderMissing"),
            Fehler::Signatur(n) => self.tf("updBadSignature", &[("file", n)]),
            Fehler::Datei(e) => self.tf("updFailed", &[("error", e)]),
        }
    }

    pub(crate) fn up_anzeigen(&mut self) {
        let w = self.w();
        let da = self.up.angebot.as_ref().map(|a| self.tf("updReady", &[("version", &a.fassung.to_string())]));
        let ordner = self.up_ordner();
        w.set_up_status(ss(if update::installiert().is_none() { self.t("updNotInstalled") }
            else if ordner.is_none() { self.t("updNoFolder") }
            else if let Some(e) = &self.up.fehler { self.up_fehlertext(e) }
            else if let Some(d) = &da { d.clone() }
            else if self.up.uhrzeit.is_empty() { String::new() }
            else { self.tf("updCurrent", &[("time", &self.up.uhrzeit)]) }));
        w.set_up_text(ss(da.unwrap_or_default()));
        w.set_up_ordner(ss(ordner.map(|o| o.display().to_string()).unwrap_or_default()));
        w.set_up_beenden(self.st.update_beim_beenden);
        w.set_up_laeuft(self.up.laeuft);
    }

    pub(crate) fn up_ordner_waehlen(&mut self) {
        let mut d = rfd::FileDialog::new().set_title(self.t("updFolder"));
        if let Some(o) = self.up_ordner().filter(|o| o.is_dir()) { d = d.set_directory(o); }
        let Some(o) = d.pick_folder() else { return };
        self.st.update_ordner = Some(o.display().to_string());
        self.st.save();
        self.up.angebot = None;
        self.up_suchen();
    }

    pub(crate) fn up_beenden_schalten(&mut self, an: bool) {
        self.st.update_beim_beenden = an;
        self.st.save();
        self.up_anzeigen();
    }

    /// „Jetzt installieren“. Ist gerade etwas in Bearbeitung, erst nachfragen: Es ginge verloren.
    pub(crate) fn up_installieren(&mut self) {
        if self.up.angebot.is_none() || self.up.laeuft { return; }
        if self.ed.is_some() || self.de.is_some() || self.te.is_some() || self.im.is_some() {
            self.ask(self.t("updInstall"), self.t("updUnsaved"), self.t("updInstall"), false, ConfirmAct::Update);
        } else { self.up_starten(); }
    }

    pub(crate) fn up_starten(&mut self) {
        let Some(a) = self.up.angebot.clone() else { return };
        self.up.laeuft = true;
        self.up_anzeigen();
        std::thread::spawn(move || {
            let r = update::starten(&a, true).map(|mut k| update::auf_setup_warten(&mut k));
            if matches!(r, Ok(true)) {
                // Erst die Sicherung am zweiten Ort fertig schreiben; das Setup wartet so lange.
                let t0 = Instant::now();
                while vault::second_pending() > 0 && t0.elapsed() < Duration::from_secs(60) { std::thread::sleep(Duration::from_millis(100)); }
                let _ = slint::invoke_from_event_loop(|| with_app(|a| a.up_uebergeben(0)));
                return;
            }
            let _ = slint::invoke_from_event_loop(move || with_app(move |a| {
                a.up.laeuft = false;
                a.up_anzeigen();
                let t = match r { Err(e) => a.up_fehlertext(&e), _ => a.t("updCancelled") };
                a.snack(t, None);
            }));
        });
    }

    /// Das Setup wartet auf das Ende von Cardfold (höchstens 90 s). Inzwischen Begonnenes erst speichern lassen.
    fn up_uebergeben(&mut self, sekunde: u32) {
        if self.ungespeichert() {
            if sekunde == 0 { self.snack(self.t("updSaveFirst"), None); }
            if sekunde < 80 { Timer::single_shot(Duration::from_secs(1), move || with_app(move |a| a.up_uebergeben(sekunde + 1))); return; }
            self.up.laeuft = false;
            self.up_anzeigen();
            self.snack(self.t("updCancelled"), None);
            return;
        }
        if let Some(m) = self.rest_speichern() { eprintln!("{m}"); }
        instanz::ende();
        let _ = slint::quit_event_loop();
    }

    /// Beim Beenden zu installieren, falls gewünscht. Eine schon einmal abgelehnte Fassung drängt sich nicht wieder auf.
    pub(crate) fn up_beim_beenden(&self) -> Option<Angebot> {
        if !self.st.update_beim_beenden || self.up.laeuft || update::windows_endet() { return None; }
        self.up.angebot.clone().filter(|a| a.fassung.build != self.st.update_abgelehnt)
    }
}
