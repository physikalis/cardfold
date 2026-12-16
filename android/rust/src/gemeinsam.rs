//! Anzeige-Bausteine, die Handy (android/rust) und Leser (web) gleich brauchen. Am PC hängen sie an `App`
//! (src/qr_ui.rs, src/visa_ui.rs, src/main.rs) und lassen sich deshalb nicht per #[path] einbinden:
//! Konto-Karte mit GiroCode und ihre Verknüpfung mit der Bankkarte (13.1/13.2), Visa-Tabelle des Reisepasses
//! und Foto der Datenseite (14.6/14.17), Feldnummern wie auf dem Dokument (14.13).
//! Der Leser bindet diese Datei per #[path] ein; Texte kommen über `crate::i18n` in der Sprache `lang`.

use crate::doks;
use crate::i18n;
use crate::types::CardType;
use crate::vault::{Entry, Vault};
use std::fmt::Write as _;

/// Zeichnet Cardfold diesen Typ selbst (Ausweise, WLAN, Allzweck, Bezahldienste, Konto-Karte mit GiroCode)
/// statt als Bankkarte mit Design? (wie `sonderkarte` am PC)
pub fn sonderkarte(type_id: &str) -> bool { doks::is_special(type_id) || type_id == "bank_account" }

/// Bankkonto mit GiroCode erscheint als Karte (13.1), solange der Tresor keine eigene Fassung des Typs hat
/// (wie `OV::refresh` am PC).
pub fn als_karte(v: &Vault, mut t: CardType) -> CardType {
    if t.id == "bank_account" && !v.has_type_override("bank_account") { t.show_as_card = true; }
    t
}

// ---- GiroCode-Karte -------------------------------------------------------------------------------

/// EPC-QR (GiroCode) für eine Überweisung an `name` mit `iban` (wie `girocode` in src/qr_ui.rs).
pub fn girocode(name: &str, iban: &str, bic: &str) -> Option<String> {
    let iban: String = iban.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase();
    if iban.len() < 15 || !iban.chars().take(2).all(|c| c.is_ascii_alphabetic()) { return None; }
    let name: String = name.trim().chars().take(70).collect();
    if name.is_empty() { return None; }
    let bic: String = bic.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase();
    Some(format!("BCD\n002\n1\nSCT\n{bic}\n{name}\n{iban}\n\n\n\n\n"))
}

fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }

/// IBAN in Vierergruppen („DE02 1203 …“).
fn iban_groups(iban: &str) -> String {
    let c: Vec<char> = iban.chars().filter(|c| !c.is_whitespace()).collect();
    c.chunks(4).map(|g| g.iter().collect::<String>()).collect::<Vec<_>>().join(" ")
}

/// IBAN ohne Leerzeichen, groß (zum Vergleichen).
pub fn norm_iban(s: &str) -> String { s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase() }

/// QR-Code als SVG-Pfad in ein Kartenbild (mm), weißes Feld mit runden Ecken.
fn qr_into(d: &mut doks::Doc, x: f64, y: f64, size: f64, data: &str) -> bool {
    let Ok(code) = qrcode::QrCode::with_error_correction_level(data.as_bytes(), qrcode::EcLevel::M) else { return false };
    let n = code.width();
    let quiet = 2.0;
    let m = size / (n as f64 + 2.0 * quiet);
    d.rect(x, y, size, size, "#ffffff", "rx=\"1.6\"");
    let mut p = String::new();
    for (i, c) in code.to_colors().iter().enumerate() {
        if *c == qrcode::Color::Dark {
            let (cx, cy) = (x + (quiet + (i % n) as f64) * m, y + (quiet + (i / n) as f64) * m);
            let _ = write!(p, "M{cx:.3} {cy:.3}h{m:.3}v{m:.3}h-{m:.3}z");
        }
    }
    let _ = write!(d.body, "<path d=\"{p}\" fill=\"#111111\" shape-rendering=\"crispEdges\"/>");
    true
}

/// Bezeichnung eines Felds der eingebauten Konto-Karte.
fn konto_label(k: &str, lang: usize) -> String {
    crate::types::builtin_type("bank_account").and_then(|t| t.field(k)).and_then(|f| f.label_key.as_deref()).filter(|k| i18n::has(k))
        .map(|k| i18n::tr(k, lang)).unwrap_or_else(|| k.to_string())
}

/// Bankkonto als Karte (wie `giro_svg` am PC): Bank oben, links Kontoinhaber, IBAN und BIC, rechts der GiroCode
/// (EPC-QR) zum Überweisen. Diskret: Werte verdeckt, kein QR. Rückseite: Notizen.
pub fn giro_svg(e: &Entry, look: &doks::Look, back: bool, masked: bool, lang: usize) -> String {
    use doks::{CARD_H, CARD_W};
    let mut d = doks::Doc::new(CARD_W, CARD_H);
    let cols: Vec<u32> = look.base.iter().map(|c| c & 0xFFFFFF).collect();
    let fill = if cols.len() > 1 { d.gradient(&cols, 135.0) } else { doks::hex(*cols.first().unwrap_or(&0x37474f)) };
    d.rect(0.0, 0.0, CARD_W, CARD_H, &fill, "");
    let ink = doks::hex(look.text);
    let g = |k: &str| e.get(k).unwrap_or("").trim().to_string();
    if back {
        d.text(5.0, 10.0, 2.4, 700, &ink, &i18n::tr("field_notes", lang), "opacity=\"0.8\"");
        for (i, l) in g("Notes").lines().take(9).enumerate() { d.text(5.0, 15.0 + i as f64 * 4.0, 2.4, 500, &ink, l, ""); }
        return d.finish();
    }
    // Kopf: Banklogo, sonst Bankname, sonst Titel
    let bank = if g("Issuer").is_empty() { e.title.trim().to_string() } else { g("Issuer") };
    match &look.logo {
        Some(src) => { let _ = write!(d.body, "<image x=\"5\" y=\"3.6\" width=\"26\" height=\"8\" preserveAspectRatio=\"xMinYMid meet\" xlink:href=\"{}\"/>", esc(src)); }
        None => d.text(5.0, 9.0, 4.0, 800, &ink, &bank, ""),
    }
    let holder = [g("Account Holder"), e.title.trim().to_string()].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
    let iban = g("IBAN");
    let code = girocode(&holder, &iban, &g("BIC"));
    let hide = |s: &str| -> String {
        if !masked || s.is_empty() { return s.to_string(); }
        let c: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
        if c.len() <= 4 { "••••".into() } else { format!("•••• •••• {}", c[c.len() - 4..].iter().collect::<String>()) }
    };
    let mut rows: Vec<(String, String, bool)> = vec![];
    if !holder.is_empty() { rows.push((konto_label("Account Holder", lang), if masked { "••••••".into() } else { holder.clone() }, false)); }
    if !iban.is_empty() { rows.push((konto_label("IBAN", lang), hide(&iban_groups(&iban)), true)); }
    for k in ["BIC", "Account Number", "CCI"] {
        let v = g(k);
        if !v.is_empty() && rows.len() < 4 { rows.push((konto_label(k, lang), hide(&v), k != "BIC")); }
    }
    // Mit QR-Code bleibt rechts Platz für Code und Unterschrift (28,9 mm wie im Entwurf).
    let qr = 28.9;
    let max_w = if code.is_some() { CARD_W - qr - 12.0 } else { CARD_W - 10.0 };
    let mut y = 16.5;
    for (l, v, mono) in &rows {
        d.text(5.0, y, 1.7, 500, &ink, l, "opacity=\"0.78\"");
        let size = if *mono { (max_w / (v.chars().count().max(1) as f64 * 0.62)).clamp(1.9, 2.8) } else { 2.6 };
        d.text(5.0, y + 3.5, size, 700, &ink, v, if *mono { "font-family=\"DejaVu Sans Mono\"" } else { "" });
        y += 8.4;
    }
    if let Some(c) = code {
        let (x, top) = (CARD_W - 4.5 - qr, 12.9);
        if masked {
            d.rect(x, top, qr, qr, "#ffffff", "opacity=\"0.18\" rx=\"1.6\"");
            d.text(x + qr / 2.0, top + qr / 2.0 + 1.0, 2.6, 700, &ink, "QR", "text-anchor=\"middle\" opacity=\"0.7\"");
        } else {
            qr_into(&mut d, x, top, qr, &c);
        }
        d.text(x + qr / 2.0, top + qr + 3.6, 1.85, 500, &ink, &i18n::tr("giroCaption", lang), "text-anchor=\"middle\" opacity=\"0.85\"");
    }
    d.finish()
}

/// Verknüpfungen über die IBAN (wie `giro_links` am PC): an der Bankkarte die Konto-Karte mit GiroCode, an der
/// Konto-Karte die Bankkarten. Ergebnis: (Textschlüssel der Bezeichnung, Eintrag).
pub fn giro_links<'a>(live: &'a [Entry], e: &Entry, t: &CardType, ist_zahlkarte: &dyn Fn(&str) -> bool) -> Vec<(&'static str, &'a Entry)> {
    let iban = norm_iban(e.get("IBAN").unwrap_or(""));
    if iban.len() < 15 || !(t.is_payment_card || t.id == "bank_account") { return vec![]; }
    let mut out = vec![];
    for x in live.iter().filter(|x| !x.in_trash && x.uuid != e.uuid && norm_iban(x.get("IBAN").unwrap_or("")) == iban) {
        let label = if t.is_payment_card && x.type_id == "bank_account" { "giroLinkAccount" }
            else if t.id == "bank_account" && ist_zahlkarte(&x.type_id) { "giroLinkCard" } else { continue };
        out.push((label, x));
    }
    out
}

/// „GiroCode-Karte erstellen“ anbieten? Nur an Zahlkarten mit gültiger IBAN und solange keine verknüpfte
/// Konto-Karte existiert (sonst steht der Chip da).
pub fn kann_giro(t: &CardType, e: &Entry, links: usize) -> bool {
    t.is_payment_card && links == 0 && girocode("x", e.get("IBAN").unwrap_or(""), "").is_some()
}

/// Konto-Karte aus den Daten der Bankkarte füllen (wie `giro_card` am PC); `k` ist ein neuer Eintrag vom Typ
/// „bank_account“.
pub fn giro_konto(k: &mut Entry, karte: &Entry, lang: usize) {
    let issuer = karte.get("Issuer").unwrap_or("").to_string();
    let typ = i18n::tr("type_bank_account", lang);
    k.title = if issuer.is_empty() { typ } else { format!("{typ} {issuer}") };
    k.set("Issuer", &issuer);
    k.set("Account Holder", karte.get("Cardholder").unwrap_or(""));
    k.set("IBAN", karte.get("IBAN").or_else(|| karte.get("Account")).unwrap_or("").trim());
    if let Some(b) = karte.get("BIC").or_else(|| karte.get("CCI/BIC")) { k.set("BIC", b); }
    k.folder = karte.folder.clone();
    k.design = karte.design.clone();
}

// ---- Reisepass: Visa-Tabelle, Foto der Datenseite --------------------------------------------------

/// Zeile der Visa-Tabelle (Land, Art, Gültig, Seite/Foto, Einreisen); abgelaufene rot.
#[derive(Clone, Debug, Default)]
pub struct VisaZeile {
    pub uuid: String,
    pub land: String,
    pub art: String,
    pub gueltig: String,
    pub seite: String,
    pub foto: bool,
    pub einreisen: String,
    pub abgelaufen: bool,
}

fn datum(e: &Entry, k: &str) -> String {
    e.get(k).map(str::trim).filter(|d| !d.is_empty())
        .map(|d| crate::ablauf::normalize_date(d, k).unwrap_or_else(|| d.to_string())).unwrap_or_default()
}

/// Visa zu einer Passnummer (eigene Einträge vom Typ „Visum“), die mit dem spätesten Ablauf zuerst.
pub fn visa_von<'a>(live: &'a [Entry], passnummer: &str) -> Vec<&'a Entry> {
    let no = passnummer.replace(' ', "");
    if no.is_empty() { return vec![]; }
    let mut v: Vec<&Entry> = live.iter()
        .filter(|x| !x.in_trash && x.type_id == "visa" && x.get("Passport Number").map(|p| p.replace(' ', "")) == Some(no.clone())).collect();
    let ablauf = |e: &Entry| chrono::NaiveDate::parse_from_str(&datum(e, "Expiry Date"), "%d.%m.%Y").ok();
    v.sort_by(|a, b| ablauf(b).cmp(&ablauf(a)));
    v
}

/// Zeilen der Visa-Tabelle (wie `visa_zeilen` am PC).
pub fn visa_zeilen<'a>(live: &'a [Entry], passnummer: &str, lang: usize) -> Vec<(VisaZeile, &'a Entry)> {
    let t_or = |k: String, v: &str| if i18n::has(&k) { i18n::tr(&k, lang) } else { v.to_string() };
    visa_von(live, passnummer).into_iter().map(|x| {
        let von = { let v = datum(x, "Valid From"); if v.is_empty() { datum(x, "Issue Date") } else { v } };
        let bis = datum(x, "Expiry Date");
        let abgelaufen = chrono::NaiveDate::parse_from_str(&bis, "%d.%m.%Y").is_ok_and(|d| d < crate::ablauf::today());
        let mut gueltig = match (von.is_empty(), bis.is_empty()) {
            (false, false) => format!("{von} – {bis}"),
            (true, false) => i18n::trf("visaUntil", lang, &[("date", &bis)]),
            (false, true) => format!("{von} –"),
            _ => String::new(),
        };
        if abgelaufen { gueltig = format!("{gueltig} ({})", i18n::tr("visaExpired", lang)); }
        let seite = x.get("Passport Page").map(str::trim).filter(|s| !s.is_empty())
            .map(|s| if s.chars().all(|c| c.is_ascii_digit()) { i18n::trf("visaPage", lang, &[("n", s)]) } else { s.to_string() }).unwrap_or_default();
        let einreisen = x.get("Entries").filter(|v| !v.is_empty()).map(|v| t_or(format!("entries_{v}"), v)).unwrap_or_default();
        (VisaZeile {
            uuid: x.uuid.clone(), land: x.get("Issuing State").unwrap_or("").trim().to_string(), art: x.get("Visa Type").unwrap_or("").trim().to_string(),
            gueltig, seite, foto: seitenfoto(x).is_some(), einreisen, abgelaufen,
        }, x)
    }).collect()
}

/// Ist der Eintrag ein Reisepass (eigener Typ oder Ausweis mit Dokumentart „passport“)?
pub fn ist_pass(t: &CardType, e: &Entry) -> bool { t.id == "passport" || e.get("Document Type") == Some("passport") }

/// Anhang mit dem Foto der Datenseite (beim Visum: der Visumseite), wie `seitenfoto` am PC.
pub fn seitenfoto(e: &Entry) -> Option<String> {
    e.attachments.iter().find(|n| {
        let l = n.to_lowercase();
        l.starts_with("datenseite") && (l.ends_with(".jpg") || l.ends_with(".jpeg") || l.ends_with(".png"))
    }).cloned()
}

/// Textschlüssel der Überschrift zum Seitenfoto, `None` bei Typen ohne Datenseite.
pub fn seitenfoto_label(t: &CardType) -> Option<&'static str> {
    match t.id.as_str() { "visa" => Some("visaPagePhotoSaved"), "passport" | "identity_card" => Some("docPagePhotoSaved"), _ => None }
}

// ---- Feldnummern wie auf dem Dokument (14.13) ---------------------------------------------------------

/// Feldnummern eines Ausweises bzw. Passes aus seiner Vorlage (Pass 1.–7., Führerschein 4a–4c, USA 4d …).
pub fn feldnummern(t: &CardType, e: &Entry) -> Vec<(String, String)> {
    match doks::doc_kind(&t.id, e.get("Document Type")) {
        Some(kind) => { let get = |k: &str| e.get(k).map(String::from); doks::field_numbers(kind, &doks::Values { get: &get }) }
        None => vec![],
    }
}

/// Bezeichnung mit Nummer davor: „1. Name“, „4a Ausstellungsdatum“ (wie im Bearbeiten am PC).
pub fn nummeriert(nummern: &[(String, String)], key: &str, label: &str) -> String {
    match nummern.iter().find(|(k, _)| k == key) {
        Some((_, n)) => format!("{n}{} {label}", if n.ends_with(|c: char| c.is_ascii_digit()) { "." } else { "" }),
        None => label.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn girocode_wie_am_pc() {
        let c = girocode("Erika Mustermann", "DE02 1203 0000 0000 2020 51", "BYLADEM1001").unwrap();
        assert_eq!(c, "BCD\n002\n1\nSCT\nBYLADEM1001\nErika Mustermann\nDE02120300000000202051\n\n\n\n\n");
        assert!(girocode("", "DE02120300000000202051", "").is_none());
        assert!(girocode("A", "123", "").is_none());
    }

    #[test]
    fn nummern_wie_auf_dem_dokument() {
        let n = vec![("Surname".to_string(), "1".to_string()), ("Document Number".to_string(), "4d".to_string())];
        assert_eq!(nummeriert(&n, "Surname", "Name"), "1. Name");
        assert_eq!(nummeriert(&n, "Document Number", "Nummer"), "4d Nummer");
        assert_eq!(nummeriert(&n, "Sex", "Geschlecht"), "Geschlecht");
    }
}
