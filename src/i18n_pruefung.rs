//! Prüftests für die Übersetzbarkeit (PC, Android, Kotlin): keine festen Anzeigetexte mehr in den
//! Oberflächendateien und im Rust-Code, und jeder im Code genannte Schlüssel steht in app_de.arb.
//! Dass de/en/es dieselben Schlüssel und Platzhalter haben, prüft `i18n::tests`.
//!
//! Ausnahmen stehen unten in Listen, jede mit Begründung. Kommt ein neuer fester Text hinzu, schlägt
//! der Test mit Datei, Zeile und Text fehl: dann einen Schlüssel anlegen (de, en, es) oder – nur wenn
//! es wirklich keine Anzeige ist – die Ausnahme mit Begründung ergänzen.

use std::path::{Path, PathBuf};

fn wurzel() -> PathBuf { PathBuf::from(env!("CARGO_MANIFEST_DIR")) }

fn lesen(p: &Path) -> String { std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display())) }

fn dateien(dir: &str, endung: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(wurzel().join(dir)).unwrap().flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == endung)).collect();
    v.sort();
    v
}

/// Zeichenkettenliterale einer Zeile: (Startbyte, Inhalt ohne Anführungszeichen). Ein Zeilenkommentar beendet die Suche.
fn literale(zeile: &str) -> Vec<(usize, String)> {
    let b: Vec<char> = zeile.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    let mut byte = 0;
    while i < b.len() {
        if b[i] == '/' && b.get(i + 1) == Some(&'/') { break; }
        if b[i] == '"' {
            let start = byte;
            let mut s = String::new();
            i += 1; byte += 1;
            while i < b.len() && b[i] != '"' {
                if b[i] == '\\' && i + 1 < b.len() { s.push(b[i]); byte += b[i].len_utf8(); i += 1; }
                s.push(b[i]); byte += b[i].len_utf8(); i += 1;
            }
            out.push((start, s));
        }
        if i < b.len() { byte += b[i].len_utf8(); }
        i += 1;
    }
    out
}

/// Literal ohne Unicode-Escapes wie `\u{e59d}` (Symbolzeichen).
fn ohne_escapes(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(p) = rest.find("\\u{") {
        out.push_str(&rest[..p]);
        rest = rest[p..].find('}').map_or("", |e| &rest[p + e + 1..]);
    }
    out.push_str(rest);
    out
}

/// Interner Bezeichner (Seitenname, Art, Rückrufschlüssel): klein beginnend, ohne Leerzeichen.
fn bezeichner(s: &str) -> bool {
    let mut c = s.chars();
    c.next().is_some_and(|x| x.is_ascii_lowercase() || x == '_') && c.all(|x| x.is_ascii_alphanumeric() || "_-:.".contains(x))
}

const ANZEIGE_EIGENSCHAFTEN: [&str; 5] = ["text:", "placeholder-text:", "title:", "tip:", "label:"];

/// Literale in .slint-Dateien, die keine übersetzbaren Anzeigetexte sind: (Datei, Text, Begründung).
const SLINT_AUSNAHMEN: &[(&str, &str, &str)] = &[
    ("app.slint", " (Rust/Slint)", "technische Angabe zur Programmfassung"),
    ("app.slint", "DejaVu Sans Mono", "Schriftname"),
    ("app.slint", "Consolas", "Schriftname"),
    ("app.slint", "Windows", "Produktname (Importquelle)"),
    ("app.slint", "Firefox", "Produktname (Importquelle)"),
    ("app.slint", "QR", "Fachbegriff QR-Code als Importquelle"),
    ("theme.slint", "Material Icons", "Schriftname"),
    ("android.slint", "Manrope", "Schriftname"),
    ("android.slint", "Card Number", "Feldschlüssel der Datenbank (Rückrufargument), keine Anzeige"),
    ("android.slint", "UserName", "Feldschlüssel der Datenbank (Rückrufargument), keine Anzeige"),
    ("android.slint", "Password", "Feldschlüssel der Datenbank (Rückrufargument), keine Anzeige"),
    ("android.slint", "SSID", "Feldschlüssel der Datenbank (Vergleich), keine Anzeige"),
    ("android.slint", "Receive QR", "Feldschlüssel der Datenbank (Vergleich), keine Anzeige"),
];

/// Nicht übersetzte .slint-Dateien: (Datei, Begründung).
const SLINT_OHNE_PRUEFUNG: &[(&str, &str)] = &[
    ("prototyp.slint", "alter Prototyp, wird nicht gebaut (build.rs übersetzt nur app.slint)"),
];

#[test]
fn keine_festen_texte_in_slint() {
    let mut pfade = dateien("ui", "slint");
    pfade.extend(dateien("android/rust/ui", "slint"));
    let mut fehler = vec![];
    for p in &pfade {
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if SLINT_OHNE_PRUEFUNG.iter().any(|(d, _)| *d == name) { continue; }
        for (nr, zeile) in lesen(p).lines().enumerate() {
            let t = zeile.trim_start();
            if t.starts_with("//") || t.starts_with("import") { continue; }
            for (start, lit) in literale(zeile) {
                let rein = ohne_escapes(&lit);
                if !rein.chars().any(char::is_alphabetic) { continue; }
                let davor = zeile[..start].trim_end();
                if ["L.t(", "L.tr(", "LF.f(", "@image-url("].iter().any(|a| davor.ends_with(a)) { continue; }
                if bezeichner(&rein) && !ANZEIGE_EIGENSCHAFTEN.iter().any(|a| davor.ends_with(a)) { continue; }
                // Zweites und drittes Argument von LF.f(schlüssel, "platzhalter", wert, sprache)
                if bezeichner(&rein) && davor.ends_with(',') && davor.contains("LF.f(") { continue; }
                if SLINT_AUSNAHMEN.iter().any(|(d, l, _)| *d == name && *l == lit) { continue; }
                fehler.push(format!("{name}:{}: \"{lit}\"", nr + 1));
            }
        }
    }
    assert!(fehler.is_empty(), "{} feste Texte in Slint-Dateien (Schlüssel anlegen oder begründete Ausnahme):\n{}", fehler.len(), fehler.join("\n"));
}

/// Wörter, an denen ein deutscher Anzeigetext im Rust-Code zu erkennen ist.
const DEUTSCHE_WOERTER: &[&str] = &["der", "die", "das", "nicht", "und", "mit", "kein", "keine", "ist", "wird", "zu", "den", "auf", "für", "im",
    "ein", "eine", "Bitte", "Fehler", "fehlgeschlagen", "gespeichert", "kopiert", "Tresor", "Eintrag", "Datei", "Gerät", "Ordner", "Karte",
    "Passwort", "oder", "bei", "nach", "von", "vom", "zum", "zur", "noch", "schon", "jetzt", "ungültig", "fehlt", "gefunden"];

fn deutsch(s: &str) -> bool {
    s.chars().any(|c| "äöüÄÖÜß„“".contains(c))
        || s.split(|c: char| !c.is_alphanumeric()).any(|w| DEUTSCHE_WOERTER.contains(&w))
}

/// Deutsche Literale im Rust-Code, die keine Anzeigetexte sind: (Datei, Anfang des Textes, Begründung).
const RUST_AUSNAHMEN: &[(&str, &str, &str)] = &[
    ("card.rs", "GÜLTIG", "Aufdruck nach Vorbild echter Karten (Design-Angabe expiryLabel), nicht Sprache der App"),
    ("card.rs", "Gültig bis", "Aufdruck nach Vorbild echter deutscher Karten, nicht Sprache der App"),
    ("browser_ui.rs", "Cardfold (kompatibel mit KeePassXC-Browser)", "Beschreibung im Native-Messaging-Manifest für den Browser, nicht sichtbar"),
    ("qr_ui.rs", "Cardfold Gästekarte.html", "Name einer temporären Datei, die das Aufräumen am Namen erkennt"),
    ("vorbelegung.rs", "116 116 gilt nicht", "Suchtext in den Hinweisen der Bankdaten (Daten), keine Anzeige"),
    ("visa_ui.rs", "{von} – {bis}", "Zeitraum mit Gedankenstrich (Formatzeichen)"),
    ("visa_ui.rs", "{von} –", "Zeitraum mit Gedankenstrich (Formatzeichen)"),
    ("gemeinsam.rs", "{von} – {bis}", "Zeitraum mit Gedankenstrich (Formatzeichen)"),
    ("gemeinsam.rs", "{von} –", "Zeitraum mit Gedankenstrich (Formatzeichen)"),
    ("esta.rs", "mär", "Monatsname, der aus dem ESTA-PDF gelesen wird, keine Anzeige"),
    ("mrz_lesen.rs", "lage {lage}", "Diagnoseausgabe der MRZ-Erkennung für die Entwicklung"),
    ("pass_chip.rs", "", "technische Diagnose des Chip-Protokolls (ICAO 9303); die Oberfläche zeigt übersetzte chipErr…-Meldungen"),
    ("zwischenstand.rs", "{jetzt}.entwurf", "Name der Entwurfsdatei, keine Anzeige"),
    ("zwischenstand.rs", "{jetzt}.neu", "Name der Entwurfsdatei beim Schreiben, keine Anzeige"),
    ("sync.rs", "keine Chip-Anfrage", "Protokollprüfung der Chip-Anfrage; die Oberfläche zeigt übersetzte Gründe (grund::…)"),
    ("sync.rs", "Kennung ungültig", "Protokollprüfung der Chip-Anfrage; die Oberfläche zeigt übersetzte Gründe (grund::…)"),
    ("sync.rs", "Dokumentdaten ungültig", "Protokollprüfung der Chip-Anfrage; die Oberfläche zeigt übersetzte Gründe (grund::…)"),
    ("sync.rs", "Zugangsdaten ungültig", "Protokollprüfung der Chip-Anfrage; die Oberfläche zeigt übersetzte Gründe (grund::…)"),
    ("sync.rs", "Frist ungültig", "Protokollprüfung der Chip-Anfrage; die Oberfläche zeigt übersetzte Gründe (grund::…)"),
    ("sync.rs", "Kennung fehlt", "Protokollprüfung der Chip-Antwort; die Oberfläche zeigt übersetzte Gründe (grund::…)"),
];

/// Rust-Dateien ohne Prüfung: (Datei, Begründung).
const RUST_OHNE_PRUEFUNG: &[(&str, &str)] = &[
    ("i18n.rs", "Übersetzungsmodul selbst (Tests mit Beispieltexten)"),
    ("i18n_pruefung.rs", "dieser Prüftest (Wortliste)"),
    ("oberflaeche_test.rs", "Oberflächentest, prüft deutsche Texte"),
    ("klickfeld_test.rs", "Test des Klicks auf die Karte, nur Meldungen des Tests"),
    ("ohne_logos_test.rs", "Test der Kartenvorlagen ohne Logos, nur Meldungen des Tests"),
    ("code_karten_entwurf.rs", "Entwurfsbilder zur Freigabe, nur im Test (#[cfg(test)] in doks.rs)"),
    ("doks.rs", "Ausweis- und Passvorlagen: Aufdruck in der Sprache des ausstellenden Staates (Daten)"),
    ("doks_alt.rs", "Ausweis- und Passvorlagen: Aufdruck in der Sprache des ausstellenden Staates (Daten)"),
    ("vorlagen.rs", "Schlüsselnamen des Vorlagenformats (JSON) und Aufdrucke der Vorlagen (Daten)"),
    ("bankdaten.rs", "Ländernamen der Bankdatenliste (Daten, Anzeige über design_country_…) und Hinweistexte der Liste"),
    ("staerke.rs", "Wörterbuch der Stärkeschätzung: häufige Passwörter, Wörter und Vornamen (Daten, keine Anzeige)"),
];

#[test]
fn keine_festen_deutschen_texte_in_rust() {
    let mut pfade = dateien("src", "rs");
    pfade.extend(dateien("android/rust/src", "rs"));
    let mut fehler = vec![];
    for p in &pfade {
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if RUST_OHNE_PRUEFUNG.iter().any(|(d, _)| *d == name) { continue; }
        let text = lesen(p);
        // Testmodule am Dateiende auslassen
        let mut ende = text.len();
        for (i, _) in text.match_indices("#[cfg(test)]") {
            if text[i..].lines().nth(1).is_some_and(|z| z.trim_start().starts_with("mod ") || z.trim_start().starts_with("pub mod ")) && text[i..].lines().nth(1).is_some_and(|z| z.contains('{')) { ende = i; break; }
        }
        for (nr, zeile) in text[..ende].lines().enumerate() {
            let t = zeile.trim_start();
            if t.starts_with("//") || t.starts_with("#[") { continue; }
            if ["log::", "eprintln!", "println!", "debug!", "assert", "panic!", "expect(", "unreachable!", "include_"].iter().any(|m| zeile.contains(m)) { continue; }
            for (_, lit) in literale(zeile) {
                if !deutsch(&lit) || bezeichner(&lit) { continue; }
                if RUST_AUSNAHMEN.iter().any(|(d, l, _)| *d == name && lit.starts_with(l)) { continue; }
                fehler.push(format!("{name}:{}: \"{lit}\"", nr + 1));
            }
        }
    }
    assert!(fehler.is_empty(), "{} feste deutsche Texte im Rust-Code (Schlüssel anlegen oder begründete Ausnahme):\n{}", fehler.len(), fehler.join("\n"));
}

/// Erstes Zeichenkettenliteral direkt nach `muster` (z. B. `L.t(` → Schlüssel).
fn schluessel_nach(text: &str, muster: &str, vorher_kein_bezeichner: bool) -> Vec<String> {
    let mut v = vec![];
    for (i, _) in text.match_indices(muster) {
        if vorher_kein_bezeichner && text[..i].chars().last().is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.' || c == ':') { continue; }
        let rest = text[i + muster.len()..].trim_start();
        if let Some(r) = rest.strip_prefix('"') { if let Some(e) = r.find('"') { v.push(r[..e].to_string()); } }
    }
    v
}

#[test]
fn benutzte_schluessel_vorhanden() {
    let mut fehlend = vec![];
    let mut pruefe = |datei: &str, keys: Vec<String>| {
        for k in keys { if !crate::i18n::has(&k) { fehlend.push(format!("{datei}: {k}")); } }
    };
    let mut slint = dateien("ui", "slint");
    slint.push(wurzel().join("android/rust/ui/android.slint"));
    for p in &slint {
        let t = lesen(p);
        let mut k = schluessel_nach(&t, "L.t(", false);
        k.extend(schluessel_nach(&t, "L.tr(", false));
        k.extend(schluessel_nach(&t, "LF.f(", false));
        pruefe(&p.display().to_string(), k);
    }
    for p in dateien("src", "rs") {
        if p.ends_with("i18n_pruefung.rs") { continue; }
        let t = lesen(&p);
        let mut k = vec![];
        for m in ["self.t(", "self.tf(", "a.t(", "a.tf(", "i18n::t(", "i18n::tf(", "i18n::tr(", "i18n::trf("] { k.extend(schluessel_nach(&t, m, false)); }
        pruefe(&p.display().to_string(), k);
    }
    for p in dateien("android/rust/src", "rs") {
        let t = lesen(&p);
        let mut k = vec![];
        for m in ["i18n::t(", "i18n::tf(", "i18n::tr(", "i18n::trf("] { k.extend(schluessel_nach(&t, m, false)); }
        for m in ["tr(", "trf("] { k.extend(schluessel_nach(&t, m, true)); }
        pruefe(&p.display().to_string(), k);
    }
    for p in dateien("android/app/src/main/kotlin/de/physikalis/cardfold/rs", "kt") {
        let t = lesen(&p);
        // T.t(kontext, "schlüssel", …)
        let mut k = vec![];
        for (i, _) in t.match_indices("T.t(") {
            // nur ein wörtlicher Schlüssel direkt nach dem Kontext; berechnete Schlüssel prüft der Test nicht
            if let Some(komma) = t[i..].find(',') { let r = t[i + komma + 1..].trim_start(); if let Some(r) = r.strip_prefix('"') { if let Some(e) = r.find('"') { k.push(r[..e].to_string()); } } }
        }
        pruefe(&p.display().to_string(), k);
    }
    fehlend.sort();
    fehlend.dedup();
    assert!(fehlend.is_empty(), "{} Schlüssel fehlen in app_de.arb:\n{}", fehlend.len(), fehlend.join("\n"));
}

/// Die Prüfungen selbst greifen (Gegenprobe mit erfundenen Zeilen).
#[test]
fn pruefung_erkennt_feste_texte() {
    let l = literale(r#"Text { text: "Hallo Welt"; tip: L.t("cancel"); } // "Kommentar""#);
    assert_eq!(l.iter().map(|(_, s)| s.as_str()).collect::<Vec<_>>(), ["Hallo Welt", "cancel"]);
    assert!(bezeichner("head-cat") && bezeichner("_title") && !bezeichner("Hallo") && !bezeichner("zwei worte"));
    assert_eq!(ohne_escapes(r"\u{e59d}"), "");
    assert!(deutsch("Speichern fehlgeschlagen") && deutsch("Größe") && !deutsch("Card Number"));
    assert_eq!(schluessel_nach(r#"x = tr("abc"); y = str("no"); z = trf( "def", &[])"#, "tr(", true), ["abc"]);
}

/// Eingebaute Namen (Muster, Ausweisvorlagen, Länderzusätze der Banken) erscheinen in jeder Sprache übersetzt.
#[test]
fn eingebaute_namen_sind_uebersetzt() {
    // Bezeichnungen in der Landessprache und Eigennamen bleiben überall gleich
    const GLEICH: &[&str] = &["EU", "DNI", "Pasaporte", "Carné de Extranjería", "Passport Card", "Driver License", "Driver Licence", "Driver's Licence", "Driving Licence",
        "Führerausweis", "Licencia de conducir", "Licencia de conductor", "Licencia de conducción", "Licencia Nacional de Conducir", "Carteira Nacional de Habilitação"];
    let t = crate::templates::Templates::load();
    let mut namen: Vec<String> = t.base.iter().map(|d| d.name.clone()).collect();
    namen.extend(crate::vorlagen::alle().into_iter().filter(|v| !v.eigene).map(|v| v.name));
    assert!(namen.len() > 100, "nur {} Namen", namen.len());
    let fr = crate::i18n::index("fr").unwrap();
    let ja = crate::i18n::index("ja").unwrap();
    let mut fehler = vec![];
    for n in &namen {
        for (deutsch, j) in n.split(" · ").zip(crate::i18n::name(n, ja).split(" · ")) {
            if deutsch == j && !GLEICH.contains(&deutsch) { fehler.push(format!("{n}: {deutsch}")); }
        }
    }
    assert!(fehler.is_empty(), "nicht übersetzt (Schlüssel name_… oder design_country_… anlegen):\n{}", fehler.join("\n"));
    assert_eq!(crate::i18n::name("Spanien · Reisepass", fr), "Espagne · Passeport");
    assert_eq!(crate::i18n::name("Revolut (Litauen)", fr), "Revolut (Lituanie)");
    assert_eq!(crate::i18n::name("BIL (Banque Internationale à Luxembourg)", fr), "BIL (Banque Internationale à Luxembourg)");
    assert_eq!(crate::i18n::name("Spanien · Reisepass", 0), "Spanien · Reisepass");
    // Schlagwort der Bankkarten: überall übersetzt angezeigt, überall gleich gespeichert
    for l in 0..crate::i18n::anzahl() {
        let t = crate::i18n::tag_zeigen("Bankkarte", l);
        assert_eq!((t.as_str(), crate::i18n::tag_speichern(&t, l).as_str()), (crate::i18n::tr("type_credit_card", l).as_str(), "Bankkarte"));
    }
    assert_eq!(crate::i18n::tag_speichern("Reise", fr), "Reise");
}
