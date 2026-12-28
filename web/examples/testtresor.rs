//! Testtresor für den Leser mit erfundenen Musterdaten (ERIKA MUSTERFRAU, Testkartennummer 4000056655665556):
//! je eine Karte jeder Sonderart, Ablaufmarken in allen Stufen, Archiv, Favoriten, Visa zum Pass (Tabelle, Foto der
//! Visumseite), Foto der Datenseite, Führerschein der USA, Konto-Karte mit GiroCode zur Bankkarte.
//! Aufruf (nativ, nicht wasm):
//!   cargo run --target x86_64-pc-windows-msvc --example testtresor -- <ziel.kdbx>
//! Hauptpasswort: „Test-Passwort 123!“.

#[path = "../../src/design.rs"] #[allow(dead_code)] mod design;
#[path = "../../src/templates.rs"] #[allow(dead_code)] mod templates;
#[path = "../../src/types.rs"] #[allow(dead_code)] mod types;
#[path = "../../src/i18n.rs"] #[allow(dead_code)] mod i18n;
#[path = "../../src/vault.rs"] #[allow(dead_code)] mod vault;
#[path = "../src/sync_stub.rs"] #[allow(dead_code)] mod sync;

use vault::Vault;
use chrono::Datelike;

/// Kleines Passbild als PNG (Silhouette), ohne Bildbibliothek: unkomprimierte Deflate-Blöcke.
fn passbild() -> Vec<u8> {
    let (w, h) = (90u32, 120u32);
    let mut raw = vec![];
    for y in 0..h {
        raw.push(0u8);
        for x in 0..w {
            let (fx, fy) = (x as f64 - 45.0, y as f64);
            let kopf = (fx / 22.0).powi(2) + ((fy - 48.0) / 28.0).powi(2) < 1.0;
            let schultern = fy > 82.0 && (fx / 44.0).powi(2) + ((fy - 128.0) / 44.0).powi(2) < 1.0;
            let c: [u8; 3] = if kopf || schultern { [96, 110, 120] } else { [214, 226, 232] };
            raw.extend_from_slice(&c);
        }
    }
    fn crc(d: &[u8]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for b in d { c ^= *b as u32; for _ in 0..8 { c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 }; } }
        !c
    }
    fn adler(d: &[u8]) -> u32 {
        let (mut a, mut b) = (1u32, 0u32);
        for x in d { a = (a + *x as u32) % 65521; b = (b + a) % 65521; }
        (b << 16) | a
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (i, blk) in blocks.iter().enumerate() {
        z.push(if i + 1 == blocks.len() { 1 } else { 0 });
        let n = blk.len() as u16;
        z.extend_from_slice(&n.to_le_bytes());
        z.extend_from_slice(&(!n).to_le_bytes());
        z.extend_from_slice(blk);
    }
    z.extend_from_slice(&adler(&raw).to_be_bytes());
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut chunk = |kind: &[u8], data: &[u8]| {
        png.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut c = kind.to_vec();
        c.extend_from_slice(data);
        png.extend_from_slice(&c);
        png.extend_from_slice(&crc(&c).to_be_bytes());
    };
    let mut ihdr = vec![];
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    png
}

fn main() {
    let ziel = std::env::args().nth(1).expect("Aufruf: testtresor <ziel.kdbx>");
    let p = std::path::Path::new(&ziel);
    let _ = std::fs::remove_file(p);
    let mut v = Vault::create(p, "Test-Passwort 123!", "Mustertresor").expect("Anlegen");
    let heute = chrono::Local::now().date_naive();
    let tag = |d: i64| (heute + chrono::Duration::days(d)).format("%d.%m.%Y").to_string();
    let mmjj = |d: i64| { let x = heute + chrono::Duration::days(d); format!("{:02}/{:02}", x.month(), x.year() % 100) };

    let bank = v.create_folder("Bank", "", "sym:account_balance", None).unwrap();
    let ausweise = v.create_folder("Ausweise", "", "sym:badge", None).unwrap();
    let zuhause = v.create_folder("Zuhause", "", "sym:home", None).unwrap();
    let archiv = v.create_folder("Archiv", "", "sym:inventory_2_outlined", None).unwrap();
    let karten = v.create_folder("Kundenkarten", "", "sym:loyalty", None).unwrap();

    let neu = |v: &mut Vault, typ: &str, titel: &str, ordner: &str, fav: bool, werte: &[(&str, &str)]| -> String {
        let mut e = v.new_entry(typ);
        e.title = titel.into();
        e.folder = ordner.into();
        e.favorite = fav;
        for (k, x) in werte { e.set(k, x); }
        v.upsert(&e).expect("Eintrag");
        e.uuid
    };
    // Bankkarten: eine läuft bald ab (gelb), eine ist abgelaufen (rot), eine liegt im Archiv (keine Marke)
    neu(&mut v, "credit_card", "Musterbank Visa", &bank, true, &[("Issuer", "Musterbank"), ("Product", "Visa Classic"), ("Network", "visa"),
        ("Card Number", "4000056655665556"), ("Cardholder", "ERIKA MUSTERFRAU"), ("Expiry", &mmjj(35)), ("CVV", "123"), ("PIN", "1234"),
        ("IBAN", "DE02120300000000202051"), ("BIC", "BYLADEM1001"), ("URL", "https://bank.example.org"), ("UserName", "erika.musterfrau"),
        ("Password", "Bank-Test-1!"), ("Notes", "Testkarte mit erfundenen Daten.\nZweite Zeile der Notiz.")]);
    neu(&mut v, "credit_card", "Alte Debitkarte", &bank, false, &[("Issuer", "Musterbank"), ("Network", "mastercard"),
        ("Card Number", "5555555555554444"), ("Cardholder", "ERIKA MUSTERFRAU"), ("Expiry", &mmjj(-40)), ("CVV", "456")]);
    neu(&mut v, "credit_card", "Abgelaufene Karte im Archiv", &archiv, false, &[("Issuer", "Musterbank"), ("Network", "visa"),
        ("Card Number", "4111111111111111"), ("Cardholder", "ERIKA MUSTERFRAU"), ("Expiry", "01/20")]);
    // Ausweise: Pass (läuft in gut 5 Monaten ab → Hinweis 6 Monate), Visum, Personalausweis, Führerschein
    let pass = neu(&mut v, "passport", "Reisepass", &ausweise, true, &[("Document Type", "passport"), ("MRZ Type", "P"), ("Issuing State", "D"),
        ("Document Number", "C01X00T47"), ("Surname", "MUSTERFRAU"), ("Given Names", "ERIKA"), ("Date of Birth", "12081964"), ("Sex", "W"),
        ("Nationality", "D"), ("Place of Birth", "BERLIN"), ("Issue Date", "01.03.2017"), ("Expiry Date", &tag(160)), ("Issuing Authority", "STADT KÖLN")]);
    v.add_attachment(&pass, "foto.png", passbild()).unwrap();
    // Foto der Datenseite (hier nur die Silhouette als Platzhalter), 14.17
    v.add_attachment(&pass, "datenseite.png", passbild()).unwrap();
    let visum = neu(&mut v, "visa", "Visum USA", &ausweise, false, &[("Issuing State", "USA"), ("Visa Type", "B1/B2"), ("Passport Number", "C01X00T47"),
        ("Valid From", "01.06.2024"), ("Expiry Date", "31.05.2034"), ("Entries", "multiple"), ("Passport Page", "12")]);
    v.add_attachment(&visum, "datenseite.png", passbild()).unwrap();
    // Abgelaufenes Visum (rot in der Visa-Tabelle)
    neu(&mut v, "visa", "Visum Peru", &ausweise, false, &[("Issuing State", "PER"), ("Visa Type", "Turista"), ("Passport Number", "C01X00T47"),
        ("Issue Date", "01.02.2019"), ("Expiry Date", "31.07.2019"), ("Entries", "single"), ("Passport Page", "14")]);
    // Führerschein der USA (eigene Vorlage mit Bundesstaat, Nummern 4d usw.), 14.21/14.13
    neu(&mut v, "identity_card", "Driver License", &ausweise, false, &[("Document Type", "driving_licence"), ("Issuing State", "USA"),
        ("Issuing Region", "California"), ("Document Number", "D1234567"), ("Surname", "MUSTERFRAU"), ("Given Names", "ERIKA"),
        ("Date of Birth", "12.08.1964"), ("Issue Date", "01.03.2022"), ("Expiry Date", "12.08.2030"), ("License Classes", "C"), ("Eye Color", "BRO")]);
    // Konto-Karte mit GiroCode zur Musterbank-Karte (gleiche IBAN), 13.1/13.2
    neu(&mut v, "bank_account", "Bankkonto Musterbank", &bank, false, &[("Issuer", "Musterbank"), ("Account Holder", "ERIKA MUSTERFRAU"),
        ("IBAN", "DE02120300000000202051"), ("BIC", "BYLADEM1001")]);
    let perso = neu(&mut v, "identity_card", "Personalausweis", &ausweise, false, &[("Document Type", "id_card"), ("Issuing State", "D"),
        ("Document Number", "L01X00T47"), ("Surname", "MUSTERFRAU"), ("Given Names", "ERIKA"), ("Date of Birth", "12.08.1964"), ("Nationality", "D"),
        ("Place of Birth", "BERLIN"), ("Expiry Date", "02.08.2031"), ("CAN", "123456"), ("Address", "HEIDESTRASSE 17\n51147 KÖLN"),
        ("Height", "160 cm"), ("Eye Color", "GRAU"), ("Issue Date", "03.08.2021"), ("Issuing Authority", "STADT KÖLN"), ("eID PIN", "246810")]);
    v.add_attachment(&perso, "foto.png", passbild()).unwrap();
    neu(&mut v, "identity_card", "Führerschein", &ausweise, false, &[("Document Type", "driving_licence"), ("Issuing State", "D"),
        ("Document Number", "B072RRE2I55"), ("Surname", "MUSTERFRAU"), ("Given Names", "ERIKA"), ("Date of Birth", "12.08.1964"),
        ("Place of Birth", "BERLIN"), ("Issue Date", "19.01.2015"), ("Expiry Date", &tag(20)), ("Issuing Authority", "LANDRATSAMT MUSTERHAUSEN"),
        ("License Classes", "AM, B, L")]);
    // WLAN, Bezahldienst, Allzweckkarte, Kundenkarte mit Strichcode
    neu(&mut v, "wifi", "WLAN Zuhause", &zuhause, true, &[("SSID", "Musternetz"), ("Password", "Test-WLAN-Passwort"), ("WiFi Security", "wpa2"),
        ("Router Model", "Musterrouter 7590"), ("Router Admin URL", "http://192.168.178.1")]);
    neu(&mut v, "payment_service", "Yape", "", false, &[("Provider", "yape"), ("Account Holder", "ERIKA MUSTERFRAU"), ("Phone", "+51 999 000 111"),
        ("Linked Account", "Musterbank Visa"), ("Receive QR", "https://example.org/yape-test-qr")]);
    neu(&mut v, "general_card", "Bibliotheksausweis", &karten, false, &[("Barcode Format", "code128"), ("Barcode Value", "BIB-0042-7"),
        ("Cardfold Fields", r#"[{"key":"Ausweisnummer","kind":"text","group":"card","customLabel":"Ausweisnummer","showOnCard":true},{"key":"Bibliothek","kind":"text","group":"card","customLabel":"Bibliothek","showOnCard":true}]"#),
        ("Ausweisnummer", "0042-7"), ("Bibliothek", "Stadtbibliothek Musterstadt")]);
    neu(&mut v, "membership", "Musterkaufhaus Kundenkarte", &karten, false, &[("Issuer", "Musterkaufhaus"), ("Member Number", "4006381333931"),
        ("Cardholder", "ERIKA MUSTERFRAU"), ("Barcode Format", "ean13"), ("Barcode Value", "4006381333931")]);
    // Zugang, Abo (Kündigungsfrist bald), Notiz
    neu(&mut v, "login", "Beispiel-Shop", "", false, &[("UserName", "erika@example.org"), ("Password", "Shop-Test-3?"), ("URL", "shop.example.org"),
        ("Notes", "Kundennummer steht in der Bestellbestätigung.")]);
    neu(&mut v, "subscription", "Streaming-Abo", "", false, &[("Provider", "Musterstream"), ("Price", "9,99 €"), ("Billing Cycle", "monthly"),
        ("Valid Until", &tag(40)), ("Notice Period", "1m")]);
    neu(&mut v, "secure_note", "Notfallnummern", "", false, &[("Notes", "Sperrnotruf 116 116\nGiftnotruf 030 19240")]);
    let (live, _) = v.entries();
    assert_eq!(live.len(), 17);
    println!("Testtresor: {} ({} Einträge)", p.display(), live.len());
}
