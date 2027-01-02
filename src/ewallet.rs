//! Import aus Ilium eWallet über dessen eigenen Textexport („File → Save As → Text File“).
//!
//! Aufbau der Datei (UTF-8, CRLF):
//! ```text
//! Category: Bank
//!
//! Card BCP Visa
//! Card Provider BCP
//! Card Number 4111 1111 1111 1111
//! Card Notes
//!
//! Notiztext, auch mehrzeilig
//!
//! Card Nächste Karte
//! ```
//! Bezeichnung und Wert trennt nur ein Leerzeichen, Bezeichnungen enthalten selbst Leerzeichen
//! („User Name“). Deshalb: bekannte eWallet-Bezeichnungen zuerst, dann Bezeichnungen, die in der
//! Datei mehrfach vorkommen; was sich so nicht sicher trennen lässt, kommt unverändert in die Notiz.
//! Leere Felder exportiert eWallet nicht, Unterkategorien stehen flach als eigene „Category:“.

use crate::import::Match;
use crate::templates;
use crate::types::{FieldDef, EXTRA_FIELDS_KEY};
use crate::vault::{Entry, ImportOp, Vault};
use std::collections::HashMap;

/// Bezeichnungen der eingebauten eWallet-Vorlagen (in der Datei so geschrieben).
const KNOWN: &[&str] = &[
    // Kreditkarte
    "Card Provider", "Credit Card Type", "Card Number", "Expiration Date", "PIN", "Name on Card", "Phone Number",
    "Start Date", "3-digit CVC#", "4-digit CID#", "CVC", "URL", "User Name", "Password",
    // Bankkonto
    "Bank Name", "Telephone", "Account Type", "Account Number", "Other Information", "Sort Code", "SWIFT Code",
    "ABA/Routing", "PIN2", "IBAN", "BIC",
    // Passwort
    "System", "Other",
    // Allgemein
    "Title", "Info1", "Info2", "Info3", "Info4", "Info5", "Info6",
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EwCard {
    pub category: String,
    pub name: String,
    /// (Bezeichnung, Wert) in Dateireihenfolge.
    pub fields: Vec<(String, String)>,
    /// Notiz der Karte („Card Notes“) bzw. Text einer Notizkarte.
    pub notes: String,
    /// Zeilen ohne sicher erkennbare Bezeichnung (kommen unverändert in die Notiz).
    pub loose: Vec<String>,
    /// Notizkarte (Vorlage „Note Card“).
    pub note_card: bool,
}

#[derive(Default)]
struct Raw { category: String, name: String, lines: Vec<String>, notes: Vec<String>, note_card: bool }

/// Textexport lesen. Fehler, wenn die Datei nicht wie ein eWallet-Export aussieht.
pub fn parse(text: &str) -> Result<Vec<EwCard>, String> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    if !lines.iter().any(|l| l.starts_with("Category: ")) || !lines.iter().any(|l| l.starts_with("Card ")) {
        return Err(crate::i18n::t("errNoEwalletExport"));
    }
    #[derive(PartialEq)]
    enum Mode { Out, Fields, Notes }
    let mut raws: Vec<Raw> = vec![];
    let mut cur: Option<Raw> = None;
    let mut category = String::new();
    let mut mode = Mode::Out;
    let mut blanks = 0usize; // Leerzeilen seit der letzten Textzeile
    let mut prev_blank = true;
    for l in lines {
        if l.trim().is_empty() {
            blanks += 1;
            prev_blank = true;
            continue;
        }
        let after_blank = prev_blank;
        prev_blank = false;
        let pending = std::mem::take(&mut blanks);
        if after_blank && l.starts_with("Category: ") {
            raws.extend(cur.take());
            category = l["Category: ".len()..].trim().to_string();
            mode = Mode::Out;
            continue;
        }
        if after_blank && l.starts_with("Card ") {
            raws.extend(cur.take());
            cur = Some(Raw { category: category.clone(), name: l["Card ".len()..].trim().to_string(), ..Default::default() });
            mode = Mode::Fields;
            continue;
        }
        let Some(c) = cur.as_mut() else { continue };
        match mode {
            Mode::Out => {}
            Mode::Fields if l == "Card Notes" => mode = Mode::Notes,
            Mode::Fields if c.note_card || (c.lines.is_empty() && (l == "Note" || l.starts_with("Note "))) => {
                // Notizkarte: alles bis zur nächsten Karte ist Text, auch Leerzeilen.
                if c.note_card {
                    for _ in 0..pending { c.notes.push(String::new()); }
                    c.notes.push(l.to_string());
                } else {
                    c.note_card = true;
                    c.notes.push(l.strip_prefix("Note").unwrap_or(l).trim_start().to_string());
                }
            }
            Mode::Fields => {
                // Nach einer Leerzeile kann nur ein mehrzeiliger Wert weitergehen.
                if after_blank && !c.lines.is_empty() {
                    let last = c.lines.last_mut().unwrap();
                    for _ in 0..pending { last.push('\n'); }
                    last.push('\n');
                    last.push_str(l);
                } else {
                    c.lines.push(l.to_string());
                }
            }
            Mode::Notes => {
                if !c.notes.is_empty() { for _ in 0..pending { c.notes.push(String::new()); } }
                c.notes.push(l.to_string());
            }
        }
    }
    raws.extend(cur.take());
    if raws.is_empty() { return Err(crate::i18n::t("errNoCardsFound")); }

    // Bezeichnungen, die in der Datei mehrfach vorkommen (bis 4 Wörter, Wert bleibt übrig).
    let mut counts: HashMap<String, usize> = HashMap::new();
    for r in &raws {
        for l in &r.lines {
            let first = l.split('\n').next().unwrap_or("");
            if KNOWN.iter().any(|k| starts_label(first, k)) { continue; }
            for p in prefixes(first) { *counts.entry(p).or_default() += 1; }
        }
    }
    let learned = |line: &str| -> Option<String> {
        let ps = prefixes(line);
        let first = ps.first()?;
        let n = *counts.get(first)?;
        if n < 2 { return None; }
        ps.iter().rev().find(|p| counts.get(*p) == Some(&n)).cloned()
    };

    Ok(raws.into_iter().map(|r| {
        let mut fields = vec![];
        let mut loose = vec![];
        for l in r.lines {
            let first = l.split('\n').next().unwrap_or("").to_string();
            let label = KNOWN.iter().filter(|k| starts_label(&first, k)).max_by_key(|k| k.len()).map(|k| k.to_string())
                .or_else(|| learned(&first));
            match label {
                Some(lb) => {
                    let value = l[lb.len()..].trim_start_matches(' ').to_string();
                    fields.push((lb, value));
                }
                None => loose.push(l),
            }
        }
        EwCard { category: r.category, name: r.name, fields, notes: trim_lines(r.notes), loose, note_card: r.note_card }
    }).collect())
}

fn starts_label(line: &str, label: &str) -> bool {
    line.len() > label.len() + 1 && line.starts_with(label) && line.as_bytes()[label.len()] == b' '
}

/// Wortpräfixe einer Zeile, die noch einen Wert übrig lassen („A“, „A B“, … höchstens 4 Wörter).
fn prefixes(line: &str) -> Vec<String> {
    let words: Vec<&str> = line.split(' ').collect();
    (1..words.len().min(5)).map(|n| words[..n].join(" ")).filter(|p| !p.is_empty()).collect()
}

fn trim_lines(mut v: Vec<String>) -> String {
    while v.last().is_some_and(|l| l.trim().is_empty()) { v.pop(); }
    while v.first().is_some_and(|l| l.trim().is_empty()) { v.remove(0); }
    v.join("\n")
}

// ---- Zuordnung zu Cardfold-Kartentypen -------------------------------------------------------

/// Ergebnis der Zuordnung einer eWallet-Karte.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mapped {
    pub type_id: String,
    pub title: String,
    pub category: String,
    /// Feldschlüssel → Wert (inklusive „Notes“).
    pub values: Vec<(String, String)>,
    /// Eigene Zusatzfelder (Bezeichnung aus eWallet).
    pub custom: Vec<FieldDef>,
}

fn has(c: &EwCard, labels: &[&str]) -> bool { c.fields.iter().any(|(l, _)| labels.contains(&l.as_str())) }

fn network_of(t: &str) -> Option<&'static str> {
    let t = t.to_lowercase();
    Some(if t.contains("visa") && t.contains("debit") { "visa_debit" }
        else if t.contains("visa") { "visa" }
        else if t.contains("debit") && t.contains("master") { "debit_mastercard" }
        else if t.contains("master") { "mastercard" }
        else if t.contains("maestro") { "maestro" }
        else if t.contains("american") || t.contains("amex") || t.contains("optima") { "amex" }
        else if t.contains("diners") { "diners" }
        else if t.contains("discover") { "discover" }
        else if t.contains("jcb") { "jcb" }
        else if t.contains("union") { "unionpay" }
        else if t.contains("giro") { "girocard" }
        else if t.contains("v pay") || t.contains("vpay") { "vpay" }
        else { return None })
}

/// eWallet-Datum (TT.MM.JJJJ, MM/TT/JJJJ, JJJJ-MM-TT, MM/JJ) → Kartenformat MM/JJ.
pub fn expiry(s: &str) -> Option<String> {
    let s = s.trim();
    let parts: Vec<&str> = s.split(['.', '/', '-']).map(str::trim).filter(|p| !p.is_empty()).collect();
    let (m, y) = match parts.as_slice() {
        [d, m, y] if s.contains('.') && d.len() <= 2 => (*m, *y),
        [y, m, _d] if s.contains('-') && y.len() == 4 => (*m, *y),
        [m, _d, y] if s.contains('/') => (*m, *y),
        [m, y] => (*m, *y),
        _ => return None,
    };
    templates::normalize_expiry(&format!("{m}/{y}"))
}

fn secret_label(l: &str) -> bool {
    let u = l.to_uppercase();
    ["PIN", "PASSWORD", "PASSWORT", "KENNWORT", "CVC", "CVV", "CID", "TAN", "PUK", "GEHEIM"].iter().any(|k| u.contains(k))
}

/// eWallet-Karte → Cardfold-Typ und Felder.
pub fn map(c: &EwCard) -> Mapped {
    let card = has(c, &["Card Number", "Credit Card Type", "Name on Card", "3-digit CVC#", "4-digit CID#", "Card Provider"]);
    let bank = !card && has(c, &["Bank Name", "Sort Code", "SWIFT Code", "ABA/Routing"]);
    let login = !card && !bank && has(c, &["User Name", "Password", "URL", "System"]);
    let get = |l: &str| c.fields.iter().find(|(k, _)| k == l).map(|(_, v)| v.as_str()).unwrap_or("");
    let mut m = Mapped { title: c.name.clone(), category: c.category.clone(), ..Default::default() };
    let put = |m: &mut Mapped, k: &str, v: &str| { if !v.trim().is_empty() { m.values.push((k.into(), v.trim().to_string())); } };
    let mut used: Vec<&str> = vec![];
    let take = |l: &'static str, used: &mut Vec<&str>| -> String { used.push(l); get(l).to_string() };

    if card {
        let kind_text = format!("{} {} {}", get("Credit Card Type"), c.name, get("Card Provider")).to_lowercase();
        let debit = ["debit", "maestro", "giro", "v pay", "vpay", "ec-karte", "ec karte"].iter().any(|k| kind_text.contains(k));
        // Ein Typ „Bankkarte“; die Kartenart steht im Feld.
        m.type_id = "credit_card".into();
        let pan = templates::digits(&take("Card Number", &mut used));
        let net = network_of(&take("Credit Card Type", &mut used)).or_else(|| templates::detect_network(&pan));
        put(&mut m, "Issuer", &take("Card Provider", &mut used));
        put(&mut m, "Card Kind", if debit { "debit" } else { "credit" });
        if let Some(n) = net { put(&mut m, "Network", n); }
        put(&mut m, "Card Number", &pan);
        put(&mut m, "Cardholder", &take("Name on Card", &mut used));
        for (from, to) in [("Expiration Date", "Expiry"), ("Start Date", "Valid From")] {
            let v = take(from, &mut used);
            match expiry(&v) { Some(e) => put(&mut m, to, &e), None if !v.is_empty() => { used.retain(|u| *u != from); } None => {} }
        }
        let cvvs = [take("3-digit CVC#", &mut used), take("4-digit CID#", &mut used), take("CVC", &mut used)];
        put(&mut m, "CVV", cvvs.iter().find(|x| !x.is_empty()).map(String::as_str).unwrap_or(""));
        put(&mut m, "PIN", &take("PIN", &mut used));
        put(&mut m, "Service Phone", &take("Phone Number", &mut used));
    } else if bank {
        m.type_id = "bank_account".into();
        put(&mut m, "Issuer", &take("Bank Name", &mut used));
        put(&mut m, "Service Phone", &take("Telephone", &mut used));
        let at = get("Account Type").to_lowercase();
        let kind = if at.contains("giro") || at.contains("check") || at.contains("corriente") { Some("checking") }
            else if at.contains("spar") || at.contains("saving") || at.contains("ahorro") { Some("savings") }
            else if at.contains("fest") || at.contains("deposit") || at.contains("plazo") { Some("deposit") }
            else if at.contains("kredit") || at.contains("loan") || at.contains("darlehen") { Some("loan") } else { None };
        if let Some(k) = kind { used.push("Account Type"); put(&mut m, "Account Type", k); }
        let acc = take("Account Number", &mut used);
        let compact: String = acc.chars().filter(|c| !c.is_whitespace()).collect();
        let is_iban = compact.len() >= 15 && compact[..2].chars().all(|c| c.is_ascii_alphabetic()) && compact[2..4].chars().all(|c| c.is_ascii_digit());
        if is_iban { put(&mut m, "IBAN", &compact.to_uppercase()); } else { put(&mut m, "Account Number", &acc); }
        put(&mut m, "IBAN", &crate::klickfeld::reiner_wert("iban", "", &take("IBAN", &mut used)));
        put(&mut m, "BIC", &take("SWIFT Code", &mut used));
        put(&mut m, "BIC", &take("BIC", &mut used));
        put(&mut m, "Bank Code", &take("Sort Code", &mut used));
    } else if login {
        m.type_id = "login".into();
        let sys = get("System");
        if sys.trim() == c.name.trim() { used.push("System"); }
    } else {
        m.type_id = "secure_note".into();
        if get("Title").trim() == c.name.trim() { used.push("Title"); }
    }
    if m.type_id != "secure_note" {
        put(&mut m, "URL", &take("URL", &mut used));
        put(&mut m, "UserName", &take("User Name", &mut used));
        put(&mut m, "Password", &take("Password", &mut used));
    }
    // Alles Übrige als eigenes Feld mit der eWallet-Bezeichnung.
    let taken: Vec<String> = m.values.iter().map(|(k, _)| k.clone()).collect();
    for (l, v) in &c.fields {
        if used.contains(&l.as_str()) || v.trim().is_empty() { continue; }
        let mut key = l.clone();
        let mut n = 2;
        while taken.contains(&key) || m.custom.iter().any(|f| f.key == key) || ["Title", "Notes"].contains(&key.as_str()) { key = format!("{l} ({n})"); n += 1; }
        let kind = if secret_label(l) { "secret" } else if v.contains('\n') { "multiline" } else { "text" };
        let mut f = FieldDef::custom(&key, kind);
        f.custom_label = Some(key.clone());
        m.custom.push(f);
        m.values.push((key, v.clone()));
    }
    let mut notes = c.notes.clone();
    if !c.loose.is_empty() {
        if !notes.is_empty() { notes.push_str("\n\n"); }
        notes.push_str(&c.loose.join("\n"));
    }
    put(&mut m, "Notes", &notes);
    m
}

// ---- Abgleich mit dem Tresor ------------------------------------------------------------------

pub struct EwRow {
    pub mapped: Mapped,
    pub m: Match,
    /// true = eWallet-Stand übernehmen, false = Cardfold behalten.
    pub take_ewallet: bool,
}

#[derive(Default)]
pub struct EwPlan {
    pub rows: Vec<EwRow>,
    /// Karten in der Datei.
    pub cards: usize,
    /// Karten mit Zeilen, die in die Notiz gewandert sind.
    pub loose: usize,
    /// In der Datei doppelt (gleiche Kategorie, gleicher Name, gleicher Inhalt).
    pub merged: usize,
}

impl EwPlan {
    pub fn count(&self, f: impl Fn(&EwRow) -> bool) -> usize { self.rows.iter().filter(|r| f(r)).count() }
    pub fn new_count(&self) -> usize { self.count(|r| r.m == Match::New) }
    pub fn same_count(&self) -> usize { self.count(|r| matches!(r.m, Match::Same { .. })) }
    pub fn differs_count(&self) -> usize { self.count(|r| matches!(r.m, Match::Differs { .. })) }
}

fn same_values(e: &Entry, m: &Mapped) -> bool {
    m.values.iter().all(|(k, v)| e.get(k).unwrap_or("") == v.as_str())
}

/// Karten mit dem Tresor abgleichen: gleicher Titel und gleicher Typ = dieselbe Karte.
pub fn plan(cards: Vec<EwCard>, entries: &[Entry]) -> EwPlan {
    let total = cards.len();
    let loose = cards.iter().filter(|c| !c.loose.is_empty()).count();
    let mut mapped: Vec<Mapped> = vec![];
    let mut merged = 0;
    for c in &cards {
        let m = map(c);
        if mapped.contains(&m) { merged += 1; continue; }
        mapped.push(m);
    }
    let rows = mapped.into_iter().map(|m| {
        let found = entries.iter().find(|e| e.type_id == m.type_id && e.title.trim().eq_ignore_ascii_case(m.title.trim()));
        let (mm, take) = match found {
            None => (Match::New, true),
            Some(e) if same_values(e, &m) => (Match::Same { uuid: e.uuid.clone(), card: false }, false),
            Some(e) => (Match::Differs { uuid: e.uuid.clone(), card: false, title: e.title.clone(), modified: e.modified }, true),
        };
        EwRow { mapped: m, m: mm, take_ewallet: take }
    }).collect();
    EwPlan { rows, cards: total, loose, merged }
}

/// Schritte für den Tresor: (Schritte, neu, aktualisiert, behalten).
/// `folder_for(Kategorie)` liefert den Ordner für neue Einträge.
pub fn build_ops(plan: &EwPlan, v: &mut Vault, live: &[Entry], mut folder_for: impl FnMut(&mut Vault, &str) -> String) -> (Vec<ImportOp>, usize, usize, usize) {
    let mut ops = vec![];
    let (mut created, mut updated, mut kept) = (0, 0, 0);
    for r in &plan.rows {
        let m = &r.mapped;
        match &r.m {
            Match::Same { .. } => {}
            Match::New => {
                let folder = folder_for(v, &m.category);
                let mut e = v.new_entry(&m.type_id);
                e.title = m.title.clone();
                e.folder = folder;
                write_values(&mut e, m);
                ops.push(ImportOp { entry: e, write: true, snapshot: false, old_passwords: vec![] });
                created += 1;
            }
            Match::Differs { uuid, .. } => {
                if !r.take_ewallet { kept += 1; continue; }
                let Some(mut e) = live.iter().find(|e| &e.uuid == uuid).cloned() else { continue };
                write_values(&mut e, m);
                e.modified = chrono::Utc::now().naive_utc();
                ops.push(ImportOp { entry: e, write: true, snapshot: true, old_passwords: vec![] });
                updated += 1;
            }
        }
    }
    (ops, created, updated, kept)
}

fn write_values(e: &mut Entry, m: &Mapped) {
    for (k, v) in &m.values { e.set(k, v); }
    if !m.custom.is_empty() {
        let mut defs = crate::types::parse_extra_fields(e.values.get(EXTRA_FIELDS_KEY).map(String::as_str));
        for f in &m.custom { if !defs.iter().any(|d| d.key == f.key) { defs.push(f.clone()); } }
        let json = serde_json::Value::Array(defs.iter().map(FieldDef::to_json).collect()).to_string();
        e.set(EXTRA_FIELDS_KEY, &json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXPORT: &str = include_str!("../testdata/ewallet-testexport.txt");

    #[test]
    fn parse_testexport() {
        let cards = parse(EXPORT).unwrap();
        let names: Vec<(&str, &str)> = cards.iter().map(|c| (c.category.as_str(), c.name.as_str())).collect();
        assert_eq!(names, vec![("Internet", "Testshop Äpfel & Birnen"), ("Foren", "Testforum"), ("My Cards", "Girokonto Testbank"),
                               ("My Cards", "Testbank Visa"), ("My Cards", "WLAN zu Hause")]);
        let shop = &cards[0];
        assert_eq!(shop.fields[1], ("User Name".into(), "erika@example.com".into()));
        assert_eq!(shop.notes, "Nur eine Zeile Notiz.");
        // „Sicherheitsfrage“ kommt nur einmal vor und ist keine eWallet-Bezeichnung → unverändert in die Notiz.
        assert_eq!(shop.loose, vec!["Sicherheitsfrage Lieblingsfarbe: Grün".to_string()]);
        let visa = &cards[3];
        assert_eq!(visa.notes, "Testkarte für den Import.\nZweite Zeile mit Umlauten äöüß und €, Komma; Semikolon \"Zitat\".");
        assert!(visa.fields.contains(&("Password".into(), "Kennwort;mit\"Sonderzeichen,äöü".into())));
        let wlan = &cards[4];
        assert!(wlan.note_card);
        assert_eq!(wlan.notes, "SSID: Testnetz\nSchlüssel: geheim-ABC-123\n\nNach Leerzeile: Router im Flur.");
        assert_eq!(cards[1].loose, vec!["Meine Kunden Nummer K-77".to_string()]);
    }

    #[test]
    fn map_types() {
        let cards = parse(EXPORT).unwrap();
        let m: Vec<Mapped> = cards.iter().map(map).collect();
        let val = |m: &Mapped, k: &str| m.values.iter().find(|(x, _)| x == k).map(|(_, v)| v.clone()).unwrap_or_default();
        assert_eq!(m[0].type_id, "login");
        assert_eq!(val(&m[0], "Password"), "Shop#Test42");
        assert_eq!(val(&m[0], "Other"), "Kundennummer 4711");
        assert!(val(&m[0], "Notes").ends_with("Sicherheitsfrage Lieblingsfarbe: Grün"));
        assert_eq!(m[2].type_id, "bank_account");
        assert_eq!(val(&m[2], "IBAN"), "DE89370400440532013000");
        assert_eq!(val(&m[2], "BIC"), "TESTDEFFXXX");
        assert_eq!(val(&m[2], "Account Type"), "checking");
        assert!(m[2].custom.iter().any(|f| f.key == "PIN" && f.protected));
        assert_eq!(m[3].type_id, "credit_card");
        assert_eq!(val(&m[3], "Card Number"), "4111111111111111");
        assert_eq!(val(&m[3], "Network"), "visa");
        assert_eq!(val(&m[3], "Expiry"), "12/29");
        assert_eq!(val(&m[3], "CVV"), "123");
        assert_eq!(val(&m[3], "Cardholder"), "ERIKA MUSTERFRAU");
        assert_eq!(m[4].type_id, "secure_note");
        assert!(val(&m[4], "Notes").contains("\n\nNach Leerzeile"));
        assert_eq!(m[1].type_id, "secure_note");
        assert_eq!(val(&m[1], "Info1"), "Mitglied seit 2019");
    }

    #[test]
    fn learned_labels_and_dates() {
        let t = "Category: A\n\nCard X\nMeine Nummer 1\n\nCard Y\nMeine Nummer 22\n";
        let c = parse(t).unwrap();
        assert_eq!(c[0].fields, vec![("Meine Nummer".to_string(), "1".to_string())]);
        assert_eq!(c[1].fields, vec![("Meine Nummer".to_string(), "22".to_string())]);
        assert_eq!(expiry("24.12.2029").as_deref(), Some("12/29"));
        assert_eq!(expiry("12/24/2029").as_deref(), Some("12/29"));
        assert_eq!(expiry("2029-07-01").as_deref(), Some("07/29"));
        assert_eq!(expiry("07/29").as_deref(), Some("07/29"));
        assert!(parse("url,username,password\n").is_err());
    }

    /// Ganzer Ablauf mit echtem Tresor, zweimal (zweiter Lauf ohne Dubletten). Pfad über CARDFOLD_IMPORT_TEST.
    #[test]
    fn with_vault() {
        let Some(dir) = std::env::var_os("CARDFOLD_IMPORT_TEST") else { return };
        let path = std::path::Path::new(&dir).join("eWallet-Importtest.kdbx");
        let _ = std::fs::remove_file(&path);
        let mut v = Vault::create(&path, "Test-Passwort 123!", "eWallet-Importtest").unwrap();
        let mut folders: HashMap<String, String> = HashMap::new();
        let mut run = |v: &mut Vault| {
            let (live, _) = v.entries();
            let p = plan(parse(EXPORT).unwrap(), &live);
            let counts = (p.new_count(), p.same_count(), p.differs_count());
            let (ops, c, u, k) = build_ops(&p, v, &live, |v, cat| {
                folders.entry(cat.to_string()).or_insert_with(|| v.create_folder(cat, "", "", None).unwrap()).clone()
            });
            v.import_batch(&ops).unwrap();
            (counts, (c, u, k))
        };
        assert_eq!(run(&mut v), ((5, 0, 0), (5, 0, 0)));
        drop(v);
        let mut v = Vault::open(&path, "Test-Passwort 123!").unwrap();
        assert_eq!(run(&mut v), ((0, 5, 0), (0, 0, 0)), "zweiter Lauf: alles schon vorhanden");
        let (live, _) = v.entries();
        assert_eq!(live.len(), 5);
        let visa = live.iter().find(|e| e.title == "Testbank Visa").unwrap();
        assert_eq!((visa.type_id.as_str(), visa.get("Card Number"), visa.get("Expiry")), ("credit_card", Some("4111111111111111"), Some("12/29")));
        let giro = live.iter().find(|e| e.title == "Girokonto Testbank").unwrap();
        assert_eq!(giro.get("PIN"), Some("9876"));
        assert!(giro.get(EXTRA_FIELDS_KEY).unwrap().contains("\"PIN\""));
    }
}
