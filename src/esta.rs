//! ESTA (elektronische Einreisegenehmigung der USA im Visa Waiver Program): Regeln zum Eintrag und Übernahme der
//! Angaben aus dem PDF, das man auf esta.cbp.dhs.gov über „View“ und Drucken speichert. Gemeinsam für PC und Handy.
//!
//! Quellen der Regeln (gelesen am 28.12.2026):
//! * 8 CFR 217.5 (Gültigkeit, neuer Antrag bei neuem Pass, neuem Namen …; gilt auch an der Landgrenze), 8 U.S.C. 1187(a)(7)
//!   (wer Auflagen einer früheren Einreise verletzt hat, ist ausgeschlossen), (a)(12) (Länderliste seit 01.03.2011)
//! * CBP, FAQ zu VWP und ESTA (19.11.2026): zwei Jahre, mehrere Besuche von je höchstens 90 Tagen, elektronischer Pass
//! * CBP Publication 3268-0723: Aufenthalt in Kuba ab 12.01.2021; ein bewilligtes ESTA wird widerrufen, dann Visum
//! * Federal Register 2026-20185 (01.10.2026): Gebühr 40,62 USD, bei Ablehnung 10,62 USD
//! * 9 FAM 201.1: Zeit in Kanada, Mexiko und auf den Karibikinseln zählt bei Abstechern zu den 90 Tagen

use chrono::{Datelike, Duration, NaiveDate};
use crate::vault::Entry;

pub const STAND: &str = "28.12.2026";
pub const SEITE: &str = "https://esta.cbp.dhs.gov";
/// Tag der letzten Einreise (für alle Visa) und Aufenthalt in einem Land der Ausschlussliste (nur ESTA).
pub const F_EINREISE: &str = "Last Entry";
pub const F_SPERRE: &str = "Restricted Countries";

pub fn ist_esta(e: &Entry) -> bool {
    e.type_id == "visa" && e.get("Visa Type").is_some_and(|a| a.split(|c: char| !c.is_alphanumeric()).any(|w| w.eq_ignore_ascii_case("ESTA")))
}

/// Felder, die nur bei ESTA in die Form gehören.
pub fn feld_passt(key: &str, e: &Entry) -> bool { key != F_SPERRE || ist_esta(e) || e.get(F_SPERRE).is_some_and(|v| v == "true") }

/// Feste Angaben eines ESTA nachtragen, solange die Felder leer sind (beim Speichern und nach dem Einlesen).
pub fn ergaenzen(e: &mut Entry, dauer: &str) {
    if !ist_esta(e) { return; }
    for (k, v) in [("Issuing State", "USA"), ("Entries", "multiple"), ("Duration of Stay", dauer)] {
        if e.get(k).is_none_or(|x| x.trim().is_empty()) { e.set(k, v); }
    }
}

/// Zeile der Regelübersicht in den Details; `warn` steht rot unter dem Wert.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Zeile { pub label: String, pub wert: String, pub warn: String, pub url: bool }

fn datum(e: &Entry, k: &str) -> Option<NaiveDate> {
    let v = e.get(k)?.trim();
    ["%d.%m.%Y", "%Y-%m-%d"].iter().find_map(|f| NaiveDate::parse_from_str(v, f).ok())
}

fn kurz(d: NaiveDate) -> String { d.format("%d.%m.%Y").to_string() }

/// Regeln zum ESTA `e`; `live` liefert den Pass mit derselben Nummer, `t` übersetzt.
pub fn zeilen(e: &Entry, live: &[Entry], heute: NaiveDate, t: &dyn Fn(&str, &[(&str, &str)]) -> String) -> Vec<Zeile> {
    let nr = |x: &Entry, k: &str| x.get(k).map(|v| v.replace(' ', "").to_uppercase()).unwrap_or_default();
    let passnr = nr(e, "Passport Number");
    let pass = live.iter().find(|x| !x.in_trash && !passnr.is_empty() && (x.type_id == "passport" || x.get("Document Type") == Some("passport")) && nr(x, "Document Number") == passnr);
    let (ende, passende) = (datum(e, "Expiry Date"), pass.and_then(|p| datum(p, "Expiry Date")));
    let mut out = vec![];
    // Zustand heute: zuerst der Ausschluss, dann das frühere der beiden Ablaufdaten.
    let mut z = Zeile { label: t("estaNow", &[]), ..Default::default() };
    if e.get(F_SPERRE) == Some("true") { z.wert = t("estaNotUsable", &[]); z.warn = t("estaBlocked", &[]); }
    else if ende.is_some_and(|d| d < heute) { z.wert = t("estaNotUsable", &[]); z.warn = t("estaExpired", &[("date", &kurz(ende.unwrap()))]); }
    else if passende.is_some_and(|d| d < heute) { z.wert = t("estaNotUsable", &[]); z.warn = t("estaPassExpired", &[("date", &kurz(passende.unwrap()))]); }
    else if let Some(d) = ende {
        let mit_pass = passende.filter(|p| *p < d);
        z.wert = t("estaUsable", &[("date", &kurz(mit_pass.unwrap_or(d)))]);
        if let Some(p) = mit_pass { z.warn = t("estaPassFirst", &[("date", &kurz(p))]); }
    } else { z.wert = t("estaNoDate", &[]); }
    out.push(z);
    // Laufender Aufenthalt: Einreisetag zählt als erster der 90 Tage (vorsichtig gerechnet; maßgeblich ist das I-94).
    if let Some(bis) = datum(e, F_EINREISE).filter(|d| *d <= heute).map(|d| d + Duration::days(89)).filter(|b| *b >= heute) {
        out.push(Zeile { label: t("estaLeaveBy", &[]), wert: t("estaLeaveByText", &[("date", &kurz(bis)), ("days", &(bis - heute).num_days().to_string())]), ..Default::default() });
    }
    for k in ["estaStay", "estaEntries", "estaCuba", "estaCountries", "estaRenew", "estaOverstay", "estaRoute", "estaFee"] {
        out.push(Zeile { label: t(k, &[]), wert: t(&format!("{k}Text"), &[]), ..Default::default() });
    }
    out.push(Zeile { label: t("estaSite", &[]), wert: SEITE.into(), url: true, ..Default::default() });
    out
}

// ---- Übernahme aus dem PDF ------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fehler { Unlesbar, KeinText, KeinEsta, NichtBewilligt, Offen, Mehrere, AndererPass }

impl Fehler {
    pub fn schluessel(self) -> &'static str {
        match self {
            Fehler::Unlesbar => "estaPdfUnreadable", Fehler::KeinText => "estaPdfNoText", Fehler::KeinEsta => "estaPdfNotEsta",
            Fehler::NichtBewilligt => "estaPdfDenied", Fehler::Offen => "estaPdfPending", Fehler::Mehrere => "estaPdfSeveral", Fehler::AndererPass => "estaPdfOtherPassport",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Angaben { pub antrag: Option<String>, pub pass: Option<String>, pub ablauf: Option<NaiveDate> }

impl Angaben {
    /// Gefundene Angaben in den Eintrag schreiben; liefert die Schlüssel der gesetzten Felder.
    pub fn eintragen(&self, e: &mut Entry, dauer: &str) -> Vec<&'static str> {
        e.set("Visa Type", "ESTA");
        let mut da = vec![];
        if let Some(v) = &self.antrag { e.set("Document Number", v); da.push("Document Number"); }
        if let Some(v) = &self.pass { e.set("Passport Number", v); da.push("Passport Number"); }
        if let Some(d) = self.ablauf { e.set("Expiry Date", &kurz(d)); da.push("Expiry Date"); }
        ergaenzen(e, dauer);
        da
    }
}

/// Text aller Seiten (höchstens zehn; ein ESTA-Ausdruck hat wenige).
#[allow(unexpected_cfgs)]
#[cfg(not(ohne_pdf))] // der Leser im Browser zeigt nur an und bringt keinen PDF-Leser mit
pub fn pdf_text(b: &[u8]) -> Result<String, Fehler> {
    let doc = lopdf::Document::load_mem(b).map_err(|_| Fehler::Unlesbar)?;
    let mut t = String::new();
    for n in doc.get_pages().keys().take(10) {
        if let Ok(s) = doc.extract_text(&[*n]) { t.push_str(&s); t.push('\n'); }
    }
    if t.chars().filter(|c| c.is_alphanumeric()).count() < 20 { Err(Fehler::KeinText) } else { Ok(t) }
}

#[allow(unexpected_cfgs)]
#[cfg(not(ohne_pdf))]
pub fn aus_pdf(b: &[u8], passnummer: &str, heute: NaiveDate) -> Result<Angaben, Fehler> { aus_text(&pdf_text(b)?, passnummer, heute) }

const MONATE: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

/// Monat aus dem Namen (englisch, deutsch, spanisch; die ersten drei Buchstaben genügen).
fn monat(w: &str) -> Option<u32> {
    let k: String = w.to_lowercase().chars().filter(|c| c.is_alphabetic()).take(3).collect();
    let k = match k.as_str() { "mär" | "mrz" => "mar", "mai" => "may", "okt" => "oct", "dez" | "dic" => "dec", "ene" => "jan", "abr" => "apr", "ago" => "aug", x => x };
    MONATE.iter().position(|m| *m == k).map(|i| i as u32 + 1)
}

/// Alle Datumsangaben mit ihrer Stelle in `woerter`.
fn daten(woerter: &[&str]) -> Vec<(usize, NaiveDate)> {
    let zahl = |w: &str| w.trim_matches(|c: char| !c.is_ascii_digit()).parse::<u32>().ok();
    let mut out = vec![];
    for (i, w) in woerter.iter().enumerate() {
        let r = w.trim_matches(|c: char| !c.is_ascii_alphanumeric());
        let teile: Vec<&str> = r.split(['/', '-', '.']).collect();
        let d = if teile.len() == 3 {
            let z: Vec<Option<u32>> = teile.iter().map(|x| x.parse().ok()).collect();
            match (z[0], z[1], z[2]) {
                (Some(j), Some(m), Some(t)) if j > 1900 => NaiveDate::from_ymd_opt(j as i32, m, t),
                // Mit Punkt Tag zuerst; mit Schrägstrich amerikanisch Monat zuerst, außer es geht nur anders herum.
                (Some(a), Some(b), Some(j)) if j > 1900 => if r.contains('.') || a > 12 { NaiveDate::from_ymd_opt(j as i32, b, a) } else { NaiveDate::from_ymd_opt(j as i32, a, b) },
                (Some(t), None, Some(j)) if j > 1900 => monat(teile[1]).and_then(|m| NaiveDate::from_ymd_opt(j as i32, m, t)),
                _ => None,
            }
        } else if let (Some(b), Some(c)) = (woerter.get(i + 1), woerter.get(i + 2)) {
            let jahr = zahl(c).filter(|j| (1900..2100).contains(j)).map(|j| j as i32);
            match (monat(w).filter(|_| w.chars().any(char::is_alphabetic)), jahr) {
                (Some(m), Some(j)) => zahl(b).and_then(|t| NaiveDate::from_ymd_opt(j, m, t)),
                (None, Some(j)) => zahl(w).zip(monat(b)).and_then(|(t, m)| NaiveDate::from_ymd_opt(j, m, t)),
                _ => None,
            }
        } else { None };
        if let Some(d) = d { out.push((i, d)); }
    }
    out
}

/// Angaben aus dem Text der ESTA-Seite. Die Seite zeigt entweder „Bezeichnung: Wert“ oder eine Tabelle, deren
/// Kopfzeile vor den Werten steht; deshalb zählt die Form des Wertes, nicht nur die Stelle hinter der Bezeichnung.
pub fn aus_text(text: &str, passnummer: &str, heute: NaiveDate) -> Result<Angaben, Fehler> {
    let woerter: Vec<&str> = text.split_whitespace().collect();
    let klein = woerter.join(" ").to_lowercase();
    if !klein.contains("esta") && !klein.contains("travel authorization") { return Err(Fehler::KeinEsta); }
    if klein.contains("not authorized") { return Err(Fehler::NichtBewilligt); }
    if klein.contains("authorization pending") && !klein.contains("authorization approved") { return Err(Fehler::Offen); }
    let rein: Vec<String> = woerter.iter().map(|w| w.trim_matches(|c: char| !c.is_ascii_alphanumeric()).to_uppercase()).collect();
    let nummer = |w: &str, von: usize, bis: usize| (von..=bis).contains(&w.len()) && w.chars().all(|c| c.is_ascii_alphanumeric()) && w.chars().any(|c| c.is_ascii_digit());
    // Antragsnummer: 16 Zeichen.
    let mut antraege: Vec<usize> = (0..rein.len()).filter(|i| nummer(&rein[*i], 16, 16)).collect();
    antraege.dedup_by(|a, b| rein[*a] == rein[*b]);
    let gesucht = passnummer.replace(' ', "").to_uppercase();
    let stelle = |worte: &[&str]| -> Option<usize> {
        (0..woerter.len()).find(|i| worte.iter().enumerate().all(|(k, w)| rein.get(i + k).is_some_and(|x| x.to_lowercase() == *w)))
    };
    let label = [&["passport", "number"][..], &["reisepassnummer"], &["passnummer"], &["pasaporte"]].iter().find_map(|l| stelle(l).map(|i| i + l.len()));
    let mut a = Angaben::default();
    let im_text = rein.iter().position(|w| !gesucht.is_empty() && *w == gesucht);
    let mut verschieden: Vec<&String> = antraege.iter().map(|i| &rein[*i]).collect();
    verschieden.sort(); verschieden.dedup();
    if verschieden.len() > 1 && im_text.is_none() { return Err(Fehler::Mehrere); }
    let passstelle = im_text.or_else(|| label.and_then(|l| (l..rein.len().min(l + 40)).find(|i| nummer(&rein[*i], 6, 12))));
    if im_text.is_none() && !gesucht.is_empty() && passstelle.is_some() { return Err(Fehler::AndererPass); }
    a.pass = passstelle.map(|i| rein[i].clone());
    // Bei mehreren Anträgen (Gruppe) gehört zur Person die Nummer, die ihrer Passnummer am nächsten steht.
    a.antrag = antraege.iter().min_by_key(|i| passstelle.map_or(**i, |p| p.abs_diff(**i))).map(|i| rein[*i].clone());
    // Ablauf der Genehmigung, nicht des Passes: Bezeichnung ohne „Passport“ davor, Datum in der möglichen Spanne.
    let alle = daten(&woerter);
    let moeglich = |d: &NaiveDate| *d >= heute - Duration::days(3 * 366) && *d <= heute + Duration::days(2 * 366 + 1);
    let ab = if verschieden.len() > 1 { passstelle } else { None };
    let marken: Vec<usize> = (0..rein.len()).filter(|i| {
        let w = rein[*i].to_lowercase();
        (matches!(w.as_str(), "expires" | "ablaufdatum" | "vencimiento") || (w == "expiration" && rein.get(i + 1).is_none_or(|x| x == "DATE" || x == "OF" || !x.is_empty())))
            && !rein[i.saturating_sub(2)..*i].iter().any(|x| x.starts_with("PASS") || x.starts_with("REISEPASS"))
    }).map(|i| ab.unwrap_or(i)).collect();
    a.ablauf = marken.iter().find_map(|m| {
        let d: Vec<NaiveDate> = alle.iter().filter(|(i, d)| i > m && *i <= m + 40 && moeglich(d)).map(|(_, d)| *d).take(3).collect();
        d.iter().find(|d| **d >= heute).or_else(|| d.iter().max_by_key(|d| d.num_days_from_ce())).copied()
    });
    if a == Angaben::default() { return Err(Fehler::KeinEsta); }
    Ok(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(j: i32, m: u32, t: u32) -> NaiveDate { NaiveDate::from_ymd_opt(j, m, t).unwrap() }
    fn heute() -> NaiveDate { tag(2026, 12, 28) }
    fn eintrag(typ: &str, w: &[(&str, &str)]) -> Entry {
        let e = chrono::NaiveDateTime::default();
        let mut x = Entry { uuid: "u".into(), type_id: typ.into(), title: String::new(), values: Default::default(), design: None, attachments: vec![], tags: vec![],
            favorite: false, in_trash: false, created: e, modified: e, moved: None, folder: String::new(), protected: Default::default() };
        for (k, v) in w { x.set(k, v); }
        x
    }

    const TABELLE: &str = "Official ESTA Application\nAUTHORIZATION APPROVED\nName Date of Birth Application Number Passport Number Status Expires\nMUSTERFRAU, ERIKA Aug 12, 1983 AB12CD34EF56GH78 C01X00T47 Authorization Approved Dec 01, 2028";
    const LISTE: &str = "ESTA\nApplication Number: AB12CD34EF56GH78\nStatus: Authorization Approved\nExpiration Date: 03/05/2027\nPassport Number: C01X00T47\nPassport Issuance Date: 04/02/2020\nPassport Expiration Date: 04/01/2030\nDate of Birth: 08/12/1983";

    #[test]
    fn tabelle_und_liste_werden_gelesen() {
        let a = aus_text(TABELLE, "", heute()).unwrap();
        assert_eq!(a, Angaben { antrag: Some("AB12CD34EF56GH78".into()), pass: Some("C01X00T47".into()), ablauf: Some(tag(2028, 12, 1)) });
        let a = aus_text(LISTE, "c01x00t47", heute()).unwrap();
        assert_eq!((a.pass.as_deref(), a.ablauf), (Some("C01X00T47"), Some(tag(2027, 3, 5))), "Ablauf des Passes statt des ESTA genommen");
    }

    #[test]
    fn passablauf_vor_dem_esta_stoert_nicht() {
        let t = LISTE.replace("Expiration Date: 03/05/2027\nPassport Number", "Passport Number") + "\nExpiration Date: 03/05/2027";
        assert_eq!(aus_text(&t, "", heute()).unwrap().ablauf, Some(tag(2027, 3, 5)));
        assert_eq!(aus_text(&LISTE.replace("Expiration Date: 03/05/2027\n", ""), "", heute()).unwrap().ablauf, None, "Passablauf als ESTA-Ablauf ausgegeben");
    }

    #[test]
    fn fremde_und_offene_antraege() {
        assert_eq!(aus_text("Rechnung Nr. 123456789 vom 01.02.2026", "", heute()), Err(Fehler::KeinEsta));
        assert_eq!(aus_text(&TABELLE.replace("AUTHORIZATION APPROVED", "").replace("Authorization Approved", "Travel Not Authorized"), "", heute()), Err(Fehler::NichtBewilligt));
        assert_eq!(aus_text(&TABELLE.replace("AUTHORIZATION APPROVED", "").replace("Authorization Approved", "Authorization Pending"), "", heute()), Err(Fehler::Offen));
        assert_eq!(aus_text(TABELLE, "X9999999", heute()), Err(Fehler::AndererPass));
        let gruppe = format!("{TABELLE}\nMUSTERMANN, MAX Jan 02, 1980 ZZ12CD34EF56GH99 C02X00T48 Authorization Approved Nov 15, 2028");
        assert_eq!(aus_text(&gruppe, "", heute()), Err(Fehler::Mehrere));
        let a = aus_text(&gruppe, "C02X00T48", heute()).unwrap();
        assert_eq!((a.antrag.as_deref(), a.ablauf), (Some("ZZ12CD34EF56GH99"), Some(tag(2028, 11, 15))));
        assert_eq!(pdf_text(b"kein pdf"), Err(Fehler::Unlesbar));
    }

    /// Erfundene Seiten, mit Edge als PDF gedruckt (Tabelle wie auf der ESTA-Seite und „Bezeichnung: Wert“).
    #[test]
    fn gedruckte_pdf_seiten() {
        for b in [&include_bytes!("proben/esta tabelle.pdf")[..], include_bytes!("proben/esta liste.pdf")] {
            let a = aus_pdf(b, "", heute()).unwrap();
            assert_eq!(a, Angaben { antrag: Some("AB12CD34EF56GH78".into()), pass: Some("C01X00T47".into()), ablauf: Some(tag(2028, 12, 1)) });
        }
    }

    #[test]
    fn datumsformen() {
        let d = |t: &str| daten(&t.split_whitespace().collect::<Vec<_>>()).first().map(|x| x.1);
        for t in ["Dec 01, 2028", "December 1, 2028", "01 Dec 2028", "12/01/2028", "2028-12-01", "01.12.2028", "01-DEC-2028", "1. Dezember 2028"] { assert_eq!(d(t), Some(tag(2028, 12, 1)), "{t}"); }
        assert_eq!(d("31/12/2028"), Some(tag(2028, 12, 31)));
        assert_eq!(d("99/99/2028"), None);
    }

    #[test]
    fn regeln_zum_eintrag() {
        let t = |k: &str, a: &[(&str, &str)]| format!("{k}{}", a.iter().map(|(_, v)| format!("|{v}")).collect::<String>());
        let mut e = eintrag("visa", &[("Visa Type", "ESTA"), ("Passport Number", "C01X00T47"), ("Expiry Date", "01.12.2028")]);
        assert!(ist_esta(&e) && !ist_esta(&eintrag("visa", &[("Visa Type", "Festaufenthalt")])));
        let z = |e: &Entry, l: &[Entry]| zeilen(e, l, heute(), &t);
        assert_eq!(z(&e, &[])[0].wert, "estaUsable|01.12.2028");
        let pass = |bis: &str| vec![eintrag("passport", &[("Document Number", "C01X00T47"), ("Expiry Date", bis)])];
        assert_eq!(z(&e, &pass("01.06.2027"))[0].wert, "estaUsable|01.06.2027", "Pass läuft vor dem ESTA ab");
        assert!(z(&e, &pass("01.06.2027"))[0].warn.starts_with("estaPassFirst"));
        assert!(z(&e, &pass("01.06.2026"))[0].warn.starts_with("estaPassExpired"));
        e.set(F_EINREISE, "20.12.2026");
        assert_eq!(z(&e, &[])[1].wert, "estaLeaveByText|19.03.2027|81", "90 Tage einschließlich Einreisetag");
        e.set(F_EINREISE, "01.01.2026");
        assert_eq!(z(&e, &[])[1].label, "estaStay", "vergangener Aufenthalt wird nicht mehr gezeigt");
        e.set(F_SPERRE, "true");
        assert_eq!(z(&e, &[])[0].warn, "estaBlocked");
        e.set(F_SPERRE, ""); e.set("Expiry Date", "01.12.2025");
        assert!(z(&e, &[])[0].warn.starts_with("estaExpired"));
        let mut leer = eintrag("visa", &[("Visa Type", "esta"), ("Entries", "single")]);
        ergaenzen(&mut leer, "90 Tage");
        assert_eq!((leer.get("Issuing State"), leer.get("Entries"), leer.get("Duration of Stay")), (Some("USA"), Some("single"), Some("90 Tage")));
    }
}
