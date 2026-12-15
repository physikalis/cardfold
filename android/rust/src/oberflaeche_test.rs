//! Bedient die Handy-Oberfläche (ui/android.slint) unsichtbar im Speicher am PC: kein Gerät, kein Emulator,
//! kein Fenster. Handyformat 412 × 900 logische Pixel (Maßstab 2), Bilder als PNG. Nur Musterdaten
//! (ERIKA MUSTERFRAU, offizielle Testkartennummern), Testpasswort „Test-Passwort 123!“.
//!
//! Bash: `CARDFOLD_PROBE=<leerer Ordner> cargo test --lib -j 2 -- --ignored oberflaeche`

use super::*;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{EventLoopProxy, Platform, WindowAdapter, WindowEvent};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const BREIT: f32 = 412.0;
const HOCH: f32 = 900.0;
const MASS: f32 = 2.0;
const PW: &str = "Test-Passwort 123!";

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

struct Buehne { fenster: Rc<MinimalSoftwareWindow>, post: Auftraege, bilder: PathBuf, hoch: std::cell::Cell<f32> }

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
        self.fenster.set_size(slint::PhysicalSize::new((BREIT * MASS) as u32, (hoch * MASS) as u32));
        self.warten();
    }

    fn zeichnen(&self) -> (u32, u32, Vec<slint::Rgb8Pixel>) {
        let (b, h) = ((BREIT * MASS) as u32, (self.hoch.get() * MASS) as u32);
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

/// Tresor mit Musterdaten: Bankkarten, Ausweise, WLAN, Bezahldienst, Kundenkarte, Zugang.
fn musterdaten(pfad: &Path) -> HashMap<&'static str, String> {
    let mut v = vault::Vault::create(pfad, PW, "Probe").unwrap();
    let banken = v.create_folder("Banken", "", "sym:account_balance_outlined", None).unwrap();
    let reisen = v.create_folder("Reisen", "", "sym:flight", None).unwrap();
    let archiv = v.create_folder("Archiv", "", "sym:inventory_2_outlined", None).unwrap();
    let mut u = HashMap::new();
    u.insert("visa", eintrag(&mut v, "credit_card", "Musterbank Visa", &banken, &[("Issuer", "Musterbank"), ("Card Number", "4000056655665556"),
        ("Cardholder", "ERIKA MUSTERFRAU"), ("Expiry", &monat(40)), ("Network", "visa"), ("Card Kind", "debit"), ("CVV", "123"), ("PIN", "1234"),
        ("URL", "https://www.example.com"), ("Block Hotline Domestic", "116 116")]));
    u.insert("master", eintrag(&mut v, "credit_card", "Kreditkarte Mastercard", &banken, &[("Card Number", "5555555555554444"),
        ("Cardholder", "ERIKA MUSTERFRAU"), ("Expiry", "12/29"), ("Network", "mastercard"), ("Card Kind", "credit")]));
    u.insert("pass", eintrag(&mut v, "passport", "Reisepass Erika", &reisen, &[("Issuing State", "D"), ("Document Number", "C01X00T47"),
        ("Surname", "Mustermann"), ("Given Names", "Erika"), ("Date of Birth", "12.08.1983"), ("Sex", "F"), ("Nationality", "DEUTSCH"),
        ("Place of Birth", "Berlin"), ("Issue Date", "01.03.2017"), ("Expiry Date", &tag(120)), ("Issuing Authority", "Stadt Köln")]));
    u.insert("visum", eintrag(&mut v, "visa", "Visum Peru", &reisen, &[("Issuing State", "PER"), ("Visa Type", "Tourismus"),
        ("Passport Number", "C01X00T47"), ("Expiry Date", &tag(300))]));
    u.insert("ausweis", eintrag(&mut v, "identity_card", "Personalausweis", "", &[("Document Type", "id_card"), ("Issuing State", "D"),
        ("Document Number", "T22000129"), ("Surname", "Mustermann"), ("Given Names", "Erika"), ("Date of Birth", "12.08.1983"),
        ("Nationality", "DEUTSCH"), ("Expiry Date", "01.08.2031"), ("CAN", "123456")]));
    u.insert("fuehrerschein", eintrag(&mut v, "identity_card", "Führerschein", "", &[("Document Type", "driving_licence"), ("Issuing State", "D"),
        ("Document Number", "B072RRE2I55"), ("Surname", "Mustermann"), ("Given Names", "Erika"), ("Date of Birth", "12.08.1983"),
        ("Expiry Date", "19.01.2033"), ("License Classes", "AM, B, L")]));
    u.insert("wlan", eintrag(&mut v, "wifi", "Hotel Muster", &reisen, &[("SSID", "Musternetz-5G"), ("Password", "Test-Kennwort 123"),
        ("WiFi Security", "wpa2"), ("Valid Until", &tag(-10))]));
    u.insert("yape", eintrag(&mut v, "payment_service", "Yape", "", &[("Provider", "yape"), ("Phone", "987 654 321"), ("Account Holder", "Erika Musterfrau")]));
    u.insert("kunde", eintrag(&mut v, "membership", "Bonuskarte", "", &[("Issuer", "Muster-Markt"), ("Member Number", "123456789"),
        ("Barcode Value", "4006381333931"), ("Barcode Format", "ean13")]));
    u.insert("allzweck", eintrag(&mut v, "general_card", "Bibliotheksausweis", "", &[("Barcode Value", "MUSTER-0815"), ("Barcode Format", "code128")]));
    u.insert("zugang", eintrag(&mut v, "login", "Muster-Webmail", "", &[("UserName", "erika@example.com"), ("Password", "test1234"),
        ("URL", "https://mail.example.com"), ("Notes", "Nur Musterdaten.")]));
    u.insert("alt", eintrag(&mut v, "credit_card", "Alte Karte", &archiv, &[("Card Number", "4242424242424242"), ("Expiry", "01/24"), ("Network", "visa")]));
    // Favorit
    let mut e = v.entries().0.into_iter().find(|e| e.uuid == u["zugang"]).unwrap();
    e.favorite = true;
    v.upsert(&e).unwrap();
    ablauf::set_folder_archive(&mut v, &archiv, true);
    v.save().unwrap();
    u
}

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

#[test]
#[ignore]
fn oberflaeche_handy() {
    let ordner = PathBuf::from(std::env::var_os("CARDFOLD_PROBE").expect("CARDFOLD_PROBE: leerer Ordner"));
    let lauf = ordner.join(format!("lauf-{}", std::process::id()));
    let daten = lauf.join("daten");
    std::fs::create_dir_all(&daten).unwrap();
    // Banklogos wie auf dem Handy (ausgepackt aus der Bibliothek)
    unpack_logos(&daten);
    let u = musterdaten(&daten.join("Probe.kdbx"));

    let fenster_ = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    let post: Auftraege = Arc::default();
    slint::platform::set_platform(Box::new(Plattform { fenster: fenster_.clone(), post: post.clone(), start: Instant::now() })).expect("Plattform");
    let b = Buehne { fenster: fenster_, post, bilder: lauf.clone(), hoch: std::cell::Cell::new(HOCH) };
    let w = AppWindow::new().unwrap();
    b.fenster.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: MASS });
    w.show().unwrap();
    b.groesse(HOCH);
    start(&w, daten.clone());
    // Statusleiste und Gestenleiste wie auf dem Handy
    w.set_top_inset(28.0);
    w.set_bottom_inset(16.0);
    b.bild("01_entsperren");

    // Entsperren
    w.invoke_unlock(PW.into());
    for _ in 0..200 { if w.get_screen() == "list" { break; } b.warten(); }
    assert_eq!(w.get_screen(), "list", "nicht entsperrt: {}", w.get_status());
    w.set_info("".into());
    b.bild("02_startseite");
    let chips: Vec<String> = w.get_cats().iter().map(|c| c.name.to_string()).collect();
    assert!(chips.iter().any(|c| c.starts_with("Läuft ab")), "Kategorie „Läuft ab“ fehlt: {chips:?}");
    // Ordner „Reisen“ trägt die rote Marke (abgelaufenes Hotel-WLAN), „Archiv“ keine
    let reisen = w.get_items().iter().find(|i| i.title == "Reisen").unwrap();
    assert_eq!(reisen.warn, 2, "Reisen ohne rote Marke");
    let archiv = w.get_items().iter().find(|i| i.title == "Archiv").unwrap();
    assert_eq!(archiv.warn, 0, "Archivordner meldet Ablauf");

    // Kategorien
    let k = w.get_cats().iter().position(|c| c.name.starts_with("Läuft ab")).unwrap();
    w.invoke_cat_pick(k as i32);
    b.bild("03_laeuft_ab");
    let k = w.get_cats().iter().position(|c| c.name == "Ausweise").unwrap();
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
    w.invoke_d_card_tap();
    b.bild("07_vollbild");
    assert!(w.get_zoom_open());
    w.invoke_zoom_flip();
    b.bild("07b_vollbild_rueck");
    w.invoke_zoom_close();
    w.invoke_d_flip();
    b.bild("08_rueckseite");
    assert!(w.invoke_back());
    assert!(w.invoke_back(), "Zurück aus dem Ordner");
    assert_eq!(w.get_l_folder(), "");

    // Pass: Umschlag in der Liste, Datenseite im Detail, MRZ, 6-Monats-Hinweis, Visum
    open_uuid(&u["pass"]);
    assert!(w.get_d_mrz_show(), "MRZ fehlt");
    assert!(w.get_d_banner().contains("6 Monate"), "Pass ohne 6-Monats-Hinweis: {}", w.get_d_banner());
    assert!(w.get_d_lines().iter().any(|l| l.kind == "entry" && l.label.contains("Visum")), "Visum fehlt beim Pass");
    b.bild("09_pass");
    b.bild_lang("09b_pass_ganz", 1900.0);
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
    w.invoke_qr_close();

    open_uuid(&u["yape"]);
    assert!(w.get_d_has_app(), "Yape ohne „App öffnen“");
    b.bild("15_yape");
    open_uuid(&u["kunde"]);
    w.invoke_d_flip();
    b.bild("16_kundenkarte_rueck");
    open_uuid(&u["allzweck"]);
    b.bild("17_allzweck");
    open_uuid(&u["zugang"]);
    b.bild("18_zugang");
    w.invoke_d_close();

    // Bearbeiten: neue Bankkarte, Nummer → Vorbelegung, Marken, Bankliste
    w.invoke_new_entry();
    let n = w.get_nt_types().iter().position(|t| t.name.contains("Kredit") || t.name.contains("Bankkarte")).unwrap();
    w.invoke_nt_pick(n as i32);
    assert_eq!(w.get_screen(), "editor");
    b.bild("19_neue_karte");
    w.invoke_ed_field_edited(ed_zeile("Card Number"), "4000056655665556".into());
    b.warten();
    assert_eq!(ed_wert("Network"), "visa");
    b.bild_lang("20_neue_karte_nummer", 2600.0);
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
    b.bild_lang("22_pass_bearbeiten", 2400.0);
    verwerfen(&b);
    w.invoke_d_close();

    // Bezahldienst: Anbieterauswahl, Felder je Anbieter
    w.invoke_new_entry();
    let n = w.get_nt_types().iter().position(|t| t.name.contains("Bezahl")).unwrap();
    w.invoke_nt_pick(n as i32);
    w.invoke_ed_field_choose(ed_zeile("Provider"));
    assert!(w.get_pick_open(), "Anbieterauswahl öffnet nicht");
    b.bild("23_anbieter");
    let p = w.get_pick_items().iter().position(|p| p.title == "Pix").expect("Pix fehlt");
    w.invoke_pick_chosen(p as i32);
    b.warten();
    assert!(w.get_ed_fields().iter().any(|f| f.key == "Pix Key"), "Pix ohne Pix-Schlüssel");
    b.bild_lang("24_pix_felder", 1600.0);
    verwerfen(&b);

    // Ordner bearbeiten (Archiv-Schalter) und Einstellungen
    st(|s| { s.cur_folder.clear(); s.cat = ablauf::ALL.into(); s.apply_filter(""); });
    w.invoke_open_entry(zeile_von("Archiv") as i32);
    w.invoke_folder_edit(-1);
    assert!(w.get_fe_archive(), "Archivordner nicht als Archiv markiert");
    b.bild("25_ordner_archiv");
    w.set_screen("list".into());
    w.invoke_open_settings();
    b.bild_lang("26_einstellungen", 2600.0);
    w.invoke_st_changed("warn0".into(), 0);
    assert_eq!(st(|s| s.cfg.warn_days[0]), ablauf::WARN_DAYS[0]);
    let faellig = std::fs::read_to_string(daten.join("faellig.json")).unwrap();
    assert!(faellig.contains("\"ab\""), "Fälligkeitsliste leer: {faellig}");
    assert!(!faellig.contains("Musterbank"), "Namen ohne Erlaubnis in der Fälligkeitsliste");
    println!("Bilder: {}", lauf.display());
}
