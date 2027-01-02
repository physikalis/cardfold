//! PC: Zwei-Faktor-Codes aus Google Authenticator übernehmen. Nutzt das Importfenster (`im-kind` 3) mit der
//! Hakenliste der WLAN-Übernahme. QR-Codes kommen aus Bildern (mehrere auf einmal wählbar, auch nacheinander)
//! oder aus einem Bild in der Zwischenablage, oder mit der Laptopkamera direkt vom Handybildschirm (Google
//! Authenticator sperrt Bildschirmfotos). Die Logik steht in `totp` und `totp_uebernahme`.

use super::*;
use crate::totp::{MigArt, MigSammlung, Ziel};
use crate::totp_uebernahme::{self as ue, UPlan};

pub struct GaState {
    pub vi: usize,
    pub sammlung: MigSammlung,
    pub plan: UPlan,
    /// Gelesene Bilddateien (enthalten alle Geheimnisse: nach dem Übernehmen Papierkorb anbieten)
    pub dateien: Vec<PathBuf>,
    /// Zielordner für neue Zugänge (`""` = oberste Ebene)
    pub ziele: Vec<String>,
    /// Schon gelesene QR-Texte (die Kamera sieht denselben Code viele Male)
    pub gelesen: Vec<String>,
    #[cfg(any(windows, target_os = "linux"))]
    pub kamera: Option<crate::kamera::Kamera>,
}

/// Kamerafenster des Editors: liest einen Zwei-Faktor-QR-Code (Website oder Google Authenticator).
pub struct EdCam {
    #[cfg(any(windows, target_os = "linux"))]
    kamera: Option<crate::kamera::Kamera>,
    /// Gelesene Sammelexporte mit mehreren Konten (für „Alle Konten übernehmen“)
    sammel: Vec<String>,
}

/// QR-Codes aus einer Bilddatei: erst rqrr (wie WLAN), sonst rxing (verträgt schräge Handyfotos besser).
fn codes_aus_datei(p: &Path) -> Result<Vec<String>, String> {
    let codes = wlan::decode_qr_file(p)?;
    if codes.iter().any(|c| totp::is_migration(c)) { return Ok(codes); }
    let mehr = std::fs::read(p).ok().and_then(|b| crate::code_lesen::lesen_bild(&b).ok().flatten()).map(|g| g.text);
    Ok(codes.into_iter().chain(mehr).collect())
}

impl App {
    /// „Aus Google Authenticator übernehmen“ für Tresor `vi`: liegt ein passendes Bild in der Zwischenablage, wird es
    /// gleich gelesen, sonst startet die Kamera (ohne Kamera: Bildauswahl).
    pub(crate) fn ga_open(&mut self, vi: usize) {
        if !self.ga_start(vi) { return; }
        #[cfg(any(windows, target_os = "linux"))]
        {
            let codes: Vec<String> = clip::image_gray().map(|(g, w, h)| wlan::decode_qr_gray_scaled(&g, w, h)).unwrap_or_default();
            if codes.iter().any(|c| totp::is_migration(c)) {
                self.ga_codes(codes, None);
                self.w().set_im_file(ss(self.t("gaClipboard")));
                return;
            }
            self.ga_cam_start();
            return;
        }
        #[allow(unreachable_code)]
        self.ga_choose();
    }

    /// Editor: „Mit der Kamera lesen“ am Zwei-Faktor-Feld.
    pub(crate) fn ed_totp_cam(&mut self) {
        if self.ed.is_none() { return; }
        self.cam = Some(EdCam { #[cfg(any(windows, target_os = "linux"))] kamera: Some(crate::kamera::Kamera::start()), sammel: vec![] });
        let w = self.w();
        w.set_cam_img(Image::default());
        w.set_cam_hint(ss(self.t("totpCamHint")));
        w.set_cam_error(ss(""));
        w.set_cam_all(ss(""));
        w.set_cam_open(true);
    }

    pub(crate) fn cam_close(&mut self) {
        self.cam = None;
        let w = self.w();
        w.set_cam_open(false);
        w.set_cam_img(Image::default());
    }

    /// Zeitgeber des Kamerafensters: Vorschau, gelesene Codes.
    pub(crate) fn cam_tick(&mut self) {
        #[cfg(any(windows, target_os = "linux"))]
        {
            let w = self.w();
            let Some(c) = self.cam.as_mut() else { w.set_cam_open(false); return };
            let Some(k) = c.kamera.as_ref() else { return };
            if let Some(v) = k.vorschau() {
                let mut buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(v.breite, v.hoehe);
                buf.make_mut_bytes().copy_from_slice(&v.rgba);
                w.set_cam_img(Image::from_rgba8(buf));
            }
            if let Some(e) = k.fehler() { c.kamera = None; w.set_cam_error(ss(e)); return; }
            let codes = k.codes();
            if let Some(code) = codes.iter().find(|x| totp::parse_uri(x).is_some() || totp::einzelkonto(x).is_some()) {
                let code = code.clone();
                self.cam_close();
                self.ed_totp_set(&code);
                self.snack(self.t("totpFromCamera"), None);
                return;
            }
            let mut neu = false;
            for x in codes.into_iter().filter(|x| totp::is_migration(x)) {
                if !c.sammel.contains(&x) { c.sammel.push(x); neu = true; }
            }
            if neu {
                let mut s = MigSammlung::default();
                for x in &c.sammel { if let Some(t) = totp::parse_migration(x) { s.add(t); } }
                let n = s.konten().len();
                w.set_cam_error(ss(self.tf("gaCamMany", &[("n", &n.to_string())])));
                w.set_cam_all(ss(self.t("gaCamAll")));
            }
        }
    }

    /// „Alle Konten übernehmen“: weiter in der Authenticator-Übernahme des Tresors, mit den schon gelesenen Codes.
    pub(crate) fn cam_all(&mut self) {
        let Some(vi) = self.ed.as_ref().map(|e| e.vi) else { return };
        let sammel = self.cam.as_ref().map(|c| c.sammel.clone()).unwrap_or_default();
        self.cam_close();
        if !self.ga_start(vi) { return; }
        if let Some(st) = self.ga.as_mut() { st.gelesen.extend(sammel.iter().cloned()); }
        self.ga_codes(sammel, None);
        #[cfg(any(windows, target_os = "linux"))]
        if self.ga.as_ref().is_some_and(|g| !g.sammlung.vollstaendig()) { self.ga_cam_start(); }
    }

    /// Knopf „Mit der Kamera lesen“ bzw. „Kamera aus“.
    pub(crate) fn ga_cam(&mut self) {
        #[cfg(any(windows, target_os = "linux"))]
        {
            if self.ga.as_ref().is_some_and(|g| g.kamera.is_some()) { self.ga_cam_stop(); } else { self.ga_cam_start(); }
        }
    }

    #[cfg(any(windows, target_os = "linux"))]
    fn ga_cam_start(&mut self) {
        let Some(st) = self.ga.as_mut() else { return };
        st.kamera = Some(crate::kamera::Kamera::start());
        let w = self.w();
        w.set_im_error(ss(""));
        w.set_im_cam_on(true);
        self.ga_cam_hint();
    }

    pub(crate) fn ga_cam_stop(&mut self) {
        #[cfg(any(windows, target_os = "linux"))]
        if let Some(st) = self.ga.as_mut() { st.kamera = None; }
        let w = self.w();
        w.set_im_cam_on(false);
        w.set_im_cam_img(Image::default());
    }

    #[cfg(any(windows, target_os = "linux"))]
    fn ga_cam_hint(&self) {
        let Some(st) = self.ga.as_ref() else { return };
        let s = &st.sammlung;
        let h = match s.fehlende().first() {
            Some(n) if s.gelesen() > 0 => self.tf("gaScanNext", &[("n", &n.to_string()), ("total", &s.gesamt().to_string())]),
            None if s.gelesen() > 0 => self.t("gaCamMore"),
            _ => self.t("gaCamHint"),
        };
        self.w().set_im_cam_hint(ss(h));
    }

    /// Zeitgeber der Oberfläche (alle 100 ms, solange die Kamera läuft): Vorschau zeigen, neue QR-Codes aufnehmen.
    pub(crate) fn ga_cam_tick(&mut self) {
        #[cfg(any(windows, target_os = "linux"))]
        {
            let w = self.w();
            let Some(st) = self.ga.as_mut() else { self.ga_cam_stop(); return };
            // Im Oberflächentest gibt es keine Kamera; die Ansicht bleibt für das Testbild stehen.
            let Some(k) = st.kamera.as_ref() else { if !cfg!(test) { self.ga_cam_stop(); } return };
            if let Some(v) = k.vorschau() {
                let mut buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(v.breite, v.hoehe);
                buf.make_mut_bytes().copy_from_slice(&v.rgba);
                w.set_im_cam_img(Image::from_rgba8(buf));
            }
            let fehler = k.fehler();
            let neu: Vec<String> = k.codes().into_iter().filter(|c| totp::is_migration(c) && !st.gelesen.contains(c)).collect();
            let fremd = neu.is_empty() && !k.laeuft();
            if let Some(e) = fehler {
                self.ga_cam_stop();
                w.set_im_error(ss(e));
                return;
            }
            if fremd { self.ga_cam_stop(); return; }
            if neu.is_empty() { return; }
            let mut neu = neu;
            neu.dedup();
            st.gelesen.extend(neu.iter().cloned());
            self.ga_codes(neu, None);
            // Nach einem vollständigen Export läuft die Kamera weiter: Große Sammlungen werden am besten in mehreren
            // kleinen Exporten (wenige Konten je QR-Code) übertragen, die Laptopkameras lesen grobe Codes viel sicherer.
            self.w().set_im_file(ss(self.t("gaCamDone")));
            self.ga_cam_hint();
        }
    }

    /// Fenster leer öffnen (ohne Zwischenablage und Bildauswahl; so auch im Oberflächentest).
    pub(crate) fn ga_start(&mut self, vi: usize) -> bool {
        if vi >= self.vaults.len() { return false; }
        self.im = None;
        let w = self.w();
        w.set_im_kind(3);
        w.set_im_vault(ss(self.vaults[vi].v.name()));
        w.set_im_file(ss(""));
        w.set_im_error(ss(""));
        w.set_im_info(ss(""));
        w.set_im_ready(false);
        w.set_im_cloud(false);
        w.set_im_nokey(0);
        w.set_im_rows(ModelRc::new(VecModel::from(vec![])));
        w.set_im_wl_rows(model(vec![]));
        w.set_im_cam_on(false);
        w.set_im_cam_img(Image::default());
        w.set_im_cam_hint(ss(""));
        w.set_im_button(ss(self.tf("gaRun", &[("n", "0")])));
        // Zielordner für neue Zugänge: oberste Ebene, dann alle Ordner
        let mut ziele = vec![String::new()];
        let mut namen = vec![self.t("folderTop")];
        let fs = self.vaults[vi].v.folders();
        let mut paare: Vec<(String, String)> = fs.iter().map(|f| (self.folder_path_pub(vi, &f.uuid), f.uuid.clone())).collect();
        paare.sort_by_key(|(p, _)| p.to_lowercase());
        for (p, u) in paare { namen.push(p); ziele.push(u); }
        w.set_im_targets(smodel(namen));
        w.set_im_target(0);
        w.set_im_open(true);
        self.im_vi = vi;
        self.ga = Some(GaState { vi, sammlung: MigSammlung::default(), plan: UPlan::default(), dateien: vec![], ziele, gelesen: vec![],
                                 #[cfg(any(windows, target_os = "linux"))] kamera: None });
        true
    }

    /// Bilder wählen (mehrere möglich) und ihre QR-Codes aufnehmen.
    pub(crate) fn ga_choose(&mut self) {
        let Some(ps) = rfd::FileDialog::new().set_title(self.t("gaPickImages")).add_filter(self.t("wlImages"), &["png", "jpg", "jpeg", "webp", "bmp"]).pick_files() else { return };
        if ps.is_empty() { return; }
        let mut codes = vec![];
        let mut fehler = None;
        for p in &ps {
            match codes_aus_datei(p) { Ok(c) => codes.extend(c), Err(e) => fehler = Some(e) }
        }
        let name = if ps.len() == 1 { ps[0].display().to_string() } else { self.tf("gaFiles", &[("n", &ps.len().to_string())]) };
        self.w().set_im_file(ss(name));
        if !codes.iter().any(|c| totp::is_migration(c)) {
            let w = self.w();
            w.set_im_error(ss(fehler.unwrap_or_else(|| self.t("gaNoQr"))));
            return;
        }
        self.ga_codes(codes, Some(ps));
    }

    /// Gelesene QR-Codes in die Sammlung; Plan neu berechnen.
    pub(crate) fn ga_codes(&mut self, codes: Vec<String>, dateien: Option<Vec<PathBuf>>) {
        let Some(st) = self.ga.as_mut() else { return };
        let mut neu = 0;
        let mut kaputt = 0;
        for c in codes.iter().filter(|c| totp::is_migration(c)) {
            match totp::parse_migration(c) { Some(t) => { if st.sammlung.add(t) { neu += 1; } } None => kaputt += 1 }
        }
        if let Some(d) = dateien { for p in d { if !st.dateien.contains(&p) { st.dateien.push(p); } } }
        let vi = st.vi;
        let plan = ue::plan(st.sammlung.konten(), &self.vaults[vi].live, Some(&st.plan));
        st.plan = plan;
        let w = self.w();
        w.set_im_error(ss(if neu == 0 && kaputt > 0 { self.t("gaBroken") } else if neu == 0 { self.t("gaAlready") } else { String::new() }));
        self.ga_show();
    }

    fn ga_show(&mut self) {
        let Some(st) = self.ga.as_ref() else { return };
        let w = self.w();
        let rows: Vec<WlRow> = st.plan.zeilen.iter().map(|z| {
            let status = match &z.ziel {
                Ziel::Neu => self.t("gaStNew"),
                Ziel::Eintrag(_, t) => self.tf("gaStEntry", &[("title", t)]),
                Ziel::Vorhanden(_, t) => self.tf("gaStExists", &[("title", t)]),
                Ziel::NichtUnterstuetzt if z.konto.art == MigArt::Hotp => self.t("gaStHotp"),
                Ziel::NichtUnterstuetzt => self.t("gaStUnsupported"),
            };
            WlRow { ssid: ss(z.konto.anzeige()), status: ss(status), checked: z.take && z.moeglich(), enabled: z.moeglich() }
        }).collect();
        w.set_im_wl_rows(model(rows));
        let s = &st.sammlung;
        let mut info = vec![];
        if s.vollstaendig() {
            info.push(self.tf("gaComplete", &[("n", &s.gesamt().to_string())]));
        } else {
            let fehlt: Vec<String> = s.fehlende().iter().map(u32::to_string).collect();
            info.push(self.tf("gaProgress", &[("read", &s.gelesen().to_string()), ("total", &s.gesamt().to_string()), ("missing", &fehlt.join(", "))]));
        }
        if st.plan.hotp() > 0 { info.push(self.tf("gaHotpNote", &[("n", &st.plan.hotp().to_string())])); }
        w.set_im_info(ss(info.join(" ")));
        w.set_im_lines(st.plan.zeilen.len() as i32);
        w.set_im_new(st.plan.neu() as i32);
        w.set_im_same(st.plan.vorhanden() as i32);
        w.set_im_differs(st.plan.ergaenzt() as i32);
        w.set_im_ready(!st.plan.zeilen.is_empty());
        w.set_im_button(ss(self.tf("gaRun", &[("n", &st.plan.angehakt().to_string())])));
    }

    pub(crate) fn ga_toggle(&mut self, i: i32, on: bool) {
        let Some(st) = self.ga.as_mut() else { return };
        st.plan.setzen(i.max(0) as usize, on);
        self.ga_show();
    }

    pub(crate) fn ga_all(&mut self, on: bool) {
        let Some(st) = self.ga.as_mut() else { return };
        st.plan.alle(on);
        self.ga_show();
    }

    pub(crate) fn ga_run(&mut self) {
        let Some(mut st) = self.ga.take() else { return };
        let w = self.w();
        if st.plan.angehakt() == 0 { self.ga = Some(st); return; }
        #[cfg(any(windows, target_os = "linux"))]
        { st.kamera = None; }
        w.set_im_cam_on(false);
        if !st.sammlung.vollstaendig() && w.get_im_error().as_str() != self.t("gaIncomplete") {
            // Erst nachfragen (zweiter Klick übernimmt trotzdem): fehlende QR-Codes gehen sonst verloren.
            w.set_im_error(ss(self.t("gaIncomplete")));
            self.ga = Some(st);
            return;
        }
        let vi = st.vi;
        let folder = st.ziele.get(w.get_im_target().max(0) as usize).cloned().unwrap_or_default();
        let o = &mut self.vaults[vi];
        let (ops, neu, erg) = ue::build_ops(&st.plan, &mut o.v, &o.live, &folder);
        let r = o.v.import_batch(&ops).map(|_| ());
        let ok = r.is_ok();
        w.set_im_open(false);
        self.after_change(vi, r);
        if !ok { return; }
        let msg = self.tf("gaDone", &[("new", &neu.to_string()), ("upd", &erg.to_string())]);
        if st.dateien.is_empty() {
            self.snack(msg, None);
        } else {
            let msg = format!("{msg} {}", self.t("gaImagesDelete"));
            self.snack(msg, Some(SnackAct::TrashFile(st.dateien.clone())));
        }
    }
}
