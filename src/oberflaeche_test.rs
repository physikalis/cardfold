//! Bedient die echte Oberfläche unsichtbar im Speicher (kein Fenster, keine echten Daten)
//! und legt Bilder ab. Nur offizielle Testkartennummern und erfundene Namen.
//!
//! PowerShell: `$env:CARDFOLD_PROBE = "<leerer Ordner>"; cargo test -j 2 --bins -- --ignored oberflaeche`

use super::*;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{EventLoopProxy, Platform, PointerEventButton, WindowAdapter, WindowEvent};
use std::sync::{Arc, Mutex};

const BREIT: u32 = 1280;
const HOCH: u32 = 3300;

type Auftraege = Arc<Mutex<Vec<Box<dyn FnOnce() + Send>>>>;

struct Briefkasten(Auftraege);

impl EventLoopProxy for Briefkasten {
    fn quit_event_loop(&self) -> Result<(), slint::EventLoopError> { Ok(()) }
    fn invoke_from_event_loop(&self, e: Box<dyn FnOnce() + Send>) -> Result<(), slint::EventLoopError> {
        self.0.lock().unwrap().push(e);
        Ok(())
    }
}

struct Buehne { fenster: Rc<MinimalSoftwareWindow>, vergeben: std::cell::Cell<bool>, post: Auftraege, start: Instant, bilder: PathBuf, ablauf: fn(&Buehne) }

impl Platform for Buehne {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        // Nur das Hauptfenster wird gezeichnet. Das Symbol im Infobereich verlangt ein eigenes, sonst verdrängt es dessen Inhalt.
        Ok(if self.vergeben.replace(true) { MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer) } else { self.fenster.clone() })
    }
    fn duration_since_start(&self) -> Duration { self.start.elapsed() }
    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> { Some(Box::new(Briefkasten(self.post.clone()))) }
    fn run_event_loop(&self) -> Result<(), slint::PlatformError> {
        (self.ablauf)(self);
        Ok(())
    }
}

impl Buehne {
    /// Liegengebliebene Aufträge, Zeitgeber und Animationen abarbeiten.
    fn warten(&self) {
        for _ in 0..4 {
            std::thread::sleep(Duration::from_millis(120));
            let a: Vec<_> = self.post.lock().unwrap().drain(..).collect();
            for f in a { f(); }
            slint::platform::update_timers_and_animations();
            self.zeichnen();
        }
    }

    fn zeichnen(&self) -> Vec<slint::Rgb8Pixel> {
        let s = self.fenster.size();
        let mut p = vec![slint::Rgb8Pixel::default(); (s.width * s.height) as usize];
        self.fenster.request_redraw();
        self.fenster.draw_if_needed(|r| { r.render(&mut p, s.width as usize); });
        p
    }

    /// Fenstergröße ändern (z. B. schmal ≤ 820 px).
    fn groesse(&self, w: u32, h: u32) {
        self.fenster.set_size(slint::PhysicalSize::new(w, h));
        self.warten();
    }

    fn bild(&self, name: &str) {
        self.warten();
        let p = self.zeichnen();
        let s = self.fenster.size();
        let mut aus = format!("P6\n{} {}\n255\n", s.width, s.height).into_bytes();
        for x in p { aus.extend([x.r, x.g, x.b]); }
        std::fs::write(self.bilder.join(format!("{name}.ppm")), aus).unwrap();
    }

    fn taste(&self, text: SharedString) {
        self.fenster.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        self.fenster.dispatch_event(WindowEvent::KeyReleased { text });
    }

    fn tippen(&self, s: &str) {
        for c in s.chars() {
            self.taste(SharedString::from(c.to_string()));
            slint::platform::update_timers_and_animations();
        }
        self.warten();
    }

    fn klick(&self, x: f32, y: f32) {
        let position = slint::LogicalPosition::new(x, y);
        self.fenster.dispatch_event(WindowEvent::PointerMoved { position });
        self.fenster.dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
        self.fenster.dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
        self.warten();
    }
}

/// Kräftige Farbe, die sonst nirgends vorkommt: So findet der Test die Kartenfläche im gezeichneten Fenster.
fn marke(w: u32, h: u32) -> Image {
    let mut b = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(w, h);
    b.make_mut_slice().fill(slint::Rgba8Pixel { r: 255, g: 0, b: 255, a: 255 });
    Image::from_rgba8(b)
}

/// Echte Mausklicks auf jedes Datenfeld der offenen Karte (beide Seiten, groß oder in der Vergrößerung): kopiert wird der
/// Wert ohne Anzeigelücken, die Karte bleibt liegen. Ein Klick auf freie Fläche dreht sie um. Liefert die geprüften Felder.
fn kartenklicks(b: &Buehne, name: &str, zoom: bool) -> Vec<String> {
    let w = fenster();
    let mut geprueft = vec![];
    for _ in 0..2 {
        b.warten();
        let back = app(|a| a.detail_back);
        let hoch = if back { w.get_d_portrait_back() } else { w.get_d_portrait() };
        let m = if hoch { marke(200, 317) } else { marke(317, 200) };
        if zoom { w.set_zoom_front(m.clone()); w.set_zoom_back(m); }
        else if w.get_d_frames().row_count() > 0 { w.set_d_frames(model(card::flip_frames(&m, &m, 317, 19).into_iter().map(|i| if i.size().width > 0 { i } else { m.clone() }).collect())); if back { w.set_d_card_back(m); } else { w.set_d_card(m); } }
        else { w.set_d_card(m.clone()); w.set_d_card_back(m); }
        b.warten();
        let p = b.zeichnen();
        let breit = b.fenster.size().width as usize;
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
        for (i, c) in p.iter().enumerate() { if c.r > 250 && c.g < 5 && c.b > 250 { let (x, y) = (i % breit, i / breit); x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x + 1); y1 = y1.max(y + 1); } }
        assert!(x1 > x0 + 100 && y1 > y0 + 60, "{name}: Karte im Fenster nicht gefunden ({x0},{y0})–({x1},{y1})");
        let (kx, ky, kb, kh) = (x0 as f64, y0 as f64, (x1 - x0) as f64, (y1 - y0) as f64);
        app(|a| a.refresh_detail());
        if zoom { app(|a| a.zoom_open()); }
        b.warten();
        let (svg, felder, gekennzeichnet) = app(|a| a.offene_seite()).expect("offene Karte");
        let treffer = |fx: f64, fy: f64| crate::klickfeld::finden(card::texte_bei(&svg, fx, fy), &felder, gekennzeichnet).cloned();
        let klick = |fx: f64, fy: f64| b.klick((kx + fx * kb) as f32, (ky + fy * kh) as f32);
        let mut schon = HashSet::new();
        for (_, text, [l, o, r, u], k) in card::alle_texte(&svg) {
            let (fx, fy) = ((l + r) / 2.0 / k.0, (o + u) / 2.0 / k.1);
            let Some(f) = treffer(fx, fy).filter(|f| schon.insert(f.key.clone())) else { continue };
            app(|a| a.clip_value = None);
            klick(fx, fy);
            let ist = app(|a| a.clip_value.clone());
            assert_eq!(ist.as_deref(), Some(f.wert.as_str()), "{name}: Klick auf „{text}“ ({}) kopiert nicht", f.key);
            assert_eq!(app(|a| a.detail_back), back, "{name}: Klick auf „{text}“ dreht die Karte");
            if matches!(f.key.as_str(), "Card Number" | "IBAN") { assert!(!ist.unwrap().contains(char::is_whitespace), "{name}: {} mit Leerzeichen kopiert", f.key); }
            geprueft.push(f.key);
        }
        let (fx, fy) = (1..40).flat_map(|i| (1..25).map(move |j| (i as f64 / 40.0, j as f64 / 25.0))).find(|(x, y)| treffer(*x, *y).is_none()).expect("keine freie Fläche");
        app(|a| a.clip_value = None);
        klick(fx, fy);
        b.warten();
        assert_eq!(app(|a| a.detail_back), !back, "{name}: Klick auf freie Fläche dreht nicht");
        assert!(app(|a| a.clip_value.is_none()), "{name}: Klick auf freie Fläche kopiert");
    }
    geprueft
}

/// Wie `with_app`, aber sofort und mit Rückgabewert.
fn app<R>(f: impl FnOnce(&mut App) -> R) -> R {
    let s = APP.with(|a| a.borrow().as_ref().and_then(Weak::upgrade)).expect("App läuft");
    let mut a = s.borrow_mut();
    f(&mut a)
}

fn fenster() -> AppWindow { app(|a| a.w()) }

fn zeile(key: &str) -> i32 {
    app(|a| a.ed.as_ref().unwrap().rows.iter().position(|r| matches!(r, EdRow::Field(f, _) if f.key == key)).expect(key)) as i32
}

fn wert(key: &str) -> String { app(|a| a.ed.as_ref().unwrap().work.get(key).unwrap_or("").to_string()) }

/// Wert, den das Eingabefeld aus dem Modell bezieht.
fn im_feld(key: &str) -> String { fenster().get_ed_fields().row_data(zeile(key) as usize).unwrap().value.to_string() }

fn titel() -> String { fenster().get_ed_entry_title().to_string() }

/// Schlüssel der Editorzeilen in ihrer Reihenfolge; „“ = Titel.
fn reihenfolge() -> Vec<String> {
    app(|a| a.ed.as_ref().unwrap().rows.iter().filter_map(|r| match r {
        EdRow::Field(f, _) => Some(f.key.clone()), EdRow::Title => Some(String::new()), _ => None }).collect())
}

fn netz_waehlen(netz: &str) {
    let i = zeile("Network");
    let k = templates::NETWORKS.iter().position(|n| *n == netz).unwrap() as i32 + 1;
    fenster().invoke_ed_field_index(i, k);
}

fn drehbuch(b: &Buehne) {
    b.warten();
    for _ in 0..100 {
        if app(|a| !a.vaults.is_empty()) { break; }
        b.warten();
    }
    assert!(app(|a| !a.vaults.is_empty()), "Tresor nicht geöffnet");
    // Der Leerlauf-Rückweg misst die echte Untätigkeit am PC; im Test abschalten.
    app(|a| a.st.discreet_secs = 0);

    // 1. Neue Karte: Reihenfolge und Schreibmarke
    fenster().invoke_new_entry();
    b.warten();
    // 5.10: Reihenfolge wie im Kartentyp, Bezeichnung hinter dem Produkt
    assert_eq!(reihenfolge()[..6], ["Card Number", "Issuer", "Product", "", "Card Kind", "Network"]);
    b.bild("01_neu");

    // 2. Nummer tippen: die Tasten müssen ohne Klick im Nummernfeld landen
    b.tippen("4000056655665556");
    assert_eq!(wert("Card Number"), "4000056655665556", "Schreibmarke nicht im Nummernfeld");
    assert_eq!(wert("Network"), "visa");
    assert_eq!(wert("Block Hotline Domestic"), "116 116");
    b.bild("02_nummer");

    // 3. Bankauswahl: suchen und mit der Eingabetaste wählen
    fenster().invoke_ed_field_choose(zeile("Issuer"));
    b.bild("03_bankliste");
    b.tippen("banco de crédito");
    b.bild("04_suche");
    b.taste("\n".into());
    b.warten();
    assert!(!fenster().get_wahl_open(), "Auswahl noch offen");
    assert_eq!(wert("Issuer"), "BCP");
    assert_eq!(wert("Product"), "Visa");
    assert_eq!(wert("Block Hotline Domestic"), "(01) 311-9898");
    assert_eq!(titel(), "BCP Visa");
    b.bild("05_bcp");

    // Von Hand Gewähltes bleibt, auch wenn sich Nummer oder Bank ändern
    netz_waehlen("maestro");
    assert_eq!(wert("Network"), "maestro");
    b.bild("06_netz_warnung");
    netz_waehlen("visa");
    fenster().invoke_ed_save();
    b.warten();
    b.bild("07_gespeichert");

    // 4. Deutsche Bank: je Kartenart eigene Nummern
    fenster().invoke_new_entry();
    b.warten();
    b.tippen("4242424242424241");
    fenster().invoke_ed_field_choose(zeile("Issuer"));
    b.warten();
    b.tippen("deutsche bank");
    b.taste("\n".into());
    b.warten();
    assert_eq!(wert("Issuer"), "Deutsche Bank");
    assert_eq!(wert("Block Hotline Domestic"), "116 116");
    b.bild("08_deutsche");
    fenster().invoke_ed_field_choose(zeile("Block Hotline Domestic"));
    b.bild("09_nummernwahl");
    fenster().invoke_wahl_gewaehlt(1);
    b.warten();
    assert_eq!(wert("Block Hotline Domestic"), "069 910-10035");
    // Gewählte Nummer übersteht weitere Änderungen an der Kartennummer …
    let ziffern = app(|a| a.ed.as_ref().unwrap().work.get("Card Number").unwrap().to_string());
    fenster().invoke_ed_field_edited(zeile("Card Number"), ziffern.into());
    assert_eq!(wert("Block Hotline Domestic"), "069 910-10035");
    // … gehört aber zur Bank: beim Wechsel geht sie mit.
    fenster().invoke_ed_field_edited(zeile("Issuer"), "BCP".into());
    b.warten();
    assert_eq!(wert("Block Hotline Domestic"), "(01) 311-9898");
    assert_eq!(titel(), "BCP Visa");

    // 5. Freie Bezeichnung: nichts von anderen Banken übernehmen
    fenster().invoke_ed_field_edited(zeile("Issuer"), "Erikas Bank".into());
    b.warten();
    assert_eq!(wert("Issuer"), "Erikas Bank");
    assert_eq!(wert("Block Hotline Domestic"), "116 116");
    assert_eq!(wert("URL"), "");
    assert_eq!(im_feld("Block Hotline Domestic"), "116 116");
    b.bild("10_freie_bank");

    // Geleertes Feld, danach derselbe Vorschlag: er muss wieder im Eingabefeld ankommen.
    fenster().invoke_ed_field_edited(zeile("Issuer"), "BCP".into());
    b.warten();
    fenster().invoke_ed_field_edited(zeile("Block Hotline Domestic"), "".into());
    b.warten();
    assert_eq!(im_feld("Block Hotline Domestic"), "");
    fenster().invoke_ed_field_edited(zeile("Card Number"), "4000056655665556".into());
    b.warten();
    assert_eq!(wert("Block Hotline Domestic"), "(01) 311-9898");
    assert_eq!(im_feld("Block Hotline Domestic"), "(01) 311-9898");
    b.bild("10b_wieder_gefuellt");
    app(|a| a.close_editor());

    // 6. Älterer Eintrag mit früherem Banknamen: Hinweis, ansehen, übernehmen
    app(|a| {
        let mut e = a.vaults[0].v.new_entry("credit_card");
        e.title = "Barclays Visa".into();
        e.set("Issuer", "Barclays");
        e.set("Cardholder", "ERIKA MUSTERFRAU");
        e.set("Card Number", "4242424242424242");
        e.set("Network", "visa");
        a.vaults[0].v.upsert(&e).unwrap();
        a.selected = Some((a.vaults[0].v.path.clone(), e.uuid.clone()));
        a.after_change(0, Ok(()));
        a.refresh_detail();
    });
    b.warten();
    assert!(fenster().get_d_neuigkeit(), "kein Hinweis");
    b.bild("11_hinweis");
    fenster().invoke_neu_zeigen();
    b.bild("12_vorher_nachher");
    fenster().invoke_neu_ergebnis(1);
    b.warten();
    let rest = app(|a| { let (vi, e) = a.selected_entry().unwrap(); let t = a.vaults[vi].type_of(&e.type_id);
        a.abweichungen(&e, &t).iter().map(|x| format!("{}: {:?} -> {:?}", x.schluessel, x.vorher, x.nachher)).collect::<Vec<_>>() });
    assert!(!fenster().get_d_neuigkeit(), "Hinweis bleibt nach dem Übernehmen: {rest:?}");
    assert_eq!(app(|a| a.selected_entry().unwrap().1.get("Issuer").unwrap().to_string()), "easybank");

    // Ablehnen: derselbe Hinweis kommt nicht wieder.
    app(|a| {
        let (vi, mut e) = a.selected_entry().unwrap();
        e.set("Issuer", "Barclays");
        a.vaults[vi].v.upsert(&e).unwrap();
        a.after_change(vi, Ok(()));
        a.refresh_detail();
    });
    b.warten();
    assert!(fenster().get_d_neuigkeit());
    fenster().invoke_neu_ergebnis(0);
    b.warten();
    assert!(!fenster().get_d_neuigkeit());

    // Beide behalten: die veraltete Sperrnummer wird ersetzt, die alte steht danach in den Notizen.
    app(|a| {
        let mut e = a.vaults[0].v.new_entry("credit_card");
        e.title = "Pichincha Visa".into();
        e.set("Issuer", "Banco Pichincha Perú");
        e.set("Cardholder", "ERIKA MUSTERFRAU");
        e.set("Block Hotline Domestic", "0801-00222");
        e.set("Notes", "Meine Notiz");
        a.vaults[0].v.upsert(&e).unwrap();
        a.selected = Some((a.vaults[0].v.path.clone(), e.uuid.clone()));
        a.after_change(0, Ok(()));
        a.refresh_detail();
    });
    b.warten();
    assert!(fenster().get_d_neuigkeit(), "kein Hinweis zur alten Sperrnummer");
    fenster().invoke_neu_zeigen();
    b.bild("12b_quelle_beide_behalten");
    fenster().invoke_neu_ergebnis(2);
    b.warten();
    let (nummer, notiz) = app(|a| { let e = a.selected_entry().unwrap().1; (e.get("Block Hotline Domestic").unwrap().to_string(), e.get("Notes").unwrap().to_string()) });
    assert_eq!(nummer, "01 612-2222");
    assert!(notiz.starts_with("Meine Notiz") && notiz.contains("0801-00222") && notiz.contains("01 612-2222"), "{notiz}");
    assert!(!fenster().get_d_neuigkeit(), "Hinweis bleibt nach „Beide behalten“");

    // 7. Einstellungen
    app(|a| a.go(Target::Settings));
    b.bild("13_einstellungen");
    let w = fenster();
    assert!(w.get_st_bankdaten_bereit(), "Import muss möglich sein");
    // Bedarfsliste: Designs und Logos der Karten, nichts aus dem Tresor; importierte Logos lassen sich wieder löschen
    {
        // Zwei Karten bekommen dafür ein Bankdesign, das zweite kennt diese Fassung nicht (etwa aus einem fehlenden Paket).
        let (liste, logo) = app(|a| {
            let d = a.tpl.banks.iter().flat_map(|b| &b.products).map(|p| &p.design)
                .find(|d| d.id.starts_with("bank.") && crate::entwurf::design_logo_name(d).is_some()).expect("kein Bankdesign").clone();
            let mut fremd = d.clone();
            fremd.id = "bank.gibtesnicht.karte".into();
            let logo = crate::entwurf::design_logo_name(&d).unwrap();
            let id = d.id.clone();
            let mut neu = vec![fremd, d];
            let vorher: Vec<_> = a.vaults.iter().map(|o| o.live.clone()).collect();
            for e in a.vaults.iter_mut().flat_map(|o| o.live.iter_mut()).filter(|e| !e.in_trash && e.get("Card Number").is_some_and(|n| !n.trim().is_empty())) { e.design = neu.pop().or(e.design.take()); }
            assert!(neu.is_empty(), "Testkarten fehlen");
            let liste = a.bedarfsliste().expect("keine Bedarfsliste");
            for (o, v) in a.vaults.iter_mut().zip(vorher) { o.live = v; }
            assert!(liste.lines().any(|z| z == id) && liste.lines().any(|z| z == "bank.gibtesnicht.karte"), "Design fehlt: {liste}");
            (liste, logo)
        });
        let zeilen: Vec<&str> = liste.lines().collect();
        println!("Bedarfsliste: {zeilen:?}");
        assert_eq!(zeilen[0], "cardfold-bedarf 1");
        assert!(zeilen.contains(&logo.as_str()), "Banklogo {logo} fehlt");
        let geheim: Vec<String> = app(|a| a.vaults.iter().flat_map(|o| o.live.iter().flat_map(|e| ["Card Number", "Cardholder", "UserName", "Password", "IBAN"].map(|k| e.get(k).unwrap_or("").trim().to_string()))).filter(|v| !v.is_empty()).collect());
        assert!(!geheim.is_empty() && geheim.iter().all(|g| !liste.contains(g.as_str())), "Tresorinhalt in der Bedarfsliste");
        let datei = std::env::temp_dir().join(format!("cardfold-probe-logos-{}.svg", std::process::id()));
        std::fs::write(&datei, r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" viewBox="0 0 1000 1000"><g class="logo" inkscape:groupmode="layer" inkscape:label="probe logo"><svg viewBox="0 0 40 10" x="0" y="375" width="1000" height="250"><rect width="40" height="10" fill="#0a0"/></svg></g></svg>"##).unwrap();
        let da = || app(|a| a.logo_dir.as_deref().map(crate::logolager::logo_namen).unwrap_or_default()).contains(&"probe logo".to_string());
        assert!(!w.get_st_logos() && !da());
        app(|a| a.daten_uebernehmen(vec![datei.clone()], |_, _| true));
        assert!(w.get_st_logos() && da(), "Logo nicht importiert: {}", w.get_snack());
        b.bild("13o_einstellungen_logos");
        app(|a| a.logos_loeschen());
        assert!(!w.get_st_logos() && !da(), "importierte Logos nicht gelöscht");
        let _ = std::fs::remove_file(&datei);
    }
    for (i, seite) in ["appearance", "security", "expiry", "sync", "about"].iter().enumerate() {
        w.set_st_page((*seite).into());
        b.bild(&format!("13{}_einstellungen_{seite}", (b'a' + i as u8) as char));
    }
    for seite in ["browser", "backup"] {
        w.set_st_page(seite.into());
        b.bild(&format!("13e_einstellungen_{seite}"));
    }

    // 7b. Abgleich: eigenes WLAN des PCs zu und offen, dazu der Kopplungsdialog (ohne echtes Netz)
    w.set_sync_vault("Muster".into());
    let vorher = w.get_content();
    w.set_content("sync".into());
    b.bild("13k_abgleich");
    w.set_netz_name("Cardfold 1234".into());
    w.set_netz_passwort("Abcd2345Efgh6789".into());
    w.set_netz_qr(crate::sync_ui::qr_image("WIFI:T:WPA;S:Cardfold 1234;P:Abcd2345Efgh6789;;"));
    b.bild("13l_abgleich_eigenes_netz");
    w.set_pair_qr(crate::sync_ui::qr_image("cardfold-probe"));
    w.set_pair_code("123 456".into());
    w.set_pair_mode("host".into());
    b.bild("13m_koppeln_eigenes_netz");
    w.set_netz_name("".into());
    b.bild("13n_koppeln");
    w.set_pair_mode("".into());
    w.set_netz_passwort("".into());
    w.set_content(vorher);

    // 8. Weitere Eintragsarten anlegen (nur Musterdaten)
    let anlegen = |typ: &str, titel: &str, werte: &[(&str, &str)]| -> String {
        app(|a| {
            let mut e = a.vaults[0].v.new_entry(typ);
            e.title = titel.into();
            for (k, v) in werte { e.set(k, v); }
            a.vaults[0].v.upsert(&e).unwrap();
            a.after_change(0, Ok(()));
            format!("0::{}", e.uuid)
        })
    };
    let pass = anlegen("passport", "Reisepass Erika", &[("Issuing State", "D"), ("Document Number", "C01X00T47"), ("Surname", "Mustermann"),
        ("Given Names", "Erika"), ("Date of Birth", "12.08.1983"), ("Sex", "W"), ("Nationality", "DEUTSCH"), ("Place of Birth", "Berlin"),
        ("Issue Date", "01.03.2017"), ("Expiry Date", "28.02.2027"), ("Issuing Authority", "Stadt Köln")]);
    let wlan = anlegen("wifi", "Hotel Muster", &[("SSID", "Musternetz-5G"), ("Password", "Test-Kennwort 123"), ("Security", "WPA"), ("Valid Until", "01.01.2026")]);
    let yape = anlegen("payment_service", "Yape", &[("Provider", "yape"), ("Phone", "987 654 321"), ("Account Holder", "Erika Musterfrau")]);
    let _allz = anlegen("general_card", "Packstation", &[("Kundennummer", "123456789"), ("Barcode Value", "123456789"), ("Barcode Format", "code128")]);

    // 9. Diskrete Kacheln einer Kategorie, große Ansicht, Zoom
    // WLAN-Kategorie: Knopf „WLAN aus Windows übernehmen“ im Kopf, in anderen Kategorien nicht
    app(|a| { let p = a.vaults[0].v.path.clone(); a.go(Target::Section(p, "_wifi".into())); });
    b.bild("13f_wlan_kategorie");
    // Nur Windows gibt gespeicherte WLANs her, unter Linux fehlt der Knopf absichtlich
    assert_eq!(fenster().get_fh_wlan(), if cfg!(windows) { 0 } else { -1 }, "WLAN-Kategorie: Knopf „Aus Windows übernehmen“");
    // WLAN-Übernahme mit Musternetzen (nicht die echten Profile des Rechners): Auswahl zum An- und Abhaken
    app(|a| {
        let w = a.w(); w.set_im_kind(2); w.set_im_open(true); a.im_vi = 0;
        let netz = |n: &str, pw: Option<&str>, sec: &str| crate::wlan::Wlan { ssid: n.into(), password: pw.map(Into::into), security: sec.into(), hidden: false, ..Default::default() };
        let liste = vec![netz("Musternetz-5G", Some("Test-Kennwort 123"), "wpa2"), netz("Muster-Gast", None, "none"),
            netz("Muster-Buero", None, "wpa2"), netz("Muster-Cafe", Some("Test-Kennwort 9"), "wpa2"), netz("Muster-Hotel", Some("Test-Kennwort 7"), "wpa2")];
        a.wl_plan(liste, PathBuf::new());
    });
    b.bild("13g_wlan_auswahl");
    let zeilen = fenster().get_im_wl_rows();
    assert_eq!(zeilen.row_count(), 5, "WLAN-Auswahl: nicht alle Netze gelistet");
    app(|a| a.im_wl_all(false));
    assert!(fenster().get_im_wl_rows().iter().all(|r| !r.checked), "„Alle abwählen“ wirkt nicht");
    assert!(fenster().get_im_button().contains('0'), "Knopf zählt nach „Alle abwählen“ nicht 0");
    app(|a| a.im_wl_all(true));
    let ziel = fenster().get_im_wl_rows().iter().position(|r| r.ssid == "Muster-Cafe").unwrap() as i32;
    app(|a| a.im_wl_toggle(ziel, false));
    b.bild("13h_wlan_auswahl_teil");
    // Kleines Fenster: Liste schrumpft, Knopfleiste bleibt erreichbar (Fehler: verschwand beim Verkleinern)
    b.groesse(900, 560);
    b.bild("13i_wlan_klein");
    b.groesse(900, 420);
    b.bild("13j_wlan_sehr_klein");
    b.groesse(BREIT, HOCH);
    app(|a| a.im_run());
    let wlan_titel: Vec<String> = app(|a| a.vaults[0].live.iter().filter(|e| e.type_id == "wifi").map(|e| e.title.clone()).collect());
    assert!(wlan_titel.iter().any(|t| t == "Muster-Hotel") && !wlan_titel.iter().any(|t| t == "Muster-Cafe") && !wlan_titel.iter().any(|t| t == "Muster-Buero"),
        "WLAN-Übernahme hält sich nicht an die Haken: {wlan_titel:?}");
    app(|a| { let p = a.vaults[0].v.path.clone(); a.go(Target::Section(p, CARDS.into())); });
    assert_eq!(fenster().get_fh_wlan(), -1, "Knopf „Aus Windows übernehmen“ außerhalb von WLAN");
    b.bild("14_kacheln");
    // Bankkarten mit Lücken in gespeicherter Nummer und IBAN (wie aus anderen Programmen übernommen, auch geschützte Leerzeichen)
    for (titel, design) in [("Klickprobe", None), ("Klickprobe hochkant", Some("hoch")), ("Klickprobe gemischt", Some("gemischt"))] {
        let id = anlegen("credit_card", titel, &[("Issuer", "Musterbank"), ("Card Number", "4111 1111\u{a0}1111\u{202f}1111"), ("Cardholder", "ERIKA MUSTERFRAU"),
            ("Expiry", "08/29"), ("CVV", "123"), ("PIN", "1111"), ("IBAN", "DE89 3704 0044 0532 0130 00"), ("Network", "visa")]);
        if let Some(art) = design {
            let d = app(|a| a.tpl.base.iter().chain(a.tpl.banks.iter().flat_map(|b| b.products.iter().map(|p| &p.design))).find(|d| {
                let (v, h) = (d.side_orientation(false), d.side_orientation(true));
                v == Orientation::Portrait && (h == Orientation::Portrait) == (art == "hoch")
            }).cloned());
            let Some(d) = d else { continue };
            app(|a| { let u = id[3..].to_string(); let mut e = a.entry_at(0, &u).unwrap().clone(); e.design = Some(d); a.vaults[0].v.upsert(&e).unwrap(); a.after_change(0, Ok(())); });
        }
        app(|a| { a.detail_back = false; a.tile_clicked(&id); });
        let g = kartenklicks(b, titel, false);
        for k in ["Card Number", "Cardholder", "Expiry", "CVV"] { assert!(g.iter().any(|x| x == k), "{titel}: {k} nicht anklickbar: {g:?}"); }
        assert!(!g.iter().any(|k| k == "PIN"), "{titel}: PIN steht nicht auf der Karte");
        app(|a| a.zoom_open());
        let z = kartenklicks(b, &format!("{titel} (Vergrößerung)"), true);
        assert!(z.iter().any(|k| k == "Card Number") && z.iter().any(|k| k == "CVV"), "{titel} vergrößert: {z:?}");
        fenster().set_zoom_open(false);
        // Knöpfe unter der Karte: dieselbe Regel
        for (i, f) in fenster().get_d_card_fields().iter().enumerate() {
            app(|a| a.clip_value = None);
            fenster().invoke_d_copy(i as i32);
            b.warten();
            let v = app(|a| a.clip_value.clone()).unwrap_or_default();
            if f.key == "Card Number" { assert_eq!(v, "4111111111111111"); }
            if f.key == "IBAN" { assert_eq!(v, "DE89370400440532013000"); }
        }
    }
    app(|a| { a.detail_back = false; a.tile_clicked(&pass); });
    let g = kartenklicks(b, "Reisepass", false);
    for k in ["Document Number", "Surname", "Given Names", "Date of Birth", "Expiry Date", "MRZ"] { assert!(g.iter().any(|x| x == k), "Pass: {k} nicht anklickbar: {g:?}"); }
    app(|a| { a.detail_back = false; a.tile_clicked(&wlan); });
    let g = kartenklicks(b, "WLAN", false);
    for k in ["SSID", "Password"] { assert!(g.iter().any(|x| x == k), "WLAN: {k} nicht anklickbar: {g:?}"); }
    app(|a| { a.detail_back = false; a.tile_clicked(&yape); });
    let g = kartenklicks(b, "Bezahldienst", false);
    assert!(g.iter().any(|x| x == "Phone"), "Yape: Telefon nicht anklickbar: {g:?}");
    app(|a| { a.detail_back = false; a.tile_clicked(&pass); });
    b.bild("15_pass_gross");
    assert!(fenster().get_d_has_mrz(), "MRZ fehlt in der großen Ansicht");
    app(|a| a.zoom_open());
    b.bild("16_zoom");
    app(|a| a.w().set_zoom_open(false));
    app(|a| a.tile_clicked(&wlan));
    b.bild("17_wlan_abgelaufen");
    assert!(!fenster().get_d_banner_action().is_empty(), "kein Archiv-Vorschlag");
    app(|a| a.tile_clicked(&yape));
    assert!(fenster().get_d_has_app(), "Yape ohne „App öffnen“");
    // Kundenkarte mit Strichcode (EAN-13-Beispielnummer) auf der Rückseite
    let kunde = anlegen("customer_card", "Bonuskarte", &[("Issuer", "Mustermarkt"), ("Product", "Bonuskarte"), ("Cardholder", "ERIKA MUSTERFRAU"),
        ("Customer Number", "2401778831052"), ("Barcode Value", "2401778831052"), ("Barcode Format", "ean13")]);
    app(|a| { a.detail_back = false; a.tile_clicked(&kunde); });
    let g = kartenklicks(b, "Kundenkarte", false);
    assert!(g.iter().any(|x| x == "Customer Number"), "Kundenkarte: Nummer nicht anklickbar: {g:?}");
    app(|a| { a.detail_back = false; a.tile_clicked(&kunde); });
    assert!(fenster().get_d_is_code(), "Kundenkarte ohne „Code abspielen“");
    b.bild("17a_kundenkarte");
    fenster().invoke_d_flip();
    b.bild("17b_kundenkarte_rueck");
    app(|a| a.qr_big());
    assert!(fenster().get_code_open(), "Code abspielen öffnet nicht");
    b.bild("17c_code_abspielen");
    fenster().set_code_open(false);
    let mitglied = anlegen("membership", "Sportverein", &[("Issuer", "TSV Musterstadt 1898 e. V."), ("Cardholder", "ERIKA MUSTERFRAU"),
        ("Member Number", "M-2026-0471"), ("Expiry", "12/2027"), ("Barcode Value", "TSV*M-2026-0471"), ("Barcode Format", "qr")]);
    app(|a| a.tile_clicked(&mitglied));
    b.bild("17d_mitgliedsausweis");
    let appcode = anlegen("customer_card", "Kaffeekarte", &[("Issuer", "Musterkaffee"), ("Cardholder", "ERIKA MUSTERFRAU"),
        ("Customer Number", "0471 2026 1898"), ("Barcode Value", "MK*047120261898"), ("Barcode Format", "qr"), ("Code Design", "app"), ("Brand Color", "brown")]);
    app(|a| a.tile_clicked(&appcode));
    assert!(fenster().get_d_portrait(), "App-Code-Karte nicht hochkant");
    b.bild("17e_app_code");
    // Bearbeiten: Hausfarbe als Auswahl (gespeichert wird die Bezeichnung), Foto- und Logo-Knöpfe
    fenster().invoke_d_edit();
    assert!(fenster().get_ed_is_code(), "Foto/Logo-Knöpfe fehlen");
    fenster().invoke_ed_field_choose(zeile("Brand Color"));
    b.warten();
    let farben: Vec<String> = fenster().get_wahl_zeilen().iter().map(|z| z.titel.to_string()).collect();
    let blau_text = i18n::t("brandColor_blue");
    let blau = farben.iter().position(|f| *f == blau_text).expect("Hausfarbe „Blau“ fehlt");
    fenster().invoke_wahl_gewaehlt(blau as i32);
    b.warten();
    assert_eq!(app(|a| a.ed.as_ref().unwrap().work.get("Brand Color").unwrap_or("").to_string()), blau_text);
    b.bild("17g_app_code_bearbeiten");
    app(|a| a.close_editor());
    // Vielfliegerkonten in den drei Designs (Musterdaten), Rückseite mit Code und Vorteilen, Vorteilsliste in den Details
    let flieger = [
        ("latam", "LATAM Pass", "status", &[("Program", "latam-pass"), ("Status Level", "Gold"), ("Member Number", "123456789012"), ("Cardholder", "Erika Musterfrau"),
            ("Valid Until", "31.03.2028"), ("Miles Balance", "48.230"), ("Balance Date", "16.12.2026"), ("Barcode Value", "123456789012"), ("Barcode Format", "code128"),
            ("Service Phone", "+00 000 000 000")][..]),
        ("flyingblue", "Flying Blue", "brand", &[("Program", "flying-blue"), ("Status Level", "Platinum"), ("Member Number", "1234567890"), ("Cardholder", "Erika Musterfrau"),
            ("Valid Until", "28.02.2027"), ("Miles Balance", "112.400"), ("Balance Date", "16.12.2026"), ("Barcode Value", "1234567890"), ("Barcode Format", "qr")][..]),
        ("milesmore", "Miles & More", "boarding", &[("Program", "miles-more"), ("Status Level", "Senator"), ("Member Number", "992000123456789"), ("Cardholder", "Erika Musterfrau"),
            ("Valid Until", "28.02.2028"), ("Miles Balance", "76.910"), ("Balance Date", "16.12.2026"), ("Barcode Value", "992000123456789"), ("Barcode Format", "code128")][..]),
        // Wie die echte Karte; der QR-Inhalt hat das Format der Flying-Blue-Karte (Musterdaten)
        ("flyingblue_echt", "Flying Blue Silver", "original", &[("Program", "flying-blue"), ("Status Level", "Silver"), ("Member Number", "1234567890"), ("Cardholder", "Erika Musterfrau"),
            ("Valid Until", "31.07.2027"), ("Barcode Value", "FPAFR1234567890          MUSTERFRAU          ERIKA               FLYING BLUE SILVER                      120270731                                        00000000-0000-0000-0000-000000000000           "), ("Barcode Format", "qr")][..]),
        ("latam_echt", "LATAM Pass Gold", "original", &[("Program", "latam-pass"), ("Status Level", "Gold"), ("Member Number", "123456789100"), ("Cardholder", "Erika Musterfrau"),
            ("Valid Until", "31.03.2028"), ("Barcode Value", "123456789100"), ("Barcode Format", "code128")][..]),
    ];
    let mut flieger_ids = vec![];
    for (n, titel, design, felder) in flieger {
        let mut f: Vec<(&str, &str)> = felder.to_vec();
        f.push(("Card Design", design));
        let id = anlegen("frequent_flyer", titel, &f);
        app(|a| { a.detail_back = false; a.tile_clicked(&id); });
        b.bild(&format!("17c_vielflieger_{n}_vorn"));
        let g = kartenklicks(b, titel, false);
        assert!(g.iter().any(|x| x == "Member Number"), "{titel}: Nummer nicht anklickbar: {g:?}");
        let felder_d: Vec<String> = fenster().get_d_fields().iter().map(|f| f.label.to_string()).collect();
        assert!(!nur_de() || felder_d.iter().any(|l| l.starts_with("Vorteile ")), "{n}: keine Vorteile in den Details: {felder_d:?}");
        assert!(!nur_de() || felder_d.iter().any(|l| l.starts_with("Nächste Stufe")), "{n}: keine nächste Stufe: {felder_d:?}");
        fenster().invoke_d_flip();
        b.bild(&format!("17d_vielflieger_{n}_rueck"));
        fenster().invoke_d_flip();
        flieger_ids.push(id);
    }
    // Bearbeiten: Programm als Auswahl, Stufen des Programms als Liste
    app(|a| a.tile_clicked(&flieger_ids[0]));
    fenster().invoke_d_edit();
    b.bild("17e_vielflieger_bearbeiten");
    let stufe = fenster().get_ed_fields().row_data(zeile("Status Level") as usize).unwrap();
    assert_eq!(stufe.list, 2, "Stufe ohne Auswahlliste");
    // Die Vorschläge einer Freitext-Auswahl stehen im Auswahldialog, nicht in der Feldzeile.
    fenster().invoke_ed_field_choose(zeile("Status Level"));
    b.warten();
    b.bild("17f_vielflieger_stufen");
    let stufen: Vec<String> = fenster().get_wahl_zeilen().iter().map(|z| z.titel.to_string()).collect();
    assert!(stufen.iter().any(|s| s == "Gold") && stufen.iter().any(|s| s == "Platinum"), "Stufen von LATAM Pass fehlen: {stufen:?}");
    let platin = stufen.iter().position(|s| s == "Platinum").unwrap();
    fenster().invoke_wahl_gewaehlt(platin as i32);
    b.warten();
    assert_eq!(wert("Status Level"), "Platinum", "Stufe nicht übernommen");
    let prog = fenster().get_ed_fields().row_data(zeile("Program") as usize).unwrap();
    assert!(prog.options.iter().any(|o| o.as_str() == "Flying Blue"), "Programme fehlen in der Auswahl");
    app(|a| a.close_editor());

    // 10. Bearbeiten: Pass mit MRZ live, Allzweckkarte mit GESTALTUNG, Bezahldienst mit Anbieterdialog
    app(|a| a.tile_clicked(&pass));
    fenster().invoke_d_edit();
    b.bild("18_pass_bearbeiten");
    assert!(!nur_de() || fenster().get_ed_fields().iter().any(|f| f.label.as_str() == "1. Name"), "Passfelder nicht nummeriert");
    let typ = fenster().get_ed_fields().row_data(zeile("MRZ Type") as usize).unwrap();
    assert_eq!(typ.list, 2, "Typ (MRZ) ohne Auswahlliste");
    app(|a| a.close_editor());
    app(|a| { let e = a.vaults[0].v.new_entry("general_card"); a.open_editor(0, e, true); });
    b.bild("19_allzweck_neu");
    app(|a| { let e = a.vaults[0].v.new_entry("payment_service"); a.open_editor(0, e, true); a.pv_open(); });
    b.bild("20_anbieter");
    fenster().invoke_pv_pick("pix".into());
    fenster().invoke_pv_ok(false);
    b.bild("21_pix_felder");
    app(|a| a.close_editor());

    // 12. Reisepass mit Visa-Tabelle (14.6), gespeichertes Foto der Datenseite (14.17), Form in 4 Spalten mit Feldnummern (14.13)
    let musterbild = |text: &str, farbe: &str| card::svg_png(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"600\" height=\"420\"><rect width=\"600\" height=\"420\" fill=\"{farbe}\"/>\
         <rect x=\"30\" y=\"60\" width=\"150\" height=\"190\" fill=\"#ffffff80\"/><text x=\"210\" y=\"110\" font-size=\"34\" font-family=\"Manrope\" fill=\"#1a2a3a\">{text}</text>\
         <text x=\"210\" y=\"160\" font-size=\"24\" font-family=\"Manrope\" fill=\"#1a2a3a\">MUSTERFRAU, ERIKA</text></svg>"), 600)
        // svg_png zeichnet quadratisch: auf das Seitenformat 600 × 420 zuschneiden
        .and_then(|png| image::load_from_memory(&png).ok()).map(|b| b.crop_imm(0, 90, 600, 420)).map(|b| {
            let mut out = std::io::Cursor::new(vec![]);
            b.write_to(&mut out, image::ImageFormat::Png).unwrap();
            out.into_inner()
        }).unwrap();
    let anhaengen = |key: &str, bytes: Vec<u8>| app(|a| {
        let u = key.split("::").nth(1).unwrap().to_string();
        a.vaults[0].v.add_attachment(&u, "datenseite.png", bytes).unwrap();
        a.after_change(0, Ok(()));
    });
    anhaengen(&pass, musterbild("MUSTER · DATENSEITE", "#d9e4ec"));
    let visum_usa = anlegen("visa", "Visum USA", &[("Issuing State", "USA"), ("Visa Type", "B1/B2"), ("Document Number", "M0012345"),
        ("Passport Number", "C01X00T47"), ("Passport Page", "12"), ("Valid From", "01.05.2024"), ("Expiry Date", "30.04.2034"), ("Entries", "multiple")]);
    anhaengen(&visum_usa, musterbild("MUSTER · VISUM", "#e8efe2"));
    let _visum_alt = anlegen("visa", "Visum Indien", &[("Issuing State", "IND"), ("Visa Type", "e-Tourist"), ("Passport Number", "C01X00T47"),
        ("Passport Page", "14"), ("Valid From", "01.03.2025"), ("Expiry Date", "01.06.2025"), ("Entries", "double")]);
    app(|a| a.tile_clicked(&pass));
    b.bild("24_pass_visa_tabelle");
    let w = fenster();
    assert_eq!(w.get_d_visas().row_count(), 2, "Visa-Tabelle unvollständig");
    let v0 = w.get_d_visas().row_data(0).unwrap();
    if nur_de() { assert_eq!((v0.land.as_str(), v0.art.as_str(), v0.seite.as_str(), v0.foto), ("USA", "B1/B2", "S. 12", true)); }
    if nur_de() { assert_eq!(v0.gueltig.as_str(), "01.05.2024 – 30.04.2034"); }
    assert!(w.get_d_visas().row_data(1).unwrap().abgelaufen, "abgelaufenes Visum nicht markiert");
    if nur_de() { assert_eq!(w.get_d_page_photo_label().as_str(), "Gespeichertes Foto der Datenseite"); }
    w.invoke_d_act("page-photo".into());
    assert!(fenster().get_photo_open(), "Foto der Datenseite lässt sich nicht vergrößern");
    b.bild("25_datenseite_gross");
    fenster().set_photo_open(false);
    fenster().invoke_d_act("visa-photo:0".into());
    assert!(fenster().get_photo_open(), "Foto der Visumseite fehlt");
    b.bild("26_visumseite_gross");
    fenster().set_photo_open(false);
    fenster().invoke_d_act("visa-open:0".into());
    b.warten();
    if nur_de() { assert_eq!(app(|a| a.selected_entry().unwrap().1.title), "Visum USA"); }
    if nur_de() { assert_eq!(fenster().get_d_page_photo_label().as_str(), "Gespeichertes Foto der Visumseite"); }
    b.bild("27_visum_details");
    app(|a| a.tile_clicked(&pass));
    fenster().invoke_d_edit();
    b.warten();
    let w = fenster();
    assert_eq!(w.get_ed_cols(), 4, "Pass nicht in 4 Spalten");
    assert!(w.get_ed_visa_show() && w.get_ed_visas().row_count() == 2, "Visa-Tabelle fehlt im Bearbeiten");
    assert!(w.get_ed_fields().iter().any(|f| f.label.as_str() == "7. Ausstellende Behörde" || f.label.starts_with("7. ")), "Behörde ohne Nummer");
    b.bild("28_pass_bearbeiten_visa");
    // Visum eintragen: Pass wird gespeichert, das neue Visum trägt die Passnummer
    fenster().invoke_ed_visa("add".into());
    b.warten();
    assert_eq!(app(|a| a.ed.as_ref().map(|e| e.work.type_id.clone())), Some("visa".to_string()));
    assert_eq!(wert("Passport Number"), "C01X00T47");
    b.bild("29_visum_neu_aus_pass");
    // ESTA aus dem PDF: Angaben im Editor, danach Regeln in den Details; Kuba macht es unbrauchbar
    app(|a| a.ed_esta_bytes(include_bytes!("proben/esta tabelle.pdf").to_vec()));
    b.warten();
    assert_eq!((wert("Document Number"), wert("Expiry Date"), wert("Issuing State")), ("AB12CD34EF56GH78".into(), "01.12.2028".into(), "USA".into()));
    assert!(fenster().get_ed_fields().iter().any(|f| f.key.as_str() == "Restricted Countries"), "Kuba-Schalter fehlt beim ESTA");
    b.bild("29a_esta_aus_pdf");
    // In „Alle“ speichern: in der Rubrik „Karten“ stünde das Visum nicht und bliebe nach dem Speichern nicht ausgewählt
    app(|a| a.target = Target::Section(a.vaults[0].v.path.clone(), ALL.into()));
    app(|a| a.ed.as_mut().unwrap().work.set("Last Entry", &today().format("%d.%m.%Y").to_string()));
    fenster().invoke_ed_save();
    b.warten();
    let esta = |k: &str| fenster().get_d_fields().iter().find(|f| f.key.as_str() == k).unwrap_or_else(|| panic!("{k} fehlt"));
    assert_eq!(app(|a| a.selected_entry().unwrap().1.attachments), vec!["ESTA.pdf".to_string()]);
    if nur_de() { assert!(esta("esta:0").value.contains("01.12.2028") || !esta("esta:0").warn.is_empty(), "{:?}", esta("esta:0").value); }
    if nur_de() { assert!(esta("esta:1").value.contains("noch 89 Tage")); }
    b.bild("29b_esta_regeln");
    app(|a| { let (vi, mut e) = a.selected_entry().unwrap(); e.set("Restricted Countries", "true"); let r = a.vaults[vi].v.upsert(&e); a.after_change(vi, r); a.refresh_detail(); });
    b.warten();
    if nur_de() { assert_eq!(esta("esta:0").value.as_str(), "Nicht nutzbar"); }
    b.bild("29c_esta_kuba");
    app(|a| { let p = a.vaults[0].v.path.clone(); a.go(Target::Section(p, CARDS.into())); });
    // Führerschein USA (Nummern 4d, 4a …) und EU (4a, 4b …), Personalausweis D ohne Nummern
    let fs_us = anlegen("identity_card", "Führerschein Kalifornien", &[("Document Type", "driving_licence"), ("Issuing State", "USA"),
        ("Issuing Region", "California"), ("Document Number", "D1234567"), ("Surname", "Musterfrau"), ("Given Names", "Erika"),
        ("Date of Birth", "12.08.1983"), ("Expiry Date", "12.08.2029"), ("License Classes", "C")]);
    app(|a| a.tile_clicked(&fs_us));
    b.bild("30_fuehrerschein_us");
    fenster().invoke_d_edit();
    b.warten();
    let labels: Vec<String> = fenster().get_ed_fields().iter().map(|f| f.label.to_string()).collect();
    assert!(labels.iter().any(|l| l.starts_with("4d ")), "US-Führerschein ohne 4d: {labels:?}");
    assert!(labels.iter().any(|l| l.starts_with("1. ")), "US-Führerschein ohne 1.: {labels:?}");
    assert_eq!(fenster().get_ed_cols(), 4);
    b.bild("31_fuehrerschein_us_bearbeiten");
    app(|a| a.close_editor());
    let fs_d = anlegen("identity_card", "Führerschein", &[("Document Type", "driving_licence"), ("Issuing State", "D"), ("Document Number", "B072RRE2I55"),
        ("Surname", "Musterfrau"), ("Given Names", "Erika")]);
    app(|a| a.tile_clicked(&fs_d));
    fenster().invoke_d_edit();
    b.warten();
    let labels: Vec<String> = fenster().get_ed_fields().iter().map(|f| f.label.to_string()).collect();
    assert!(labels.iter().any(|l| l.starts_with("4a ")) && labels.iter().any(|l| l.starts_with("5. ")), "EU-Führerschein ohne Nummern: {labels:?}");
    b.bild("32_fuehrerschein_eu_bearbeiten");
    app(|a| a.close_editor());
    let pa = anlegen("identity_card", "Personalausweis", &[("Issuing State", "D"), ("Document Number", "L01X00T47"), ("Surname", "Mustermann"), ("Given Names", "Erika")]);
    app(|a| a.tile_clicked(&pa));
    fenster().invoke_d_edit();
    b.warten();
    assert!(!fenster().get_ed_fields().iter().any(|f| f.label.starts_with("1. ")), "Personalausweis D hat keine Feldnummern");
    assert!(!fenster().get_ed_visa_show());
    b.bild("33_personalausweis_bearbeiten");
    app(|a| a.close_editor());
    // Griechischer Reisepass als Beispiel für die neuen Länder
    let gr = anlegen("passport", "Διαβατήριο", &[("Issuing State", "GRC"), ("Document Number", "AE0000000"), ("Surname", "Musterfrau"), ("Given Names", "Erika"),
        ("Date of Birth", "12.08.1983"), ("Sex", "W"), ("Expiry Date", "28.02.2030")]);
    app(|a| a.tile_clicked(&gr));
    b.bild("34_pass_griechenland");

    // 11. Kartentyp-Seite, Kategorien
    app(|a| { a.go(Target::Types); a.type_open("credit_card", false); });
    b.bild("22_kartentyp");
    app(|a| a.cats_open(0));
    b.bild("23_kategorien");
    // 2.9: Kategorie am Griff ziehen (erste Zeile hinter die zweite)
    let vorher: Vec<String> = app(|a| a.categories(0).iter().map(|c| c.id.clone()).collect());
    fenster().invoke_cats_move(0, 1);
    let nachher: Vec<String> = app(|a| a.categories(0).iter().map(|c| c.id.clone()).collect());
    assert_eq!((nachher[0].clone(), nachher[1].clone()), (vorher[1].clone(), vorher[0].clone()), "Ziehen ordnet nicht um");
    fenster().invoke_cats_move(1, 0);
    app(|a| a.w().set_cats_open(false));

    // 7.10: Auswahlliste im Kartentyp mit eigenen Einträgen
    app(|a| { a.go(Target::Types); a.type_open("membership", false); });
    let fi = app(|a| a.te.as_ref().unwrap().fields.iter().position(|f| f.key == "Issuer").unwrap());
    let k = types::KIND_MENU.iter().position(|(_, k)| *k == "select_free").unwrap();
    app(|a| a.te_kind(fi, k));
    assert!(fenster().get_input_open(), "Einträge der Liste werden nicht abgefragt");
    fenster().set_input_value("Muster-Markt, Beispiel-Bau, Probe-Drogerie".into());
    b.bild("24_kartentyp_liste");
    let liste = fenster().get_input_value().to_string();
    app(|a| a.input_result(true, liste));
    assert_eq!(app(|a| a.te.as_ref().unwrap().fields[fi].options.clone()), ["Muster-Markt", "Beispiel-Bau", "Probe-Drogerie"]);
    b.bild("24b_kartentyp_liste_zeile");
    app(|a| { a.te = None; a.w().set_te_open(false); let p = a.vaults[0].v.path.clone(); a.go(Target::Section(p, CARDS.into())); });
    // Zusatzfeld nur für diese Karte: Auswahlliste mit Einträgen
    app(|a| { let e = a.vaults[0].v.new_entry("membership"); a.open_editor(0, e, true); a.ed_add_field(); });
    fenster().set_input_value("Stufe".into());
    fenster().set_input_kind(CUSTOM_SELECT_FROM as i32);
    fenster().set_input_options("Gold, Silber, Bronze".into());
    b.bild("25_zusatzfeld_liste");
    app(|a| a.input_result(true, "Stufe".into()));
    let stufe = app(|a| a.ed.as_ref().unwrap().rows.iter().find_map(|r| match r { EdRow::Field(f, _) if f.key == "Stufe" => Some(f.clone()), _ => None }));
    let stufe = stufe.expect("Zusatzfeld fehlt");
    assert_eq!((stufe.kind.as_str(), stufe.options.clone()), ("select", vec!["Gold".to_string(), "Silber".into(), "Bronze".into()]));
    app(|a| a.close_editor());

    // 10.7: Allzweckkarte mit QR-Code unten
    let qr = anlegen("general_card", "Mitgliedsausweis", &[("Kundennummer", "123456789"), ("Barcode Value", "https://example.org/mitglied/123456789"), ("Barcode Format", "qr")]);
    app(|a| a.tile_clicked(&qr));
    b.bild("26_allzweck_qr_unten");

    // 13.1/13.2: Bankkarte mit IBAN → Konto-Karte mit GiroCode, Chip an beiden Karten
    let bank = anlegen("credit_card", "Girokarte Muster", &[("Card Number", "4000056655665556"), ("Issuer", "Musterbank"), ("Card Kind", "debit"),
        ("Network", "visa"), ("Cardholder", "ERIKA MUSTERFRAU"), ("Expiry", "08/29"), ("IBAN", "DE02120300000000202051"), ("BIC", "BYLADEM1001")]);
    app(|a| a.tile_clicked(&bank));
    assert!(fenster().get_d_can_giro(), "GiroCode-Karte nicht anlegbar");
    app(|a| a.giro_card());
    b.bild("27_girocode_karte");
    assert!(fenster().get_d_fields().iter().any(|f| f.kind.as_str() == "entry" && f.key.starts_with("giro:")), "Chip zur Bankkarte fehlt");
    app(|a| a.tile_clicked(&bank));
    assert!(!fenster().get_d_can_giro(), "GiroCode-Karte doppelt anlegbar");
    assert!(fenster().get_d_fields().iter().any(|f| f.kind.as_str() == "entry" && f.key.starts_with("giro:")), "Chip zur Konto-Karte fehlt");
    b.bild("28_bankkarte_chip");
    // 5.10/6.21/7.12: Bankkarte bearbeiten (Felder und Gruppen wie im Kartentyp)
    fenster().invoke_d_edit();
    b.bild("29_bankkarte_bearbeiten");
    app(|a| a.close_editor());

    // Zwei-Faktor-Codes: KeePassXC-Feld „otp“ und KeePass-2-Felder (Geheimnis aus RFC 6238, kein echtes)
    const GEHEIM: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
    let portal = anlegen("login", "Musterportal", &[("UserName", "erika.musterfrau@example.com"), ("Password", "Muster-Passwort-1"),
        ("URL", "https://portal.example.com"), ("otp", &format!("otpauth://totp/Musterportal:erika?secret={GEHEIM}&period=30&digits=6&issuer=Musterportal"))]);
    app(|a| a.tile_clicked(&portal));
    let zeilen: Vec<DField> = fenster().get_d_fields().iter().collect();
    let i = zeilen.iter().position(|f| f.kind.as_str() == "totp").expect("Zwei-Faktor-Zeile fehlt");
    assert_eq!(zeilen[i - 1].key.as_str(), "Password", "Zwei-Faktor-Code nicht hinter dem Passwort");
    assert!(!zeilen.iter().any(|f| f.kind.as_str() != "totp" && totp::is_otp_key(&f.key)), "Geheimnis als eigene Zeile sichtbar");
    let soll = |s: &str| { let t = totp::parse_input(s).unwrap(); [t.code_at(totp::now_secs()), t.code_at(totp::now_secs().saturating_sub(5))] };
    assert!(soll(GEHEIM).contains(&zeilen[i].value.replace(' ', "")), "falscher Code {}", zeilen[i].value);
    assert!(fenster().global::<Otp>().get_left() > 0, "Restzeit fehlt");
    let n = fenster().get_d_card_field_count() as usize;
    app(|a| a.d_copy(n + i));
    assert!(soll(GEHEIM).contains(&app(|a| a.clip_value.clone().unwrap_or_default())), "Kopiert wurde nicht der Code");
    app(|a| a.clip_forget());
    b.bild("35_zwei_faktor_detail");
    // KeePass 2: Geheimnis in TimeOtp-Secret-Base32, 8 Stellen, SHA-256
    let kp = anlegen("login", "KeePass-Muster", &[("UserName", "erika"), ("Password", "Muster-Passwort-2"), ("TimeOtp-Secret-Base32", GEHEIM),
        ("TimeOtp-Length", "8"), ("TimeOtp-Algorithm", "HMAC-SHA-256")]);
    app(|a| a.tile_clicked(&kp));
    let z = fenster().get_d_fields().iter().find(|f| f.kind.as_str() == "totp").expect("Zwei-Faktor-Zeile (KeePass 2) fehlt");
    assert_eq!(z.value.len(), 9, "8 Stellen in zwei Vierergruppen erwartet: {}", z.value);
    // Bearbeiten: vorhandene Felder bleiben als geschützte Zeilen, kein zweites Einrichten
    fenster().invoke_d_edit();
    b.warten();
    assert!(!fenster().get_ed_can_totp(), "„Einrichten“ trotz vorhandenem Code");
    let f = fenster().get_ed_fields().iter().find(|f| f.key.as_str() == "TimeOtp-Secret-Base32").expect("KeePass-2-Geheimnis fehlt im Editor");
    assert!(f.secret, "Geheimnis nicht verdeckt");
    app(|a| a.close_editor());
    // Neu einrichten: Knopf, Geheimnis eintippen (mit Leerzeichen, klein), speichern → otpauth-Adresse im Feld „otp“
    app(|a| { let e = a.vaults[0].v.new_entry("login"); a.open_editor(0, e, true); });
    b.warten();
    assert!(fenster().get_ed_can_totp(), "„Zwei-Faktor-Code einrichten“ fehlt");
    fenster().set_ed_entry_title("Beispielshop".into());
    fenster().invoke_ed_field_edited(zeile("UserName"), "erika".into());
    fenster().invoke_ed_totp_add();
    b.warten();
    assert!(!fenster().get_ed_can_totp());
    let i = zeile("otp");
    fenster().invoke_ed_field_edited(i, "kein geheimnis!".into());
    b.warten();
    assert!(!fenster().get_ed_fields().row_data(i as usize).unwrap().error.is_empty(), "ungültiges Geheimnis ohne Fehlermeldung");
    fenster().invoke_ed_field_edited(i, "gezd gnbv gy3t qojq gezd gnbv gy3t qojq".into());
    b.warten();
    let f = fenster().get_ed_fields().row_data(i as usize).unwrap();
    assert!(f.error.is_empty() && !f.hint.is_empty(), "gültiges Geheimnis ohne Bestätigung");
    b.bild("36_zwei_faktor_einrichten");
    fenster().invoke_ed_save();
    b.warten();
    let otp = app(|a| a.vaults[0].live.iter().find(|e| e.title == "Beispielshop").and_then(|e| e.get("otp").map(String::from))).expect("nicht gespeichert");
    assert_eq!(otp, format!("otpauth://totp/Beispielshop:erika?secret={GEHEIM}&period=30&digits=6&issuer=Beispielshop"));
    assert!(fenster().get_d_fields().iter().any(|f| f.kind.as_str() == "totp"), "neuer Code nicht in der Detailansicht");
    b.bild("37_zwei_faktor_neu");

    // Beliebige Dateien anhängen und wieder entfernen (KeePass-Anhänge)
    let shop = app(|a| a.vaults[0].live.iter().find(|e| e.title == "Beispielshop").cloned()).unwrap();
    app(|a| a.open_editor(0, shop.clone(), false));
    b.warten();
    assert_eq!(fenster().get_ed_attachments().row_count(), 0);
    app(|a| { a.ed_attach_datei("probe-schluessel.jks".into(), vec![1, 2, 3, 250]); a.ed_attach_datei("notiz.txt".into(), b"Hallo".to_vec()); });
    b.warten();
    assert_eq!(fenster().get_ed_attachments().row_count(), 2, "angehängte Dateien fehlen im Editor");
    b.bild("38_anhaenge_editor");
    fenster().invoke_ed_attach_remove(1);
    b.warten();
    assert_eq!(fenster().get_ed_attachments().iter().map(|s| s.to_string()).collect::<Vec<_>>(), vec!["probe-schluessel.jks".to_string()]);
    fenster().invoke_ed_save();
    b.warten();
    assert_eq!(app(|a| a.vaults[0].v.attachment(&shop.uuid, "probe-schluessel.jks")), Some(vec![1, 2, 3, 250]), "Anhang nicht gespeichert");
    assert_eq!(app(|a| a.vaults[0].v.attachment(&shop.uuid, "notiz.txt")), None, "entfernter neuer Anhang trotzdem gespeichert");
    assert!(fenster().get_d_attachments().iter().any(|s| s.as_str() == "probe-schluessel.jks"), "Anhang nicht in der Detailansicht");
    // Gespeicherten Anhang entfernen: erst beim Speichern weg, Abbrechen behält ihn
    let shop = app(|a| a.vaults[0].live.iter().find(|e| e.title == "Beispielshop").cloned()).unwrap();
    app(|a| a.open_editor(0, shop.clone(), false));
    b.warten();
    assert_eq!(fenster().get_ed_attachments().row_count(), 1);
    fenster().invoke_ed_attach_remove(0);
    b.warten();
    assert_eq!(fenster().get_ed_attachments().row_count(), 0);
    assert!(app(|a| a.vaults[0].v.attachment(&shop.uuid, "probe-schluessel.jks")).is_some(), "Anhang vor dem Speichern gelöscht");
    fenster().invoke_ed_save();
    b.warten();
    assert_eq!(app(|a| a.vaults[0].v.attachment(&shop.uuid, "probe-schluessel.jks")), None, "Anhang nach Entfernen noch da");

    // Google Authenticator „Konten übertragen“: zwei QR-Codes (selbst erzeugt, erfundene Geheimnisse)
    let bankzugang = anlegen("login", "Beispielbank Online", &[("UserName", "erika"), ("Password", "Muster-Passwort-3"), ("URL", "https://www.beispielbank.de/login")]);
    let ga = |s: &[u8], n: &str, i: &str, art: totp::MigArt| totp::MigKonto { secret: s.to_vec(), name: n.into(), issuer: i.into(), algo: Some(totp::Algo::Sha1), digits: 6, art, counter: 0 };
    let teil1 = totp::migration_uri(&[ga(b"erfunden-bank-0001", "erika@beispiel.de", "Beispielbank", totp::MigArt::Totp),
        ga(b"erfunden-neu-00002", "erika.musterfrau", "Neuportal", totp::MigArt::Totp)], 2, 0, 4711);
    let teil2 = totp::migration_uri(&[ga(b"erfunden-zaehler03", "erika", "Altdienst", totp::MigArt::Hotp),
        ga(b"erfunden-forum-004", "erika", "Musterforum", totp::MigArt::Totp)], 2, 1, 4711);
    assert!(app(|a| a.ga_start(0)));
    assert!(!fenster().get_im_cam_on(), "Kamera darf ohne Klick nicht laufen");
    // Kameraansicht (ohne echte Kamera): graues Probebild, Hinweis, Knopf „Kamera aus“
    {
        let mut buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(480, 270);
        for p in buf.make_mut_slice() { *p = slint::Rgba8Pixel { r: 90, g: 90, b: 90, a: 255 }; }
        fenster().set_im_cam_img(slint::Image::from_rgba8(buf));
        fenster().set_im_cam_hint(app(|a| a.t("gaCamHint")).into());
        fenster().set_im_cam_on(true);
        b.bild("37b_ga_kamera");
        app(|a| a.ga_cam_stop());
        assert!(!fenster().get_im_cam_on());
    }
    app(|a| a.ga_codes(vec![teil1.clone()], None));
    assert!(fenster().get_im_open() && fenster().get_im_kind() == 3);
    assert_eq!(fenster().get_im_wl_rows().row_count(), 2);
    if nur_de() { assert!(fenster().get_im_info().contains("1 von 2"), "Fortschritt fehlt: {}", fenster().get_im_info()); }
    b.bild("38_ga_teil_1");
    app(|a| a.ga_codes(vec![teil1.clone()], None));
    assert!(!fenster().get_im_error().is_empty(), "doppelt gelesener QR-Code ohne Hinweis");
    app(|a| a.ga_codes(vec![teil2], None));
    let rows: Vec<WlRow> = fenster().get_im_wl_rows().iter().collect();
    assert_eq!(rows.len(), 4);
    assert!(rows[0].enabled && rows[0].checked && rows[1].enabled && rows[3].enabled);
    assert!(!rows[2].enabled && !rows[2].checked, "HOTP darf nicht wählbar sein");
    if nur_de() {
        assert!(rows[0].status.contains("Beispielbank Online"), "Konto nicht dem Eintrag zugeordnet: {}", rows[0].status);
        assert!(rows[2].status.contains("HOTP"));
    }
    assert_eq!((fenster().get_im_new(), fenster().get_im_differs()), (2, 1));
    b.bild("39_ga_vollstaendig");
    fenster().invoke_im_wl_toggle(3, false);
    assert!(fenster().get_im_button().contains('2'), "Knopf zählt nicht mit: {}", fenster().get_im_button());
    fenster().invoke_im_run();
    b.warten();
    assert!(!fenster().get_im_open());
    let (bankotp, neu, forum) = app(|a| {
        let l = &a.vaults[0].live;
        (l.iter().find(|e| e.uuid == bankzugang.split("::").nth(1).unwrap()).and_then(|e| totp::from_values(&e.values)).map(|t| t.secret),
         l.iter().find(|e| e.title == "Neuportal").map(|e| (e.get("UserName").unwrap_or("").to_string(), e.get("otp").is_some())),
         l.iter().any(|e| e.title == "Musterforum"))
    });
    assert_eq!(bankotp.as_deref(), Some(&b"erfunden-bank-0001"[..]), "Bankzugang nicht ergänzt");
    assert_eq!(neu, Some(("erika.musterfrau".to_string(), true)), "neuer Zugang fehlt");
    assert!(!forum, "abgewähltes Konto übernommen");
    app(|a| a.tile_clicked(&bankzugang));
    assert!(fenster().get_d_fields().iter().any(|f| f.kind.as_str() == "totp"), "übernommener Code nicht in der Detailansicht");
    b.bild("40_ga_uebernommen");
    // Zugänge als Kacheln: Dienst auf der Karte, Name direkt darunter (nicht unter der nächsten Reihe)
    app(|a| { a.d_close(); let p = a.vaults[0].v.path.clone(); a.go(Target::Section(p, "_logins".into())); });
    assert!(fenster().get_tiles().row_count() >= 4, "zu wenige Zugänge für mehrere Reihen");
    b.bild("40b_zugaenge_kacheln");

    // 1.9/1.11/2.17: schmal (≤ 820 px): Symbolleiste, Baumliste, Karte oben
    let (oben, unter) = app(|a| {
        let o = a.vaults[0].v.create_folder("Bank", "", "sym:account_balance_outlined", None).unwrap();
        let u = a.vaults[0].v.create_folder("Musterbank", &o, "", None).unwrap();
        a.after_change(0, Ok(()));
        (o, u)
    });
    app(|a| {
        let u = bank.split("::").nth(1).unwrap().to_string();
        let mut e = a.vaults[0].live.iter().find(|x| x.uuid == u).unwrap().clone();
        e.folder = unter.clone();
        a.vaults[0].v.upsert(&e).unwrap();
        a.after_change(0, Ok(()));
    });
    b.groesse(820, 1300);
    app(|a| { let p = a.vaults[0].v.path.clone(); a.go(Target::Section(p, format!("{}{}", baum_ui::FOLDER_SEC, oben))); });
    app(|a| a.tile_clicked(&bank));
    b.bild("30_schmal_ordner");
    assert!(fenster().get_nav_sub().iter().any(|n| n.kind.as_str() == "folder"), "Baumliste ohne Unterordner");
    app(|a| { let p = a.vaults[0].v.path.clone(); a.go(Target::Section(p, CARDS.into())); });
    app(|a| a.tile_clicked(&bank));
    b.bild("31_schmal_kategorie");
    app(|a| a.fo_new(0));
    b.bild("32_ordnerdialog");
    b.groesse(BREIT, HOCH);
    app(|a| a.w().set_fo_open(false));

    // 12. KeePass-Umsteiger: Feldverweise, fremdes geschütztes Feld, Passkey; Generator mit Wörtern
    let haupt = anlegen("login", "Sparkasse Online", &[("UserName", "erika.musterfrau"), ("Password", "Muster-Kennwort-1"), ("URL", "https://bank.example")]);
    let hex = app(|a| crate::verweise::uuid_hex(a.vaults[0].entry(haupt.split_once("::").unwrap().1).unwrap()));
    let zweit = app(|a| {
        let mut e = a.vaults[0].v.new_entry("login");
        e.title = "Sparkasse Zweitzugang".into();
        e.set("UserName", &format!("{{REF:U@I:{hex}}}"));
        e.set("Password", "{REF:P@T:Sparkasse Online}");
        e.set("URL", "{REF:A@T:Sparkasse Online}");
        e.set("Notes", "Kopie für das Familienkonto: {REF:N@T:Fehlt}");
        e.set("Online-PIN", "2468");
        e.protected.insert("Online-PIN".into()); // wie aus KeePass: geschütztes Zusatzfeld
        a.vaults[0].v.upsert(&e).unwrap();
        a.after_change(0, Ok(()));
        format!("0::{}", e.uuid)
    });
    app(|a| a.tile_clicked(&zweit));
    b.warten();
    let zeilen: Vec<DField> = fenster().get_d_fields().iter().collect();
    let z = |k: &str| zeilen.iter().find(|r| r.key.as_str() == k).unwrap_or_else(|| panic!("Zeile {k} fehlt"));
    assert_eq!(z("UserName").value.as_str(), "erika.musterfrau", "Verweis nicht aufgelöst");
    assert!(z("UserName").verweis.contains("Sparkasse Online"), "Hinweis fehlt: {}", z("UserName").verweis);
    assert!(z("Online-PIN").secret, "fremdes geschütztes Feld offen angezeigt");
    assert!(app(|a| a.detail_copy.iter().any(|(_, v)| v == "Muster-Kennwort-1")), "Kopieren liefert nicht den aufgelösten Wert");
    assert!(fenster().get_d_notes().contains("{REF:N@T:Fehlt}"), "fehlendes Ziel: Rohtext bleibt stehen");
    // Gespeichert bleibt der Rohtext
    assert_eq!(app(|a| a.vaults[0].entry(zweit.split_once("::").unwrap().1).unwrap().get("Password").map(String::from)), Some("{REF:P@T:Sparkasse Online}".into()));
    b.bild("45_verweis_details");
    fenster().invoke_d_edit();
    b.warten();
    b.bild("46_verweis_bearbeiten");
    app(|a| a.close_editor());

    let shop = anlegen("login", "Beispiel-Shop", &[("UserName", "erika"), ("KPEX_PASSKEY_RELYING_PARTY", "shop.example"), ("KPEX_PASSKEY_USERNAME", "erika"),
        ("KPEX_PASSKEY_CREDENTIAL_ID", "Y3JlZGVudGlhbA"), ("KPEX_PASSKEY_PRIVATE_KEY_PEM", "-----BEGIN PRIVATE KEY-----MUSTERSCHLUESSEL-----END PRIVATE KEY-----")]);
    app(|a| a.tile_clicked(&shop));
    b.warten();
    let zeilen: Vec<DField> = fenster().get_d_fields().iter().collect();
    assert!(zeilen.iter().any(|r| r.key.as_str() == "Passkey" && r.value.contains("shop.example") && r.value.contains("erika")), "Passkey-Zeile fehlt");
    assert!(!zeilen.iter().any(|r| r.value.contains("PRIVATE") || r.key.starts_with("KPEX_")), "Passkey-Rohfelder sichtbar");
    assert!(!app(|a| a.detail_copy.iter().any(|(_, v)| v.contains("PRIVATE"))), "privater Schlüssel kopierbar");
    b.bild("47_passkey_details");
    fenster().invoke_d_edit();
    b.warten();
    assert!(!reihenfolge().iter().any(|k| k.starts_with("KPEX_")), "Passkey-Felder im Editor");
    app(|a| a.close_editor());

    let neu = app(|a| a.vaults[0].v.new_entry("login"));
    app(|a| a.open_editor(0, neu, true));
    b.warten();
    let pz = zeile("Password") as usize;
    app(|a| a.ed_generate(pz));
    fenster().set_gen_words(true);
    app(|a| a.gen_refresh());
    b.warten();
    let pw = fenster().get_gen_value().to_string();
    assert_eq!(pw.split('-').count(), 5, "{pw}");
    assert!(fenster().get_gen_strength().contains("bit"), "{}", fenster().get_gen_strength());
    b.bild("48_generator_woerter");
    fenster().set_gen_capitalize(true);
    fenster().set_gen_digit(true);
    fenster().set_gen_separator(" ".into());
    fenster().set_gen_word_count(6.0);
    app(|a| a.gen_refresh());
    let pw = fenster().get_gen_value().to_string();
    assert_eq!(pw.split(' ').count(), 6, "{pw}");
    assert!(pw.chars().next().unwrap().is_uppercase() && pw.chars().last().unwrap().is_ascii_digit(), "{pw}");
    b.bild("49_generator_woerter_optionen");
    app(|a| a.gen_apply());
    b.warten();
    assert_eq!(wert("Password"), pw);
    app(|a| a.close_editor());

    sicherheit_und_import(b);
}

/// 60–66: Sicherheitsübersicht (schwach, mehrfach, sehr alt, abgelaufen) und Import aus anderen Programmen (Musterdateien).
fn sicherheit_und_import(b: &Buehne) {
    let tag = |y: i32, m: u32, d: u32| chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(12, 0, 0).unwrap();
    let (schwach, alt) = app(|a| {
        let v = &mut a.vaults[0].v;
        let mut neu = |titel: &str, url: &str, pw: &str| -> String {
            let mut e = v.new_entry("login");
            e.title = titel.into(); e.set("URL", url); e.set("UserName", "erika"); e.set("Password", pw);
            v.upsert(&e).unwrap();
            e.uuid
        };
        let s = neu("Muster-Forum", "https://forum.example.org", "Sommer2024!");
        neu("Muster-Shop A", "https://a.example.com", "k8#Lm2pQ-vX7!rT9");
        neu("Muster-Shop B", "https://b.example.com", "k8#Lm2pQ-vX7!rT9");
        let alt = neu("Muster-Altkonto", "https://alt.example.net", "Zq7&uLp3^Vn8*Ks1");
        let ab = neu("Muster-Abgelaufen", "https://ab.example.net", "tKw9-mZp4-Ld7x-QrA2");
        v.test_zeiten(&alt, None, Some(tag(2020, 1, 15)));
        v.test_zeiten(&ab, Some(tag(2026, 1, 1)), None);
        a.after_change(0, Ok(()));
        (s, alt)
    });
    b.groesse(BREIT, 1000);
    app(|a| a.nav_foot("safety"));
    assert_eq!(fenster().get_content(), "safety");
    let n: Vec<i32> = fenster().get_si_kacheln().iter().map(|k| k.n).collect();
    assert!(n[0] >= 1 && n[1] >= 2 && n[2] >= 1 && n[3] >= 1, "Kacheln: {n:?}");
    let zeilen: Vec<String> = fenster().get_si_zeilen().iter().map(|z| z.title.to_string()).collect();
    assert!(zeilen.contains(&"Muster-Forum".to_string()) && zeilen.contains(&"Muster-Altkonto".to_string()), "{zeilen:?}");
    // Keine Passwörter in der Oberfläche
    let alles: String = fenster().get_si_zeilen().iter().map(|z| format!("{} {} {}", z.title, z.sub, z.info)).collect();
    assert!(!alles.contains("Sommer2024") && !alles.contains("k8#Lm2pQ"), "Passwort in der Übersicht");
    b.bild("60_sicherheit");
    fenster().invoke_si_waehlen(1);
    b.warten();
    assert!(fenster().get_si_zeilen().iter().all(|z| z.art == 1) && fenster().get_si_zeilen().row_count() >= 2, "Filter „mehrfach“");
    b.bild("61_sicherheit_mehrfach");
    fenster().invoke_si_waehlen(-1);
    // Grenze „sehr alt“: nie → keine alten
    fenster().invoke_si_alt_geaendert(5);
    assert_eq!(fenster().get_si_kacheln().row_data(2).unwrap().n, 0, "„nicht prüfen“ zählt trotzdem");
    fenster().invoke_si_alt_geaendert(2);
    // Sprung zum Eintrag und zurück
    let i = fenster().get_si_zeilen().iter().position(|z| z.title == "Muster-Forum").unwrap() as i32;
    fenster().invoke_si_oeffnen(i);
    b.warten();
    assert_eq!(fenster().get_content(), "entries");
    assert_eq!(app(|a| a.selected_entry().map(|(_, e)| e.uuid)), Some(schwach.clone()));
    if nur_de() { assert_eq!(fenster().get_d_back_label(), "Sicherheit"); }
    b.bild("62_sicherheit_sprung");
    fenster().invoke_d_close();
    b.warten();
    assert_eq!(fenster().get_content(), "safety", "„←“ führt nicht zur Übersicht zurück");
    let _ = alt;

    // Import: Bitwarden-JSON (Kopie der Musterdatei, sie wird danach überschrieben und gelöscht)
    let quelle = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdaten/import");
    let lauf = PathBuf::from(std::env::var_os("TEMP").unwrap());
    let oeffnen = |datei: &str| -> PathBuf {
        let p = lauf.join(datei);
        std::fs::copy(quelle.join(datei), &p).unwrap();
        app(|a| { a.im_vi = 0; let w = a.w(); w.set_im_vault(a.vaults[0].v.name().into()); w.set_im_kind(0); w.set_im_folder(true); w.set_im_wipe(true); w.set_im_open(true); a.im_datei(p.clone()); });
        p
    };
    let bw = oeffnen("bitwarden.json");
    assert_eq!(fenster().get_im_error(), "");
    assert_eq!(fenster().get_im_source(), "Bitwarden");
    assert_eq!(fenster().get_im_new(), 5, "Bitwarden: 2 Anmeldungen, Notiz, Karte, Kontakt");
    b.bild("63_import_bitwarden");
    app(|a| a.im_run());
    assert!(!bw.exists(), "Exportdatei nicht gelöscht");
    let (mail, karte, ordner) = app(|a| {
        let o = &a.vaults[0];
        let mail = o.live.iter().find(|e| e.title == "Mail").cloned().unwrap();
        let karte = o.live.iter().find(|e| e.title == "Visa Testbank" && e.type_id == "credit_card").cloned().unwrap();
        (mail.clone(), karte.clone(), a.folder_path_pub(0, &karte.folder))
    });
    assert!(mail.get("otp").is_some_and(|o| o.starts_with("otpauth://")), "TOTP fehlt");
    assert_eq!(karte.get("Card Number"), Some("4000056655665556"));
    assert!(ordner.starts_with("Bitwarden-Import") && ordner.ends_with("Karten"), "Ordner: {ordner}");
    // KeePassXC mit abweichendem Passwort (Anmeldung ohne Website über Titel und Benutzer)
    app(|a| {
        let mut e = a.vaults[0].v.new_entry("login");
        e.title = "Router".into(); e.set("UserName", "admin"); e.set("Password", "Router-alt");
        a.vaults[0].v.upsert(&e).unwrap();
        a.after_change(0, Ok(()));
    });
    let kx = oeffnen("keepassxc.csv");
    assert_eq!(fenster().get_im_source(), "KeePassXC");
    assert!(fenster().get_im_differs() >= 1, "Router mit anderem Passwort nicht erkannt");
    assert!(fenster().get_im_same() >= 1, "Shop aus dem Bitwarden-Import nicht als vorhanden erkannt");
    b.bild("64_import_keepassxc");
    app(|a| a.im_cancel());
    let _ = std::fs::remove_file(&kx);
    // 1Password (1PUX) nur Vorschau
    let op = oeffnen("1password.1pux");
    assert_eq!(fenster().get_im_source(), "1Password");
    b.bild("65_import_1password");
    app(|a| a.im_cancel());
    let _ = std::fs::remove_file(&op);
    // Unbekanntes Format
    std::fs::write(lauf.join("unbekannt.csv"), "a,b,c\n1,2,3\n").unwrap();
    app(|a| { a.w().set_im_open(true); a.im_datei(lauf.join("unbekannt.csv")); });
    assert!(!fenster().get_im_error().is_empty(), "unbekanntes Format ohne Hinweis");
    assert_eq!(fenster().get_im_source(), "", "Quelle der vorigen Datei bleibt stehen");
    b.bild("66_import_unbekannt");
    app(|a| a.im_cancel());
    b.groesse(BREIT, HOCH);

    // Ablaufhinweis bei gesperrtem Tresor: nach dem Sperren steht er auf der Startseite und beim Entsperren
    app(|a| a.lock());
    b.warten();
    let r = fenster().get_recent().row_data(0).expect("Tresor nicht in der Liste");
    assert!(!r.due.is_empty(), "kein Ablaufhinweis auf der Startseite");
    if nur_de() { assert!(r.due.contains("bald ab"), "Hinweis: {}", r.due); }
    b.bild("67_gesperrt_ablaufhinweis");
    app(|a| a.show_unlock(PathBuf::from(r.path.to_string())));
    b.warten();
    assert_eq!(fenster().get_unlock_due(), r.due);
    b.bild("68_entsperren_ablaufhinweis");

    // Getipptes, nicht abgeschicktes Hauptpasswort verschwindet nach der Sperrfrist aus dem Feld:
    // Die Eingabetaste schickt danach nichts mehr ab (ein leeres Passwort startet kein Entsperren).
    let versuch = |b: &Buehne| { b.taste(slint::platform::Key::Return.into()); let v = fenster().get_busy(); b.warten(); v };
    b.tippen("falsch");
    // Echtes Tippen setzt die Ruhezeit des PCs zurück, nachgeahmtes nicht: Steht der PC schon länger still, gälte das Feld
    // als längst geleert. Diesen Takt nach dem Tippen hier nachholen.
    app(|a| a.pw_geleert = false);
    let frist = app(|a| std::mem::replace(&mut a.st.idle_secs, 0));
    app(|a| a.tick());
    b.warten();
    assert!(!versuch(&b), "Passwort steht nach der Sperrfrist noch im Feld");
    app(|a| a.st.idle_secs = frist);
    b.tippen("falsch");
    assert!(versuch(&b), "Eingabetaste schickt das Passwort nicht ab, die Prüfung davor sagt nichts aus");
}

/// Prüfungen auf deutsche Texte nur im deutschen Lauf (CARDFOLD_LANG=en/es für Stichproben).
fn nur_de() -> bool { i18n::SPRACHE.load(std::sync::atomic::Ordering::Relaxed) == 0 }

/// Anfrage wie aus dem Browser: in einem eigenen Faden, während die Oberfläche weiterläuft.
fn browser_fragt<T: Send + 'static>(b: &Buehne, f: impl FnOnce(&mut browser_ui::UiBackend) -> T + Send + 'static) -> T {
    let t = std::thread::spawn(move || f(&mut browser_ui::UiBackend));
    for _ in 0..240 { if t.is_finished() { break; } b.warten(); }
    assert!(t.is_finished(), "Cardfold antwortet dem Browser nicht");
    t.join().unwrap()
}

/// Was bei gesperrter Anzeige schiefgehen kann. Beginnt und endet gesperrt, mit Browser-Zugang zu `pfad`.
fn ruhe_stoerungen(b: &Buehne, keys: &[(String, String)], pfad: &std::path::Path, karte: &str) {
    use browser::{Backend, SetLogin};
    const PW: &str = "nur-zum-testen-1";
    let w = fenster();
    let login = |url: &str, name: &str| SetLogin { url: url.into(), submit_url: String::new(), login: name.into(), password: "geheim4".into(), uuid: String::new(), group: String::new(), group_uuid: String::new() };
    let speichern = |name: &'static str| { let (k, l) = (keys.to_vec(), login("https://stoerung.example", name)); browser_fragt(b, move |u| u.set_login(&k, l)) };
    let holen = |url: &'static str| { let k = keys.to_vec(); browser_fragt(b, move |u| u.logins(&k, url, "")).map(|l| l.into_iter().map(|l| l.login).collect::<Vec<_>>()) };
    let in_datei = |name: &str| Vault::open(pfad, PW).unwrap().entries().0.iter().any(|e| e.get("UserName") == Some(name));
    let oeffnen = |p: &std::path::Path, pw: &str| {
        let n = app(|a| a.vaults.len());
        if w.get_start_mode() != "unlock" || w.get_page() != "start" { app(|a| a.show_unlock(p.to_path_buf())); }
        w.invoke_unlock(pw.into());
        for _ in 0..100 { if app(|a| a.vaults.len()) > n { break; } b.warten(); }
        assert_eq!(app(|a| a.vaults.len()), n + 1, "{p:?} geht nicht auf");
    };

    // Speichern misslingt (die Zwischendatei lässt sich nicht anlegen): Der Browser erfährt es jedes Mal, nichts gilt als erledigt.
    let sperre = pfad.with_extension("kdbx.cardfold-tmp");
    std::fs::create_dir(&sperre).unwrap();
    assert!(speichern("trotz").is_err() && speichern("trotz").is_err(), "misslungenes Speichern gilt als gelungen");
    assert!(holen("https://stoerung.example").is_ok_and(|l| l.is_empty()) || holen("https://stoerung.example").is_err(), "nicht Gespeichertes wird angeboten");
    std::fs::remove_dir(&sperre).unwrap();
    speichern("trotz").unwrap();
    assert!(in_datei("trotz"));

    // Sonst noch Ungespeichertes (hier von Hand nachgestellt) steht nach dem Entladen in der Datei, nicht im Nichts.
    app(|a| { a.ruhend[0].offen.as_mut().unwrap().v.set_meta_text("PROBE_REST", Some("da".into())); a.ruhend[0].altern(); a.ruhe_tick(false); });
    assert!(!app(|a| a.ruhend[0].geladen()));
    assert_eq!(Vault::open(pfad, PW).unwrap().meta_text("PROBE_REST").as_deref(), Some("da"), "beim Entladen verloren");

    // Ein anderes Gerät ändert die Datei, während der Tresor im Hintergrund geladen ist.
    assert_eq!(holen("https://example.com").unwrap(), ["erika"]);
    {
        let mut v = Vault::open(pfad, PW).unwrap();
        let mut e = v.new_entry("login");
        e.title = "Vom Handy".into();
        for (k, x) in [("URL", "https://handy.example"), ("UserName", "mobil"), ("Password", "geheim5")] { e.set(k, x); }
        v.upsert(&e).unwrap();
    }
    assert_eq!(holen("https://handy.example").unwrap(), ["mobil"], "fremde Änderung bleibt unbemerkt");

    // Eine andere Rückfrage ist offen: Die Browser-Frage wartet und folgt danach, statt zu scheitern.
    let (k, l) = (keys.to_vec(), browser_fragt(b, { let k = keys.to_vec(); move |u| u.logins(&k, "https://handy.example", "") }).unwrap().remove(0));
    let mut aendern = login("https://handy.example", "mobil");
    (aendern.uuid, aendern.password) = (l.uuid, "geheim6".into());
    app(|a| a.ask("Andere Frage".into(), String::new(), "Ja".into(), false, ConfirmAct::WipeExport));
    let t = std::thread::spawn(move || browser_ui::UiBackend.set_login(&k, aendern));
    for _ in 0..40 { if app(|a| a.br_wartend.is_some()) { break; } b.warten(); }
    app(|a| a.br_tick());
    assert!(!t.is_finished() && w.get_confirm_title() == "Andere Frage", "Browser-Frage verdrängt die andere oder scheitert");
    w.invoke_confirm_result(false);
    app(|a| a.br_tick());
    b.warten();
    assert!(w.get_confirm_open() && w.get_confirm_title() != "Andere Frage", "Browser-Frage kommt nicht nach");
    w.invoke_confirm_result(true);
    for _ in 0..40 { if t.is_finished() { break; } b.warten(); }
    assert_eq!(t.join().unwrap(), Ok(()));
    assert!(Vault::open(pfad, PW).unwrap().entries().0.iter().any(|e| e.get("Password") == Some("geheim6")));

    // Fenster zu, während der Browser etwas fragt: Die Frage ist beantwortet, das Fenster verschwindet, nichts bleibt hängen.
    let (k, l) = (keys.to_vec(), browser_fragt(b, { let k = keys.to_vec(); move |u| u.logins(&k, "https://handy.example", "") }).unwrap().remove(0));
    let mut aendern = login("https://handy.example", "mobil");
    aendern.uuid = l.uuid;
    let t = std::thread::spawn(move || browser_ui::UiBackend.set_login(&k, aendern));
    for _ in 0..40 { if w.get_confirm_open() { break; } b.warten(); }
    assert!(w.get_confirm_open());
    app(|a| { a.st.ruhe_erklaert = true; assert!(a.darf_schliessen() && a.in_den_hintergrund()); });
    for _ in 0..40 { if t.is_finished() { break; } b.warten(); }
    assert_eq!(t.join().unwrap(), Err(browser::E_CANCELLED));
    assert!(!w.get_confirm_open() && app(|a| a.versteckt && a.confirm.is_none()));
    // Meldungen aus dieser Zeit erscheinen beim nächsten Öffnen.
    app(|a| { a.snack("Probemeldung".into(), None); a.w().set_snack("".into()); a.nach_vorn(); });
    assert_eq!(w.get_snack(), "Probemeldung");

    // Zweiter Tresor offen, Karte aus dem gesperrten: dessen Entsperrseite erscheint trotzdem.
    let zwei = pfad.with_file_name("Zweiter.kdbx");
    Vault::create(&zwei, "Zweites-Passwort-2", "Zweiter").unwrap();
    oeffnen(&zwei, "Zweites-Passwort-2");
    assert!(w.get_page() == "home" && w.get_ruhe_aktiv());
    let m = serde_json::json!({ "uuid": karte, "url": "https://shop.example.net/kasse", "seite": "https://shop.example.net", "rollen": ["number"] });
    let k = keys.to_vec();
    let t = std::thread::spawn(move || browser_ui::UiBackend.eigen("cardfold-werte", &k, &m));
    for _ in 0..40 { if w.get_page() == "start" && w.get_start_mode() == "unlock" { break; } b.warten(); }
    assert!(w.get_page() == "start" && w.get_start_mode() == "unlock", "Entsperrseite fehlt, solange ein anderer Tresor offen ist");
    b.bild("85_karte_entsperren_zweiter_offen");
    oeffnen(pfad, PW);
    for _ in 0..100 { if t.is_finished() { break; } b.warten(); }
    assert!(t.join().unwrap().unwrap().to_string().contains("4111111111111111"));

    // Nur diesen Tresor schließen: Der Browser behält auch dann seinen Zugang.
    let i = w.get_nav().iter().position(|n| n.closable && n.vault == 1).expect("kein Schließen-Knopf am zweiten Tresor");
    app(|a| a.nav_close(i));
    assert!(app(|a| a.vaults.len() == 1 && a.vaults[0].v.path == zwei) && w.get_ruhe_aktiv());
    assert_eq!(holen("https://example.com").unwrap(), ["erika"]);

    // Typ-Editor offen beim Sperren: nach dem Entsperren geht es mit den Eingaben weiter.
    app(|a| { let id = a.vaults[0].types[0].id.clone(); a.type_open(&id, true); });
    w.invoke_te_name_edited("Mein Probetyp".into());
    app(|a| a.lock());
    assert!(!w.get_te_open());
    oeffnen(&zwei, "Zweites-Passwort-2");
    assert!(w.get_te_open() && w.get_te_name() == "Mein Probetyp", "Eingaben im Typ-Editor verloren: {}", w.get_te_name());
    b.bild("86_typ_editor_geht_weiter");
    // … und bleibt offen, wenn das Speichern misslingt
    let sperre = zwei.with_extension("kdbx.cardfold-tmp");
    std::fs::create_dir(&sperre).unwrap();
    app(|a| a.te_save());
    assert!(w.get_te_open() && !w.get_te_error().is_empty() && !app(|a| a.vaults[0].v.ungespeichert()));
    std::fs::remove_dir(&sperre).unwrap();
    // Gespeichert wird das zuletzt Getippte, nicht der Stand beim Öffnen.
    w.invoke_te_name_edited("Mein zweiter Probetyp".into());
    app(|a| a.te_save());
    assert!(!w.get_te_open());
    app(|a| a.lock());
    assert!(OV::new(Vault::open(&zwei, "Zweites-Passwort-2").unwrap()).types.iter().any(|t| t.custom_name.as_deref() == Some("Mein zweiter Probetyp")));

    // Hauptpasswort auf einem anderen Gerät geändert: Der alte Zugang endet, statt mit altem Stand weiterzulaufen.
    Vault::open(pfad, PW).unwrap().change_password("Ganz-Anders-456!").unwrap();
    assert!(holen("https://example.com").is_err());
    assert!(!w.get_ruhe_aktiv(), "Zugang trotz geändertem Hauptpasswort");
    Vault::open(pfad, "Ganz-Anders-456!").unwrap().change_password(PW).unwrap();
    app(|a| a.w().set_start_mode("list".into()));
    oeffnen(pfad, PW);
    app(|a| a.lock());
    assert_eq!(holen("https://example.com").unwrap(), ["erika"]);
    app(|a| a.st.ruhe_erklaert = false);
}

/// Cardfold sperrt sich, der verbundene Browser liest und speichert weiter.
fn ruhe_drehbuch(b: &Buehne) {
    use browser::{Backend, SetLogin};
    for _ in 0..100 { if app(|a| !a.vaults.is_empty()) { break; } b.warten(); }
    browser_ui::start().unwrap();
    let keys = vec![("Testbrowser".to_string(), "c2NobHVlc3NlbA==".to_string())];
    let (karte, pfad) = app(|a| {
        a.st.browser = true;
        let v = &mut a.vaults[0].v;
        v.set_meta_text(&format!("{}Testbrowser", browser::ASSOC_PREFIX), Some("c2NobHVlc3NlbA==".into()));
        let mut e = v.new_entry("login");
        e.title = "Beispiel".into();
        for (k, w) in [("URL", "https://example.com"), ("UserName", "erika"), ("Password", "geheim1")] { e.set(k, w); }
        v.upsert(&e).unwrap();
        let mut k = v.new_entry("credit_card");
        k.title = "Testkarte".into();
        for (f, w) in [("Card Number", "4111111111111111"), ("Expiry", "08/29"), ("CVV", "123")] { k.set(f, w); }
        v.upsert(&k).unwrap();
        let p = v.path.clone();
        a.after_change(0, Ok(()));
        a.vaults[0].v.save_if_dirty().unwrap();
        (browser::b64_to_hex(&k.uuid), p)
    });
    let hash = browser_fragt(b, |u| u.db_hash(false, &[])).expect("offen ohne Kennung");
    let verknuepft = |b: &Buehne| browser_fragt(b, |u| u.test_associate("Testbrowser", "c2NobHVlc3NlbA=="));
    assert_eq!(verknuepft(b), Ok(true));

    // Sperren: Die Anzeige ist leer, für den Browser ändert sich nichts.
    app(|a| a.lock());
    b.warten();
    let w = fenster();
    assert!(app(|a| a.vaults.is_empty()) && w.get_ruhe_aktiv());
    b.bild("80_gesperrt_browser_bleibt");
    assert_eq!(browser_fragt(b, |u| u.db_hash(false, &[])), Some(hash.clone()));
    assert_eq!(verknuepft(b), Ok(true));
    let k = keys.clone();
    let l = browser_fragt(b, move |u| u.logins(&k, "https://example.com/login", "")).unwrap();
    assert_eq!(l.iter().map(|l| (l.login.as_str(), l.password.as_str())).collect::<Vec<_>>(), [("erika", "geheim1")]);
    assert_eq!(browser_fragt(b, |u| u.logins(&[("Testbrowser".into(), "falsch".into())], "https://example.com", "").err()), Some(browser::E_ASSOCIATION), "fremder Browser bekommt Anmeldungen");

    // Neue Anmeldung aus dem Browser: steht sofort in der Datei, auf dem Bildschirm erscheint nichts davon.
    let k = keys.clone();
    browser_fragt(b, move |u| u.set_login(&k, SetLogin { url: "https://shop.example.net".into(), submit_url: String::new(), login: "max".into(), password: "geheim2".into(), uuid: String::new(), group: String::new(), group_uuid: String::new() })).unwrap();
    let mut v = Vault::open(&pfad, "nur-zum-testen-1").unwrap();
    assert!(v.entries().0.iter().any(|e| e.get("UserName") == Some("max") && e.get("Password") == Some("geheim2")), "neue Anmeldung nicht gespeichert");
    assert!(app(|a| a.vaults.is_empty()) && w.get_page() == "start" && w.get_tiles().row_count() == 0, "Inhalte trotz Sperre sichtbar");

    // Ohne Anfrage verlässt der Tresor den Speicher wieder, die nächste Anfrage holt ihn zurück.
    assert!(app(|a| a.ruhend[0].geladen()));
    app(|a| { a.ruhend[0].altern(); a.ruhe_tick(false); });
    assert!(!app(|a| a.ruhend[0].geladen()), "Tresor bleibt geladen");

    // Passwort ändern: Rückfrage auch bei gesperrter Anzeige
    let (k, u1) = (keys.clone(), l[0].uuid.clone());
    let t = std::thread::spawn(move || browser_ui::UiBackend.set_login(&k, SetLogin { url: "https://example.com".into(), submit_url: String::new(), login: "erika".into(), password: "geheim3".into(), uuid: u1, group: String::new(), group_uuid: String::new() }));
    for _ in 0..40 { if w.get_confirm_open() { break; } b.warten(); }
    assert!(w.get_confirm_open(), "keine Rückfrage zum neuen Passwort");
    b.bild("81_gesperrt_rueckfrage");
    w.invoke_confirm_result(true);
    while !t.is_finished() { b.warten(); }
    t.join().unwrap().unwrap();
    assert!(Vault::open(&pfad, "nur-zum-testen-1").unwrap().entries().0.iter().any(|e| e.get("Password") == Some("geheim3")));

    ruhe_stoerungen(b, &keys, &pfad, &karte);

    // Karte: erst das Hauptpasswort, danach kommt sie von selbst an.
    let m = serde_json::json!({ "uuid": karte, "url": "https://shop.example.net/kasse", "seite": "https://shop.example.net", "rollen": ["number", "cvv"] });
    let k = keys.clone();
    let t = std::thread::spawn(move || browser_ui::UiBackend.eigen("cardfold-werte", &k, &m));
    for _ in 0..40 { if w.get_start_mode() == "unlock" { break; } b.warten(); }
    assert_eq!(w.get_start_mode(), "unlock", "Karte ohne Entsperren");
    assert!(!t.is_finished());
    b.bild("82_karte_entsperren");
    w.invoke_unlock("nur-zum-testen-1".into());
    for _ in 0..100 { if t.is_finished() { break; } b.warten(); }
    let r = t.join().unwrap().unwrap();
    assert!(r.to_string().contains("4111111111111111") && r.to_string().contains("123"), "Kartenwerte: {r}");
    assert!(app(|a| a.vaults.len() == 1 && a.ruhend.is_empty()) && !w.get_ruhe_aktiv());
    assert!(app(|a| a.vaults[0].live.iter().any(|e| e.get("UserName") == Some("max"))), "gespeicherte Anmeldung fehlt nach dem Entsperren");

    // Einstellungen und Fenster schließen
    app(|a| a.go(Target::Settings));
    w.set_st_page("browser".into());
    b.bild("83_einstellung_browser");
    w.set_page("start".into());
    assert!(app(|a| a.in_den_hintergrund()) && w.get_confirm_open() && !app(|a| a.versteckt));
    b.bild("84_hinweis_hintergrund");
    w.invoke_confirm_result(true);
    b.warten();
    assert!(app(|a| a.versteckt && a.vaults.is_empty() && !a.ruhend.is_empty()));
    let k = keys.clone();
    assert_eq!(browser_fragt(b, move |u| u.logins(&k, "https://example.com", "")).unwrap()[0].password, "geheim3");
    app(|a| a.gerufen(None));
    assert!(!app(|a| a.versteckt), "zweiter Start zeigt das Fenster nicht");

    // Minimieren: aus der Taskleiste in den Infobereich, Tresor bleibt bis zur Frist offen, Lage und Größe bleiben
    let oeffnen = |b: &Buehne| { app(|a| a.show_unlock(pfad.clone())); w.invoke_unlock("nur-zum-testen-1".into()); for _ in 0..100 { if app(|a| !a.vaults.is_empty()) { break; } b.warten(); } };
    oeffnen(b);
    app(|a| { a.infobereich = Some(Infobereich::new().unwrap()); a.st.tray = false; let g = a.w().window().size(); a.lage.set(Some([120, 80, g.width as i64, g.height as i64, 0])); });
    let mini = || { w.window().set_minimized(true); app(|a| a.minimiert_pruefen()); app(|a| a.versteckt) };
    assert!(!mini(), "ausgeschaltet und trotzdem im Infobereich");
    app(|a| a.st.tray = true);
    assert!(app(|a| a.symbol_geht()));
    {
        assert!(mini() && app(|a| a.vaults.len() == 1 && a.infobereich.as_ref().unwrap().get_offen()));
        app(|a| a.tick());
        assert!(app(|a| a.vaults.len() == 1), "sperrt vor der Frist");
        app(|a| { a.kurz_zeigen(); a.nach_rueckfrage(); });
        assert!(app(|a| a.versteckt), "nach der Rückfrage bleibt das Fenster stehen");
        app(|a| a.gerufen(None));
        assert!(app(|a| !a.versteckt && !a.nur_frage && a.vaults.len() == 1) && !w.window().is_minimized());
        assert!(mini());
        app(|a| { a.hidden_since = Instant::now().checked_sub(Duration::from_secs(a.st.background_secs + 1)); a.tick(); });
        assert!(app(|a| a.vaults.is_empty() && a.versteckt && !a.infobereich.as_ref().unwrap().get_offen()), "im Infobereich läuft die Frist nicht");
        app(|a| a.gerufen(None));
    }
    w.window().set_minimized(false);
    app(|a| a.lock());
    app(|a| a.lage.set(None));

    // Enden: bei gesperrtem Bildschirm (nur mit dieser Einstellung), auf Wunsch, mit „gleich mitsperren“
    app(|a| a.ruhe_tick(true));
    assert!(!app(|a| a.ruhend.is_empty()));
    app(|a| { a.st.browser_ruhe = ruhe::BILDSCHIRM; a.ruhe_tick(true); });
    assert_eq!(browser_fragt(b, |u| u.db_hash(false, &[])), None);
    let wieder = |b: &Buehne| { app(|a| a.show_unlock(pfad.clone())); w.invoke_unlock("nur-zum-testen-1".into()); for _ in 0..100 { if app(|a| !a.vaults.is_empty()) { break; } b.warten(); } };
    wieder(b);
    app(|a| a.lock());
    assert!(w.get_ruhe_aktiv());
    w.invoke_ruhe_ende();
    b.warten();
    assert!(!w.get_ruhe_aktiv() && app(|a| a.ruhend.is_empty()));
    assert_eq!(browser_fragt(b, move |u| u.logins(&keys, "https://example.com", "").err()), Some(browser::E_NOT_OPENED));
    wieder(b);
    app(|a| { a.st.browser_ruhe = ruhe::GLEICH; a.lock(); });
    assert_eq!(browser_fragt(b, |u| u.db_hash(false, &[])), None);
    browser_ui::stop();
}

/// Was beim Speichern, Sperren und Übernehmen schiefgehen kann: Es wird gemeldet, und nichts geht verloren.
fn stoerungen_drehbuch(b: &Buehne) {
    use browser::Backend;
    const PW: &str = "nur-zum-testen-1";
    for _ in 0..100 { if app(|a| !a.vaults.is_empty()) { break; } b.warten(); }
    let w = fenster();
    let pfad = app(|a| a.vaults[0].v.path.clone());
    let sperre = pfad.with_extension("kdbx.cardfold-tmp");
    let klemmt = |an: bool| if an { std::fs::create_dir(&sperre).unwrap() } else { std::fs::remove_dir(&sperre).unwrap() };
    let entsperren = || {
        app(|a| a.show_unlock(pfad.clone()));
        w.invoke_unlock(PW.into());
        for _ in 0..100 { if app(|a| !a.vaults.is_empty()) { break; } b.warten(); }
        assert!(app(|a| a.vaults.len() == 1));
    };
    let datei = || Vault::open(&pfad, PW).unwrap();

    // Portdatei für den Browser: Fehlt sie oder zeigt sie auf ein beendetes Cardfold, legt sich die eigene wieder hin;
    // die eines anderen laufenden Cardfold bleibt.
    browser_ui::start().unwrap();
    let port = browser_ui::port_pruefen();
    let eigene = std::fs::read(&port).unwrap();
    std::fs::remove_file(&port).unwrap();
    browser_ui::port_pruefen();
    assert_eq!(std::fs::read(&port).unwrap(), eigene, "gelöschte Portdatei nicht ersetzt");
    let fremd = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let fremde = format!("{{\"port\":{},\"token\":\"fremd\"}}", fremd.local_addr().unwrap().port());
    std::fs::write(&port, &fremde).unwrap();
    browser_ui::port_pruefen();
    assert_eq!(std::fs::read_to_string(&port).unwrap(), fremde, "Portdatei eines laufenden Cardfold überschrieben");
    drop(fremd);
    browser_ui::port_pruefen();
    assert_eq!(std::fs::read(&port).unwrap(), eigene, "Portdatei eines beendeten Cardfold nicht ersetzt");
    browser_ui::stop();
    assert!(!port.exists(), "Portdatei bleibt nach dem Ausschalten liegen");

    // Neuer Eintrag mit Anhang, die Datei lässt sich nicht schreiben: Alles bleibt im Editor, der zweite Versuch gelingt ganz.
    app(|a| {
        let mut e = a.vaults[0].v.new_entry("login");
        e.set("UserName", "erika");
        a.open_editor(0, e, true);
        a.w().set_ed_entry_title("Mit Anhang".into());
        a.ed_attach_datei("Vertrag.txt".into(), b"Inhalt".to_vec());
    });
    let vorher = std::fs::read(&pfad).unwrap();
    klemmt(true);
    app(|a| a.ed_save());
    assert!(w.get_ed_open() && !w.get_snack().is_empty(), "misslungenes Speichern nicht gemeldet");
    b.bild("90_speichern_misslungen");
    assert!(app(|a| a.ed_anhaenge() == ["Vertrag.txt"] && a.ungespeichert() && a.vaults[0].v.entries().0.is_empty()));
    assert_eq!(std::fs::read(&pfad).unwrap(), vorher, "Tresordatei trotz Fehler verändert");
    klemmt(false);
    app(|a| a.ed_save());
    assert!(!w.get_ed_open());
    let mut v = datei();
    let e = v.entries().0.remove(0);
    assert_eq!((e.title.as_str(), v.attachment(&e.uuid, "Vertrag.txt")), ("Mit Anhang", Some(b"Inhalt".to_vec())));

    // Fenster schließen mitten in der Eingabe: erst fragen. Sperren mitten in der Eingabe: danach geht es weiter.
    app(|a| { let e = a.vaults[0].live[0].clone(); a.open_editor(0, e, false); a.w().set_ed_entry_title("Halb fertig".into()); });
    assert!(!app(|a| a.darf_schliessen()) && w.get_confirm_open());
    w.invoke_confirm_result(false);
    assert!(w.get_ed_open());
    app(|a| a.lock());
    assert!(!w.get_ed_open());
    entsperren();
    assert!(w.get_confirm_open(), "Entwurf wird nicht angeboten");
    b.bild("91_entwurf_anbieten");
    w.invoke_confirm_result(true);
    assert!(w.get_ed_open() && w.get_ed_entry_title() == "Halb fertig");
    app(|a| a.ed_save());
    assert_eq!(datei().entries().0[0].title, "Halb fertig");

    // Sperren, obwohl sich die Datei nicht schreiben lässt: gemeldet, der Stand liegt bei den Sicherungen.
    klemmt(true);
    app(|a| { a.vaults[0].v.set_meta_text("PROBE_REST", Some("da".into())); a.lock(); });
    assert!(!w.get_snack().is_empty(), "verlorener Stand nicht gemeldet");
    b.bild("92_gesperrt_mit_rettungskopie");
    klemmt(false);
    let ordner = vault::backup_dir_for(&pfad, None);
    let neueste = std::fs::read_dir(&ordner).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "kdbx")).max().unwrap();
    assert_eq!(Vault::open(&neueste, PW).unwrap().meta_text("PROBE_REST").as_deref(), Some("da"));
    entsperren();

    // Sicherung nicht möglich (statt des Ordners liegt dort eine Datei): gespeichert wird trotzdem, der Fehler erscheint.
    let weg = ordner.with_extension("beiseite");
    std::fs::rename(&ordner, &weg).unwrap();
    std::fs::write(&ordner, b"").unwrap();
    app(|a| { a.w().set_snack("".into()); let mut e = a.vaults[0].live[0].clone(); e.set("UserName", "max"); let r = a.vaults[0].v.upsert(&e); assert!(a.after_change(0, r)); });
    assert!(!w.get_snack().is_empty(), "misslungene Sicherung nicht gemeldet");
    b.bild("93_sicherung_misslungen");
    std::fs::remove_file(&ordner).unwrap();
    std::fs::rename(&weg, &ordner).unwrap();

    // Passwort-Erinnerung verschieben: kommt später wieder, nicht beim nächsten Entsperren.
    let ort = pfad.to_string_lossy().to_string();
    app(|a| a.open_pw(0, "remind"));
    w.invoke_pw_submit("falsch".into(), "".into(), "".into());
    assert!(w.get_pw_mode() == "remind" && !w.get_pw_error().is_empty());
    app(|a| a.pw_cancel());
    assert!(w.get_pw_mode() == "" && app(|a| a.st.reminder_next(&ort)).unwrap() > now_ms());

    // Eine andere Rückfrage ist offen: Die des Browsers wartet und kommt danach; „Nein“ meldet ihm „abgebrochen“.
    browser_ui::start().unwrap();
    app(|a| { a.st.browser = true; a.br_stand(); a.ask("Probe".into(), "Probe".into(), "Ja".into(), false, ConfirmAct::Discard); });
    let hash = browser_fragt(b, |u| u.db_hash(false, &[])).unwrap();
    let t = std::thread::spawn(move || browser_ui::UiBackend.associate("Firefox", "c2NobHVlc3NlbA==", &hash, false));
    for _ in 0..40 { if app(|a| a.br_wartend.is_some()) { break; } b.warten(); }
    app(|a| a.br_tick());
    assert!(!t.is_finished() && w.get_confirm_open() && w.get_confirm_title() == "Probe");
    w.invoke_confirm_result(false);
    app(|a| a.br_tick());
    assert!(w.get_confirm_open() && w.get_confirm_title() != "Probe", "Browser-Frage kommt nicht nach");
    w.invoke_confirm_result(false);
    for _ in 0..40 { if t.is_finished() { break; } b.warten(); }
    assert_eq!(t.join().unwrap(), Err(browser::E_CANCELLED));
    browser_ui::stop();

    // Eintippen auf Wunsch des Browsers: Passen zwei Anmeldungen zur Seite, wählt der Nutzer; gesperrt kommt ein Hinweis.
    app(|a| {
        for name in ["anna", "bernd"] {
            let mut e = a.vaults[0].v.new_entry("login");
            e.title = "Laden".into();
            for (k, x) in [("URL", "https://laden.example"), ("UserName", name), ("Password", "geheim6")] { e.set(k, x); }
            let r = a.vaults[0].v.upsert(&e);
            assert!(a.after_change(0, r));
        }
        a.autotype_suchen(0, "laden.example");
    });
    let wahl: Vec<String> = w.get_pick_items().iter().map(|s| s.to_string()).collect();
    assert!(w.get_pick_open() && wahl == ["Laden · anna", "Laden · bernd"], "Auswahl zum Eintippen: {wahl:?}");
    // Das Fenster hat hier keinen Titel; statt leerer Anführungszeichen steht die Seite da.
    assert!(w.get_pick_title().contains("laden.example"), "Überschrift: {}", w.get_pick_title());
    b.bild("94_eintippen_auswahl");
    w.set_pick_open(false);
    app(|a| { a.list = None; a.lock(); a.w().set_snack("".into()); a.autotype_suchen(0, "laden.example"); });
    assert!(!w.get_pick_open() && w.get_snack() == app(|a| a.t("autotypeLocked")).as_str(), "gesperrt fehlt der Hinweis: {}", w.get_snack());
    entsperren();

    // Tresor von einem anderen Gerät übernehmen, der Ordner ist nicht beschreibbar: Die Daten bleiben für den nächsten Versuch.
    let vorlage = pfad.with_file_name("Vorlage.kdbx");
    let adopt = {
        let mut v = Vault::create(&vorlage, PW, "Vorlage").unwrap();
        let mut e = v.new_entry("login");
        e.title = "Vom anderen Gerät".into();
        v.upsert(&e).unwrap();
        v.sync_setup("Probegerät", "probe-kennung").unwrap();
        let (bytes, pw) = v.transfer().unwrap();
        sync_ui::Adopt { group: v.sync_group().unwrap(), members: v.sync_members(), me: v.sync_identity("probe-kennung").unwrap(), bytes, pw }
    };
    let fertig = || { for _ in 0..100 { if !w.get_busy() { return; } b.warten(); } panic!("Übernahme endet nicht") };
    app(|a| { a.lock(); a.sync.adopt = Some(adopt); a.adopt_vault(pfad.join("gibt es nicht").join("Neu.kdbx"), PW.into()); });
    fertig();
    assert!(app(|a| a.sync.adopt.is_some() && a.vaults.is_empty()) && !w.get_nv_error().is_empty(), "gescheiterte Übernahme nicht gemeldet");
    let neu = pfad.with_file_name("Übernommen.kdbx");
    app(|a| { a.adopt_vault(neu.clone(), PW.into()); });
    fertig();
    assert!(app(|a| a.sync.adopt.is_none() && a.vaults.len() == 1));
    assert_eq!(Vault::open(&neu, PW).unwrap().entries().0[0].title, "Vom anderen Gerät");
}

#[test]
#[ignore]
fn stoerungen_im_speicher() { probelauf(stoerungen_drehbuch); }

#[test]
#[ignore]
fn browser_nach_sperren_im_speicher() { probelauf(ruhe_drehbuch); }

#[test]
#[ignore]
fn oberflaeche_im_speicher() {
    probelauf(drehbuch);
}

/// Ganze Oberfläche im Speicher mit leerem Probetresor starten und [ablauf] spielen.
fn probelauf(ablauf: fn(&Buehne)) {
    let ordner = PathBuf::from(std::env::var_os("CARDFOLD_PROBE").expect("CARDFOLD_PROBE: leerer Ordner"));
    // Frischer Unterordner je Lauf: keine gemerkte Fensterlage, nichts wird gelöscht.
    let lauf = ordner.join(format!("lauf-{}", std::process::id()));
    std::fs::create_dir_all(&lauf).unwrap();
    let tresor = lauf.join("Probe.kdbx");
    Vault::create(&tresor, "nur-zum-testen-1", "Probe").unwrap();
    // Einstellungen, Zwischenspeicher und Temp-Dateien nur in den Probeordner.
    // SAFETY: der Test läuft allein, bevor weitere Threads die Umgebung lesen.
    unsafe {
        for k in ["APPDATA", "LOCALAPPDATA", "TEMP", "TMP", "TMPDIR"] { std::env::set_var(k, &lauf); }
        std::env::set_var("CARDFOLD_OPEN", &tresor);
        std::env::set_var("CARDFOLD_PW", "nur-zum-testen-1");
    }
    // Andere Sprache für Stichproben: CARDFOLD_LANG=en bzw. es (Standard Deutsch, die Prüfungen erwarten deutsche Texte).
    let sprache = std::env::var("CARDFOLD_LANG").unwrap_or_else(|_| "de".into());
    std::fs::create_dir_all(lauf.join("Cardfold")).unwrap();
    std::fs::write(lauf.join("Cardfold").join("einstellungen.json"), serde_json::json!({ "ui.locale": sprache,
        // Mit niedrigster CPU-Priorität dauert der Lauf länger als die Sperre nach 5 Minuten ohne Eingabe.
        "lock.idleDesktopSeconds": 7200, "lock.backgroundDesktopSeconds": 7200 }).to_string()).unwrap();
    let fenster = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    fenster.set_size(slint::PhysicalSize::new(BREIT, HOCH));
    let buehne = Buehne { fenster, vergeben: Default::default(), post: Arc::default(), start: Instant::now(), bilder: ordner, ablauf };
    slint::platform::set_platform(Box::new(buehne)).expect("Plattform");
    super::main();
}

/// Gegenprobe mit KeePassXC: Tresor aus keepassxc-cli (Verweise, Platzhalter, Passkey, fremde Felder) in der echten
/// Oberfläche öffnen, Anzeige prüfen, jeden Eintrag einmal bearbeiten und speichern. Danach liest keepassxc-cli ihn wieder.
fn kpxc_drehbuch(b: &Buehne) {
    b.warten();
    for _ in 0..100 {
        if app(|a| !a.vaults.is_empty()) { break; }
        b.warten();
    }
    assert!(app(|a| !a.vaults.is_empty()), "Tresor nicht geöffnet");
    app(|a| a.st.discreet_secs = 0);
    let alle: Vec<(String, String)> = app(|a| a.vaults[0].live.iter().map(|e| (e.title.clone(), format!("0::{}", e.uuid))).collect());
    let schl = |t: &str| alle.iter().find(|(x, _)| x == t).unwrap_or_else(|| panic!("Eintrag {t} fehlt")).1.clone();
    let zeigen = |t: &str| -> Vec<DField> { app(|a| a.tile_clicked(&schl(t))); b.warten(); fenster().get_d_fields().iter().collect() };
    let wert_von = |z: &[DField], k: &str| z.iter().find(|r| r.key.as_str() == k).map(|r| r.value.to_string()).unwrap_or_else(|| panic!("Zeile {k} fehlt"));
    let kopie = |v: &str| app(|a| a.detail_copy.iter().any(|(_, x)| x == v));

    // Anzeige: wie KeePassXC aufgelöst
    let z = zeigen("Zweitzugang");
    assert_eq!(wert_von(&z, "UserName"), "erika.musterfrau");
    assert_eq!(wert_von(&z, "URL"), "https://bank.example");
    assert_eq!(wert_von(&z, "Kundennummer"), "Testnotiz Hauptkonto");
    assert!(kopie("Muster-Kennwort-1"), "Kennwort aus dem Verweis nicht kopierbar");
    assert_eq!(fenster().get_d_notes().as_str(), "Kunde Testnotiz Hauptkonto, angemeldet als erika.musterfrau");
    assert!(fenster().get_d_notes_verweis().contains("Hauptkonto"), "Marke an der Notiz fehlt");
    assert!(z.iter().find(|r| r.key.as_str() == "UserName").unwrap().verweis.contains("Hauptkonto"));
    b.bild("50_kpxc_zweitzugang");
    let z = zeigen("Kette");
    assert_eq!(wert_von(&z, "UserName"), "erika.musterfrau");
    assert!(kopie("Muster-Kennwort-1"));
    let z = zeigen("Platzhalter");
    assert_eq!(wert_von(&z, "URL"), "https://max.mustermann.example");
    assert_eq!(fenster().get_d_notes().as_str(), "Platzhalter unter https://max.mustermann.example");
    let z = zeigen("Hauptkonto");
    for k in ["Online-PIN", "Sicherheitsfrage"] { assert!(z.iter().find(|r| r.key.as_str() == k).unwrap_or_else(|| panic!("{k} fehlt")).secret, "{k} offen angezeigt"); }
    assert_eq!(wert_von(&z, "Kundennummer"), "K-4711");
    b.bild("51_kpxc_hauptkonto");
    let z = zeigen("Beispiel-Shop");
    assert!(z.iter().any(|r| r.key.as_str() == "Passkey" && r.value.contains("shop.example") && r.value.contains("erika")), "Passkey-Zeile fehlt");
    assert!(!z.iter().any(|r| r.key.starts_with("KPEX_")), "Passkey-Rohfelder sichtbar");
    b.bild("52_kpxc_passkey");
    let z = zeigen("Ohne Ziel");
    assert!(z.iter().find(|r| r.key.as_str() == "Password").unwrap().verweis.len() > 0, "kaputter Verweis ohne Marke");

    // Jeden Eintrag im Editor öffnen und speichern; im Hauptkonto die Notiz ändern
    for (t, _) in &alle {
        zeigen(t);
        fenster().invoke_d_edit();
        b.warten();
        assert!(app(|a| a.ed.is_some()), "Editor für {t} nicht offen");
        if t == "Zweitzugang" { assert_eq!(wert("Password"), "{REF:P@T:Hauptkonto}", "Editor zeigt nicht den Rohtext"); b.bild("53_kpxc_zweitzugang_editor"); }
        if t == "Hauptkonto" { app(|a| a.ed.as_mut().unwrap().work.set("Notes", "Testnotiz geändert in Cardfold")); }
        fenster().invoke_ed_save();
        b.warten();
        assert!(app(|a| a.ed.is_none()), "Speichern von {t} fehlgeschlagen");
    }
    app(|a| a.vaults[0].v.save_if_dirty().unwrap());
    // Nach der Änderung zeigt der Verweis den neuen Wert
    let z = zeigen("Zweitzugang");
    assert_eq!(wert_von(&z, "Kundennummer"), "Testnotiz geändert in Cardfold");
}

/// `CARDFOLD_KPXC=<Kopie des Testtresors>` (Passwort „Test-Passwort 123!“), `CARDFOLD_PROBE=<Bilderordner>`.
#[test]
#[ignore]
fn kpxc_gegenprobe() {
    let Some(tresor) = std::env::var_os("CARDFOLD_KPXC").map(PathBuf::from) else { return };
    let ordner = PathBuf::from(std::env::var_os("CARDFOLD_PROBE").expect("CARDFOLD_PROBE: leerer Ordner"));
    let lauf = ordner.join(format!("kpxc-{}", std::process::id()));
    std::fs::create_dir_all(lauf.join("Cardfold")).unwrap();
    // SAFETY: der Test läuft allein, bevor weitere Threads die Umgebung lesen.
    unsafe {
        for k in ["APPDATA", "LOCALAPPDATA", "TEMP", "TMP", "TMPDIR"] { std::env::set_var(k, &lauf); }
        std::env::set_var("CARDFOLD_OPEN", &tresor);
        std::env::set_var("CARDFOLD_PW", "Test-Passwort 123!");
    }
    std::fs::write(lauf.join("Cardfold").join("einstellungen.json"), serde_json::json!({ "ui.locale": "de" }).to_string()).unwrap();
    let fenster = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    fenster.set_size(slint::PhysicalSize::new(BREIT, 1400));
    let buehne = Buehne { fenster, vergeben: Default::default(), post: Arc::default(), start: Instant::now(), bilder: ordner, ablauf: kpxc_drehbuch };
    slint::platform::set_platform(Box::new(buehne)).expect("Plattform");
    super::main();
}

/// Große Pakete (Kartendesigns, Logos) in der echten Oberfläche importieren: annehmen, sofort nutzen, nach einem Neustart noch da.
fn pakete_drehbuch(b: &Buehne) {
    b.warten();
    for _ in 0..100 {
        if app(|a| !a.vaults.is_empty()) { break; }
        b.warten();
    }
    app(|a| a.st.discreet_secs = 0);
    let ordner = PathBuf::from(std::env::var_os("CARDFOLD_PAKETE").unwrap());
    let mut dateien: Vec<PathBuf> = std::fs::read_dir(&ordner).unwrap().flatten().map(|e| e.path()).collect();
    dateien.sort();
    let zahl = |t: &Templates| t.banks.iter().map(|x| x.products.len()).sum::<usize>();
    let vorher = app(|a| zahl(&a.tpl));
    let fragen = std::cell::Cell::new(0);
    let t0 = Instant::now();
    app(|a| a.daten_uebernehmen(dateien.clone(), |_, _| { fragen.set(fragen.get() + 1); true }));
    println!("Import: {} Dateien, {} Rückfragen, {} ms, Designs {vorher} → {}", dateien.len(), fragen.get(), t0.elapsed().as_millis(), app(|a| zahl(&a.tpl)));
    app(|a| a.go(Target::Settings));
    fenster().set_st_page("general".into());
    b.bild("70_import_meldung");
    assert_eq!(fragen.get(), dateien.len(), "nicht jedes Paket wurde angenommen: {}", fenster().get_snack());
    // Neustart: aus dem Datenordner lesen
    let dir = datenort::config_dir();
    let neu = Templates::load_mit(&datenpaket::designs("", &dir));
    assert_eq!(zahl(&neu), app(|a| zahl(&a.tpl)), "nach einem Neustart fehlen Designs");
    assert!(datenpaket::gespeichert(datenpaket::Art::Logos, &dir).is_some(), "Logos nach einem Neustart nicht lesbar");
    // Dauer der Einzelschritte: Umwandeln, Prüfen und Ablegen, Lesen beim Start, Auspacken beim ersten und bei jedem weiteren Mal
    let probe = std::env::temp_dir().join("tempo");
    for d in &dateien {
        let inhalt = std::fs::read(d).unwrap();
        let t0 = Instant::now();
        let paket = datenpaket::datei_zu_paket(&d.file_name().unwrap().to_string_lossy(), &inhalt, "2026-12-29T12:00").unwrap();
        let t1 = Instant::now();
        let art = datenpaket::importieren(&paket, &probe, "", |_| true).unwrap().art;
        let t2 = Instant::now();
        assert!(datenpaket::gespeichert(art, &probe).is_some());
        println!("{:?}: umwandeln {} ms, prüfen und ablegen {} ms, lesen {} ms", d.extension().unwrap(), (t1 - t0).as_millis(), (t2 - t1).as_millis(), t2.elapsed().as_millis());
    }
    let ziel = probe.join("logos");
    std::fs::create_dir_all(&ziel).unwrap();
    for lauf in ["erstes", "zweites"] {
        let t0 = Instant::now();
        datenpaket::logos_bereitstellen(&[], &probe, &ziel).unwrap();
        println!("{lauf} Anmelden: {} Logos, {} ms", crate::logolager::logo_namen(&ziel).len(), t0.elapsed().as_millis());
    }
    // Je Bank die Vorlagenleiste im Editor, die erste Vorlage wählen und speichern
    for (n, bank) in ["bcp", "deutsche-bank", "barclays", "banco-nacion"].iter().enumerate() {
        fenster().invoke_new_entry();
        b.warten();
        assert!(app(|a| a.ed.is_some()), "„Neuer Eintrag“ öffnet den Editor nicht (Durchgang {n}, 0 = aus den Einstellungen)");
        b.tippen("4111111111111111");
        let t0 = Instant::now();
        app(|a| { a.ed.as_mut().unwrap().bank = Some(bank.to_string()); a.ed_templates(); });
        let v = fenster().get_ed_templates();
        println!("{bank}: {} Vorlagen, {} ms", v.row_count(), t0.elapsed().as_millis());
        let erste = v.row_data(0).expect("keine Vorlage");
        fenster().invoke_ed_template(erste.id.clone());
        app(|a| { let e = a.ed.as_mut().unwrap(); e.work.title = format!("Karte {bank}"); });
        b.bild(&format!("71{}_editor_{bank}", (b'a' + n as u8) as char));
        fenster().invoke_ed_save();
        b.warten();
        assert!(app(|a| a.ed.is_none()), "Speichern der Karte {bank} fehlgeschlagen");
        b.bild(&format!("72{}_karte_{bank}", (b'a' + n as u8) as char));
    }
    let p = app(|a| a.vaults[0].v.path.clone());
    app(|a| a.go(Target::Section(p, "_all".into())));
    b.bild("73_alle_karten");
}

/// `CARDFOLD_PAKETE=<Ordner nur mit den Paketen>`, `CARDFOLD_PROBE=<Bilderordner>`.
#[test]
#[ignore]
fn pakete_importieren() {
    if std::env::var_os("CARDFOLD_PAKETE").is_none() { return }
    let ordner = PathBuf::from(std::env::var_os("CARDFOLD_PROBE").expect("CARDFOLD_PROBE: leerer Ordner"));
    let lauf = ordner.join(format!("pakete-{}", std::process::id()));
    std::fs::create_dir_all(lauf.join("Cardfold")).unwrap();
    let tresor = lauf.join("Probe.kdbx");
    Vault::create(&tresor, "nur-zum-testen-1", "Probe").unwrap();
    // SAFETY: der Test läuft allein, bevor weitere Threads die Umgebung lesen.
    unsafe {
        for k in ["APPDATA", "LOCALAPPDATA", "TEMP", "TMP", "TMPDIR"] { std::env::set_var(k, &lauf); }
        std::env::set_var("CARDFOLD_OPEN", &tresor);
        std::env::set_var("CARDFOLD_PW", "nur-zum-testen-1");
    }
    std::fs::write(lauf.join("Cardfold").join("einstellungen.json"), serde_json::json!({ "ui.locale": "de",
        "lock.idleDesktopSeconds": 7200, "lock.backgroundDesktopSeconds": 7200 }).to_string()).unwrap();
    let fenster = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    fenster.set_size(slint::PhysicalSize::new(BREIT, HOCH));
    let buehne = Buehne { fenster, vergeben: Default::default(), post: Arc::default(), start: Instant::now(), bilder: ordner, ablauf: pakete_drehbuch };
    slint::platform::set_platform(Box::new(buehne)).expect("Plattform");
    super::main();
}

/// Hinweis auf ein Update: Startseite, Leiste (breit und schmal), Einstellungen, Rückfrage bei offenem Editor.
fn update_drehbuch(b: &Buehne) {
    use crate::update::{Angebot, Fassung, Fehler};
    let pfad = std::env::var_os("CARDFOLD_UPDATE_TRESOR").map(PathBuf::from).unwrap();
    b.groesse(1100, 800);
    assert_eq!(fenster().get_up_text(), "", "ohne Setup-Ordner kein Hinweis");
    let da = || Ok(Some(Angebot { setup: "X:\\Setup.exe".into(), fassung: Fassung { version: [0, 9, 0], build: 999 } }));
    app(|a| a.up_ergebnis(da()));
    b.bild("80_update_start");
    assert!(fenster().get_up_text().contains("0.9.0 Build 999"));
    app(|a| { assert!(a.up_beim_beenden().is_some()); a.st.update_abgelehnt = 999; assert!(a.up_beim_beenden().is_none()); a.st.update_abgelehnt = 0; });
    app(|a| { a.show_unlock(pfad.clone()); a.unlock("nur-zum-testen-1".into()); });
    for _ in 0..40 { b.warten(); if app(|a| !a.vaults.is_empty()) { break; } }
    assert!(app(|a| !a.vaults.is_empty()), "Testtresor nicht offen");
    b.bild("81_update_leiste");
    fenster().set_nav_collapsed(true);
    b.bild("82_update_schmal");
    fenster().set_nav_collapsed(false);
    fenster().invoke_new_entry();
    b.warten();
    fenster().invoke_up_installieren();
    b.bild("83_update_rueckfrage");
    assert!(app(|a| matches!(a.confirm, Some(ConfirmAct::Update)) && !a.up.laeuft));
    app(|a| { a.confirm_result(false); a.close_editor(); a.go(Target::Settings); });
    fenster().set_st_page("about".into());
    b.bild("84_update_einstellungen");
    fenster().invoke_up_beenden_schalten(false);
    app(|a| { assert!(!a.st.update_beim_beenden && a.up_beim_beenden().is_none()); a.up_beenden_schalten(true); });
    app(|a| a.up_ergebnis(Err(Fehler::Signatur("Setup.exe".into()))));
    assert_eq!(fenster().get_up_text(), "");
    b.bild("85_update_fehler");
}

/// `CARDFOLD_PROBE=<Bilderordner>`; allein laufen lassen (eigene Plattform).
#[test]
#[ignore]
fn update_hinweis_im_speicher() {
    let ordner = PathBuf::from(std::env::var_os("CARDFOLD_PROBE").expect("CARDFOLD_PROBE: leerer Ordner"));
    let lauf = ordner.join(format!("update-{}", std::process::id()));
    std::fs::create_dir_all(lauf.join("Cardfold")).unwrap();
    let tresor = lauf.join("Probe.kdbx");
    Vault::create(&tresor, "nur-zum-testen-1", "Probe").unwrap();
    // SAFETY: der Test läuft allein, bevor weitere Threads die Umgebung lesen.
    unsafe {
        for k in ["APPDATA", "LOCALAPPDATA", "TEMP", "TMP", "TMPDIR"] { std::env::set_var(k, &lauf); }
        std::env::set_var("CARDFOLD_UPDATE_TRESOR", &tresor);
    }
    std::fs::write(lauf.join("Cardfold").join("einstellungen.json"), serde_json::json!({ "ui.locale": "de",
        "lock.idleDesktopSeconds": 7200, "lock.backgroundDesktopSeconds": 7200, "update.onQuit": true }).to_string()).unwrap();
    let fenster = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    fenster.set_size(slint::PhysicalSize::new(1100, 800));
    let buehne = Buehne { fenster, vergeben: Default::default(), post: Arc::default(), start: Instant::now(), bilder: ordner, ablauf: update_drehbuch };
    slint::platform::set_platform(Box::new(buehne)).expect("Plattform");
    super::main();
}
