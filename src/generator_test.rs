//! Tests zu Vorlagen und Designgenerator (generator_ui.rs) mit der PC-Oberfläche.

mod tests {
    use crate::*;
    use crate::generator_ui::*;

    #[test]
    fn zahlen_lesen() {
        assert_eq!(zahl("12,5"), Some(12.5));
        assert_eq!(zahl(" 3 mm"), Some(3.0));
        assert_eq!(zahl("x"), None);
        assert_eq!(mm_text(10.2), "10,2");
        assert_eq!(mm_text(4.0), "4");
    }

    #[test]
    fn alle_felder_uebersetzt() {
        for (_, k) in FELDER { assert!(i18n::has(k), "Übersetzung fehlt: {k}"); }
        for i in 0..vorlagen::SCHRIFTEN.len() { assert!(i18n::has(&format!("genFont{i}"))); }
    }
}

/// Bedient Übersicht und Designgenerator unsichtbar im Speicher (kein Fenster) und legt PNG-Bilder ab.
/// PowerShell: `$env:CARDFOLD_PROBE = "<leerer Ordner>"; cargo test -j 2 --bin Cardfold -- --ignored generator_im_speicher`
mod im_speicher {
    use crate::*;
    use crate::generator_ui::*;
    use crate::vorlagen::{Kasten, Vorlage};
    use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
    use slint::platform::{EventLoopProxy, Platform, PointerEventButton, WindowAdapter, WindowEvent};
    use std::sync::{Arc, Mutex};

    const BREIT: u32 = 1280;
    const HOCH: u32 = 820;
    type Auftraege = Arc<Mutex<Vec<Box<dyn FnOnce() + Send>>>>;

    struct Post(Auftraege);
    impl EventLoopProxy for Post {
        fn quit_event_loop(&self) -> Result<(), slint::EventLoopError> { Ok(()) }
        fn invoke_from_event_loop(&self, e: Box<dyn FnOnce() + Send>) -> Result<(), slint::EventLoopError> { self.0.lock().unwrap().push(e); Ok(()) }
    }

    struct Buehne { fenster: Rc<MinimalSoftwareWindow>, vergeben: std::cell::Cell<bool>, post: Auftraege, start: Instant, bilder: PathBuf }

    impl Platform for Buehne {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
            // Das Symbol im Infobereich bekommt ein eigenes Fenster (siehe oberflaeche_test.rs).
            Ok(if self.vergeben.replace(true) { MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer) } else { self.fenster.clone() })
        }
        fn duration_since_start(&self) -> Duration { self.start.elapsed() }
        fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> { Some(Box::new(Post(self.post.clone()))) }
        fn run_event_loop(&self) -> Result<(), slint::PlatformError> { ablauf(self); Ok(()) }
    }

    impl Buehne {
        fn warten(&self) {
            for _ in 0..4 {
                std::thread::sleep(Duration::from_millis(100));
                let a: Vec<_> = self.post.lock().unwrap().drain(..).collect();
                for f in a { f(); }
                slint::platform::update_timers_and_animations();
                self.zeichnen();
            }
        }
        fn zeichnen(&self) -> Vec<slint::Rgb8Pixel> {
            let mut p = vec![slint::Rgb8Pixel::default(); (BREIT * HOCH) as usize];
            self.fenster.request_redraw();
            self.fenster.draw_if_needed(|r| { r.render(&mut p, BREIT as usize); });
            p
        }
        fn bild(&self, name: &str) {
            self.warten();
            let p = self.zeichnen();
            let mut pix = resvg::tiny_skia::Pixmap::new(BREIT, HOCH).unwrap();
            for (o, x) in pix.data_mut().chunks_mut(4).zip(p) { o.copy_from_slice(&[x.r, x.g, x.b, 255]); }
            std::fs::write(self.bilder.join(format!("{name}.png")), pix.encode_png().unwrap()).unwrap();
        }
        fn maus(&self, ev: WindowEvent) { self.fenster.dispatch_event(ev); slint::platform::update_timers_and_animations(); }
        /// Ziehen mit gedrückter linker Taste von a nach b (in Schritten).
        fn ziehen(&self, a: (f32, f32), b: (f32, f32)) {
            let pos = |x: f32, y: f32| slint::LogicalPosition::new(x, y);
            self.maus(WindowEvent::PointerMoved { position: pos(a.0, a.1) });
            self.maus(WindowEvent::PointerPressed { position: pos(a.0, a.1), button: PointerEventButton::Left });
            for s in 1..=8 {
                let f = s as f32 / 8.0;
                self.maus(WindowEvent::PointerMoved { position: pos(a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f) });
            }
            self.maus(WindowEvent::PointerReleased { position: pos(b.0, b.1), button: PointerEventButton::Left });
            self.warten();
        }
    }

    fn app<R>(f: impl FnOnce(&mut App) -> R) -> R {
        let s = APP.with(|a| a.borrow().as_ref().and_then(Weak::upgrade)).expect("App läuft");
        let mut a = s.borrow_mut();
        f(&mut a)
    }

    fn kasten(i: usize) -> Kasten { mit_gen(|g| g.t.seite(g.hinten).kaesten[i].clone()).unwrap() }

    fn ablauf(b: &Buehne) {
        b.warten();
        for _ in 0..100 { if app(|a| !a.vaults.is_empty()) { break; } b.warten(); }
        assert!(app(|a| !a.vaults.is_empty()), "Tresor nicht geöffnet");

        // Übersicht „Vorlagen“ über den Knopf der Kartentyp-Seite
        app(|a| a.nav_foot("templates"));
        b.warten();
        let w = app(|a| a.w());
        assert_eq!(w.get_content().as_str(), "templates");
        assert!(w.global::<Dg>().get_templates().row_count() >= 8);
        b.bild("g1_vorlagen");

        // Deutscher Reisepass im Generator
        w.global::<Dg>().invoke_open_template(0);
        b.warten();
        assert!(w.global::<Dg>().get_open());
        b.bild("g2_generator");

        // Kasten „1. Name“ (Nr. 7) wählen und ziehen: Lage danach im Raster 2 mm
        let i = mit_gen(|g| g.t.vorn.kaesten.iter().position(|k| k.feld == "Surname")).flatten().unwrap();
        let k = kasten(i);
        let d = w.global::<Dg>();
        // Linke obere Ecke des Kastens auf dem Bildschirm suchen: erster Punkt, an dem ein Klick ihn wählt.
        let klick = |x: f32, y: f32| {
            let p = slint::LogicalPosition::new(x, y);
            b.maus(WindowEvent::PointerMoved { position: p });
            b.maus(WindowEvent::PointerPressed { position: p, button: PointerEventButton::Left });
            b.maus(WindowEvent::PointerReleased { position: p, button: PointerEventButton::Left });
            d.get_sel() == i as i32
        };
        let mut start = None;
        'suche: for y in (90..720).step_by(3) {
            for x in (24..940).step_by(3) {
                if klick(x as f32, y as f32) { start = Some((x as f32, y as f32)); break 'suche; }
            }
        }
        let (x0, y0) = start.expect("Kasten „Name“ nicht gefunden");
        // Maßstab: rechte Kante des Kastens in derselben Zeile
        let mut x1 = x0;
        while klick(x1 + 1.0, y0 + 2.0) { x1 += 1.0; }
        let skala = (x1 + 1.0 - x0) / k.b as f32;
        assert!(skala > 2.0, "Maßstab {skala}");
        b.ziehen((x0 + 10.0, y0 + 5.0), (x0 + 10.0 + 6.0 * skala, y0 + 5.0 + 4.0 * skala));
        let k2 = kasten(i);
        assert!(k2.x > k.x && k2.y > k.y, "Kasten nicht verschoben: {:?} → {:?}", (k.x, k.y), (k2.x, k2.y));
        assert!((k2.x / vorlagen::RASTER).fract().abs() < 1e-9 && (k2.y / vorlagen::RASTER).fract().abs() < 1e-9, "nicht im Raster");
        b.bild("g3_gezogen");

        // Anfasser unten rechts: schmaler und höher ziehen
        let ex = x0 + ((k2.x + k2.b - k.x) as f32) * skala - 1.0;
        let ey = y0 + ((k2.y + k2.h - k.y) as f32) * skala - 1.0;
        b.ziehen((ex, ey), (ex - 10.0 * skala, ey + 4.0 * skala));
        let k3 = kasten(i);
        assert!(k3.b < k2.b && k3.h > k2.h, "Größe nicht geändert: {:?} → {:?}", (k2.b, k2.h), (k3.b, k3.h));
        b.bild("g4_groesse");

        // Eigenschaft rechts: Schriftgröße
        d.invoke_prop("size".into(), "3,5".into());
        b.warten();
        assert_eq!(kasten(i).groesse, 3.5);

        // Speichern: eigene JSON-Vorlage im Ordner „vorlagen“
        d.invoke_save();
        b.warten();
        let dateien: Vec<_> = std::fs::read_dir(vorlagen::ordner()).unwrap().flatten().collect();
        assert_eq!(dateien.len(), 1, "genau eine gespeicherte Vorlage");
        let t = Vorlage::lesen(&std::fs::read_to_string(dateien[0].path()).unwrap()).unwrap();
        assert_eq!(t.id, "de-reisepass");
        assert_eq!(t.vorn.kaesten[i].groesse, 3.5);
        b.bild("g5_gespeichert");
        d.invoke_close();
        b.warten();
        assert!(!d.get_open());
        b.bild("g6_vorlagen_eigene");
        let gespeichert = vorlagen::alle().into_iter().find(|t| t.id == "de-reisepass").unwrap();
        assert!(gespeichert.eigene && gespeichert.aktiv, "bearbeitete eingebaute Vorlage bleibt aktiv");

        // Neue Vorlage (Kopie): inaktiv; Schließen ohne Speichern fragt nach
        d.invoke_new_template();
        b.warten();
        assert!(!d.get_t_active(), "Kopien starten inaktiv");
        d.invoke_side_changed(1);
        b.bild("g7_neu_rueckseite");
        d.invoke_close();
        b.warten();
        assert!(d.get_open() && d.get_ask_close(), "Abbrechen mit ungespeicherten Änderungen muss nachfragen");
        b.bild("g8_nachfrage");
        d.invoke_close_answer("save".into());
        b.warten();
        assert!(!d.get_open());
        let kopie = vorlagen::alle().into_iter().find(|t| t.id.starts_with("eigene-")).expect("Kopie gespeichert");
        assert!(!kopie.aktiv);
        assert_eq!(vorlagen::passend("", doks::DocKind::IdCard).unwrap().id, "allgemein-ausweis", "inaktive Kopie hat keinen Vorrang");
        b.bild("g9_vorlagen_kopie");
    }

    #[test]
    #[ignore]
    fn generator_im_speicher() {
        let ordner = PathBuf::from(std::env::var_os("CARDFOLD_PROBE").expect("CARDFOLD_PROBE: leerer Ordner"));
        let lauf = ordner.join(format!("lauf-{}", std::process::id()));
        std::fs::create_dir_all(&lauf).unwrap();
        let tresor = lauf.join("Probe.kdbx");
        Vault::create(&tresor, "nur-zum-testen-1", "Probe").unwrap();
        // SAFETY: der Test läuft allein, bevor weitere Threads die Umgebung lesen.
        unsafe {
            for k in ["APPDATA", "LOCALAPPDATA", "TEMP", "TMP", "TMPDIR"] { std::env::set_var(k, &lauf); }
            std::env::set_var("CARDFOLD_VORLAGEN", lauf.join("vorlagen"));
            std::env::set_var("CARDFOLD_OPEN", &tresor);
            std::env::set_var("CARDFOLD_PW", "nur-zum-testen-1");
        }
        let fenster = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        fenster.set_size(slint::PhysicalSize::new(BREIT, HOCH));
        let buehne = Buehne { fenster, vergeben: Default::default(), post: Arc::default(), start: Instant::now(), bilder: lauf };
        slint::platform::set_platform(Box::new(buehne)).expect("Plattform");
        crate::main();
    }
}
