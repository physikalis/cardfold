//! Bedient die Handy-Oberfläche (ui/android.slint) unsichtbar im Speicher am PC: kein Gerät, kein Emulator,
//! kein Fenster. Handyformat 412 × 900 logische Pixel (Maßstab 2), Bilder als PNG. Nur Musterdaten
//! (ERIKA MUSTERFRAU, offizielle Testkartennummern), Testpasswort „Test-Passwort 123!“.
//!
//! Bash: `CARDFOLD_PROBE=<leerer Ordner> cargo test --lib -j 2 -- --ignored oberflaeche`
//! Andere Sprache (Systemsprache am PC): zusätzlich `CARDFOLD_LANG=en` bzw. `CARDFOLD_LANG=ja` usw.

use super::*;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{EventLoopProxy, Platform, PointerEventButton, WindowAdapter, WindowEvent};
use std::sync::{Arc, Mutex};
use std::time::Duration;

// Breite in logischen Pixeln; CARDFOLD_BREIT=346 entspricht dem Wiko mit großer Anzeigegröße (Dichte 500).
fn breit() -> f32 { std::env::var("CARDFOLD_BREIT").ok().and_then(|s| s.parse().ok()).unwrap_or(412.0) }
const HOCH: f32 = 900.0;
const MASS: f32 = 2.0;
const PW: &str = "Test-Passwort 123!";

/// Prüfungen deutscher Anzeigetexte nur im deutschen Lauf; mit `CARDFOLD_LANG=en` bzw. `es` entstehen nur die Bilder.
macro_rules! nur_de { ($($t:tt)*) => { if crate::sprache::aktuell() == 0 { $($t)*; } } }

type Auftraege = Arc<Mutex<Vec<Box<dyn FnOnce() + Send>>>>;

struct Briefkasten(Auftraege);

impl EventLoopProxy for Briefkasten {
    fn quit_event_loop(&self) -> Result<(), slint::EventLoopError> { Ok(()) }
    fn invoke_from_event_loop(&self, e: Box<dyn FnOnce() + Send>) -> Result<(), slint::EventLoopError> {
        self.0.lock().unwrap().push(e);
        Ok(())
    }
}

struct Plattform { fenster: Rc<MinimalSoftwareWindow>, post: Auftraege, start: Instant }

impl Platform for Plattform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> { Ok(self.fenster.clone()) }
    fn duration_since_start(&self) -> Duration { self.start.elapsed() }
    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> { Some(Box::new(Briefkasten(self.post.clone()))) }
}

struct Buehne { fenster: Rc<MinimalSoftwareWindow>, post: Auftraege, bilder: PathBuf, hoch: std::cell::Cell<f32>, breit: std::cell::Cell<f32> }

impl Buehne {
    /// Liegengebliebene Aufträge (Bilder aus dem Zeichen-Faden), Zeitgeber und Animationen abarbeiten.
    fn warten(&self) {
        for _ in 0..6 {
            std::thread::sleep(Duration::from_millis(150));
            let a: Vec<_> = self.post.lock().unwrap().drain(..).collect();
            for f in a { f(); }
            slint::platform::update_timers_and_animations();
            self.zeichnen();
        }
    }

    fn groesse(&self, hoch: f32) {
        self.hoch.set(hoch);
        self.fenster.set_size(slint::PhysicalSize::new((self.breit.get() * MASS) as u32, (hoch * MASS) as u32));
        self.warten();
    }

    fn zeichnen(&self) -> (u32, u32, Vec<slint::Rgb8Pixel>) {
        let (b, h) = ((self.breit.get() * MASS) as u32, (self.hoch.get() * MASS) as u32);
        let mut p = vec![slint::Rgb8Pixel::default(); (b * h) as usize];
        self.fenster.request_redraw();
        self.fenster.draw_if_needed(|r| { r.render(&mut p, b as usize); });
        (b, h, p)
    }

    fn bild(&self, name: &str) {
        self.warten();
        let (b, h, p) = self.zeichnen();
        let roh: Vec<u8> = p.iter().flat_map(|x| [x.r, x.g, x.b]).collect();
        image::save_buffer(self.bilder.join(format!("{name}.png")), &roh, b, h, image::ColorType::Rgb8).unwrap();
    }

    /// Tablet quer: vorübergehend breites Fenster.
    fn bild_breit(&self, name: &str, breite: f32, hoch: f32) {
        self.breit.set(breite);
        self.groesse(hoch);
        self.bild(name);
        self.breit.set(breit());
        self.groesse(HOCH);
    }

    /// Langer Bildschirm (Einstellungen, Editor): vorübergehend hohes Fenster, damit alles auf ein Bild passt.
    fn bild_lang(&self, name: &str, hoch: f32) {
        self.groesse(hoch);
        self.bild(name);
        self.groesse(HOCH);
    }
}

fn st<R>(f: impl FnOnce(&mut St) -> R) -> R { with_st(f).expect("Zustand") }
fn fenster() -> AppWindow { st(|s| s.w()) }

/// Datum relativ zu heute als TT.MM.JJJJ bzw. MM/JJ.
fn tag(d: i64) -> String { (ablauf::today() + chrono::Duration::days(d)).format("%d.%m.%Y").to_string() }
fn monat(d: i64) -> String { (ablauf::today() + chrono::Duration::days(d)).format("%m/%y").to_string() }

fn eintrag(v: &mut vault::Vault, typ: &str, titel: &str, ordner: &str, werte: &[(&str, &str)]) -> String {
    let mut e = v.new_entry(typ);
    e.title = titel.into();
    e.folder = ordner.into();
    for (k, w) in werte { e.set(k, w); }
    v.upsert(&e).unwrap();
    e.uuid
}

/// Echtes Antippen jedes Datenfelds der offenen Karte (beide Seiten, im Detail oder im Vollbild, hoch und quer): kopiert wird
/// der Wert ohne Anzeigelücken, die Karte bleibt liegen; daneben getippt dreht sie sich. Liefert die geprüften Felder.
fn kartentipps(b: &Buehne, name: &str, zoom: bool) -> Vec<String> {
    let w = fenster();
    let marke = |w: u32, h: u32| {
        let mut b = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(w, h);
        b.make_mut_slice().fill(slint::Rgba8Pixel { r: 255, g: 0, b: 255, a: 255 });
        Image::from_rgba8(b)
    };
    let seite = || st(|s| if zoom { s.zoom_back } else { s.detail.as_ref().unwrap().back_shown });
    let mut geprueft = vec![];
    for _ in 0..2 {
        b.warten();
        let back = seite();
        // Kartenfläche im gezeichneten Bild suchen
        let (alt_v, alt_h) = if zoom { (w.get_zoom_img(), w.get_zoom_img_back()) } else { (w.get_d_card(), w.get_d_card_back()) };
        let wie = |i: &Image| { let g = i.size(); marke(g.width.max(1), g.height.max(1)) };
        if zoom { w.set_zoom_img(wie(&alt_v)); w.set_zoom_img_back(wie(&alt_h)); } else { w.set_d_card(wie(&alt_v)); w.set_d_card_back(wie(&alt_h)); }
        let (breit, _, p) = b.zeichnen();
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
        for (i, c) in p.iter().enumerate() { if c.r > 250 && c.g < 5 && c.b > 250 { let (x, y) = (i % breit as usize, i / breit as usize); x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x + 1); y1 = y1.max(y + 1); } }
        if zoom { w.set_zoom_img(alt_v); w.set_zoom_img_back(alt_h); } else { w.set_d_card(alt_v); w.set_d_card_back(alt_h); }
        assert!(x1 > x0 + 100 && y1 > y0 + 100, "{name}: Karte nicht gefunden ({x0},{y0})–({x1},{y1})");
        let (kx, ky, kb, kh) = (x0 as f64, y0 as f64, (x1 - x0) as f64, (y1 - y0) as f64);
        let quer = zoom && if back { w.get_zoom_quer_back() } else { w.get_zoom_quer() };
        let (svg, felder, gekennzeichnet) = gezeigte_seite(zoom).expect("offene Karte");
        let treffer = |fx: f64, fy: f64| klickfeld::finden(card::texte_bei(&svg, fx, fy), &felder, gekennzeichnet).cloned();
        let tipp = |fx: f64, fy: f64| {
            KOPIERT.with(|k| *k.borrow_mut() = None);
            let (dx, dy) = if quer { (1.0 - fy, fx) } else { (fx, fy) };
            let position = slint::LogicalPosition::new((kx + dx * kb) as f32 / MASS, (ky + dy * kh) as f32 / MASS);
            b.fenster.dispatch_event(WindowEvent::PointerMoved { position });
            b.fenster.dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
            b.fenster.dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
            b.fenster.dispatch_event(WindowEvent::PointerExited);
            b.warten();
            KOPIERT.with(|k| k.borrow_mut().take())
        };
        let mut schon = std::collections::HashSet::new();
        for (_, text, [l, o, r, u], k) in card::alle_texte(&svg) {
            let (fx, fy) = ((l + r) / 2.0 / k.0, (o + u) / 2.0 / k.1);
            let Some(f) = treffer(fx, fy).filter(|f| schon.insert(f.key.clone())) else { continue };
            let ist = tipp(fx, fy);
            assert_eq!(ist.as_deref(), Some(f.wert.as_str()), "{name}: Tippen auf „{text}“ ({}) kopiert nicht", f.key);
            assert_eq!(seite(), back, "{name}: Tippen auf „{text}“ dreht die Karte");
            if matches!(f.key.as_str(), "Card Number" | "IBAN") { assert!(!ist.unwrap().contains(char::is_whitespace), "{name}: {} mit Leerzeichen kopiert", f.key); }
            geprueft.push(f.key);
        }
        let (fx, fy) = (1..40).flat_map(|i| (1..25).map(move |j| (i as f64 / 40.0, j as f64 / 25.0))).find(|(x, y)| treffer(*x, *y).is_none()).expect("keine freie Fläche");
        assert_eq!(tipp(fx, fy), None, "{name}: Tippen auf freie Fläche kopiert");
        assert_eq!(seite(), !back, "{name}: Tippen auf freie Fläche dreht nicht");
    }
    geprueft
}

/// Widget: folgt Änderungen der Karte, verliert sein Bild nach dem Löschen und bleibt beim Öffnen eines anderen Tresors unberührt.
fn widget_abgleich(daten: &std::path::Path, u: &HashMap<&str, String>) {
    let (live, tresor) = st(|s| { let v = s.vault.as_mut().unwrap(); (v.entries().0, v.path.to_string_lossy().to_string()) });
    let typen = |id: &str| st(|s| crate::typ(s.vault.as_ref().unwrap(), id));
    let finde = |k: &str| live.iter().find(|e| e.uuid == u[k]).unwrap().clone();
    let gleich = |l: &[crate::vault::Entry], t: &str| crate::widget::abgleich(daten, t, l, &typen);
    for k in ["wlan", "kunde", "mitglied"] {
        let e = finde(k);
        let token = crate::widget::vorbereiten(daten, &tresor, &e, &typen(&e.type_id)).expect(k);
        let (png, json) = (daten.join(format!("widget/{token}.png")), daten.join(format!("widget/{token}.json")));
        let bild = std::fs::read(&png).unwrap();
        // Der Code im Bild ist lesbar und enthält den richtigen Inhalt
        let c = crate::code_lesen::lesen_bild(&bild).unwrap().unwrap_or_else(|| panic!("{k}: Code nicht lesbar"));
        let gelesen = format!("{c:?}");
        assert!(gelesen.contains(match k { "wlan" => "Musternetz-5G", "kunde" => "2401778831052", _ => "TSV*M-2026-0471" }), "{k}: {gelesen}");
        let text = std::fs::read_to_string(&json).unwrap();
        assert!(!text.contains("Test-Kennwort"), "Kennwort im Klartext in der Beschreibung");
        assert!(gleich(&live, &tresor));
        assert_eq!(std::fs::read(&png).unwrap(), bild, "{k}: ohne Änderung neu gezeichnet");
        // Anderer Tresor offen: nichts anfassen
        gleich(&[], "anderer.kdbx");
        assert!(png.exists(), "{k}: anderer Tresor hat das Bild gelöscht");
        // Geändert
        let mut neu = e.clone();
        neu.title = "Neuer Name".into();
        match k { "wlan" => neu.values.insert("Password".into(), "anders 456".into()), "kunde" => neu.values.insert("Barcode Value".into(), "4006381333931".into()), _ => neu.values.insert("Barcode Value".into(), "NEU".into()) };
        gleich(&[neu], &tresor);
        assert_ne!(std::fs::read(&png).unwrap(), bild, "{k}: Änderung nicht übernommen");
        assert!(std::fs::read_to_string(&json).unwrap().contains("Neuer Name"));
        // Gelöscht, dann wiederhergestellt
        gleich(&[], &tresor);
        assert!(!png.exists(), "{k}: Bild nach dem Löschen noch da");
        gleich(&live, &tresor);
        assert_eq!(std::fs::read(&png).unwrap(), bild, "{k}: nach dem Wiederherstellen kein Bild");
        crate::widget::verwerfen(daten, &token);
    }
    assert!(!gleich(&live, &tresor), "Widget-Ordner nicht leer");
}

/// Tresor mit Musterdaten: Bankkarten, Ausweise, WLAN, Bezahldienst, Kundenkarte, Zugang.
fn musterdaten(pfad: &Path) -> HashMap<&'static str, String> {
    let mut v = vault::Vault::create(pfad, PW, "Probe").unwrap();
    let banken = v.create_folder("Banken", "", "sym:account_balance_outlined", None).unwrap();
    let reisen = v.create_folder("Reisen", "", "sym:flight", None).unwrap();
    let archiv = v.create_folder("Archiv", "", "sym:inventory_2_outlined", None).unwrap();
    let mut u = HashMap::new();
    u.insert("visa", eintrag(&mut v, "credit_card", "Musterbank Visa", &banken, &[("Issuer", "Musterbank"), ("Card Number", "4000056655665556"),
        ("Cardholder", "ERIKA MUSTERFRAU"), ("Expiry", &monat(20)), ("Network", "visa"), ("Card Kind", "debit"), ("CVV", "123"), ("PIN", "1234"),
        ("URL", "https://www.example.com"), ("Block Hotline Domestic", "116 116"), ("IBAN", "DE02 1203 0000 0000 2020 51"), ("BIC", "BYLADEM1001")]));
    u.insert("master", eintrag(&mut v, "credit_card", "Kreditkarte Mastercard", &banken, &[("Card Number", "5555555555554444"),
        ("Cardholder", "ERIKA MUSTERFRAU"), ("Expiry", "12/29"), ("Network", "mastercard"), ("Card Kind", "credit")]));
    u.insert("pass", eintrag(&mut v, "passport", "Reisepass Erika", &reisen, &[("Issuing State", "D"), ("Document Number", "C01X00T47"),
        ("Surname", "Mustermann"), ("Given Names", "Erika"), ("Date of Birth", "12.08.1983"), ("Sex", "F"), ("Nationality", "DEUTSCH"),
        ("Place of Birth", "Berlin"), ("Issue Date", "01.03.2017"), ("Expiry Date", &tag(120)), ("Issuing Authority", "Stadt Köln")]));
    u.insert("visum", eintrag(&mut v, "visa", "Visum Peru", &reisen, &[("Issuing State", "PER"), ("Visa Type", "Tourismus"),
        ("Passport Number", "C01X00T47"), ("Expiry Date", &tag(300))]));
    // Abgelaufenes Visum mit Seite, Einreisen und Foto der Visumseite (14.6)
    u.insert("visum_alt", eintrag(&mut v, "visa", "Visum USA", &reisen, &[("Issuing State", "USA"), ("Visa Type", "B1/B2"),
        ("Passport Number", "C01X00T47"), ("Valid From", "01.02.2019"), ("Expiry Date", "31.01.2024"), ("Passport Page", "12"), ("Entries", "multiple")]));
    v.add_attachment(&u["visum_alt"], "datenseite.jpg", muster_seite()).unwrap();
    v.add_attachment(&u["pass"], "datenseite.jpg", muster_seite()).unwrap();
    // Führerschein der USA mit eigener Vorlage und Bundesstaat (14.21), Nummern 4d usw. (14.13)
    u.insert("fs_usa", eintrag(&mut v, "identity_card", "Driver License", &reisen, &[("Document Type", "driving_licence"), ("Issuing State", "USA"),
        ("Issuing Region", "California"), ("Document Number", "D1234567"), ("Surname", "Musterfrau"), ("Given Names", "Erika"),
        ("Date of Birth", "12.08.1984"), ("Issue Date", "01.03.2022"), ("Expiry Date", "12.08.2030"), ("License Classes", "C"), ("Eye Color", "BRO")]));
    u.insert("ausweis", eintrag(&mut v, "identity_card", "Personalausweis", "", &[("Document Type", "id_card"), ("Issuing State", "D"),
        ("Document Number", "T22000129"), ("Surname", "Mustermann"), ("Given Names", "Erika"), ("Date of Birth", "12.08.1983"),
        ("Nationality", "DEUTSCH"), ("Expiry Date", "01.08.2031"), ("CAN", "123456")]));
    u.insert("fuehrerschein", eintrag(&mut v, "identity_card", "Führerschein", "", &[("Document Type", "driving_licence"), ("Issuing State", "D"),
        ("Document Number", "B072RRE2I55"), ("Surname", "Mustermann"), ("Given Names", "Erika"), ("Date of Birth", "12.08.1983"),
        ("Expiry Date", "19.01.2033"), ("License Classes", "AM, B, L")]));
    u.insert("wlan", eintrag(&mut v, "wifi", "Hotel Muster", &reisen, &[("SSID", "Musternetz-5G"), ("Password", "Test-Kennwort 123"),
        ("WiFi Security", "wpa2"), ("Valid Until", &tag(-10))]));
    u.insert("yape", eintrag(&mut v, "payment_service", "Yape", "", &[("Provider", "yape"), ("Phone", "987 654 321"), ("Account Holder", "Erika Musterfrau")]));
    u.insert("kunde", eintrag(&mut v, "customer_card", "Bonuskarte", "", &[("Issuer", "Mustermarkt"), ("Product", "Bonuskarte"), ("Cardholder", "ERIKA MUSTERFRAU"),
        ("Customer Number", "2401778831052"), ("Barcode Value", "2401778831052"), ("Barcode Format", "ean13"), ("Code Design", "customer")]));
    u.insert("mitglied", eintrag(&mut v, "membership", "Sportverein", "", &[("Issuer", "TSV Musterstadt 1898 e. V."), ("Cardholder", "ERIKA MUSTERFRAU"),
        ("Member Number", "M-2026-0471"), ("Expiry", "12/2027"), ("Barcode Value", "TSV*M-2026-0471"), ("Barcode Format", "qr")]));
    u.insert("appcode", eintrag(&mut v, "customer_card", "Kaffeekarte", "", &[("Issuer", "Musterkaffee"), ("Cardholder", "ERIKA MUSTERFRAU"),
        ("Customer Number", "0471 2026 1898"), ("Barcode Value", "MK*047120261898"), ("Barcode Format", "qr"), ("Code Design", "app"), ("Brand Color", "brown")]));
    u.insert("allzweck", eintrag(&mut v, "general_card", "Bibliotheksausweis", "", &[("Barcode Value", "MUSTER-0815"), ("Barcode Format", "code128")]));
    u.insert("zugang", eintrag(&mut v, "login", "Muster-Webmail", "", &[("UserName", "erika@example.com"), ("Password", "test1234"),
        ("URL", "https://mail.example.com"), ("Notes", "Nur Musterdaten."),
        // Zwei-Faktor-Code im KeePassXC-Format; Geheimnis aus RFC 6238 (kein echtes)
        ("otp", "otpauth://totp/Muster-Webmail:erika?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&period=30&digits=6&issuer=Muster-Webmail")]));
    u.insert("alt", eintrag(&mut v, "credit_card", "Alte Karte", &archiv, &[("Card Number", "4242424242424242"), ("Expiry", "01/24"), ("Network", "visa")]));
    // Favorit
    let mut e = v.entries().0.into_iter().find(|e| e.uuid == u["zugang"]).unwrap();
    e.favorite = true;
    v.upsert(&e).unwrap();
    ablauf::set_folder_archive(&mut v, &archiv, true);
    v.save().unwrap();
    u
}

/// Position eines Kategorie-Chips über die Kennung (die Namen sind übersetzt).
fn kat(id: &str) -> usize { st(|s| s.cats.iter().filter(|c| !c.hidden).position(|c| c.id == id)).unwrap_or_else(|| panic!("Kategorie {id} fehlt")) }

fn zeile_von(titel: &str) -> usize {
    fenster().get_items().iter().position(|i| i.title == titel).unwrap_or_else(|| panic!("{titel} fehlt in der Liste"))
}

fn ed_zeile(key: &str) -> i32 {
    fenster().get_ed_fields().iter().position(|f| f.key == key).unwrap_or_else(|| panic!("Feld {key} fehlt")) as i32
}

fn ed_wert(key: &str) -> String { st(|s| s.ed.as_ref().unwrap().work.get(key).unwrap_or("").to_string()) }

/// Editor ohne Speichern schließen (Rückfrage „Verwerfen“ bestätigen).
fn verwerfen(b: &Buehne) {
    let w = fenster();
    w.invoke_ed_cancel();
    b.warten();
    if w.get_confirm_open() { w.invoke_confirm_result(true); }
    b.warten();
}

/// ICAO-/BSI-Muster: Reisepass ERIKA MUSTERMANN (Datenseite 2017).
const MUSTER_MRZ: [&str; 2] = ["P<D<<MUSTERMANN<<ERIKA<<<<<<<<<<<<<<<<<<<<<<", "C01X00T478D<<6408125F2702283<<<<<<<<<<<<<<<4"];

/// TD3-MRZ für den simulierten Chip mit den gegebenen Zugangsdaten (Prüfziffern nach ICAO 9303).
fn td3_mrz(nummer: &str, geburt: &str, ablauf: &str) -> [String; 2] {
    let pz = |s: &str| mrz_lesen::pruefziffer(s.as_bytes()) as char;
    let n = format!("{nummer:<<9}");
    let (g, a, opt) = (geburt.to_string(), ablauf.to_string(), "<".repeat(14));
    let gesamt = format!("{n}{}{g}{}{a}{}{opt}{}", pz(&n), pz(&g), pz(&a), pz(&opt));
    let zeile2 = format!("{n}{}D<<{g}{}F{a}{}{opt}{}{}", pz(&n), pz(&g), pz(&a), pz(&opt), pz(&gesamt));
    [format!("{:<<44}", "P<D<<MUSTERMANN<<ERIKA"), zeile2]
}

/// Foto einer Datenseite (nur Flächen und Linien, keine Daten) als JPEG.
fn muster_seite() -> Vec<u8> {
    let mut bild = image::RgbImage::new(600, 420);
    for (x, y, p) in bild.enumerate_pixels_mut() {
        let foto = (30..190).contains(&x) && (60..270).contains(&y);
        let zeile = x > 220 && x < 560 && (y % 40) < 6 && y > 60 && y < 300;
        let mrz = y > 330 && y < 390 && x > 30 && x < 570 && (y % 26) < 12 && (x % 14) < 9;
        p.0 = if foto { [150, 160, 172] } else if zeile || mrz { [60, 64, 80] } else { [226, 232, 240] };
    }
    let mut v = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(bild).write_to(&mut v, image::ImageFormat::Jpeg).unwrap();
    v.into_inner()
}

/// Lichtbild für den simulierten Chip: graue Silhouette als JPEG (kein echtes Gesicht).
fn muster_foto() -> Vec<u8> {
    let mut bild = image::RgbImage::new(120, 160);
    for (x, y, p) in bild.enumerate_pixels_mut() {
        let (dx, dy) = (x as f32 - 60.0, y as f32 - 62.0);
        let kopf = dx * dx / 900.0 + dy * dy / 1400.0 < 1.0;
        let schulter = y > 115 && (dx.abs() < 55.0 - (160.0 - y as f32) * 0.4);
        p.0 = if kopf || schulter { [120, 128, 140] } else { [214, 226, 236] };
    }
    let mut v = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(bild).write_to(&mut v, image::ImageFormat::Jpeg).unwrap();
    v.into_inner()
}

#[test]
#[ignore]
fn oberflaeche_handy() {
    let ordner = PathBuf::from(std::env::var_os("CARDFOLD_PROBE").expect("CARDFOLD_PROBE: leerer Ordner"));
    let lauf = ordner.join(format!("lauf-{}", std::process::id()));
    let daten = lauf.join("daten");
    std::fs::create_dir_all(&daten).unwrap();
    // Banklogos wie auf dem Handy (bei Bedarf aus der Bibliothek)
    logos_anmelden(&daten);
    let u = musterdaten(&daten.join("Probe.kdbx"));

    let fenster_ = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    let post: Auftraege = Arc::default();
    slint::platform::set_platform(Box::new(Plattform { fenster: fenster_.clone(), post: post.clone(), start: Instant::now() })).expect("Plattform");
    let b = Buehne { fenster: fenster_, post, bilder: lauf.clone(), hoch: std::cell::Cell::new(HOCH), breit: std::cell::Cell::new(breit()) };
    let w = AppWindow::new().unwrap();
    b.fenster.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: MASS });
    w.show().unwrap();
    b.groesse(HOCH);
    start(&w, daten.clone());
    // Statusleiste und Gestenleiste wie auf dem Handy
    w.set_top_inset(28.0);
    w.set_bottom_inset(16.0);
    b.bild("01_entsperren");

    use slint::Model;
    // Tresore verwalten: einer verknüpft (ausgedachter Speicherort), einer nur auf dem Gerät
    std::fs::copy(daten.join("Probe.kdbx"), daten.join("Zweiter Tresor.kdbx")).unwrap();
    // Auswählen allein ändert nichts Dauerhaftes: Gemerkt wird ein Tresor erst, wenn er sich öffnen lässt.
    crate::refresh_vaults(&w);
    w.invoke_pick_vault(1);
    assert_eq!(w.get_vault_index(), 1);
    assert!(!std::fs::read_to_string(daten.join("aktuell")).unwrap_or_default().contains("Zweiter"), "nur ausgewählter Tresor als geöffnet gemerkt");
    // Fingerabdruck des ersten Tresors: Einrichten, Abbrechen und Entfernen beim zweiten lassen ihn unberührt.
    let (erster, zweiter) = (daten.join("Probe.kdbx"), daten.join("Zweiter Tresor.kdbx"));
    let bestaetigen = |ja: bool| crate::bio::BESTAETIGT.store(ja, std::sync::atomic::Ordering::Relaxed);
    crate::bio::merken(&erster, PW);
    assert!(crate::bio::da(&erster) && !crate::bio::da(&zweiter) && !w.get_bio_enrolled(), "Fingerabdruck gilt für den falschen Tresor");
    bestaetigen(false);
    crate::bio::merken(&zweiter, "anderes");
    bestaetigen(true);
    assert!(crate::bio::da(&erster) && !crate::bio::da(&zweiter));
    crate::bio::merken(&zweiter, "anderes");
    assert!(w.get_bio_enrolled());
    w.set_status("".into());
    b.bild("01a_zwei_tresore");
    w.invoke_pick_vault(0);
    assert_eq!(w.get_vault_index(), 0);
    crate::orte::verknuepfen(&daten, &daten.join("Probe.kdbx"), "content://beispiel/tresor", "Google Drive · Probe.kdbx", "");
    w.invoke_vlt_show();
    assert_eq!(w.get_screen(), "vaults");
    assert_eq!(w.get_vlt_rows().row_count(), 2);
    b.bild("01b_tresore_verwalten");
    w.set_vlt_confirm(1);
    b.bild("01c_tresor_entfernen_fragen");
    w.invoke_vlt_remove(1);
    assert_eq!(w.get_vlt_rows().row_count(), 1, "„Zweiter Tresor“ nicht entfernt");
    assert!(!daten.join("Zweiter Tresor.kdbx").exists());
    assert!(crate::bio::da(&erster) && !crate::bio::da(&zweiter), "Entfernen trifft den Fingerabdruck des anderen Tresors");
    assert_eq!(w.get_sich_entfernte().row_count(), 0, "zweiter Tresor hatte keine Sicherungen");
    // Automatische Sicherungen des verbliebenen Tresors: Liste mit Datum, neueste zuerst
    w.invoke_sich_tresor(0);
    assert_eq!(w.get_screen(), "sicherungen");
    assert!(w.get_sich_zeilen().row_count() > 0 && !w.get_sich_entfernt());
    b.bild("01f_sicherungen");
    w.invoke_sich_close();
    assert_eq!(w.get_screen(), "vaults");
    w.invoke_vlt_close();
    assert_eq!(w.get_screen(), "unlock");
    crate::orte::loesen(&daten, &daten.join("Probe.kdbx"));

    // Ohne Tresor: kein Passwortfeld, sondern „Neuen Tresor anlegen“ und „Von anderem Gerät übernehmen“
    std::fs::rename(daten.join("Probe.kdbx"), lauf.join("Probe.kdbx.weg")).unwrap();
    crate::refresh_vaults(&w);
    assert_eq!(w.get_vault_list().row_count(), 0);
    b.bild("01d_ohne_tresor");
    w.invoke_new_vault();
    assert_eq!(w.get_screen(), "adopt");
    assert!(w.get_adopt_new(), "„Neuen Tresor anlegen“ öffnet nicht das Anlegen");
    w.invoke_adopt_cancel();
    assert_eq!(w.get_screen(), "unlock");
    std::fs::rename(lauf.join("Probe.kdbx.weg"), daten.join("Probe.kdbx")).unwrap();
    crate::refresh_vaults(&w);
    assert_eq!(w.get_vault_list().row_count(), 1);

    // Getipptes, nicht abgeschicktes Hauptpasswort verschwindet, wenn das Handy sperrt
    w.set_pw("halb getippt".into());
    crate::with_st(|s| s.sperren());
    assert_eq!((w.get_pw().as_str(), w.get_screen().as_str()), ("", "unlock"), "Passwort bleibt nach dem Sperren im Feld");

    // Entsperren
    w.invoke_unlock(PW.into());
    for _ in 0..200 { if w.get_screen() == "list" { break; } b.warten(); }
    assert_eq!(w.get_screen(), "list", "nicht entsperrt: {}", w.get_status());
    b.bild("02_startseite");
    // Ohne Android gibt es keinen Autofill-Dienst: also keine Frage nach dem Entsperren; die Frage selbst als Bild.
    assert!(!w.get_confirm_open(), "Rückfrage nach dem Entsperren offen: {}", w.get_confirm_title());
    crate::edit::ask_autofill();
    assert!(w.get_confirm_open());
    b.bild("02a_frage_autofill");
    w.invoke_confirm_result(false);
    assert!(!w.get_confirm_open());
    // Vorgemerkte Anmeldungen (auf iPhone und iPad aus Safari): neu speichern, zurückstellen, verwerfen, aktualisieren
    {
        use crate::eingang::{self, Neu, PROBE};
        let merke = |id: &str, pass: &str| PROBE.lock().unwrap().push(Neu { id: id.into(), seite: "vormerkung.example".into(), user: "erika".into(), pass: pass.into(), ..Default::default() });
        let offen = || PROBE.lock().unwrap().len();
        let im_tresor = || crate::with_st(|s| s.vault.as_mut().unwrap().entries().0.into_iter().filter(|e| e.get("URL") == Some("https://vormerkung.example"))
            .map(|e| (e.uuid.clone(), e.get("Password").unwrap_or("").to_string())).collect::<Vec<_>>()).unwrap();
        merke("1", "erstes");
        eingang::nach_entsperren();
        assert!(w.get_confirm_open() && w.get_confirm_text().contains("vormerkung.example") && !w.get_confirm_text().contains("erstes"), "Rückfrage fehlt oder zeigt das Passwort");
        b.bild("02e_anmeldung_vorgemerkt");
        w.invoke_confirm_result(false);
        assert!(w.get_confirm_open() && w.get_confirm_danger(), "keine Frage nach dem Verwerfen");
        b.bild("02f_vorgemerkt_verwerfen");
        w.invoke_confirm_result(false);
        assert!(!w.get_confirm_open() && offen() == 1, "zurückgestellte Anmeldung ist weg oder wird sofort wieder gezeigt");
        eingang::nach_entsperren();
        w.invoke_confirm_result(true);
        assert_eq!((offen(), im_tresor().len(), im_tresor()[0].1.as_str()), (0, 1, "erstes"));
        let uuid = im_tresor()[0].0.clone();
        // Dieselbe Anmeldung noch einmal: ohne Frage erledigt; ein anderes Passwort: aktualisieren
        merke("2", "erstes"); merke("3", "zweites");
        eingang::pruefen();
        assert_eq!((w.get_confirm_open(), offen()), (true, 1));
        b.bild("02g_vorgemerkt_aktualisieren");
        w.invoke_confirm_result(true);
        assert_eq!((offen(), im_tresor()), (0, vec![(uuid.clone(), "zweites".to_string())]));
        // Dieselbe Anmeldung auf einer anderen Seite: die Adresse kommt zum vorhandenen Eintrag.
        PROBE.lock().unwrap().push(Neu { id: "5".into(), seite: "zweite.example".into(), user: "erika".into(), pass: "zweites".into(), ..Default::default() });
        eingang::pruefen();
        assert!(w.get_confirm_open() && w.get_confirm_text().contains("zweite.example") && !w.get_confirm_text().contains("zweites"));
        b.bild("02h_vorgemerkt_adresse");
        w.invoke_confirm_result(true);
        let e = crate::with_st(|s| s.vault.as_mut().unwrap().entries().0.into_iter().find(|e| e.uuid == uuid)).flatten().unwrap();
        assert_eq!((offen(), im_tresor().len(), e.get("KP2A_URL")), (0, 1, Some("https://zweite.example")));
        // Beim Ausfüllen gewählter Eintrag: ablehnen erledigt auch doppelt Vorgemerktes, ein unbekannter Eintrag fragt nicht.
        let waehle = |id: &str, eintrag: &str| PROBE.lock().unwrap().push(Neu { id: id.into(), seite: "dritte.example".into(), user: "erika".into(), eintrag: eintrag.into(), zeit: crate::totp::now_secs() as f64, ..Default::default() });
        waehle("6", &uuid); waehle("7", &uuid);
        eingang::pruefen();
        w.invoke_confirm_result(false);
        assert_eq!((offen(), w.get_confirm_open()), (0, false));
        waehle("8", &uuid);
        eingang::pruefen();
        w.invoke_confirm_result(true);
        let e = crate::with_st(|s| s.vault.as_mut().unwrap().entries().0.into_iter().find(|e| e.uuid == uuid)).flatten().unwrap();
        assert_eq!((offen(), e.get("KP2A_URL_1"), e.get("Password")), (0, Some("https://dritte.example"), Some("zweites")));
        waehle("9", "unbekannt");
        eingang::pruefen();
        assert_eq!((offen(), w.get_confirm_open()), (1, false));
        PROBE.lock().unwrap().clear();
        merke("4", "drittes");
        eingang::pruefen();
        w.invoke_confirm_result(false);
        w.invoke_confirm_result(true);
        assert_eq!((offen(), w.get_confirm_open(), im_tresor()[0].1.as_str()), (0, false, "zweites"), "Verwerfen ändert den Tresor");
        let r = crate::with_st(|s| s.vault.as_mut().unwrap().delete_permanently(&uuid)).unwrap();
        crate::edit::after_change(r, None);
        w.set_status("".into());
    }
    // Passwort-Erinnerung (Signal-Prinzip): nach eingetipptem Passwort nie, nach Fingerabdruck, wenn fällig.
    assert_eq!(w.get_screen(), "list", "nach dem ersten Entsperren keine Erinnerung");
    let probe = daten.join("Probe.kdbx");
    let spaeter = || crate::merker::von(&daten, &probe).naechste.unwrap_or(0) > crate::now_ms();
    let faellig = |getippt: bool| { crate::with_st(|s| s.unlock_typed = Some(getippt)); crate::merker::aendern(&daten, &probe, |m| m.naechste = Some(0)); };
    assert!(spaeter(), "erstes Entsperren plant die Erinnerung");
    faellig(true);
    assert!(!crate::reminder_after_unlock(), "Passwort eingetippt = bestanden, keine Abfrage");
    assert!(spaeter());
    faellig(false);
    assert!(crate::reminder_after_unlock(), "nach Fingerabdruck fällig → Abfrage");
    assert_eq!(w.get_screen(), "remind");
    b.bild("02b_passwort_erinnerung");
    w.invoke_rm_submit("falsch".into());
    assert!(!w.get_rm_error().is_empty(), "falsches Passwort meldet Fehler");
    b.bild("02c_passwort_erinnerung_falsch");
    w.invoke_rm_submit(PW.into());
    assert_eq!(w.get_screen(), "list");
    assert!(spaeter());
    faellig(false);
    assert!(crate::reminder_after_unlock());
    w.invoke_rm_forgot();
    assert_eq!(w.get_screen(), "pwchange");
    assert!(w.get_pc_reset());
    b.bild("02d_neues_passwort_festlegen");
    w.set_pc_reset(false);
    w.set_screen("list".into());
    // Gesperrt während der Bearbeitung: Die Eingabe liegt verschlüsselt auf dem Gerät und wird nach dem Entsperren angeboten.
    {
        let entsperren = || { w.invoke_unlock(PW.into()); for _ in 0..200 { if w.get_screen() == "list" { break; } b.warten(); } };
        let entwuerfe = || std::fs::read_dir(daten.join("entwuerfe/Probe.kdbx")).map(|r| r.flatten().map(|d| d.path()).collect::<Vec<_>>()).unwrap_or_default();
        crate::with_st(|s| s.vault.as_mut().unwrap().new_entry("login")).map(|e| crate::edit::open_editor(e, true));
        w.set_ed_entry_title("Halb fertig".into());
        crate::with_st(|s| s.sperren());
        assert_eq!((w.get_screen().as_str(), entwuerfe().len()), ("unlock", 1), "Entwurf beim Sperren verloren");
        assert!(!String::from_utf8_lossy(&std::fs::read(&entwuerfe()[0]).unwrap()).contains("Halb fertig"), "Entwurf im Klartext");
        entsperren();
        assert!(w.get_confirm_open() && w.get_confirm_text().contains("Halb fertig"), "Entwurf nicht angeboten");
        b.bild("02h_entwurf_anbieten");
        w.invoke_confirm_result(true);
        assert_eq!((w.get_screen().as_str(), w.get_ed_entry_title().as_str()), ("editor", "Halb fertig"));
        // Erneut gesperrt, dann verworfen
        crate::with_st(|s| s.sperren());
        entsperren();
        w.invoke_confirm_result(false);
        w.invoke_confirm_result(true);
        assert_eq!((w.get_confirm_open(), entwuerfe().len()), (false, 0), "verworfener Entwurf noch da");
        w.set_status("".into());
    }
    // Während der Bearbeitung ändert ein anderes Gerät denselben Eintrag: beide Änderungen bleiben.
    {
        let uuid = st(|s| eintrag(s.vault.as_mut().unwrap(), "login", "Gemeinsam", "", &[("UserName", "alt"), ("Password", "alt")]));
        let lesen = || st(|s| s.vault.as_mut().unwrap().entries().0.into_iter().find(|e| e.uuid == uuid).unwrap());
        crate::edit::open_editor(lesen(), false);
        std::thread::sleep(Duration::from_millis(1100)); // KDBX speichert Zeiten auf die Sekunde
        st(|s| { let v = s.vault.as_mut().unwrap(); let mut e = v.entries().0.into_iter().find(|e| e.uuid == uuid).unwrap(); e.set("Password", "vom PC"); v.upsert(&e).unwrap(); });
        st(|s| s.ed.as_mut().unwrap().work.set("UserName", "vom Handy"));
        w.invoke_ed_save();
        let e = lesen();
        assert_eq!((e.get("UserName"), e.get("Password")), (Some("vom Handy"), Some("vom PC")), "Abgleich während der Bearbeitung überschrieben");
        let r = st(|s| s.vault.as_mut().unwrap().delete_permanently(&uuid));
        crate::edit::after_change(r, None);
        w.set_screen("list".into());
        w.set_status("".into());
    }
    sperr_szenen(&b, &daten);
    tresor_szenen(&b, &daten);
    let chips: Vec<String> = w.get_cats().iter().map(|c| c.name.to_string()).collect();
    nur_de!(assert!(chips.iter().any(|c| c.starts_with("Läuft ab")), "Kategorie „Läuft ab“ fehlt: {chips:?}"));
    // Ordner „Reisen“ trägt die rote Marke (abgelaufenes Hotel-WLAN), „Archiv“ keine
    let reisen = w.get_items().iter().find(|i| i.title == "Reisen").unwrap();
    assert_eq!(reisen.warn, 2, "Reisen ohne rote Marke");
    let archiv = w.get_items().iter().find(|i| i.title == "Archiv").unwrap();
    assert_eq!(archiv.warn, 0, "Archivordner meldet Ablauf");

    // Kategorien
    let k = kat(ablauf::EXPIRING);
    w.invoke_cat_pick(k as i32);
    b.bild("03_laeuft_ab");
    let k = kat("_ids");
    w.invoke_cat_pick(k as i32);
    b.bild("04_ausweise");
    w.invoke_cat_pick(0);

    // Ordner öffnen
    w.invoke_open_entry(zeile_von("Banken") as i32);
    assert_eq!(w.get_l_folder(), "Banken");
    b.bild("05_ordner_banken");

    // Karte öffnen: Detail mit Ablaufbanner, Vollbild quer, Rückseite
    w.invoke_open_entry(zeile_von("Musterbank Visa") as i32);
    assert_eq!(w.get_screen(), "detail");
    assert!(!w.get_d_banner().is_empty(), "kein Ablaufbanner");
    b.bild("06_detail_karte");
    b.bild_lang("06b_detail_karte_ganz", 1700.0);
    // Zu lange Titel beginnen mit ihrer ersten Zeile und enden mit „…“.
    let (titel, pfad) = (w.get_d_title(), w.get_d_path());
    w.set_d_title("Kreditkartendoppelausfertigung der Musterbank Aktiengesellschaft, Zweitkarte Familienkonto".into());
    w.set_d_path("".into());
    b.bild("06c_langer_titel");
    w.set_d_title(titel);
    w.set_d_path(pfad);
    w.invoke_d_card_tap();
    b.bild("07_vollbild");
    assert!(w.get_zoom_open());
    w.invoke_zoom_flip();
    b.bild("07b_vollbild_rueck");
    w.invoke_zoom_close();
    w.invoke_d_flip();
    b.bild("08_rueckseite");
    w.invoke_d_flip();
    // Nummer und IBAN mit Lücken gespeichert, wie aus anderen Programmen übernommen (auch geschützte Leerzeichen)
    for hoch in [false, true] {
        let uuid = st(|s| {
            let v = s.vault.as_mut().unwrap();
            let u = eintrag(v, "credit_card", "Klickprobe", "", &[("Issuer", "Musterbank"), ("Card Number", "4111 1111\u{a0}1111\u{202f}1111"), ("Cardholder", "ERIKA MUSTERFRAU"),
                ("Expiry", "08/29"), ("CVV", "123"), ("PIN", "1111"), ("IBAN", "DE89 3704 0044 0532 0130 00"), ("Network", "visa")]);
            if hoch {
                let t = templates::Templates::load();
                let d = t.base.iter().chain(t.banks.iter().flat_map(|b| b.products.iter().map(|p| &p.design))).find(|d| d.side_orientation(false) == design::Orientation::Portrait).expect("kein Hochformat").clone();
                let mut e = v.entries().0.into_iter().find(|e| e.uuid == u).unwrap();
                e.design = Some(d);
                v.upsert(&e).unwrap();
            }
            u
        });
        crate::reload_list();
        open_uuid(&uuid);
        let g = kartentipps(&b, "Bankkarte", false);
        for k in ["Card Number", "Cardholder", "Expiry", "CVV"] { assert!(g.iter().any(|x| x == k), "{k} nicht antippbar (hoch: {hoch}): {g:?}"); }
        w.invoke_d_card_tap();
        b.warten();
        let g = kartentipps(&b, "Bankkarte im Vollbild", true);
        for k in ["Card Number", "Cardholder", "Expiry", "CVV"] { assert!(g.iter().any(|x| x == k), "{k} im Vollbild nicht antippbar (hoch: {hoch}): {g:?}"); }
        w.invoke_zoom_close();
        st(|s| { s.vault.as_mut().unwrap().delete_permanently(&uuid).unwrap(); });
        crate::reload_list();
    }
    for (k, soll) in [("pass", &["Document Number", "Surname", "MRZ"][..]), ("wlan", &["SSID", "Password"][..]), ("kunde", &["Customer Number"][..]), ("yape", &["Phone"][..]), ("ausweis", &["Document Number", "Surname"][..])] {
        open_uuid(&u[k]);
        let g = kartentipps(&b, k, false);
        for s in soll { assert!(g.iter().any(|x| x == s), "{k}: {s} nicht antippbar: {g:?}"); }
    }
    open_uuid(&u["visa"]);
    assert!(w.invoke_back());
    assert!(w.invoke_back(), "Zurück aus dem Ordner");
    assert_eq!(w.get_l_folder(), "");

    // Aktualisierte Bankdaten: früherer Banknamen → Hinweis, ansehen, übernehmen; ablehnen; beide behalten
    {
        let neuer = |titel: &str, werte: &[(&str, &str)]| {
            let uuid = st(|s| eintrag(s.vault.as_mut().unwrap(), "credit_card", titel, "", werte));
            crate::reload_list();
            uuid
        };
        let uuid = neuer("Barclays Visa", &[("Issuer", "Barclays"), ("Cardholder", "ERIKA MUSTERFRAU"), ("Card Number", "4242424242424242"), ("Network", "visa")]);
        open_uuid(&uuid);
        assert!(w.get_d_neuigkeit(), "kein Hinweis „Aktualisierte Daten verfügbar“");
        b.bild("11a_hinweis_bankdaten");
        w.invoke_neu_zeigen();
        assert!(w.get_neu_open() && w.get_neu_zeilen().row_count() > 0, "Dialog ohne Zeilen");
        b.bild("11b_vorher_nachher");
        w.invoke_neu_ergebnis(1);
        let wert = |u: &str, k: &str| st(|s| s.vault.as_mut().unwrap().entries().0.into_iter().find(|e| e.uuid == u).unwrap().get(k).unwrap_or("").to_string());
        assert_eq!(wert(&uuid, "Issuer"), "easybank");
        open_uuid(&uuid);
        assert!(!w.get_neu_open() && !w.get_d_neuigkeit(), "Hinweis bleibt nach dem Übernehmen");
        // Ablehnen: derselbe Hinweis kommt nicht wieder
        st(|s| { let v = s.vault.as_mut().unwrap(); let mut e = v.entries().0.into_iter().find(|e| e.uuid == uuid).unwrap(); e.set("Issuer", "Barclays"); v.upsert(&e).unwrap(); });
        crate::reload_list();
        open_uuid(&uuid);
        assert!(w.get_d_neuigkeit());
        w.invoke_neu_ergebnis(0);
        open_uuid(&uuid);
        assert!(!w.get_d_neuigkeit(), "Hinweis kommt nach „Nicht mehr anzeigen“ wieder");
        st(|s| { s.vault.as_mut().unwrap().delete_permanently(&uuid).unwrap(); });
        // Beide behalten: neue Sperrnummer übernehmen, die alte mit Datum in die Notizen
        let uuid = neuer("Pichincha Visa", &[("Issuer", "Banco Pichincha Perú"), ("Cardholder", "ERIKA MUSTERFRAU"), ("Block Hotline Domestic", "0801-00222"), ("Notes", "Meine Notiz")]);
        open_uuid(&uuid);
        assert!(w.get_d_neuigkeit(), "kein Hinweis zur alten Sperrnummer");
        w.invoke_neu_zeigen();
        b.bild("11c_quelle_beide_behalten");
        w.invoke_neu_ergebnis(2);
        let (nummer, notiz) = (wert(&uuid, "Block Hotline Domestic"), wert(&uuid, "Notes"));
        assert_eq!(nummer, "01 612-2222");
        assert!(notiz.starts_with("Meine Notiz") && notiz.contains("0801-00222") && notiz.contains("01 612-2222"), "{notiz}");
        st(|s| { s.vault.as_mut().unwrap().delete_permanently(&uuid).unwrap(); });
        crate::reload_list();
        w.set_screen("list".into());
    }

    // Pass: Umschlag in der Liste, Datenseite im Detail, MRZ, 6-Monats-Hinweis, Visum
    open_uuid(&u["pass"]);
    assert!(w.get_d_mrz_show(), "MRZ fehlt");
    nur_de!(assert!(w.get_d_banner().contains("6 Monate"), "Pass ohne 6-Monats-Hinweis: {}", w.get_d_banner()));
    assert!(w.get_d_visa_show() && w.get_d_visas().row_count() == 2, "Visa-Tabelle fehlt beim Pass");
    b.bild("09_pass");
    b.bild_lang("09b_pass_ganz", 2300.0);
    w.invoke_d_card_tap();
    b.bild("10_pass_vollbild");
    w.invoke_zoom_close();

    open_uuid(&u["ausweis"]);
    b.bild("11_ausweis");
    open_uuid(&u["fuehrerschein"]);
    b.bild("12_fuehrerschein");

    // WLAN: abgelaufen, Archiv-Vorschlag, QR groß
    open_uuid(&u["wlan"]);
    assert!(!w.get_d_banner_action().is_empty(), "kein Archiv-Vorschlag");
    b.bild("13_wlan");
    w.invoke_qr_show();
    assert!(w.get_qr_open());
    b.bild("14_wlan_qr");
    // Als Widget: Rückfrage mit Hinweis auf das WLAN-Passwort; ohne Android bleibt nach dem Bestätigen kein Bild liegen
    w.invoke_widget_add();
    assert!(w.get_confirm_open(), "Widget ohne Rückfrage");
    assert!(w.get_confirm_text().contains(&tr("widgetAskWifi")), "kein Hinweis auf das WLAN-Passwort");
    b.bild("14b_widget_rueckfrage");
    w.invoke_confirm_result(true);
    assert_eq!(std::fs::read_dir(daten.join("widget")).unwrap().count(), 0, "Bild ohne Widget");
    w.invoke_qr_close();
    widget_abgleich(&daten, &u);
    // Lange Knopftexte brechen auf schmalen Handys um, statt sich zu überdecken (Wiko, 28.12.2026)
    w.invoke_d_edit();
    b.bild_lang("14c_wlan_bearbeiten", 2200.0);
    w.invoke_ed_cancel();

    // Schrittweise einfügen: nur Feldnamen, Tipp hakt ab, geschützte PIN fehlt, beim Schließen des Eintrags bleibt nichts stehen
    w.invoke_d_schritt();
    assert!(w.get_schritt_open(), "Schrittweise einfügen öffnet nicht");
    let zeilen = w.get_schritt_zeilen();
    assert!((0..zeilen.row_count()).any(|i| zeilen.row_data(i).unwrap().label == tr("field_password")), "Passwort fehlt beim schrittweisen Einfügen");
    w.invoke_schritt_kopieren(0);
    assert!(w.get_schritt_zeilen().row_data(0).unwrap().fertig, "kopiertes Feld ohne Haken");
    b.bild("14d_schrittweise");
    st(|s| s.close_detail());
    assert!(!w.get_schritt_open() && w.get_schritt_zeilen().row_count() == 0, "Felder bleiben nach dem Schließen stehen");

    open_uuid(&u["yape"]);
    assert!(w.get_d_has_app(), "Yape ohne „App öffnen“");
    b.bild("15_yape");
    open_uuid(&u["kunde"]);
    assert!(w.get_d_code(), "Kundenkarte ohne „Code abspielen“");
    b.bild("16_kundenkarte");
    w.invoke_d_flip();
    b.bild("16_kundenkarte_rueck");
    w.invoke_code_show();
    assert!(w.get_code_open(), "Code abspielen öffnet nicht");
    b.bild("16b_code_abspielen_ean");
    w.invoke_code_close();
    assert!(!w.get_code_open());
    open_uuid(&u["mitglied"]);
    b.bild("16c_mitgliedsausweis");
    w.invoke_code_show();
    b.bild("16d_code_abspielen_qr");
    w.invoke_code_close();
    open_uuid(&u["appcode"]);
    assert!(w.get_d_portrait(), "App-Code-Karte nicht hochkant");
    b.bild("16e_app_code");
    // Kundenkarte bearbeiten: Code scannen bzw. aus Bild, Prüfziffer, Foto-Knopf, Ergebnis der Kamera übernehmen
    open_uuid(&u["kunde"]);
    w.invoke_d_edit();
    let code = w.get_ed_fields().row_data(ed_zeile("Barcode Value") as usize).unwrap();
    assert!(!code.scan.is_empty() && !code.choose.is_empty(), "Code ohne Kamera bzw. Bild");
    assert!(!w.get_ed_code_photo().is_empty(), "Foto-Knopf fehlt");
    let i = ed_zeile("Barcode Value");
    w.invoke_ed_field_edited(i, "2401778831053".into());
    w.invoke_ed_field_left(i);
    assert!(!w.get_ed_fields().row_data(i as usize).unwrap().error.is_empty(), "falsche EAN-Prüfziffer ohne Fehler");
    b.bild_lang("16f_kundenkarte_bearbeiten", 3200.0);
    w.invoke_ed_field_scan(i);
    assert_eq!(einlesen::LETZTER_SCAN.with(|l| l.borrow().clone()), "code");
    einlesen::kamera_ergebnis("code", Some("ean8\n96385074".into()), None);
    assert_eq!(ed_wert("Barcode Value"), "96385074");
    assert_eq!(ed_wert("Barcode Format"), "ean8");
    b.bild_lang("16g_code_gescannt", 3200.0);
    verwerfen(&b);
    open_uuid(&u["allzweck"]);
    b.bild("17_allzweck");
    open_uuid(&u["zugang"]);
    // Zwei-Faktor-Code hinter dem Passwort, das Geheimnis selbst nicht als Zeile
    let zeilen: Vec<DLine> = w.get_d_lines().iter().collect();
    let i = zeilen.iter().position(|l| l.kind == "totp").expect("Zwei-Faktor-Zeile fehlt");
    let code = totp::parse_input("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ").unwrap();
    let soll = [code.code_at(totp::now_secs()), code.code_at(totp::now_secs().saturating_sub(5))];
    assert!(soll.contains(&zeilen[i].value.replace(' ', "")), "falscher Code {}", zeilen[i].value);
    assert!(!zeilen.iter().any(|l| l.label == tr("field_otpSecret") || l.label == "otp"), "Geheimnis als eigene Zeile sichtbar");
    assert_eq!(zeilen[i - 1].label, tr("field_password"), "Zwei-Faktor-Code nicht hinter dem Passwort");
    assert!(w.global::<Otp>().get_left() > 0, "Restzeit fehlt");
    b.bild("18_zugang");
    w.invoke_d_close();

    // Google Authenticator „Konten übertragen“: zwei QR-Codes (selbst erzeugt, erfundene Geheimnisse), Kamera
    let ga = |s: &[u8], n: &str, i: &str, art: totp::MigArt| totp::MigKonto { secret: s.to_vec(), name: n.into(), issuer: i.into(), algo: Some(totp::Algo::Sha1), digits: 6, art, counter: 0 };
    let teil1 = totp::migration_uri(&[ga(b"erfunden-handy-001", "erika", "Musterportal", totp::MigArt::Totp),
        ga(b"erfunden-handy-002", "erika.musterfrau", "Handyportal", totp::MigArt::Totp)], 2, 0, 815);
    let teil2 = totp::migration_uri(&[ga(b"erfunden-handy-003", "erika", "Altdienst", totp::MigArt::Hotp)], 2, 1, 815);
    w.set_l_menu(true);
    b.bild("18a_menue_google_authenticator");
    w.set_l_menu(false);
    w.invoke_ga_open();
    assert_eq!(w.get_screen(), "gauth");
    b.bild("18b_ga_leer");
    w.invoke_ga_scan();
    assert_eq!(einlesen::LETZTER_SCAN.with(|l| l.borrow().clone()), "ga");
    einlesen::kamera_ergebnis("qr", Some(teil1.clone()), None);
    assert_eq!(gauth::zustand(), Some((1, 2, 2)));
    assert!(gauth::wartet_auf_kamera(), "Kamera sucht nicht gleich den zweiten QR-Code");
    nur_de! { assert!(w.get_ga_info().contains("1 von 2"), "Fortschritt fehlt: {}", w.get_ga_info()) }
    b.bild("18c_ga_teil_1");
    einlesen::kamera_ergebnis("qr", Some(teil2), None);
    assert_eq!(gauth::zustand(), Some((2, 2, 2)));
    assert!(!gauth::wartet_auf_kamera(), "Kamera nach dem letzten QR-Code noch einmal gestartet");
    let rows: Vec<GaRow> = w.get_ga_rows().iter().collect();
    assert_eq!(rows.len(), 3);
    assert!(rows[0].enabled && rows[1].on && !rows[2].enabled, "HOTP darf nicht wählbar sein");
    nur_de! { assert!(rows[2].status.contains("HOTP")) }
    b.bild("18d_ga_vollstaendig");
    w.invoke_ga_toggle(0);
    assert_eq!(gauth::zustand(), Some((2, 2, 1)));
    w.invoke_ga_apply();
    b.warten();
    assert_eq!(w.get_screen(), "list");
    let neu = with_st(|s| s.vault.as_mut().unwrap().entries().0.into_iter().find(|e| e.title == "Handyportal")).flatten().expect("neuer Zugang fehlt");
    assert_eq!(totp::from_values(&neu.values).map(|t| t.secret), Some(b"erfunden-handy-002".to_vec()));
    assert!(gauth::zustand().is_none(), "Geheimnisse nach dem Übernehmen noch im Speicher");
    b.bild("18e_ga_uebernommen");

    // Bearbeiten: neue Bankkarte, Nummer → Vorbelegung, Marken, Bankliste
    w.invoke_new_entry();
    let n = w.get_nt_types().iter().position(|t| t.name == tr("type_credit_card")).unwrap();
    w.invoke_nt_pick(n as i32);
    assert_eq!(w.get_screen(), "editor");
    b.bild("19_neue_karte");
    w.invoke_ed_field_edited(ed_zeile("Card Number"), "4000056655665556".into());
    b.warten();
    assert_eq!(ed_wert("Network"), "visa");
    b.bild_lang("20_neue_karte_nummer", 4000.0);
    w.invoke_ed_field_choose(ed_zeile("Issuer"));
    assert!(w.get_pick_open(), "Bankliste öffnet nicht");
    b.bild("21_bankliste");
    w.set_pick_open(false);
    verwerfen(&b);

    // Pass bearbeiten: MRZ live, Datum beim Verlassen in TT.MM.JJJJ
    open_uuid(&u["pass"]);
    w.invoke_d_edit();
    assert!(w.get_ed_mrz_show(), "MRZ live fehlt");
    let i = ed_zeile("Date of Birth");
    w.invoke_ed_field_edited(i, "12081984".into());
    w.invoke_ed_field_left(i);
    assert_eq!(ed_wert("Date of Birth"), "12.08.1984");
    b.bild_lang("22_pass_bearbeiten", 3400.0);
    verwerfen(&b);
    w.invoke_d_close();

    // ---- Einlesen (12.9, 14.26–14.29): Kamera-Knöpfe, Chip (simuliert), Übernehmen-Bildschirm mit Marken ----
    einlesen::NFC_TEST.with(|c| c.set(Some(2)));
    open_uuid(&u["pass"]);
    w.invoke_d_edit();
    assert!(w.get_ed_is_doc() && w.get_ed_chip_show(), "Pass ohne „MRZ mit Kamera lesen“ bzw. „Chip lesen“");
    nur_de!(assert_eq!(w.get_tx_chip(), "Chip lesen"));
    b.bild("27_pass_bearbeiten_knoepfe");
    // „MRZ mit Kamera lesen“: am PC ohne Activity nur der Hinweis; das Ergebnis der Kamera kommt wie vom Handy
    einlesen::mrz_kamera();
    assert_eq!(einlesen::LETZTER_SCAN.with(|l| l.borrow().clone()), "mrz");
    einlesen::kamera_ergebnis("mrz", Some("XYZ\nfalsch".into()), None);
    assert_eq!(w.get_screen(), "editor", "MRZ mit falschen Prüfziffern geöffnet");
    einlesen::kamera_ergebnis("mrz", Some(format!("{}\n{}", MUSTER_MRZ[0], MUSTER_MRZ[1])), None);
    assert_eq!(w.get_screen(), "einlesen");
    let rows: Vec<UeRow> = w.get_ue_rows().iter().collect();
    assert!(rows.iter().all(|r| tr("badgeFromMrz") == r.badge.as_str()), "Marke „aus MRZ“ fehlt");
    assert!(rows.iter().any(|r| r.key == "Date of Birth" && r.value == "12.08.1964" && r.old.contains("12.08.1983")), "Geburtsdatum/bisher fehlt: {:?}", rows.iter().map(|r| (r.key.to_string(), r.value.to_string(), r.old.to_string())).collect::<Vec<_>>());
    b.bild_lang("28_mrz_uebernehmen", 1300.0);
    // Vornamen nicht übernehmen
    let i = rows.iter().position(|r| r.key == "Given Names").unwrap();
    w.invoke_ue_toggle(i as i32);
    assert!(!w.get_ue_rows().row_data(i).unwrap().on);
    w.invoke_ue_apply();
    assert_eq!(w.get_screen(), "editor");
    assert_eq!(ed_wert("Date of Birth"), "12.08.1964");
    assert_eq!(ed_wert("Given Names"), "Erika", "abgewählter Wert überschrieben");
    let marke = |k: &str| fenster().get_ed_fields().iter().find(|f| f.key == k).map(|f| f.badge.to_string()).unwrap_or_default();
    assert_eq!(marke("Date of Birth"), tr("badgeFromMrz"));
    assert_eq!(marke("Given Names"), "");
    b.bild_lang("29_pass_marken_mrz", 3400.0);

    // „Chip lesen“: Zugang aus den Feldern, Chip als Rust-Simulation (BAC, Secure Messaging, DG1, DG2 als JPEG)
    einlesen::chip_lesen();
    assert_eq!(einlesen::LETZTER_SCAN.with(|l| l.borrow().clone()), "chip");
    let zugang = st(|s| einlesen::chip_zugang(&s.ed.as_ref().unwrap().work)).expect("Zugangsdaten");
    let z: Vec<&str> = zugang.split('|').collect();
    assert_eq!((z[0], z[1]), ("C01X00T47", "640812"));
    let dg1 = td3_mrz("C01X00T47", z[1], z[2]);
    let foto = muster_foto();
    let mut chip = pass_chip::simulation::ChipSim::neu(z[0], z[1], z[2], pass_chip::simulation::ChipSim::musterpass(&[&dg1[0], &dg1[1]], &foto));
    let json = einlesen::chip_ergebnis_json(pass_chip::lies_pass(&mut chip, z[0], z[1], z[2]));
    einlesen::kamera_ergebnis("chip", Some(json), None);
    assert_eq!(w.get_screen(), "einlesen", "Chip-Ergebnis ohne Übernehmen-Bildschirm: {}", w.get_status());
    assert!(w.get_ue_has_photo(), "Lichtbild aus DG2 fehlt");
    assert!(w.get_ue_rows().iter().all(|r| tr("badgeFromChip") == r.badge.as_str()));
    b.bild_lang("30_chip_uebernehmen", 1400.0);
    w.invoke_ue_apply();
    assert_eq!(marke("Surname"), tr("badgeFromChip"));
    assert_eq!(marke("Date of Birth"), tr("badgeFromChip"), "Marke „Chip“ ersetzt „aus MRZ“ nicht");
    assert_eq!(ed_wert("Given Names"), "ERIKA");
    assert!(st(|s| s.ed.as_ref().unwrap().pending.iter().any(|(n, _)| n == einlesen::FOTO_ANHANG)), "Lichtbild nicht vorgemerkt");
    b.bild_lang("31_pass_marken_chip", 3400.0);
    // Falsches Geburtsdatum: der Chip lehnt ab, nichts geöffnet
    let mut chip = pass_chip::simulation::ChipSim::neu(z[0], z[1], z[2], pass_chip::simulation::ChipSim::musterpass(&[&dg1[0], &dg1[1]], &foto));
    let json = einlesen::chip_ergebnis_json(pass_chip::lies_pass(&mut chip, z[0], "640813", z[2]));
    einlesen::kamera_ergebnis("chip", Some(json), None);
    assert_eq!(w.get_screen(), "editor");
    nur_de!(assert!(w.get_status().contains("Zugang abgelehnt"), "keine Meldung: {}", w.get_status()));
    b.bild("32_chip_zugang_abgelehnt");
    // JPEG 2000: nur DG1, klar vermerkt
    let mut jp2 = vec![0, 0, 0, 0x0C, 0x6A, 0x50, 0x20, 0x20, 0x0D, 0x0A, 0x87, 0x0A];
    jp2.extend([7u8; 3000]);
    let mut chip = pass_chip::simulation::ChipSim::neu(z[0], z[1], z[2], pass_chip::simulation::ChipSim::musterpass(&[&dg1[0], &dg1[1]], &jp2));
    let json = einlesen::chip_ergebnis_json(pass_chip::lies_pass(&mut chip, z[0], z[1], z[2]));
    einlesen::kamera_ergebnis("chip", Some(json), None);
    assert!(!w.get_ue_has_photo() && w.get_ue_photo_note().contains("JPEG 2000"), "JPEG 2000 nicht vermerkt");
    b.bild("33_chip_jpeg2000");
    w.invoke_ue_cancel();
    assert_eq!(w.get_screen(), "editor");
    // Speichern legt das Lichtbild als verschlüsselten Anhang ab
    let uuid = st(|s| s.ed.as_ref().unwrap().work.uuid.clone());
    w.invoke_ed_save();
    b.warten();
    let anhang = st(|s| s.vault.as_ref().unwrap().attachment(&uuid, einlesen::FOTO_ANHANG));
    assert_eq!(anhang.as_deref(), Some(&foto[..]), "Lichtbild nicht gespeichert");
    w.invoke_d_close();

    // Personalausweis: MRZ-Kamera und „Chip lesen“ wie beim Reisepass (ICAO-Anwendung, PACE mit der MRZ)
    open_uuid(&u["ausweis"]);
    w.invoke_d_edit();
    assert!(w.get_ed_is_doc() && w.get_ed_chip_show(), "Personalausweis ohne „Chip lesen“");
    b.bild("34_ausweis_mit_chip");
    verwerfen(&b);
    w.invoke_d_close();
    // Ohne NFC kein „Chip lesen“
    einlesen::NFC_TEST.with(|c| c.set(Some(0)));
    open_uuid(&u["pass"]);
    w.invoke_d_edit();
    assert!(!w.get_ed_chip_show(), "„Chip lesen“ ohne NFC");
    // Gerät ohne NFC (iPad): „Chip mit Handy lesen“, Wartedialog, Annahme, Absage und Abbruch
    let frage = |id: &str| {
        st(|s| s.sync.chip_frage = Some(chip_handy::Frage { id: id.into(), uuid: u["pass"].clone() }));
        w.set_chipwait_text(tr("chipPhoneWaiting").as_str().into());
        w.set_chipwait_open(true);
    };
    w.set_ed_chip_show(true);
    w.set_ed_chip_fern(true);
    b.bild_lang("34b_chip_mit_handy", 1400.0);
    frage("t1");
    chip_handy::angenommen("fremd", "Anderes");
    assert_eq!(w.get_chipwait_text(), tr("chipPhoneWaiting"), "fremde Kennung ändert den Dialog");
    chip_handy::angenommen("t1", "Wiko");
    assert!(w.get_chipwait_text().contains("Wiko"));
    b.bild("34c_chip_warten");
    chip_handy::ergebnis("fremd", "Wiko", Err(crate::sync::ChipAbsage::neu(crate::sync::grund::ABGELEHNT, "")));
    assert!(w.get_chipwait_open(), "fremde Antwort schließt den Dialog");
    chip_handy::ergebnis("t1", "Wiko", Err(crate::sync::ChipAbsage::neu(crate::sync::grund::ABGELEHNT, "")));
    assert!(!w.get_chipwait_open() && w.get_status().contains("Wiko"), "Absage ohne Meldung");
    frage("t2");
    w.invoke_chipwait_cancel();
    assert!(!w.get_chipwait_open() && st(|s| s.sync.chip_frage.is_none()), "Abbrechen lässt die Anfrage offen");
    verwerfen(&b);
    w.invoke_d_close();
    einlesen::NFC_TEST.with(|c| c.set(Some(2)));

    // WLAN: Teilen-QR mit der Kamera (12.9)
    open_uuid(&u["wlan"]);
    w.invoke_d_edit();
    let i = ed_zeile("SSID");
    nur_de!(assert_eq!(w.get_ed_fields().row_data(i as usize).unwrap().scan, "Mit Kamera scannen"));
    w.invoke_ed_field_scan(i);
    assert_eq!(einlesen::LETZTER_SCAN.with(|l| l.borrow().clone()), "qr");
    einlesen::kamera_ergebnis("qr", Some("WIFI:T:WPA;S:Musternetz-Gast;P:Test-Kennwort 456;;".into()), None);
    assert_eq!(ed_wert("SSID"), "Musternetz-Gast");
    assert_eq!(ed_wert("Password"), "Test-Kennwort 456");
    assert_eq!(marke("SSID"), tr("badgeFromQr"));
    b.bild_lang("35_wlan_qr_kamera", 2200.0);
    verwerfen(&b);
    w.invoke_d_close();

    // Bezahldienst: Anbieterauswahl, Felder je Anbieter
    w.invoke_new_entry();
    let n = w.get_nt_types().iter().position(|t| t.name == tr("type_payment_service")).unwrap();
    w.invoke_nt_pick(n as i32);
    w.invoke_ed_field_choose(ed_zeile("Provider"));
    assert!(w.get_pick_open(), "Anbieterauswahl öffnet nicht");
    b.bild("23_anbieter");
    let p = w.get_pick_items().iter().position(|p| p.title == "Pix").expect("Pix fehlt");
    w.invoke_pick_chosen(p as i32);
    b.warten();
    assert!(w.get_ed_fields().iter().any(|f| f.key == "Pix Key"), "Pix ohne Pix-Schlüssel");
    b.bild_lang("24_pix_felder", 2300.0);
    verwerfen(&b);

    // Ordner bearbeiten (Archiv-Schalter) und Einstellungen
    st(|s| { s.cur_folder.clear(); s.cat = ablauf::ALL.into(); s.apply_filter(""); });
    w.invoke_open_entry(zeile_von("Archiv") as i32);
    w.invoke_folder_edit(-1);
    assert!(w.get_fe_archive(), "Archivordner nicht als Archiv markiert");
    b.bild("25_ordner_archiv");
    w.set_screen("list".into());
    w.invoke_open_settings();
    b.bild_lang("26_einstellungen", 4800.0);
    // Daten importieren: Stand in den Einstellungen, Rückfrage bei Dateien ohne Unterschrift, Ja und Abbrechen
    nur_de!(assert!(w.get_st_bankdaten().starts_with("Stand: "), "Stand der Bankdaten: {}", w.get_st_bankdaten()));
    {
        let eingang = daten.join("import-test");
        std::fs::create_dir_all(&eingang).unwrap();
        let md = "# Testland\n\n## testbank\n\n| Feld | Wert | Status | Geprüft | Quelle | Anmerkung |\n|---|---|---|---|---|---|\n| name | Testbank | belegt | 28.12.2026 | https://example.org/ | |\n";
        let a = eingang.join("0-xx-eins.md");
        let c = eingang.join("1-xx-zwei.md");
        std::fs::write(&a, md).unwrap();
        std::fs::write(&c, md.replace("Testbank", "Zweitbank")).unwrap();
        crate::daten::gewaehlt(vec![a.clone(), c.clone()]);
        assert!(w.get_confirm_open(), "keine Rückfrage vor der Datei ohne Unterschrift");
        assert!(w.get_confirm_text().contains("xx-eins.md"), "Text der Rückfrage: {}", w.get_confirm_text());
        crate::edit::confirm_result(true);
        assert!(w.get_confirm_open(), "die zweite Datei fragt einzeln nach");
        crate::edit::confirm_result(false);
        assert!(!w.get_confirm_open());
        let gespeichert = crate::datenpaket::gespeichert(crate::datenpaket::Art::Eigene, &daten).expect("eigene Bankdaten gespeichert");
        assert_eq!(gespeichert.dateien.iter().map(|d| d.0.as_str()).collect::<Vec<_>>(), ["xx-eins.md"], "nur die bestätigte Datei");
        assert!(!a.exists() && !c.exists(), "Kopien im Cache-Ordner nicht gelöscht");
        nur_de!(assert!(w.get_st_bankdaten().contains("Eigene Bankdaten: Stand: "), "Stand nach Import: {}", w.get_st_bankdaten()));
        // Sperren während der Rückfrage verwirft den Dialog; die nächste Auswahl darf trotzdem nicht hängen
        std::fs::create_dir_all(&eingang).unwrap();
        std::fs::write(&a, md).unwrap();
        crate::daten::gewaehlt(vec![a.clone()]);
        st(|s| crate::edit::reset(s));
        std::fs::write(&c, md).unwrap();
        crate::daten::gewaehlt(vec![c.clone()]);
        assert!(w.get_confirm_open(), "nach verworfener Rückfrage fragt die nächste Datei nicht");
        assert!(w.get_confirm_text().contains("xx-zwei.md"), "Text der Rückfrage: {}", w.get_confirm_text());
        crate::edit::confirm_result(false);
        let _ = std::fs::remove_dir_all(&eingang);
        let _ = std::fs::remove_file(daten.join("eigene.paket"));
        w.invoke_open_settings();
    }
    // Bedarfsliste: Designs und Logos der Karten, nichts aus dem Tresor; importierte Logos lassen sich wieder löschen
    {
        let liste = crate::daten::bedarfsliste().expect("keine Bedarfsliste");
        let zeilen: Vec<&str> = liste.lines().collect();
        println!("Bedarfsliste: {zeilen:?}");
        assert!(zeilen[0] == "cardfold-bedarf 1" && zeilen.len() > 1);
        let geheim: Vec<String> = st(|s| s.vault.as_mut().unwrap().entries().0.iter().flat_map(|e| ["Card Number", "Cardholder", "UserName", "Password", "IBAN"].map(|k| e.get(k).unwrap_or("").trim().to_string())).filter(|v| !v.is_empty()).collect());
        assert!(!geheim.is_empty() && geheim.iter().all(|g| !liste.contains(g.as_str())), "Tresorinhalt in der Bedarfsliste");
        w.invoke_st_bedarfsliste();
        let eingang = daten.join("logo-test");
        std::fs::create_dir_all(&eingang).unwrap();
        let datei = eingang.join("0-logos_alle.svg");
        std::fs::write(&datei, r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" viewBox="0 0 1000 1000"><g class="logo" inkscape:groupmode="layer" inkscape:label="probe logo"><svg viewBox="0 0 40 10" x="0" y="375" width="1000" height="250"><rect width="40" height="10" fill="#0a0"/></svg></g></svg>"##).unwrap();
        let da = || crate::logolager::logo_namen(&daten.join("logos")).contains(&"probe logo".to_string());
        assert!(!w.get_st_logos() && !da());
        crate::daten::gewaehlt(vec![datei]);
        crate::edit::confirm_result(true);
        assert!(w.get_st_logos() && da(), "Logo nicht importiert: {}", w.get_status());
        b.bild_lang("26e_einstellungen_logos", 4800.0);
        w.invoke_st_logos_loeschen();
        assert!(w.get_confirm_open(), "keine Rückfrage vor dem Löschen");
        crate::edit::confirm_result(true);
        assert!(!w.get_st_logos() && !da(), "importierte Logos nicht gelöscht");
        crate::sprache::vorlage_gespeichert(true, "Liste.txt".into());
        assert_eq!(w.get_status(), crate::trf("tplSaved", &[("path", "Liste.txt")]).as_str());
        let _ = std::fs::remove_dir_all(&eingang);
        w.invoke_open_settings();
    }
    // Wappen: über beide Knöpfe, als Sammeldatei und einzeln; das Ergebnis bleibt in den Einstellungen stehen
    {
        let eingang = daten.join("wappen-test");
        let lege = |name: &str, text: &str| { std::fs::create_dir_all(&eingang).unwrap(); let p = eingang.join(name); std::fs::write(&p, text).unwrap(); p };
        let fertig = || { for _ in 0..40 { b.warten(); if !w.get_st_wappen_laeuft() { return; } } panic!("Wappen-Import endet nicht") };
        let bild = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><title>X</title><rect width="10" height="10"/></svg>"##;
        let bogen = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1000 1000"><g id="DEU" class="land"><desc>x</desc><svg viewBox="0 0 10 10"><rect width="10" height="10"/></svg></g><g id="PER" class="land"><svg viewBox="0 0 10 10"><rect width="10" height="10"/></svg></g></svg>"##;
        assert!(doks::wappen("D").is_none() && w.get_st_wappen() == 0);
        crate::wappen_einlesen(vec![lege("0-wappen_alle.svg", bogen)]);
        assert!(w.get_st_wappen_laeuft() && !w.get_status().is_empty(), "keine Meldung beim Start des Imports");
        fertig();
        assert_eq!(w.get_st_wappen(), 2);
        assert!(w.get_st_wappen_stand().contains('2') && w.get_st_wappen_stand().ends_with("D · PER"), "Stand: {}", w.get_st_wappen_stand());
        assert_eq!(w.get_status().lines().count(), 1, "Meldung: {}", w.get_status());
        assert!(doks::wappen("D").is_some(), "der Umschlag findet das Wappen nicht");
        crate::daten::gewaehlt(vec![lege("0-USA_fertig.svg", bild)]);
        fertig();
        assert_eq!(w.get_st_wappen(), 3, "einzelnes Wappen über „Datei importieren“");
        assert!(w.get_st_wappen_stand().contains('3') && w.get_st_wappen_stand().ends_with("USA"), "Gesamtzahl: {}", w.get_st_wappen_stand());
        b.bild_lang("26d_einstellungen_wappen", 4800.0);
        crate::wappen_einlesen(vec![lege("0-zeichnung.svg", bild)]);
        fertig();
        assert!(w.get_st_wappen_stand().starts_with("zeichnung.svg: "), "Fehler ohne Meldung: {}", w.get_st_wappen_stand());
        assert_eq!(w.get_st_wappen(), 3, "eine unpassende Datei darf nichts löschen");
        crate::wappen_einlesen(vec![]);
        assert!(!w.get_status().is_empty(), "nicht lesbare Datei ohne Meldung");
        w.invoke_st_wappen_remove();
        assert!(w.get_st_wappen() == 0 && w.get_st_wappen_stand().is_empty());
        // Echte Dateien der Wappen-Werkstatt, falls vorhanden (nicht im Repository)
        if let Some(q) = std::env::var_os("CARDFOLD_WAPPEN") {
            crate::daten::gewaehlt(std::fs::read_dir(q).unwrap().flatten().map(|f| { let z = lege(&format!("0-{}", f.file_name().to_string_lossy()), ""); std::fs::copy(f.path(), &z).unwrap(); z }).collect());
            fertig();
            println!("Echte Wappen: {}", w.get_st_wappen_stand());
            w.invoke_st_wappen_remove();
        }
        let _ = std::fs::remove_dir_all(&eingang);
        w.invoke_open_settings();
    }
    // iPhone/iPad: der Abschnitt zum Importieren mit je einem Knopf zum Holen
    w.set_ios(true);
    b.bild_lang("26c_einstellungen_ios", 4800.0);
    for nr in 0..3 { w.invoke_st_daten_holen_art(nr); }
    w.set_ios(false);
    // Autofill-Abschnitt: am PC gibt es keinen Autofill-Dienst (0 = ausgeblendet), Zustand „nicht eingerichtet“ vorgeben
    assert_eq!(w.get_st_autofill(), 0);
    w.set_st_autofill(1);
    b.bild_lang("26a_einstellungen_autofill_aus", 4800.0);
    w.set_st_autofill(2);
    b.bild_lang("26b_einstellungen_autofill_an", 4800.0);
    w.set_st_autofill(0);
    w.invoke_st_changed("warn0".into(), 0);
    assert_eq!(st(|s| s.cfg.warn_days[0]), ablauf::WARN_DAYS[0]);
    let faellig = std::fs::read_to_string(daten.join("faellig.json")).unwrap();
    assert!(faellig.contains("\"ab\""), "Fälligkeitsliste leer: {faellig}");
    assert!(!faellig.contains("Musterbank"), "Namen ohne Erlaubnis in der Fälligkeitsliste");
    // Dieselbe Liste liefert den Hinweis auf dem Sperrbildschirm, ohne Entsperren
    crate::refresh_vaults(&w);
    assert!(!w.get_due_hint().is_empty(), "kein Ablaufhinweis auf dem Sperrbildschirm");
    nur_de!(assert!(w.get_due_hint().contains("bald ab"), "Hinweis: {}", w.get_due_hint()));
    w.set_screen("unlock".into());
    b.bild("01e_sperre_mit_ablauf");
    w.set_screen("list".into());
    angleich_szenen(&b, &u);
    println!("Bilder: {}", lauf.display());
}

/// Szenen der Angleichung an die PC-Pakete „rest-ui“ und „rest-doks“ (5.10, 6.21, 7.10, 13.1/13.2, 14.6, 14.13,
/// 14.17, 14.20/14.21).
fn angleich_szenen(b: &Buehne, u: &HashMap<&'static str, String>) {
    let w = fenster();
    st(|s| { s.cur_folder.clear(); s.cat = ablauf::ALL.into(); s.apply_filter(""); });

    // 14.6: Visa-Tabelle des Passes (das neueste zuerst, abgelaufenes rot), 14.17: Foto der Datenseite, 14.13: Nummern
    open_uuid(&u["pass"]);
    let visa: Vec<VisaRow> = w.get_d_visas().iter().collect();
    assert_eq!(visa.len(), 2);
    assert!(visa[0].titel.starts_with("PER") && !visa[0].abgelaufen, "{:?}", visa[0].titel);
    nur_de!(assert!(visa[1].abgelaufen && visa[1].foto && visa[1].gueltig.contains("abgelaufen") && visa[1].mehr.contains("S. 12"), "{:?} {:?}", visa[1].gueltig, visa[1].mehr));
    nur_de!(assert_eq!(w.get_d_page_photo_label(), "GESPEICHERTES FOTO DER DATENSEITE"));
    nur_de!(assert!(w.get_d_lines().iter().any(|l| l.label == "1. Name"), "Feldnummer 1. fehlt in den Details"));
    assert!(w.get_d_lines().iter().any(|l| l.label.starts_with("7. ")), "Feldnummer 7. fehlt in den Details");
    b.bild_lang("36_pass_visa_foto", 2300.0);
    w.invoke_d_visa("page".into());
    b.warten();
    assert!(w.get_photo_open() && w.get_photo_img().size().width > 0, "Foto der Datenseite vergrößert sich nicht");
    b.bild("37_datenseite_gross");
    assert!(w.invoke_back(), "Zurück schließt das Foto nicht");
    assert!(!w.get_photo_open());
    w.invoke_d_visa("photo:1".into());
    b.warten();
    nur_de!(assert!(w.get_photo_title().contains("Visumseite"), "{}", w.get_photo_title()));
    b.bild("38_visumseite_gross");
    w.invoke_photo_close();
    // Visum öffnen: Foto der Visumseite in den Details
    w.invoke_d_visa("open:1".into());
    assert_eq!(w.get_d_title(), "Visum USA");
    nur_de!(assert_eq!(w.get_d_page_photo_label(), "GESPEICHERTES FOTO DER VISUMSEITE"));
    b.bild_lang("39_visum_details", 1500.0);

    // „Visum eintragen“ aus den Details: neues Visum mit der Passnummer
    open_uuid(&u["pass"]);
    w.invoke_d_visa("add".into());
    assert_eq!(w.get_screen(), "editor");
    assert_eq!(ed_wert("Passport Number"), "C01X00T47");
    assert!(w.get_ed_fields().iter().any(|f| f.key == "Passport Page"), "Visum ohne „Seite im Pass“");
    b.bild_lang("40_visum_neu", 2700.0);
    verwerfen(b);

    // Pass bearbeiten: Visa-Tabelle, leeres Textfeld „Eingetragene Visa“ fehlt, Nummern, Foto der Datenseite
    open_uuid(&u["pass"]);
    w.invoke_d_edit();
    assert!(w.get_ed_visa_show() && w.get_ed_visas().row_count() == 2);
    assert!(!w.get_ed_fields().iter().any(|f| f.key == "Visas"), "leeres Feld „Eingetragene Visa“ im Editor");
    let label = |k: &str| fenster().get_ed_fields().iter().find(|f| f.key == k).map(|f| f.label.to_string()).unwrap_or_default();
    nur_de!(assert_eq!(label("Surname"), "1. Name"));
    assert_eq!(label("Issuing Authority").split(' ').next(), Some("7."));
    nur_de!(assert_eq!(w.get_ed_page_photo(), "Foto der Datenseite"));
    b.bild_lang("41_pass_bearbeiten_visa", 3000.0);
    // Foto der Visumseite anhängen (das Bild kommt wie von der Android-Auswahl)
    w.invoke_ed_visa("photo:0".into());
    edit::image_picked(muster_seite(), "bild".into());
    b.warten();
    let peru = st(|s| s.vault.as_mut().unwrap().entries().0.into_iter().find(|e| e.uuid == u["visum"]).unwrap());
    assert_eq!(peru.attachments, ["datenseite.jpg"], "Foto der Visumseite nicht angehängt");
    assert!(w.get_ed_visas().row_data(0).unwrap().foto, "Tabelle zeigt das neue Foto nicht");
    // Ein altes Textfeld mit Inhalt bleibt sichtbar
    w.invoke_ed_field_edited(ed_zeile("Surname"), "Mustermann".into());
    st(|s| { s.ed.as_mut().unwrap().work.set("Visas", "USA B1/B2 2019"); });
    edit::ed_rebuild(true);
    assert!(w.get_ed_fields().iter().any(|f| f.key == "Visas"), "Textfeld „Eingetragene Visa“ mit Inhalt fehlt");
    verwerfen(b);
    // ESTA aus dem PDF: Angaben im Editor, danach Regeln in den Details; die Datei kommt über dieselbe Auswahl wie Sprachdateien
    open_uuid(&u["pass"]);
    w.invoke_d_visa("add".into());
    assert!(w.get_ed_can_esta(), "Knopf „ESTA aus PDF übernehmen“ fehlt");
    w.invoke_ed_esta_pdf();
    crate::sprache::datei_geladen(Some(include_bytes!("../../../src/proben/esta tabelle.pdf").to_vec()));
    b.warten();
    assert_eq!((ed_wert("Document Number"), ed_wert("Expiry Date"), ed_wert("Issuing State")), ("AB12CD34EF56GH78".into(), "01.12.2028".into(), "USA".into()));
    assert!(w.get_ed_fields().iter().any(|f| f.key == "Restricted Countries"), "Kuba-Schalter fehlt beim ESTA");
    b.bild_lang("41a_esta_aus_pdf", 2300.0);
    st(|s| { s.ed.as_mut().unwrap().work.set("Last Entry", &ablauf::today().format("%d.%m.%Y").to_string()); });
    w.invoke_ed_save();
    b.warten();
    let esta = st(|s| s.vault.as_mut().unwrap().entries().0.into_iter().find(|e| e.get("Visa Type") == Some("ESTA")).unwrap());
    assert_eq!(esta.attachments, ["ESTA.pdf"]);
    open_uuid(&esta.uuid);
    let zeile = |k: &str| fenster().get_d_lines().iter().find(|l| l.label == k).unwrap_or_else(|| panic!("{k} fehlt"));
    nur_de!(assert!(zeile("Ausreise").value.contains("noch 89 Tage") && zeile("Kuba").value.contains("widerrufen")));
    b.bild_lang("41b_esta_regeln", 2900.0);
    w.invoke_d_close();
    w.invoke_d_close();

    // 14.13/14.21: Führerschein der USA mit Bundesstaat, Nummern 4d, 15 … aus der Vorlage
    open_uuid(&u["fs_usa"]);
    assert!(w.get_d_lines().iter().any(|l| l.label.starts_with("4d ")), "Nummer 4d fehlt: {:?}", w.get_d_lines().iter().map(|l| l.label.to_string()).collect::<Vec<_>>());
    b.bild_lang("42_fuehrerschein_usa", 1700.0);
    w.invoke_d_edit();
    assert!(w.get_ed_fields().iter().any(|f| f.key == "Document Number" && f.label.starts_with("4d ")));
    // 14.20: alle Länder in der Auswahl „Land/Vorlage“
    w.invoke_ed_field_choose(ed_zeile("Issuing State"));
    assert!(w.get_pick_open());
    let laender: Vec<String> = w.get_pick_items().iter().map(|p| p.sub.to_string()).collect();
    for c in ["USA", "CAN", "MEX", "AUS", "NZL", "GRC", "CZE", "CRI", "DOM", "ISL"] { assert!(laender.iter().any(|x| x == c), "{c} fehlt in Land/Vorlage"); }
    assert!(laender.iter().filter(|x| !x.is_empty()).count() >= 56, "nur {} Länder", laender.len());
    b.bild("43_land_vorlage");
    w.set_pick_open(false);
    verwerfen(b);
    w.invoke_d_close();

    // 13.1/13.2: Bankkarte mit IBAN bietet „GiroCode-Karte erstellen“, danach Konto-Karte als Karte, Chips in beide Richtungen
    open_uuid(&u["visa"]);
    assert!(w.get_d_can_giro(), "„GiroCode-Karte erstellen“ fehlt");
    b.bild_lang("44_bankkarte_iban", 2000.0);
    w.invoke_d_giro();
    b.warten();
    assert_eq!(w.get_screen(), "detail");
    nur_de!(assert!(w.get_d_title().starts_with("Bankkonto"), "Konto-Karte nicht gezeigt: {}", w.get_d_title()));
    assert!(w.get_d_is_card() && w.get_d_card().size().width > 0, "Konto-Karte nicht als Karte");
    nur_de!(assert!(w.get_d_lines().iter().any(|l| l.kind == "entry" && l.label == "Bankkarte" && l.value == "Musterbank Visa"), "Chip „Bankkarte“ fehlt"));
    assert!(!w.get_d_can_giro());
    b.bild_lang("45_girocode_karte", 1500.0);
    w.invoke_d_card_tap();
    b.bild("46_girocode_vollbild");
    w.invoke_zoom_close();
    let i = w.get_d_lines().iter().position(|l| l.kind == "entry").unwrap();
    w.invoke_d_open(i as i32);
    assert_eq!(w.get_d_title(), "Musterbank Visa");
    assert!(!w.get_d_can_giro(), "Knopf trotz Konto-Karte");
    let lines: Vec<DLine> = w.get_d_lines().iter().collect();
    let iban = lines.iter().position(|l| l.label.contains("IBAN")).expect("IBAN-Zeile");
    nur_de!(assert!(lines[iban + 1].kind == "entry" && lines[iban + 1].label == "GiroCode-Karte", "Chip nicht hinter der IBAN"));
    b.bild_lang("47_bankkarte_chip", 2000.0);
    // Liste: Konto-Karte als Miniatur
    st(|s| { s.cur_folder.clear(); s.apply_filter(""); });
    w.invoke_d_close();
    w.invoke_open_entry(zeile_von("Banken") as i32);
    b.bild("48_ordner_banken_konto");
    assert!(w.invoke_back());

    // 5.10/6.21: Bearbeiten folgt dem Kartentyp, die Bezeichnung hinter dem Produkt
    open_uuid(&u["visa"]);
    w.invoke_d_edit();
    let keys: Vec<String> = w.get_ed_fields().iter().map(|f| if f.kind == "_title" { String::new() } else { f.key.to_string() }).collect();
    assert_eq!(keys[..8], ["Card Number", "Issuer", "Product", "", "Card Kind", "Network", "Network 2", "Cardholder"], "{keys:?}");
    nur_de!(assert_eq!(label("Issuer"), "Bank"));
    b.bild_lang("49_bankkarte_bearbeiten", 3200.0);
    // 7.10: eigenes Feld als Auswahlliste
    w.invoke_ed_add_field();
    w.set_af_name("Kartenstufe".into());
    w.set_af_kind(16);
    w.invoke_af_ok();
    assert!(w.get_af_open() && !w.get_af_error().is_empty(), "Auswahlliste ohne Einträge angenommen");
    w.set_af_options("Gold, Silber, Bronze".into());
    b.bild("50_feld_auswahlliste");
    w.invoke_af_ok();
    assert!(!w.get_af_open());
    let f = w.get_ed_fields().iter().find(|f| f.key == "Kartenstufe").expect("Auswahlliste fehlt");
    assert_eq!(f.kind, "select");
    assert_eq!(f.options.iter().map(|o| o.to_string()).collect::<Vec<_>>(), [edit_keine(), "Gold".into(), "Silber".into(), "Bronze".into()]);
    w.invoke_ed_field_index(ed_zeile("Kartenstufe"), 2);
    assert_eq!(ed_wert("Kartenstufe"), "Silber");
    // Auswahlliste mit Freitext: Einträge über den Knopf
    w.invoke_ed_add_field();
    w.set_af_name("Filiale".into());
    w.set_af_kind(17);
    w.set_af_options("Mitte; Nord".into());
    w.invoke_af_ok();
    let i = ed_zeile("Filiale");
    assert_eq!(w.get_ed_fields().row_data(i as usize).unwrap().list, 2);
    w.invoke_ed_field_choose(i);
    assert_eq!(w.get_pick_items().iter().map(|p| p.title.to_string()).collect::<Vec<_>>(), ["Mitte", "Nord"]);
    w.invoke_pick_chosen(1);
    assert_eq!(ed_wert("Filiale"), "Nord");
    b.bild_lang("51_auswahllisten_editor", 3400.0);
    w.invoke_ed_save();
    b.warten();
    assert_eq!(w.get_screen(), "detail");
    assert!(w.get_d_lines().iter().any(|l| l.label == "Kartenstufe" && l.value == "Silber"));
    assert!(w.get_d_lines().iter().any(|l| l.label == "Filiale" && l.value == "Nord"));
    b.bild_lang("52_auswahllisten_details", 2200.0);
    w.invoke_d_close();

    // Synchronisation: nur die Ansicht (der Netzdienst startet erst mit „Gerät hinzufügen“ bzw. „Beitreten“)
    w.invoke_open_sync();
    assert_eq!(w.get_screen(), "sync");
    b.bild("53_synchronisation");
    assert!(w.invoke_back());
    anhang_szenen(b);
    gestalt_szenen(b);
    typen_szenen(b);
    kategorien_szenen(b);
    vorlagen_szenen(b);
    druck_szenen(b);
    schluessel_szenen(b);
    keepass_szenen(b);
    w.set_screen("list".into());
    sicherheit(&b, &w);
}

/// Solange `f` läuft, lässt sich die Tresordatei weder lesen noch schreiben: An ihrer Stelle liegt ein Ordner.
fn ohne_datei(tresor: &Path, f: impl FnOnce()) {
    let weg = tresor.with_extension("weg");
    std::fs::rename(tresor, &weg).unwrap();
    std::fs::create_dir(tresor).unwrap();
    f();
    std::fs::remove_dir(tresor).unwrap();
    std::fs::rename(&weg, tresor).unwrap();
}

fn sperren() { st(|s| s.sperren()); assert_eq!(fenster().get_screen(), "unlock"); }

/// Mit dem Hauptpasswort entsperren; danach kann auch gleich ein Entwurf offen sein.
fn entsperren(b: &Buehne) {
    let w = fenster();
    w.invoke_unlock(PW.into());
    for _ in 0..200 { if w.get_screen() != "unlock" { break; } b.warten(); }
    assert_ne!(w.get_screen(), "unlock", "nicht entsperrt: {}", w.get_status());
}

/// Nichts geht verloren: nicht gespeicherter Tresor beim Sperren, vorgemerkte Anmeldungen, offener Editor, Kartentyp und
/// Gestaltung, auch wenn das System die App im Hintergrund beendet.
fn sperr_szenen(b: &Buehne, daten: &Path) {
    let w = fenster();
    let probe = daten.join("Probe.kdbx");
    let (t, g) = (w.global::<Typen>(), w.global::<Gestalt>());
    let marke = |x: Option<&str>| st(|s| s.vault.as_mut().unwrap().set_meta_text("cardfold.probe", x.map(String::from)));
    let gelesen = |p: &Path| vault::Vault::open(p, PW).expect("Tresor nicht lesbar").meta_text("cardfold.probe").unwrap_or_default();
    let entwuerfe = || std::fs::read_dir(daten.join("entwuerfe/Probe.kdbx")).map(|r| r.flatten().map(|d| d.path()).collect::<Vec<_>>()).unwrap_or_default();

    // Noch nicht Geschriebenes: Sperren speichert es; geht das nicht, liegt es in den Sicherungen, und das nächste Entsperren sagt es.
    marke(Some("eins"));
    sperren();
    assert_eq!(gelesen(&probe), "eins", "Sperren verwirft nicht Gespeichertes");
    entsperren(b);
    assert!(!w.get_confirm_open(), "Meldung ohne Anlass: {}", w.get_confirm_text());
    marke(Some("zwei"));
    ohne_datei(&probe, sperren);
    assert_eq!(gelesen(&probe), "eins");
    let kopie = std::fs::read_dir(vault::backup_dir_for(&probe, None)).unwrap().flatten().map(|d| d.path()).filter(|p| p.extension().is_some_and(|x| x == "kdbx")).max().expect("keine Rettungskopie");
    assert_eq!(gelesen(&kopie), "zwei", "Rettungskopie ohne den letzten Stand");
    entsperren(b);
    assert!(w.get_confirm_open() && w.get_confirm_title() == tr("unsavedTitle") && w.get_confirm_text().contains(".kdbx"), "gescheitertes Speichern nicht gemeldet");
    b.bild("02i_nicht_gespeichert");
    w.invoke_confirm_result(false);
    assert!(!w.get_confirm_open(), "Meldung erscheint mehrfach");
    std::fs::remove_file(&kopie).unwrap();

    // Vorgemerkte Anmeldung: erst weg, wenn sie in der Datei steht
    {
        use crate::eingang::{self, Neu, PROBE};
        let merke = |id: &str, seite: &str, pass: &str| PROBE.lock().unwrap().push(Neu { id: id.into(), seite: seite.into(), user: "erika".into(), pass: pass.into(), ..Default::default() });
        let offen = || PROBE.lock().unwrap().len();
        let zahl = |url: &str| st(|s| s.vault.as_mut().unwrap().entries().0.iter().filter(|e| e.get("URL") == Some(url)).count());
        let uuid = st(|s| eintrag(s.vault.as_mut().unwrap(), "login", "Gleich", "", &[("URL", "https://gleich.example"), ("UserName", "erika"), ("Password", "gleich")]));
        merke("g", "gleich.example", "gleich");
        marke(Some("drei"));
        ohne_datei(&probe, eingang::nach_entsperren);
        assert_eq!((offen(), w.get_confirm_open()), (1, false), "vorgemerkte Anmeldung ohne gespeicherten Tresor gelöscht");
        eingang::nach_entsperren();
        assert_eq!((offen(), gelesen(&probe).as_str()), (0, "drei"));
        merke("n", "neu.example", "anders");
        eingang::nach_entsperren();
        ohne_datei(&probe, || w.invoke_confirm_result(true));
        assert_eq!((offen(), zahl("https://neu.example")), (1, 0), "nach gescheitertem Speichern gilt die Anmeldung als erledigt");
        eingang::nach_entsperren();
        assert!(w.get_confirm_open(), "Anmeldung wird nicht noch einmal vorgelegt");
        w.invoke_confirm_result(true);
        assert_eq!((offen(), zahl("https://neu.example")), (0, 1));
        let neu = st(|s| s.vault.as_mut().unwrap().entries().0.into_iter().find(|e| e.get("URL") == Some("https://neu.example")).unwrap().uuid);
        st(|s| { let v = s.vault.as_mut().unwrap(); for u in [&uuid, &neu] { v.delete_permanently(u).unwrap(); } });
    }

    // Der Ausfülldienst hat in die Datei geschrieben, während hier noch etwas nicht gespeichert ist: Beides bleibt.
    {
        let hat = |titel: &str| st(|s| s.vault.as_mut().unwrap().entries().0.into_iter().find(|e| e.title == titel).map(|e| e.uuid));
        let mut dienst = vault::Vault::open(&probe, PW).unwrap();
        let mut neu = dienst.new_entry("login");
        neu.title = "Vom Dienst".into();
        dienst.upsert(&neu).unwrap();
        dienst.save().unwrap();
        st(|s| { let v = s.vault.as_mut().unwrap(); let mut e = v.new_entry("login"); e.title = "Noch offen".into(); v.upsert(&e).unwrap(); v.dirty = true; });
        crate::reload_from_disk(probe.clone());
        for _ in 0..60 { b.warten(); if hat("Vom Dienst").is_some() && !st(|s| s.vault.as_ref().unwrap().dirty) { break; } }
        let (d, o) = (hat("Vom Dienst").expect("Eintrag des Ausfülldienstes fehlt"), hat("Noch offen").expect("nicht gespeicherter Eintrag verloren"));
        let platte = vault::Vault::open(&probe, PW).unwrap().entries().0;
        assert!([&d, &o].iter().all(|u| platte.iter().any(|e| e.uuid == **u)), "nicht beides in der Datei");
        st(|s| { let v = s.vault.as_mut().unwrap(); for u in [&d, &o] { v.delete_permanently(u).unwrap(); } });
        reload_list();
    }

    // Gescheitertes Speichern im Editor: Er bleibt offen, ein zweiter Versuch legt genau einen Eintrag an.
    let halbe = |titel: &str| {
        let e = st(|s| s.vault.as_mut().unwrap().new_entry("login"));
        edit::open_editor(e, true);
        fenster().set_ed_entry_title(titel.into());
    };
    let mit_titel = |titel: &str| st(|s| s.vault.as_mut().unwrap().entries().0.into_iter().filter(|e| e.title == titel).map(|e| e.uuid).collect::<Vec<_>>());
    halbe("Zweiter Versuch");
    ohne_datei(&probe, || w.invoke_ed_save());
    assert_eq!((w.get_screen().as_str(), w.get_ed_error().is_empty(), mit_titel("Zweiter Versuch").len()), ("editor", false, 0));
    w.invoke_ed_save();
    b.warten();
    let da = mit_titel("Zweiter Versuch");
    assert_eq!((w.get_screen().as_str(), da.len()), ("detail", 1));
    w.invoke_d_close();
    st(|s| s.vault.as_mut().unwrap().delete_permanently(&da[0]).unwrap());
    reload_list();

    // App verlassen, Tresor offen: Der Entwurf liegt bereit, der Editor bleibt offen; Verwerfen löscht beides.
    let hintergrund = || { st(crate::entwurf_handy::im_hintergrund); std::thread::sleep(Duration::from_millis(5)); };
    halbe("Im Hintergrund");
    hintergrund();
    hintergrund();
    assert_eq!((entwuerfe().len(), w.get_screen().as_str(), w.get_ed_entry_title().as_str()), (1, "editor", "Im Hintergrund"));
    let (pfad, inhalt) = (entwuerfe()[0].clone(), std::fs::read(&entwuerfe()[0]).unwrap());
    verwerfen(b);
    assert!(entwuerfe().is_empty(), "verworfene Eingaben noch als Entwurf da");
    // Vom System beendet: Der Entwurf ist noch da und wird nach dem Entsperren angeboten.
    sperren();
    std::fs::create_dir_all(pfad.parent().unwrap()).unwrap();
    std::fs::write(&pfad, inhalt).unwrap();
    entsperren(b);
    assert!(w.get_confirm_open() && w.get_confirm_text().contains("Im Hintergrund"), "Entwurf nach dem Beenden nicht angeboten");
    w.invoke_confirm_result(true);
    assert_eq!(w.get_ed_entry_title(), "Im Hintergrund");
    verwerfen(b);
    assert!(entwuerfe().is_empty());

    // Kartentyp: unverändert kein Entwurf; geändert nach dem Entsperren gleich wieder offen, auch Getipptes
    let wlan = || crate::type_name(&st(|s| s.vault.as_ref().unwrap().type_by_id("wifi")));
    let alt = wlan();
    t.invoke_oeffnen("wifi".into());
    sperren();
    assert!(entwuerfe().is_empty(), "Entwurf ohne Änderung");
    entsperren(b);
    assert_eq!(w.get_screen(), "list");
    t.invoke_oeffnen("wifi".into());
    t.set_name("Halber Typ".into());
    t.set_neues_feld("Halbes Feld".into());
    let feld = t.get_felder().iter().position(|f| !f.gruppe).unwrap() as i32;
    t.invoke_getippt(feld, false, "Getippt".into());
    ohne_datei(&probe, || t.invoke_speichern());
    assert_eq!((w.get_screen().as_str(), t.get_fehler().is_empty(), wlan() == alt), ("type", false, true), "Kartentyp nach gescheitertem Speichern geschlossen");
    t.set_neues_feld("Noch eins".into());
    sperren();
    assert_eq!(entwuerfe().len(), 1, "Kartentyp beim Sperren verloren");
    entsperren(b);
    assert_eq!((w.get_screen().as_str(), t.get_name().as_str(), t.get_neues_feld().as_str()), ("type", "Halber Typ", "Noch eins"));
    b.bild_lang("02j_kartentyp_wieder_offen", 1700.0);
    t.invoke_speichern();
    let typ = st(|s| s.vault.as_ref().unwrap().type_by_id("wifi"));
    assert!(wlan() == "Halber Typ" && entwuerfe().is_empty());
    for f in ["Getippt", "Halbes Feld", "Noch eins"] { assert!(typ.fields.iter().any(|x| crate::field_label(x) == f), "{f} fehlt"); }
    t.invoke_oeffnen("wifi".into());
    t.invoke_loeschen();
    w.invoke_confirm_result(true);
    assert_eq!(wlan(), alt);
    w.set_screen("list".into());

    // Gestaltung: Nicht Übernommenes steht danach im Editor der Karte; ein Kartentyp über dem Editor öffnet sich mit ihm.
    let (bank, allzweck) = st(|s| {
        let v = s.vault.as_mut().unwrap();
        (eintrag(v, "credit_card", "Gestaltung offen", "", &[("Card Number", "4111111111111111")]), eintrag(v, "general_card", "Typ offen", "", &[("Rahmennummer", "RN-1")]))
    });
    reload_list();
    open_uuid(&bank);
    w.invoke_d_edit();
    g.invoke_oeffnen();
    b.warten();
    g.invoke_setzen("s-kind".into(), 3.0);
    sperren();
    assert_eq!(entwuerfe().len(), 1, "Gestaltung beim Sperren verloren");
    entsperren(b);
    w.invoke_confirm_result(true);
    assert_eq!(w.get_screen(), "editor");
    assert_eq!(st(|s| edit::ed_design(s).shapes.first().map(|l| l.kind.index())), Some(3), "Gestaltung fehlt im Entwurf");
    verwerfen(b);
    open_uuid(&allzweck);
    w.invoke_d_edit();
    t.invoke_aus_eintrag();
    t.set_name("Fahrradtyp".into());
    sperren();
    entsperren(b);
    w.invoke_confirm_result(true);
    assert_eq!((w.get_screen().as_str(), t.get_name().as_str()), ("type", "Fahrradtyp"));
    assert!(w.invoke_back());
    assert_eq!((w.get_screen().as_str(), w.get_ed_entry_title().as_str()), ("editor", "Typ offen"));
    verwerfen(b);
    assert!(entwuerfe().is_empty());

    // Archivierte Anmeldung: nur, solange es für die Seite keine aktuelle gibt (wie am PC)
    let archiv = st(|s| s.folders.iter().find(|f| f.name == "Archiv").unwrap().uuid.clone());
    let konto = |titel: &str, ordner: &str| st(|s| eintrag(s.vault.as_mut().unwrap(), "login", titel, ordner, &[("URL", "https://archiv.example"), ("UserName", "erika"), ("Password", "p")]));
    let suche = || serde_json::from_str::<Vec<serde_json::Value>>(&find_logins(daten, PW, "", "archiv.example")).unwrap().into_iter()
        .filter(|j| j["match"] == true).map(|j| j["title"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let frueher = konto("Früheres Konto", &archiv);
    assert_eq!(suche(), ["Früheres Konto"]);
    let heute = konto("Heutiges Konto", "");
    assert_eq!(suche(), ["Heutiges Konto"]);
    st(|s| { let v = s.vault.as_mut().unwrap(); for u in [&bank, &allzweck, &frueher, &heute] { v.delete_permanently(u).unwrap(); } });
    marke(None);
    st(|s| s.vault.as_mut().unwrap().save().unwrap());
    reload_list();
    w.set_screen("list".into());
    w.set_status("".into());
}

/// Fingerabdruck (veraltet, Fehler, ausschalten), „Später“, weitere Tresordatei bei offenem Tresor samt Widget-Code,
/// unlesbare Datei, Gerät entkoppeln, Fehler auf der Abgleichseite.
fn tresor_szenen(b: &Buehne, daten: &Path) {
    use crate::{bio, merker, sync, sync_android, tresore, widget};
    let w = fenster();
    let probe = daten.join("Probe.kdbx");
    let name = || "Probe.kdbx".to_string();
    // Hauptpasswort auf einem anderen Gerät geändert: Der Platz verschwindet, und der Grund steht da.
    sperren();
    let platz = |pw: &str| bio::PROBE.lock().unwrap().insert("Probe.kdbx".into(), pw.to_string());
    platz("früheres Passwort");
    bio::ergebnis(name(), true, String::new(), Some("früheres Passwort".into()));
    for _ in 0..200 { if !w.get_busy() { break; } b.warten(); }
    assert_eq!((w.get_screen().as_str(), w.get_status().as_str(), bio::da(&probe), w.get_bio_enrolled()), ("unlock", tr("andBioStale").as_str(), false, false));
    // Fehler des Sensors: Meldung nur für den gewählten Tresor
    bio::ergebnis(name(), false, "Sensor gesperrt".into(), None);
    assert_eq!(w.get_status(), "Sensor gesperrt");
    w.set_status("".into());
    bio::ergebnis("Fremd.kdbx".into(), false, "Sensor gesperrt".into(), None);
    assert_eq!(w.get_status(), "");
    // Mit dem Finger entsperrt und Erinnerung fällig: „Später“ fragt morgen wieder, von der ersten Stufe an.
    platz(PW);
    merker::aendern(daten, &probe, |m| { m.naechste = Some(0); m.stufe = 2; });
    bio::ergebnis(name(), true, String::new(), Some(PW.into()));
    for _ in 0..200 { if w.get_screen() != "unlock" { break; } b.warten(); }
    assert_eq!(w.get_screen(), "remind");
    w.invoke_rm_later();
    let m = merker::von(daten, &probe);
    let in_tagen = (m.naechste.unwrap_or(0) - crate::now_ms()) as f64 / 86_400_000.0;
    assert!(w.get_screen() == "list" && m.stufe == 0 && (0.9..1.1).contains(&in_tagen), "„Später“: Stufe {}, in {in_tagen} Tagen", m.stufe);
    assert!(w.get_bio_enrolled());
    w.invoke_bio_off();
    assert_eq!((bio::da(&probe), w.get_bio_enrolled(), w.get_status().as_str()), (false, false, tr("andBioOff").as_str()));
    platz(PW);

    // Tresordatei mit „Öffnen mit“ bei offenem Tresor: kommt dazu, der offene bleibt offen; dieselbe Datei nicht doppelt
    let ablage = std::env::temp_dir().join(format!("cardfold-uebergabe-{}", std::process::id()));
    std::fs::create_dir_all(&ablage).unwrap();
    let quelle = ablage.join("0-Weiterer.kdbx");
    let mut v = vault::Vault::create(&quelle, PW, "Weiterer").unwrap();
    let uuid = eintrag(&mut v, "wifi", "Gastnetz", "", &[("SSID", "Gastnetz"), ("Password", "Test-Kennwort"), ("WiFi Security", "wpa2")]);
    let gast = v.entries().0.into_iter().find(|e| e.uuid == uuid).unwrap();
    let doppelt = ablage.join("1-Weiterer.kdbx");
    std::fs::copy(&quelle, &doppelt).unwrap();
    let offener = || st(|s| s.vault.as_ref().map(|v| v.path.clone()));
    tresore::uebergeben(quelle.clone());
    let ziel = daten.join("Weiterer.kdbx");
    assert!(ziel.exists() && !quelle.exists(), "übergebene Tresordatei nicht übernommen");
    assert_eq!((w.get_screen().as_str(), w.get_vlt_rows().row_count(), offener().as_ref()), ("vaults", 2, Some(&probe)));
    tresore::uebergeben(doppelt);
    assert_eq!(w.get_vlt_rows().row_count(), 2, "dieselbe Datei doppelt aufgenommen");
    // Entfernen nimmt auch das Codebild seines Widgets mit, der offene Tresor bleibt unberührt.
    let dir = widget::ablage(daten);
    let token = widget::vorbereiten(&dir, &widget::tresor(&ziel), &gast, &types::builtin_type("wifi").cloned().unwrap()).expect("kein Code");
    let png = dir.join(format!("widget/{token}.png"));
    assert!(png.exists());
    let i = w.get_vlt_rows().iter().position(|r| r.name == "Weiterer").unwrap() as i32;
    w.invoke_vlt_remove(i);
    assert!(!ziel.exists() && !png.exists() && probe.exists(), "Code des entfernten Tresors noch da");
    assert_eq!(offener().as_ref(), Some(&probe));
    widget::verwerfen(&dir, &token);
    // Der offene Tresor lässt sich nicht entfernen.
    w.invoke_vlt_remove(0);
    assert!(probe.exists() && w.get_status() == tr("andLockFirst"));

    // Gewählte Datei nicht lesbar: sagen statt schweigen
    w.set_status("".into());
    crate::anhang::waehlen(crate::anhang::Wofuer::Anhang);
    assert!(crate::anhang::dateien(&[ablage.join("fehlt.pdf")]));
    assert_eq!(w.get_status(), tr("andFileUnreadable"));
    let _ = std::fs::remove_dir_all(&ablage);

    // Gerät entkoppeln: erst nach der Rückfrage. Mit fremder Kennung, damit der Test keinen Netzdienst startet.
    let kennung = st(|s| std::mem::replace(&mut s.install_id, "probe-anderes-geraet".into()));
    let tablet = sync::Identity::generate("Probe-Tablet", "probe-tablet").as_member();
    st(|s| { let v = s.vault.as_mut().unwrap(); v.set_sync_members(std::slice::from_ref(&tablet)); v.save().unwrap(); });
    let gekoppelt = || st(|s| s.vault.as_ref().unwrap().sync_members().iter().any(|m| m.id == tablet.id && m.active()));
    sync_android::sync_remove(&tablet.id);
    assert!(w.get_confirm_open() && w.get_confirm_danger() && w.get_confirm_text().contains("Probe-Tablet") && gekoppelt(), "ohne Rückfrage entkoppelt");
    w.invoke_confirm_result(false);
    assert!(gekoppelt());
    sync_android::sync_remove(&tablet.id);
    w.invoke_confirm_result(true);
    assert!(!gekoppelt(), "Gerät nach der Rückfrage noch gekoppelt");
    st(|s| { s.vault.as_mut().unwrap().set_sync_members(&[]); s.install_id = kennung; });

    // Fehler eines selbsttätigen Abgleichs: steht auf der Seite, bis wieder einer gelingt
    st(|s| { let iid = s.install_id.clone(); s.vault.as_mut().unwrap().sync_setup("Probe-Handy", &iid).unwrap(); });
    sync_android::on_event(sync::Event::Error("Probefehler".into()));
    assert!(w.get_sync_error().contains("Probefehler"), "Fehler des Abgleichs nicht angezeigt");
    sync_android::on_event(sync::Event::Error(i18n::t("errSyncVaultNotOpenHere")));
    assert!(w.get_sync_error().contains("Probefehler"), "Anfrage nach einem anderen Tresor gilt als Fehler");
    w.set_screen("sync".into());
    b.bild("53a_abgleich_fehler");
    sync_android::on_event(sync::Event::Done { sync_id: String::new(), from_name: "Probe-Tablet".into(), exchanged: false });
    assert_eq!(w.get_sync_error(), "");
    st(|s| {
        let v = s.vault.as_mut().unwrap();
        for k in [vault::KEY_SYNC_LOCAL, vault::KEY_SYNC_GROUP, vault::KEY_SYNC_DEVICES] { v.set_meta_text(k, None); }
        v.save().unwrap();
        s.sync.status.clear();
    });
    reload_list();
    w.set_screen("list".into());
    w.set_status("".into());
}

/// Anhänge und Schlagwörter: anhängen, entfernen, speichern, ansehen, ausgeben.
fn anhang_szenen(b: &Buehne) {
    let w = fenster();
    let uuid = st(|s| { let v = s.vault.as_mut().unwrap(); let u = eintrag(v, "login", "Anhang-Probe", "", &[("UserName", "erika")]); v.save().unwrap(); u });
    reload_list();
    b.warten();
    let ablage = std::env::temp_dir().join(format!("cardfold-anhang-{}", std::process::id()));
    std::fs::create_dir_all(&ablage).unwrap();
    let datei = |name: &str, inhalt: &[u8]| { let p = ablage.join(format!("0-{name}")); std::fs::write(&p, inhalt).unwrap(); p };
    let namen = |m: slint::ModelRc<SharedString>| m.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let auf = |u: &str| { open_uuid(u); fenster().invoke_d_edit(); };
    let probe = || st(|s| s.vault.as_mut().unwrap().entries().0.into_iter().find(|e| e.uuid == uuid).unwrap());

    auf(&uuid);
    let (vertrag, foto) = (datei("Vertrag 2026.pdf", b"%PDF-Probe"), datei("Beleg.jpg", &muster_foto()));
    w.invoke_ed_attach();
    crate::daten::gewaehlt(vec![vertrag.clone(), foto]);
    assert!(!vertrag.exists(), "Kopie im Cache-Ordner nicht gelöscht");
    assert_eq!(namen(w.get_ed_attachments()), ["Vertrag 2026.pdf", "Beleg.jpg"]);
    w.invoke_ed_tag_add("#Arbeit".into());
    w.invoke_ed_tag_add("arbeit".into());
    w.invoke_ed_tag_add("Reise".into());
    assert_eq!(namen(w.get_ed_tags()), ["Arbeit", "Reise"], "doppeltes Schlagwort angenommen");
    b.bild_lang("55_anhaenge_editor", 1500.0);
    w.invoke_ed_save();
    b.warten();
    let e = probe();
    assert_eq!((e.attachments.len(), e.tags.clone()), (2, vec!["Arbeit".to_string(), "Reise".into()]));
    let nr = |n: &str| namen(fenster().get_d_attachments()).iter().position(|x| x == n).unwrap() as i32;
    b.bild_lang("55a_anhaenge_details", 1100.0);
    // Foto öffnet sich in Cardfold, das PDF wird ausgegeben; Abbrechen lässt nichts Entschlüsseltes liegen
    w.invoke_d_attachment(nr("Beleg.jpg"));
    assert!(w.get_photo_open() && crate::anhang::ausgabe().is_none());
    w.invoke_photo_close();
    w.invoke_d_attachment(nr("Vertrag 2026.pdf"));
    assert_eq!(crate::anhang::ausgabe().as_deref(), Some(&b"%PDF-Probe"[..]));
    crate::tresore::gewaehlt("anhang".into(), None, String::new());
    assert!(crate::anhang::ausgabe().is_none());
    // Entfernt wird erst mit dem Speichern
    auf(&uuid);
    w.invoke_ed_tag_remove(0);
    let weg = namen(w.get_ed_attachments()).iter().position(|n| n == "Beleg.jpg").unwrap() as i32;
    w.invoke_ed_attach_remove(weg);
    assert_eq!(namen(w.get_ed_attachments()), ["Vertrag 2026.pdf"]);
    assert_eq!(probe().attachments.len(), 2, "vor dem Speichern entfernt");
    w.invoke_ed_save();
    b.warten();
    let e = probe();
    assert_eq!((e.attachments, e.tags), (vec!["Vertrag 2026.pdf".to_string()], vec!["Reise".to_string()]));
    w.invoke_d_close();
    // Abgebrochene Auswahl: Das nächste Datenpaket darf nicht als Anhang enden
    w.invoke_ed_attach();
    w.invoke_st_daten_importieren();
    assert!(!crate::anhang::dateien(&[]), "Auswahl galt weiter als Anhang");
    st(|s| { let v = s.vault.as_mut().unwrap(); v.delete_permanently(&uuid).unwrap(); v.save().unwrap(); });
    let _ = std::fs::remove_dir_all(&ablage);
    reload_list();
    b.warten();
}

/// Aktueller Stand eines Eintrags im Tresor
fn im_tresor(uuid: &str) -> vault::Entry { st(|s| s.vault.as_mut().unwrap().entries().0.into_iter().find(|e| e.uuid == uuid).expect("Eintrag fehlt")) }

/// Foto größer als erlaubt (3000 × 2000), damit das Verkleinern geprüft wird
fn grosses_foto() -> Vec<u8> {
    let bild = image::RgbImage::from_fn(3000, 2000, |x, y| image::Rgb([(x / 12) as u8, (y / 8) as u8, 140]));
    let mut v = std::io::Cursor::new(vec![]);
    image::DynamicImage::ImageRgb8(bild).write_to(&mut v, image::ImageFormat::Jpeg).unwrap();
    v.into_inner()
}

/// Eigenes Kartenbild und Logo, Fläche der Allzweckkarte, Design-Editor.
fn gestalt_szenen(b: &Buehne) {
    let w = fenster();
    let g = w.global::<Gestalt>();
    let (uuid, bank) = st(|s| {
        let v = s.vault.as_mut().unwrap();
        let u = eintrag(v, "general_card", "Gestalt-Probe", "", &[("Barcode Value", "GESTALT-1"), ("Barcode Format", "code128")]);
        let k = eintrag(v, "credit_card", "Design-Probe", "", &[("Card Number", "4111111111111111"), ("Cardholder", "ERIKA MUSTERFRAU")]);
        v.save().unwrap();
        (u, k)
    });
    reload_list();
    b.warten();
    let auf = |u: &str| { open_uuid(u); fenster().invoke_d_edit(); b.warten(); };
    auf(&uuid);
    assert!(g.get_allzweck() && !g.get_eigenes_bild());
    g.invoke_flaeche("color".into(), 3);
    b.warten();
    assert_eq!(g.get_farbe(), 3, "Farbe der Allzweckkarte nicht übernommen");
    g.invoke_flaeche("cols".into(), 2);
    assert_eq!(g.get_spalten(), 2);
    // Eigenes Bild: verkleinert, als Anhang vorgemerkt, nach dem Speichern im Tresor
    g.invoke_bild_waehlen();
    edit::image_picked(grosses_foto(), "Urlaub.jpg".into());
    b.warten();
    assert!(g.get_eigenes_bild(), "eigenes Bild nicht gesetzt");
    g.invoke_logo_waehlen();
    edit::image_picked(muster_foto(), "Logo.png".into());
    b.warten();
    assert!(g.get_hat_logo());
    b.bild_lang("56_eigenes_bild_editor", 2200.0);
    w.invoke_ed_save();
    b.warten();
    let e = im_tresor(&uuid);
    assert_eq!(e.attachments.len(), 2, "{:?}", e.attachments);
    let name = e.design.as_ref().unwrap().background_image_ref.clone().unwrap();
    let bytes = st(|s| s.vault.as_ref().unwrap().attachment(&uuid, name.strip_prefix("attachment:").unwrap())).expect("Kartenbild fehlt im Tresor");
    let gross = image::load_from_memory(&bytes).unwrap();
    assert_eq!((gross.width(), gross.height()), (1600, 1067), "Bild nicht verkleinert");
    b.bild("56a_eigenes_bild_details");
    // Entfernen löscht auch den Anhang, aber erst mit dem Speichern
    auf(&uuid);
    g.invoke_bild_entfernen();
    g.invoke_flaeche("logo-clear".into(), 0);
    b.warten();
    assert!(!g.get_eigenes_bild() && !g.get_hat_logo());
    assert_eq!(w.get_ed_attachments().row_count(), 0, "entfernte Bilder stehen noch in der Liste");
    assert_eq!(im_tresor(&uuid).attachments.len(), 2);
    // Unlesbares Bild ändert nichts
    g.invoke_bild_waehlen();
    edit::image_picked(b"kein Bild".to_vec(), "kaputt.jpg".into());
    assert!(!g.get_eigenes_bild());
    w.invoke_ed_save();
    b.warten();
    let e = im_tresor(&uuid);
    assert!(e.attachments.is_empty() && e.design.as_ref().is_none_or(|d| d.background_image_ref.is_none()));
    w.invoke_d_close();

    // Design-Editor: Form, Muster, Farbe; Abbrechen verwirft, Übernehmen speichert mit der Karte
    auf(&bank);
    g.invoke_oeffnen();
    b.warten();
    assert_eq!(w.get_screen(), "gestalt");
    assert!(g.get_vorschau().size().width > 0, "keine Vorschau");
    g.invoke_form(0);
    g.invoke_setzen("s-kind".into(), 3.0);
    b.warten();
    assert_eq!(g.get_d().s_kind, 3);
    b.bild_lang("57_design_editor", 2600.0);
    assert!(w.invoke_back());
    assert_eq!(w.get_screen(), "editor");
    g.invoke_oeffnen();
    assert_ne!(g.get_d().s_kind, 3, "Abbrechen hat das Design geändert");
    g.invoke_setzen("p-kind".into(), 2.0);
    g.invoke_farbe_waehlen("c1".into());
    assert!(g.get_farbe_offen());
    b.bild("57a_farbe_waehlen");
    g.invoke_hex_gewaehlt("keine Farbe".into());
    assert!(g.get_farbe_offen() && !g.get_farbe_fehler().is_empty(), "falscher Farbwert angenommen");
    g.invoke_hex_gewaehlt("#336699".into());
    assert!(!g.get_farbe_offen());
    g.invoke_uebernehmen();
    b.warten();
    assert_eq!(w.get_screen(), "editor");
    w.invoke_ed_save();
    b.warten();
    let d = im_tresor(&bank).design.expect("Design nicht gespeichert");
    assert_eq!((d.base.colors[0] & 0xFFFFFF, d.pattern.as_ref().map(|p| p.kind.index())), (0x336699, Some(2)));
    b.bild("57b_design_details");
    w.invoke_d_close();
    st(|s| { let v = s.vault.as_mut().unwrap(); v.delete_permanently(&uuid).unwrap(); v.delete_permanently(&bank).unwrap(); v.save().unwrap(); });
    reload_list();
}

/// Eigene Kartentypen: anlegen, ändern, aus einem Eintrag, Löschen erst ohne Einträge, eingebauten Typ zurücksetzen.
fn typen_szenen(b: &Buehne) {
    let w = fenster();
    let t = w.global::<Typen>();
    let typen = || st(|s| s.vault.as_ref().unwrap().types());
    let eigene = || typen().into_iter().filter(|t| !t.built_in).collect::<Vec<_>>();
    let vorher = eigene().len();
    let zeile = |n: &str| t.get_felder().iter().position(|f| f.name == n).unwrap_or_else(|| panic!("Feld {n} fehlt")) as i32;
    t.invoke_zeigen();
    assert_eq!(w.get_screen(), "types");
    b.bild("58_kartentypen");
    t.invoke_neu();
    t.invoke_speichern();
    assert!(!t.get_fehler().is_empty(), "Typ ohne Namen gespeichert");
    t.set_name("Probetyp".into());
    t.invoke_feld_neu("Stufe".into());
    t.invoke_feld_neu("stufe".into());
    assert!(!t.get_fehler().is_empty(), "doppelter Feldname angenommen");
    let wahl = crate::types::KIND_MENU.iter().position(|(_, k)| *k == "select").unwrap() as i32;
    t.invoke_art_gewaehlt(zeile("Stufe"), wahl);
    t.invoke_speichern();
    assert_eq!(eigene().len(), vorher, "Auswahlliste ohne Einträge gespeichert");
    t.invoke_eintraege(zeile("Stufe"), "Silber, Gold".into());
    t.invoke_haken(zeile("Stufe"), "card".into(), true);
    t.invoke_feld_neu("Filiale".into());
    let platz = zeile("Filiale");
    t.invoke_schieben(platz, -1);
    assert_eq!(zeile("Filiale"), platz - 1, "Feld nicht verschoben");
    b.bild_lang("58a_kartentyp_editor", 1700.0);
    // Getippt, aber nicht bestätigt: Speichern übernimmt es trotzdem
    t.invoke_getippt(zeile("Filiale"), false, "Zweigstelle".into());
    t.set_neues_feld("Bemerkung".into());
    t.invoke_speichern();
    assert_eq!(w.get_screen(), "types");
    let neu = eigene().into_iter().find(|t| crate::type_name(t) == "Probetyp").expect("Typ nicht gespeichert");
    assert!(neu.fields.iter().any(|f| crate::field_label(f) == "Zweigstelle") && neu.fields.iter().any(|f| f.key == "Bemerkung"), "Getipptes verloren");
    let stufe = neu.fields.iter().find(|f| f.key == "Stufe").unwrap();
    assert_eq!((stufe.kind.as_str(), stufe.options.clone(), stufe.show_on_card), ("select", vec!["Silber".to_string(), "Gold".into()], true));

    // Mit Eintrag nicht löschbar, danach schon
    let uuid = st(|s| { let v = s.vault.as_mut().unwrap(); let u = eintrag(v, &neu.id, "Typ-Probe", "", &[("Stufe", "Gold")]); v.save().unwrap(); u });
    t.invoke_oeffnen(neu.id.clone().into());
    t.invoke_loeschen();
    assert!(!w.get_confirm_open() && !t.get_fehler().is_empty(), "benutzter Typ löschbar");
    st(|s| { let v = s.vault.as_mut().unwrap(); v.delete_permanently(&uuid).unwrap(); v.save().unwrap(); });
    t.invoke_loeschen();
    assert!(w.get_confirm_open());
    w.invoke_confirm_result(true);
    assert_eq!(eigene().len(), vorher, "Typ nicht gelöscht");

    // Eingebauten Typ umbenennen und zurücksetzen
    let name = |id: &str| crate::type_name(&typen().into_iter().find(|t| t.id == id).unwrap());
    let alt = name("wifi");
    t.invoke_oeffnen("wifi".into());
    assert!(t.get_loeschen_text().is_empty());
    t.set_name("Funknetz".into());
    t.invoke_speichern();
    assert_eq!(name("wifi"), "Funknetz");
    t.invoke_oeffnen("wifi".into());
    t.invoke_loeschen();
    w.invoke_confirm_result(true);
    assert_eq!(name("wifi"), alt, "eingebauter Typ nicht zurückgesetzt");
    assert!(w.invoke_back());
    assert_eq!(w.get_screen(), "settings");
    w.set_screen("list".into());

    // Aus einem Eintrag: Zusatzfeld wird Typfeld, der Eintrag bekommt den neuen Typ
    let uuid = st(|s| {
        let v = s.vault.as_mut().unwrap();
        let u = eintrag(v, "general_card", "Fahrradkarte", "", &[("Rahmennummer", "RN-4711")]);
        v.save().unwrap();
        u
    });
    reload_list();
    open_uuid(&uuid);
    w.invoke_d_edit();
    b.warten();
    assert!(w.global::<Gestalt>().get_als_typ());
    t.invoke_aus_eintrag();
    assert_eq!((w.get_screen().as_str(), t.get_name().as_str()), ("type", "Fahrradkarte"));
    t.invoke_speichern();
    b.warten();
    assert_eq!(w.get_screen(), "editor");
    w.invoke_ed_save();
    b.warten();
    let e = im_tresor(&uuid);
    assert!(e.type_id.starts_with("custom."), "Eintrag behält alten Typ {}", e.type_id);
    assert_eq!(e.get("Rahmennummer"), Some("RN-4711"));
    b.bild("58b_typ_aus_eintrag");
    w.invoke_d_close();
    st(|s| { let v = s.vault.as_mut().unwrap(); v.delete_permanently(&uuid).unwrap(); v.delete_type(&e.type_id).unwrap(); });
    reload_list();
    b.warten();
}

/// Kategorien festlegen, Bild für einen Ordner, Gerät umbenennen.
/// Ausweisvorlagen: Übersicht, Designgenerator, speichern, ausgeben, einlesen, löschen.
fn vorlagen_szenen(b: &Buehne) {
    use slint::Model;
    let ordner = std::env::temp_dir().join(format!("cardfold-vorlagen-{}", std::process::id()));
    // SAFETY: nur dieser Test liest die Variable, er läuft allein.
    unsafe { std::env::set_var("CARDFOLD_VORLAGEN", &ordner); }
    crate::vorlagen::neu_laden();
    let w = fenster();
    let (v, d) = (w.global::<Vorlagen>(), w.global::<Dg>());
    v.invoke_zeigen();
    assert_eq!(w.get_screen(), "vorlagen");
    let n = d.get_templates().row_count();
    assert!(n > 100, "{n} Vorlagen");
    for _ in 0..400 { if d.get_templates().row_data(n - 1).unwrap().img.size().width > 0 { break; } b.warten(); }
    assert!(d.get_templates().iter().all(|t| t.img.size().width > 0), "Kacheln fehlen");
    b.bild("62_vorlagen");
    // Kopie der allgemeinen Ausweisvorlage bearbeiten
    d.invoke_new_template();
    b.warten();
    assert!(d.get_open() && !d.get_t_active());
    b.bild("62a_generator");
    v.invoke_weiter(1);
    v.invoke_weiter(1);
    let i = d.get_sel();
    assert_eq!(i, 1);
    let k = d.get_boxes().row_data(1).unwrap();
    d.invoke_move_box(i, k.x + 2.0, k.y + 2.0);
    let k2 = d.get_boxes().row_data(1).unwrap();
    assert!(k2.x > k.x && k2.y > k.y, "Kasten nicht verschoben");
    d.invoke_prop("size".into(), "3,5".into());
    d.invoke_prop("name".into(), "Probe-Ausweis".into());
    b.bild("62b_generator_gewaehlt");
    b.bild_breit("62d_generator_tablet", 1180.0, 820.0);
    b.bild_breit("62e_generator_quer", 780.0, 360.0);
    // Zurück fragt nach, noch einmal Zurück bleibt im Generator
    assert!(w.invoke_back() && d.get_ask_close() && d.get_open());
    b.bild("62c_nachfrage");
    assert!(w.invoke_back() && !d.get_ask_close() && d.get_open());
    d.invoke_save();
    b.warten();
    assert!(!d.get_note_error(), "{}", d.get_note());
    v.invoke_ausgeben();
    let datei = crate::anhang::ausgabe().expect("nichts ausgegeben");
    crate::tresore::gewaehlt("anhang".into(), None, String::new());
    assert!(w.invoke_back() && !d.get_open());
    let nr = |d: &Dg| d.get_templates().iter().position(|t| t.name == "Probe-Ausweis");
    let i = nr(&d).expect("eigene Vorlage fehlt");
    d.invoke_delete_template(i as i32);
    assert!(nr(&d).is_none(), "nicht gelöscht");
    // Dieselbe Datei wieder einlesen, dazu eine unbrauchbare
    let (gut, schlecht) = (std::env::temp_dir().join(format!("0-{}-v.json", std::process::id())), std::env::temp_dir().join(format!("1-{}-x.json", std::process::id())));
    std::fs::write(&gut, &datei).unwrap();
    std::fs::write(&schlecht, b"kein JSON").unwrap();
    v.invoke_einlesen();
    crate::daten::gewaehlt(vec![gut, schlecht]);
    assert!(nr(&d).is_some(), "nicht eingelesen");
    assert_eq!(crate::vorlagen::alle().iter().filter(|t| t.eigene).count(), 1);
    assert!(w.invoke_back());
    assert_eq!((w.get_screen().as_str(), d.get_templates().row_count()), ("settings", 0));
    let _ = std::fs::remove_dir_all(&ordner);
    crate::vorlagen::neu_laden();
    w.set_screen("list".into());
}

fn kategorien_szenen(b: &Buehne) {
    let w = fenster();
    let k = w.global::<Kategorien>();
    let vorher = st(|s| s.vault.as_ref().unwrap().meta_text(ablauf::KEY_CATS));
    let ids = || st(|s| ablauf::categories(s.vault.as_ref().unwrap())).into_iter().map(|c| c.id).collect::<Vec<_>>();
    k.invoke_zeigen();
    assert_eq!(w.get_screen(), "kategorien");
    b.bild("59_kategorien");
    let alt = ids();
    k.invoke_schieben(1, 1);
    assert_eq!((ids()[1].clone(), ids()[2].clone()), (alt[2].clone(), alt[1].clone()));
    k.invoke_schieben(0, -1);
    assert_eq!(ids()[0], alt[0]);
    k.invoke_blenden(3);
    assert!(k.get_liste().row_data(3).unwrap().verborgen);
    k.invoke_neu();
    k.set_name("Reise".into());
    b.bild("59a_kategorie_neu");
    k.invoke_speichern();
    let i = k.get_liste().iter().position(|c| c.name == "Reise").expect("Kategorie fehlt") as i32;
    assert_eq!(st(|s| ablauf::categories(s.vault.as_ref().unwrap()))[i as usize].tag, "Reise", "ohne Tag gilt der Name");
    // Vorgegebener Name bleibt ohne Änderung übersetzbar
    k.invoke_bearbeiten(0);
    assert!(k.get_vorgegeben());
    k.invoke_speichern();
    assert!(st(|s| ablauf::categories(s.vault.as_ref().unwrap()))[0].name.is_empty());
    k.invoke_loeschen(i);
    assert_eq!(ids().len(), alt.len());
    k.invoke_bearbeiten(0);
    assert!(w.invoke_back() && w.get_screen() == "kategorien" && k.get_offen() == -1, "Zurück schließt zuerst das Formular");
    assert!(w.invoke_back());
    assert_eq!(w.get_screen(), "settings");
    st(|s| { let v = s.vault.as_mut().unwrap(); v.set_meta_text(ablauf::KEY_CATS, vorher); v.save().unwrap(); });

    // Ordnerbild
    let ordner = st(|s| { let v = s.vault.as_mut().unwrap(); let u = v.create_folder("Bildordner", "", "", None).unwrap(); v.save().unwrap(); u });
    w.set_screen("list".into());
    reload_list();
    st(|s| s.cur_folder = ordner.clone());
    w.invoke_folder_edit(-1);
    assert_eq!(w.get_screen(), "folder");
    w.invoke_fe_bild();
    edit::image_picked(muster_foto(), "Ordner.png".into());
    b.bild("59b_ordnerbild");
    w.invoke_fe_save();
    b.warten();
    let f = st(|s| s.vault.as_ref().unwrap().folders()).into_iter().find(|f| f.uuid == ordner).unwrap();
    assert!(f.icon_png.is_some(), "Ordnerbild nicht gespeichert");
    st(|s| { let v = s.vault.as_mut().unwrap(); v.delete_folder(&ordner).unwrap(); v.save().unwrap(); s.cur_folder = String::new(); });
    w.set_screen("list".into());
    reload_list();

    // Gerätename
    w.invoke_open_sync();
    w.invoke_sync_rename("  Erikas Handy ".into());
    assert_eq!((sync_android::device_name().as_str(), w.get_sync_me().as_str()), ("Erikas Handy", "Erikas Handy"));
    b.bild("59c_geraetename");
    assert!(w.invoke_back());
}

/// Gästekarte drucken und Kartentyp aus der Detailansicht öffnen (am PC ohne Druckdienst: Datei).
fn druck_szenen(b: &Buehne) {
    let w = fenster();
    let uuid = st(|s| { let v = s.vault.as_mut().unwrap(); let u = eintrag(v, "wifi", "Gast-Probe", "", &[("SSID", "Gastnetz <1>"), ("Password", "Gast & Kennwort"), ("WiFi Security", "wpa2")]); v.save().unwrap(); u });
    reload_list();
    open_uuid(&uuid);
    assert!(w.get_d_can_guest());
    b.bild_lang("61_gaestekarte_detail", 1500.0);
    w.invoke_d_guest_card();
    let html = String::from_utf8(crate::anhang::ausgabe().expect("keine Gästekarte")).unwrap();
    assert!(html.contains("Gastnetz &lt;1&gt;") && html.contains("Gast &amp; Kennwort") && html.contains("<path") && html.contains("</html>"));
    std::fs::write(b.bilder.join("61a_gaestekarte.html"), &html).unwrap();
    crate::tresore::gewaehlt("anhang".into(), None, String::new());
    w.invoke_d_open_type();
    assert_eq!(w.get_screen(), "type");
    assert!(w.invoke_back());
    assert_eq!(w.get_screen(), "detail", "Zurück führt nicht zum Eintrag");
    w.invoke_d_open_type();
    w.global::<Typen>().invoke_speichern();
    assert_eq!(w.get_screen(), "detail");
    w.invoke_d_close();
    st(|s| { let v = s.vault.as_mut().unwrap(); v.delete_permanently(&uuid).unwrap(); v.delete_type("wifi").unwrap(); });
    reload_list();
    b.warten();
}

/// Schlüsseldatei anlegen, verwenden, entfernen; Notfallblatt.
fn schluessel_szenen(b: &Buehne) {
    let w = fenster();
    let pfad = st(|s| s.vault.as_ref().unwrap().path.clone());
    let ablage = std::env::temp_dir().join(format!("cardfold-schluessel-{}", std::process::id()));
    std::fs::create_dir_all(&ablage).unwrap();
    let verlangt = || st(|s| s.vault.as_ref().unwrap().has_keyfile());
    let ziel = |n: &str| format!("datei:{}", ablage.join(n).display());
    // Abgebrochen oder nicht gespeichert: Tresor bleibt ohne Schlüsseldatei
    w.invoke_st_keyfile();
    b.bild("60_schluesseldatei_menue");
    w.invoke_pick_chosen(0);
    crate::tresore::gewaehlt("anhang".into(), None, String::new());
    b.warten();
    assert!(!verlangt());
    w.invoke_st_keyfile();
    w.invoke_pick_chosen(0);
    crate::tresore::gewaehlt("anhang".into(), Some(format!("datei:{}", ablage.join("gibt es nicht").join("x.keyx").display())), "x.keyx".into());
    b.warten();
    assert!(!verlangt() && !crate::schluessel::hinterlegt(&pfad), "Schlüsseldatei verlangt, obwohl sie nicht gesichert ist");
    // Gesichert
    w.invoke_st_keyfile();
    w.invoke_pick_chosen(0);
    crate::tresore::gewaehlt("anhang".into(), Some(ziel("Probe.keyx")), "Probe.keyx".into());
    b.warten();
    assert!(verlangt() && w.get_st_keyfile_on() && w.get_unlock_keyfile());
    let datei = std::fs::read(ablage.join("Probe.keyx")).unwrap();
    assert!(crate::schluessel::oeffnen(&pfad, PW).is_ok(), "Tresor öffnet nicht mit hinterlegter Datei");
    assert!(vault::Vault::open_with(&pfad, PW, None).is_err(), "Passwort allein genügt noch");
    assert!(vault::Vault::open_with(&pfad, PW, Some(datei.clone())).is_ok(), "gesicherte Datei passt nicht");
    // Sperrbildschirm: Datei abwählen und wieder wählen
    w.invoke_unlock_keyfile_remove();
    assert!(!w.get_unlock_keyfile() && crate::schluessel::oeffnen(&pfad, PW).is_err());
    w.invoke_unlock_keyfile_choose();
    let kopie = ablage.join("0-Probe.keyx");
    std::fs::write(&kopie, &datei).unwrap();
    crate::daten::gewaehlt(vec![kopie]);
    assert!(w.get_unlock_keyfile() && crate::schluessel::oeffnen(&pfad, PW).is_ok());
    w.set_screen("unlock".into());
    b.bild("60a_entsperren_schluesseldatei");
    w.set_screen("settings".into());
    b.bild_lang("60b_einstellungen", 5200.0);
    // Entfernen nach Rückfrage
    w.invoke_st_keyfile();
    w.invoke_pick_chosen(2);
    assert!(w.get_confirm_open() && verlangt());
    w.invoke_confirm_result(true);
    b.warten();
    assert!(!verlangt() && !w.get_st_keyfile_on() && !crate::schluessel::hinterlegt(&pfad));
    assert!(vault::Vault::open_with(&pfad, PW, None).is_ok());

    // Auf einem anderen Gerät abgeschafft: Die hier noch hinterlegte Datei stört nicht und verschwindet
    w.invoke_unlock_keyfile_choose();
    let kopie = ablage.join("1-Probe.keyx");
    std::fs::write(&kopie, &datei).unwrap();
    crate::daten::gewaehlt(vec![kopie]);
    assert!(crate::schluessel::hinterlegt(&pfad) && crate::schluessel::oeffnen(&pfad, "falsch").is_err() && crate::schluessel::hinterlegt(&pfad));
    assert!(crate::schluessel::oeffnen(&pfad, PW).is_ok() && !crate::schluessel::hinterlegt(&pfad));

    // Notfallblatt: vollständig, ohne Hauptpasswort
    w.invoke_st_emergency();
    let html = String::from_utf8(crate::anhang::ausgabe().expect("kein Notfallblatt")).unwrap();
    assert!(html.contains("Probe") && html.contains("</html>") && !html.contains(PW), "Notfallblatt unvollständig");
    crate::tresore::gewaehlt("anhang".into(), Some(ziel("Notfallblatt.html")), "Notfallblatt.html".into());
    b.warten();
    std::fs::copy(ablage.join("Notfallblatt.html"), b.bilder.join("60c_notfallblatt.html")).unwrap();
    let _ = std::fs::remove_dir_all(&ablage);
    w.set_screen("list".into());
}

/// KeePass-Umsteiger: Feldverweise und Platzhalter aufgelöst (Anzeige, Kopieren, Autofill), Passkey als Zeile,
/// Rohtext im Editor und in der Datei; Generator mit Wörtern.
fn keepass_szenen(b: &Buehne) {
    let w = fenster();
    let (haupt, zweit, shop) = st(|s| {
        let v = s.vault.as_mut().unwrap();
        let haupt = eintrag(v, "login", "Sparkasse Online", "", &[("UserName", "erika.musterfrau"), ("Password", "Muster-Kennwort-1"), ("URL", "https://bank.example")]);
        let hex = verweise::uuid_hex(&v.entries().0.into_iter().find(|e| e.uuid == haupt).unwrap());
        let zweit = eintrag(v, "login", "Sparkasse Zweitzugang", "", &[("UserName", &format!("{{REF:U@I:{hex}}}")), ("Password", "{REF:P@T:Sparkasse Online}"),
            ("URL", "{REF:A@T:Sparkasse Online}"), ("Notes", "Angemeldet als {USERNAME}")]);
        let shop = eintrag(v, "login", "Beispiel-Shop", "", &[("UserName", "erika"), ("KPEX_PASSKEY_RELYING_PARTY", "shop.example"), ("KPEX_PASSKEY_USERNAME", "erika"),
            ("KPEX_PASSKEY_PRIVATE_KEY_PEM", "-----BEGIN PRIVATE KEY-----MUSTERSCHLUESSEL-----END PRIVATE KEY-----")]);
        v.save().unwrap();
        (haupt, zweit, shop)
    });
    reload_list();
    b.warten();
    // Liste: Untertitel aus dem Verweis
    let i = zeile_von("Sparkasse Zweitzugang");
    assert_eq!(w.get_items().row_data(i).unwrap().sub, "erika.musterfrau", "Untertitel nicht aufgelöst");
    open_uuid(&zweit);
    let zeilen = st(|s| s.detail.as_ref().unwrap().rows.clone());
    let z = |k: &str| zeilen.iter().find(|r| r.key == k).unwrap_or_else(|| panic!("Zeile {k} fehlt"));
    assert_eq!(z("UserName").value, "erika.musterfrau");
    assert_eq!(z("Password").copy, "Muster-Kennwort-1", "Kopieren liefert nicht den aufgelösten Wert");
    assert_eq!(z("URL").value, "https://bank.example");
    assert!(z("UserName").label.ends_with(&tr("refShort")), "Marke „Verweis“ fehlt: {}", z("UserName").label);
    assert_eq!(w.get_d_notes(), "Angemeldet als erika.musterfrau");
    assert!(w.get_d_notes_ref(), "Marke an der Notiz fehlt");
    b.bild("54_verweis_details");
    w.invoke_d_edit();
    b.warten();
    assert_eq!(ed_wert("Password"), "{REF:P@T:Sparkasse Online}", "Editor zeigt nicht den Rohtext");
    assert!(!w.get_ed_fields().row_data(ed_zeile("UserName") as usize).unwrap().hint.is_empty(), "Hinweis zum Verweis fehlt im Editor");
    b.bild_lang("55_verweis_bearbeiten", 1800.0);
    verwerfen(b);
    // Gespeichert bleibt der Rohtext
    let roh = st(|s| s.vault.as_mut().unwrap().entries().0.into_iter().find(|e| e.uuid == zweit).unwrap());
    assert_eq!(roh.get("Password"), Some("{REF:P@T:Sparkasse Online}"));
    w.invoke_d_close();
    // Autofill: aufgelöste Werte
    let dir = st(|s| s.vault.as_ref().unwrap().path.parent().unwrap().to_path_buf());
    let j = find_logins(&dir, PW, "", "bank.example");
    assert!(j.contains("Muster-Kennwort-1") && !j.contains("{REF:"), "Autofill bekommt Rohtext: {j}");

    // Weitere Adressen: leere Zeile bleibt beim Leeren stehen, leere werden nicht gespeichert; Details und Autofill kennen sie.
    open_uuid(&haupt);
    w.invoke_d_edit();
    assert!(w.get_ed_can_address());
    w.invoke_ed_address_add();
    assert!(!w.get_ed_can_address(), "zweite leere Adresszeile möglich");
    w.invoke_ed_field_edited(ed_zeile("KP2A_URL"), "https://konto.example.net".into());
    w.invoke_ed_field_edited(ed_zeile("KP2A_URL"), "".into());
    w.invoke_ed_field_edited(ed_zeile("KP2A_URL"), "https://konto.example.net/start".into());
    w.invoke_ed_address_add();
    assert_eq!(w.get_ed_fields().row_data(ed_zeile("KP2A_URL_1") as usize).unwrap().label, tr("fieldUrlMore"));
    b.bild_lang("55a_weitere_adresse", 1800.0);
    w.invoke_ed_save();
    b.warten();
    let e = st(|s| s.vault.as_mut().unwrap().entries().0.into_iter().find(|e| e.uuid == haupt).unwrap());
    assert_eq!((e.get("KP2A_URL"), e.values.contains_key("KP2A_URL_1")), (Some("https://konto.example.net/start"), false));
    assert!(w.get_d_lines().iter().any(|l| l.label == tr("fieldUrlMore") && l.value == "https://konto.example.net/start" && l.open), "weitere Adresse fehlt in den Details");
    w.invoke_d_close();
    let j: Vec<serde_json::Value> = serde_json::from_str(&find_logins(&dir, PW, "", "konto.example.net")).unwrap();
    assert_eq!(j[0]["uuid"].as_str(), Some(haupt.as_str()));
    assert_eq!((j[0]["title"].as_str(), j[0]["match"].as_bool(), j[1]["match"].as_bool()), (Some("Sparkasse Online"), Some(true), Some(false)));

    // Passkey: lesbare Zeile, keine Rohfelder, kein Schlüssel
    open_uuid(&shop);
    let zeilen = st(|s| s.detail.as_ref().unwrap().rows.clone());
    assert!(zeilen.iter().any(|r| r.key == "Passkey" && r.value.contains("shop.example") && r.value.contains("erika")), "Passkey-Zeile fehlt");
    assert!(!zeilen.iter().any(|r| r.key.starts_with("KPEX_") || r.copy.contains("PRIVATE")), "Passkey-Rohfelder sichtbar");
    b.bild("56_passkey_details");
    w.invoke_d_edit();
    b.warten();
    assert!(!w.get_ed_fields().iter().any(|f| f.key.starts_with("KPEX_")), "Passkey-Felder im Editor");
    // Generator: Wörter statt Zeichen
    w.invoke_ed_field_generate(ed_zeile("Password"));
    w.set_gen_words(true);
    w.invoke_gen_refresh();
    b.warten();
    let pw = w.get_gen_value().to_string();
    assert_eq!(pw.split('-').count(), 5, "{pw}");
    assert!(w.get_gen_strength().contains("bit"), "{}", w.get_gen_strength());
    b.bild("57_generator_woerter");
    w.set_gen_capitalize(true);
    w.set_gen_digit(true);
    w.set_gen_word_count(6.0);
    w.invoke_gen_refresh();
    let pw = w.get_gen_value().to_string();
    assert_eq!(pw.split('-').count(), 6, "{pw}");
    assert!(pw.chars().next().unwrap().is_uppercase() && pw.chars().last().unwrap().is_ascii_digit(), "{pw}");
    b.bild("58_generator_woerter_optionen");
    w.invoke_gen_apply();
    assert_eq!(ed_wert("Password"), pw);
    w.invoke_ed_save();
    b.warten();
    // Passkey-Schlüssel nach dem Speichern unverändert
    let e = st(|s| s.vault.as_mut().unwrap().entries().0.into_iter().find(|e| e.uuid == shop).unwrap());
    assert_eq!(e.get("KPEX_PASSKEY_PRIVATE_KEY_PEM"), Some("-----BEGIN PRIVATE KEY-----MUSTERSCHLUESSEL-----END PRIVATE KEY-----"));
    w.invoke_d_close();
}

/// Sicherheitsübersicht: Kacheln, Filter, Sprung zum Eintrag und zurück (nur Musterdaten).
fn sicherheit(b: &Buehne, w: &AppWindow) {
    use slint::Model;
    let tag = |y: i32, m: u32, d: u32| chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(12, 0, 0).unwrap();
    st(|s| {
        let v = s.vault.as_mut().unwrap();
        eintrag(v, "login", "Muster-Shop A", "", &[("UserName", "erika"), ("Password", "k8#Lm2pQ-vX7!rT9"), ("URL", "https://a.example.com")]);
        eintrag(v, "login", "Muster-Shop B", "", &[("UserName", "erika"), ("Password", "k8#Lm2pQ-vX7!rT9"), ("URL", "https://b.example.com")]);
        let alt = eintrag(v, "login", "Muster-Altkonto", "", &[("UserName", "erika"), ("Password", "Zq7&uLp3^Vn8*Ks1"), ("URL", "https://alt.example.net")]);
        let ab = eintrag(v, "login", "Muster-Abgelaufen", "", &[("UserName", "erika"), ("Password", "tKw9-mZp4-Ld7x-QrA2"), ("URL", "https://ab.example.net")]);
        v.test_zeiten(&alt, None, Some(tag(2020, 1, 15)));
        v.test_zeiten(&ab, Some(tag(2026, 1, 1)), None);
    });
    w.set_l_menu(true);
    b.bild("64_menue_sicherheit");
    w.set_l_menu(false);
    w.invoke_open_sicherheit();
    assert_eq!(w.get_screen(), "sicherheit");
    let n: Vec<i32> = w.get_si_kacheln().iter().map(|k| k.n).collect();
    assert!(n[0] >= 1 && n[1] >= 2 && n[2] >= 1 && n[3] >= 1, "Kacheln: {n:?}");
    let alles: String = w.get_si_zeilen().iter().map(|z| format!("{} {} {}", z.title, z.sub, z.info)).collect();
    assert!(!alles.contains("test1234") && !alles.contains("k8#Lm2pQ"), "Passwort in der Übersicht");
    b.bild_lang("65_sicherheit", 1500.0);
    w.invoke_si_waehlen(1);
    b.warten();
    assert!(w.get_si_zeilen().iter().all(|z| z.art == 1) && w.get_si_zeilen().row_count() >= 2, "Filter „mehrfach“");
    b.bild("66_sicherheit_mehrfach");
    w.invoke_si_oeffnen(0);
    b.warten();
    assert_eq!(w.get_screen(), "detail");
    w.invoke_d_close();
    b.warten();
    assert_eq!(w.get_screen(), "sicherheit", "Schließen führt nicht zur Übersicht zurück");
    // Zurück-Taste: zur Liste
    w.invoke_back();
    assert_eq!(w.get_screen(), "list");
    // Nach dem ganzen Durchgang liegen nur die gezeigten Logos ausgepackt da
    let logos = with_st(|s| s.data_dir.join("logos")).unwrap();
    let (da, alle) = (std::fs::read_dir(&logos).unwrap().count(), logolager::logo_namen(&logos).len());
    println!("Logos ausgepackt: {da} von {alle}");
    assert!(da > 0 && da < alle / 2, "{da} von {alle} Logos ausgepackt");
}

/// Erster Eintrag einer Auswahl („keine Angabe“) wie im Editor.
fn edit_keine() -> String { i18n::tr("none", sprache::aktuell()) }
