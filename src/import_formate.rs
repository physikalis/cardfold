//! Exportdateien anderer Passwortprogramme lesen (nur PC): Firefox, Chrome/Edge (CSV), Bitwarden (CSV und
//! unverschlüsseltes JSON), 1Password (1PUX und CSV), KeePass 2 und KeePassXC (CSV). Das Format wird am
//! Inhalt erkannt. Ergebnis sind Anmeldungen (`Login`) und Einträge ohne Anmeldung (`Other`) für den Plan in
//! `import`. Nichts davon wird protokolliert.

use crate::import::{self, host_of, is_internal, parse_csv, Login, Other};
use chrono::{DateTime, NaiveDateTime};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quelle { Firefox, Chrome, Edge, Bitwarden, EinsPassword, KeePass, KeePassXC, Csv }

impl Quelle {
    /// Name des Programms (Eigenname, nicht übersetzt).
    pub fn name(self) -> &'static str {
        match self {
            Quelle::Firefox => "Firefox", Quelle::Chrome => "Chrome", Quelle::Edge => "Edge", Quelle::Bitwarden => "Bitwarden",
            Quelle::EinsPassword => "1Password", Quelle::KeePass => "KeePass", Quelle::KeePassXC => "KeePassXC", Quelle::Csv => "CSV",
        }
    }
    /// Ordner für neue Einträge: „<Quelle>-Import“.
    pub fn ordner(self) -> String { format!("{}-Import", self.name()) }
}

#[derive(Debug, PartialEq)]
pub enum Fehler {
    /// Format nicht erkannt.
    Unbekannt,
    /// Verschlüsselter bzw. kennwortgeschützter Export (Bitwarden).
    Verschluesselt,
}

#[derive(Debug)]
pub struct Gelesen {
    pub quelle: Quelle,
    pub logins: Vec<Login>,
    pub others: Vec<Other>,
    /// Einträge in der Datei.
    pub lines: usize,
    /// Übersprungen (ohne Passwort, browserintern, Papierkorb/Archiv).
    pub skipped: usize,
}

/// Datei erkennen und lesen. `name` = Dateiname (Chrome und Edge unterscheiden sich nur darin).
pub fn lesen(name: &str, bytes: &[u8]) -> Result<Gelesen, Fehler> {
    if bytes.starts_with(b"PK\x03\x04") {
        let daten = zip_datei(bytes, "export.data").ok_or(Fehler::Unbekannt)?;
        return eins_pux(&String::from_utf8_lossy(&daten));
    }
    let text = String::from_utf8_lossy(bytes);
    let t = text.trim_start_matches('\u{feff}').trim_start();
    if t.starts_with('{') {
        let j: Value = serde_json::from_str(t).map_err(|_| Fehler::Unbekannt)?;
        if j.get("encrypted").and_then(Value::as_bool) == Some(true) || j.get("passwordProtected").and_then(Value::as_bool) == Some(true) {
            return Err(Fehler::Verschluesselt);
        }
        if j.get("items").is_some_and(Value::is_array) { return Ok(bitwarden_json(&j)); }
        if j.get("accounts").is_some_and(Value::is_array) { return eins_pux(t); }
        return Err(Fehler::Unbekannt);
    }
    csv(name, t)
}

// ---- Hilfen ---------------------------------------------------------------------------------

fn iso(s: &str) -> Option<NaiveDateTime> {
    let s = s.trim();
    if s.is_empty() { return None; }
    DateTime::parse_from_rfc3339(s).ok().map(|d| d.naive_utc())
        .or_else(|| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").ok())
        .or_else(|| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").ok())
}

fn secs(v: Option<&Value>) -> Option<NaiveDateTime> {
    let n = v?.as_i64().filter(|n| *n > 0)?;
    // Millisekunden oder Sekunden
    if n > 100_000_000_000 { DateTime::from_timestamp_millis(n) } else { DateTime::from_timestamp(n, 0) }.map(|d| d.naive_utc())
}

fn s(v: &Value, k: &str) -> String { v.get(k).and_then(Value::as_str).unwrap_or("").to_string() }

/// Einmalkennwort als `otpauth://`-Adresse (wie KeePassXC); ein bloßes Geheimnis (Base32) wird eingepackt.
pub fn otp_uri(roh: &str, titel: &str, user: &str) -> String {
    let r = roh.trim();
    if r.is_empty() { return String::new(); }
    if r.to_lowercase().starts_with("otpauth://") || r.to_lowercase().starts_with("steam://") { return r.to_string(); }
    let geheim: String = r.chars().filter(|c| !c.is_whitespace() && *c != '-').collect::<String>().to_uppercase();
    let enc = |x: &str| x.chars().map(|c| if c.is_ascii_alphanumeric() || "-._~".contains(c) { c.to_string() } else { c.to_string().bytes().map(|b| format!("%{b:02X}")).collect() }).collect::<String>();
    let label = if user.is_empty() { enc(titel) } else { format!("{}:{}", enc(titel), enc(user)) };
    format!("otpauth://totp/{label}?secret={geheim}&period=30&digits=6&issuer={}", enc(titel))
}

fn login(url: &str, user: &str, pw: &str) -> Login {
    let url = url.trim().to_string();
    Login { host: host_of(&url), url, user: user.trim().to_string(), password: pw.to_string(), ..Default::default() }
}

/// Netz der Karte aus der Angabe des anderen Programms (Auswahl von „Network“).
fn netz(brand: &str) -> Option<&'static str> {
    let b = brand.to_lowercase().replace([' ', '-', '_'], "");
    Some(match b.as_str() {
        "visa" => "visa", "mastercard" | "mc" => "mastercard", "amex" | "americanexpress" => "amex", "maestro" => "maestro",
        "discover" => "discover", "dinersclub" | "diners" => "diners", "jcb" => "jcb", "unionpay" => "unionpay", "" => return None, _ => "other",
    })
}

/// Ablauf „MM/JJ“ aus Monat und Jahr.
fn ablauf(monat: &str, jahr: &str) -> String {
    let (m, j) = (monat.trim().parse::<u32>().unwrap_or(0), jahr.trim());
    if !(1..=12).contains(&m) || j.len() < 2 { return String::new(); }
    format!("{m:02}/{}", &j[j.len() - 2..])
}

// ---- CSV ------------------------------------------------------------------------------------

/// Spaltensuche ohne Groß/klein und Leerzeichen.
struct Kopf(Vec<String>);
impl Kopf {
    fn neu(h: &[String]) -> Kopf { Kopf(h.iter().map(|x| x.trim().to_lowercase().replace([' ', '_'], "")).collect()) }
    fn hat(&self, n: &str) -> bool { self.0.iter().any(|x| x == n) }
    fn idx(&self, namen: &[&str]) -> Option<usize> { namen.iter().find_map(|n| self.0.iter().position(|x| x == n)) }
}

fn csv(name: &str, text: &str) -> Result<Gelesen, Fehler> {
    let rows = parse_csv(text);
    let Some((head, body)) = rows.split_first() else { return Err(Fehler::Unbekannt) };
    let k = Kopf::neu(head);
    let get = |r: &Vec<String>, i: Option<usize>| i.and_then(|i| r.get(i)).cloned().unwrap_or_default();
    let quelle = if k.hat("loginuri") && k.hat("loginpassword") { Quelle::Bitwarden }
        else if k.hat("group") && k.hat("title") && k.hat("password") && (k.hat("totp") || k.hat("lastmodified")) { Quelle::KeePassXC }
        else if k.hat("account") && k.hat("loginname") && k.hat("password") { Quelle::KeePass }
        else if k.hat("title") && k.hat("username") && k.hat("password") && (k.hat("group") || k.hat("username")) && k.hat("url") && !k.hat("otpauth") && !k.hat("archived") && !k.hat("favorite") { Quelle::KeePass }
        else if k.hat("title") && k.hat("password") && (k.hat("url") || k.hat("website")) { Quelle::EinsPassword }
        else if k.hat("url") && k.hat("username") && k.hat("password") && (k.hat("httprealm") || k.hat("formactionorigin") || k.hat("timepasswordchanged")) { Quelle::Firefox }
        else if k.hat("name") && k.hat("url") && k.hat("username") && k.hat("password") { if name.to_lowercase().contains("edge") { Quelle::Edge } else { Quelle::Chrome } }
        else if k.idx(&["url", "origin"]).is_some() && k.hat("username") && k.hat("password") { Quelle::Csv }
        else { return Err(Fehler::Unbekannt) };
    if quelle == Quelle::Firefox || quelle == Quelle::Csv {
        let (logins, lines, skipped) = import::read_logins(text).map_err(|_| Fehler::Unbekannt)?;
        return Ok(Gelesen { quelle, logins, others: vec![], lines, skipped });
    }
    let (mut logins, mut others, mut skipped) = (vec![], vec![], 0);
    for r in body {
        match quelle {
            Quelle::Chrome | Quelle::Edge => {
                let url = get(r, k.idx(&["url"]));
                let pw = get(r, k.idx(&["password"]));
                if pw.is_empty() || is_internal(&url) || host_of(&url).is_empty() { skipped += 1; continue; }
                let mut l = login(&url, &get(r, k.idx(&["username"])), &pw);
                l.notes = get(r, k.idx(&["note", "notes"]));
                logins.push(l);
            }
            Quelle::Bitwarden => {
                let typ = get(r, k.idx(&["type"])).to_lowercase();
                let titel = get(r, k.idx(&["name"]));
                let notes = get(r, k.idx(&["notes"]));
                let group: Vec<String> = ordnerpfad(&get(r, k.idx(&["folder"])));
                let fav = get(r, k.idx(&["favorite"])) == "1";
                // „fields“: je Zeile „Name: Wert“
                let extra: Vec<(String, String, bool)> = get(r, k.idx(&["fields"])).lines().filter_map(|z| z.split_once(": ").map(|(a, b)| (a.trim().to_string(), b.to_string(), false))).collect();
                if typ == "note" {
                    others.push(Other { type_id: "secure_note".into(), title: titel, values: vec![("Notes".into(), notes)], extra, group, favorite: fav, ..Default::default() });
                    continue;
                }
                let pw = get(r, k.idx(&["loginpassword"]));
                if pw.is_empty() { skipped += 1; continue; }
                let uris: Vec<String> = get(r, k.idx(&["loginuri"])).split(',').map(|u| u.trim().to_string()).filter(|u| !u.is_empty()).collect();
                let user = get(r, k.idx(&["loginusername"]));
                let mut l = login(uris.first().map_or("", |u| u.as_str()), &user, &pw);
                l.title = titel.clone();
                l.notes = notes;
                l.otp = otp_uri(&get(r, k.idx(&["logintotp"])), &titel, &user);
                l.group = group;
                l.favorite = fav;
                l.extra = extra;
                for (i, u) in uris.iter().enumerate().skip(1) { l.extra.push((format!("URL {}", i + 1), u.clone(), false)); }
                logins.push(l);
            }
            Quelle::KeePass | Quelle::KeePassXC => {
                let pw = get(r, k.idx(&["password"]));
                let titel = get(r, k.idx(&["title", "account"]));
                let user = get(r, k.idx(&["username", "loginname"]));
                let notes = get(r, k.idx(&["notes", "comments"]));
                let url = get(r, k.idx(&["url", "website"]));
                // Pfad ohne die Wurzelgruppe (KeePassXC: „Passwörter/E-Mail“)
                let mut group = ordnerpfad(&get(r, k.idx(&["group"])));
                if quelle == Quelle::KeePassXC && !group.is_empty() { group.remove(0); }
                if pw.is_empty() {
                    if titel.trim().is_empty() && notes.trim().is_empty() { skipped += 1; continue; }
                    let mut values = vec![("Notes".to_string(), notes)];
                    if !user.is_empty() { values.push(("UserName".into(), user)); }
                    others.push(Other { type_id: "secure_note".into(), title: titel, values, group, created: iso(&get(r, k.idx(&["created"]))), ..Default::default() });
                    continue;
                }
                let mut l = login(&url, &user, &pw);
                if is_internal(&url) { skipped += 1; continue; }
                l.title = titel.clone();
                l.notes = notes;
                l.otp = otp_uri(&get(r, k.idx(&["totp"])), &titel, &user);
                l.group = group;
                l.created = iso(&get(r, k.idx(&["created"])));
                l.changed = iso(&get(r, k.idx(&["lastmodified"]))).or(l.created);
                logins.push(l);
            }
            Quelle::EinsPassword => {
                if get(r, k.idx(&["archived"])) == "true" { skipped += 1; continue; }
                let pw = get(r, k.idx(&["password"]));
                let titel = get(r, k.idx(&["title"]));
                let notes = get(r, k.idx(&["notes", "notesplain"]));
                if pw.is_empty() {
                    if titel.trim().is_empty() && notes.trim().is_empty() { skipped += 1; continue; }
                    others.push(Other { type_id: "secure_note".into(), title: titel, values: vec![("Notes".into(), notes)], ..Default::default() });
                    continue;
                }
                let user = get(r, k.idx(&["username"]));
                let mut l = login(&get(r, k.idx(&["url", "website"])), &user, &pw);
                l.title = titel.clone();
                l.notes = notes;
                l.otp = otp_uri(&get(r, k.idx(&["otpauth", "onetimepassword"])), &titel, &user);
                l.favorite = get(r, k.idx(&["favorite"])) == "true";
                l.tags = get(r, k.idx(&["tags"])).split([',', ';']).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
                logins.push(l);
            }
            Quelle::Firefox | Quelle::Csv => {}
        }
    }
    Ok(Gelesen { quelle, logins, others, lines: body.len(), skipped })
}

fn ordnerpfad(p: &str) -> Vec<String> { p.split(['/', '\\']).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect() }

// ---- Bitwarden JSON -------------------------------------------------------------------------

fn bitwarden_json(j: &Value) -> Gelesen {
    let ordner: std::collections::HashMap<String, String> = j.get("folders").and_then(Value::as_array).map(|a| a.iter().map(|f| (s(f, "id"), s(f, "name"))).collect()).unwrap_or_default();
    let items = j.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    let (mut logins, mut others, mut skipped) = (vec![], vec![], 0);
    for it in &items {
        if it.get("deletedDate").is_some_and(|d| !d.is_null()) { skipped += 1; continue; }
        let titel = s(it, "name");
        let notes = s(it, "notes");
        let group = it.get("folderId").and_then(Value::as_str).and_then(|id| ordner.get(id)).map(|n| ordnerpfad(n)).unwrap_or_default();
        let fav = it.get("favorite").and_then(Value::as_bool).unwrap_or(false);
        let created = it.get("creationDate").and_then(Value::as_str).and_then(iso);
        let mut extra: Vec<(String, String, bool)> = it.get("fields").and_then(Value::as_array).map(|a| a.iter().filter(|f| f.get("type").and_then(Value::as_i64) != Some(3))
            .map(|f| (s(f, "name"), f.get("value").filter(|v| !v.is_null()).map(|v| v.as_str().map(String::from).unwrap_or_else(|| v.to_string())).unwrap_or_default(), f.get("type").and_then(Value::as_i64) == Some(1))).collect()).unwrap_or_default();
        match it.get("type").and_then(Value::as_i64).unwrap_or(0) {
            1 => {
                let lg = it.get("login").cloned().unwrap_or(Value::Null);
                let pw = s(&lg, "password");
                if pw.is_empty() { skipped += 1; continue; }
                let uris: Vec<String> = lg.get("uris").and_then(Value::as_array).map(|a| a.iter().map(|u| s(u, "uri")).filter(|u| !u.is_empty()).collect()).unwrap_or_default();
                let user = s(&lg, "username");
                let mut l = login(uris.first().map_or("", |u| u.as_str()), &user, &pw);
                l.title = titel.clone();
                l.notes = notes;
                l.otp = otp_uri(&s(&lg, "totp"), &titel, &user);
                l.group = group;
                l.favorite = fav;
                l.created = created;
                l.changed = lg.get("passwordRevisionDate").and_then(Value::as_str).and_then(iso)
                    .or_else(|| it.get("revisionDate").and_then(Value::as_str).and_then(iso)).or(created);
                // Frühere Passwörter (älteste zuerst) für den Verlauf
                let mut alt: Vec<(Option<NaiveDateTime>, String)> = it.get("passwordHistory").and_then(Value::as_array).map(|a| a.iter()
                    .map(|h| (h.get("lastUsedDate").and_then(Value::as_str).and_then(iso), s(h, "password"))).filter(|h| !h.1.is_empty() && h.1 != pw).collect()).unwrap_or_default();
                alt.sort_by_key(|h| h.0);
                l.older = alt.into_iter().map(|h| h.1).collect();
                for (i, u) in uris.iter().enumerate().skip(1) { extra.push((format!("URL {}", i + 1), u.clone(), false)); }
                l.extra = extra;
                logins.push(l);
            }
            2 => others.push(Other { type_id: "secure_note".into(), title: titel, values: vec![("Notes".into(), notes)], extra, group, created, favorite: fav, ..Default::default() }),
            3 => {
                let c = it.get("card").cloned().unwrap_or(Value::Null);
                let mut values = vec![("Card Number".to_string(), crate::klickfeld::reiner_wert("pan", "", &s(&c, "number")))];
                values.push(("Cardholder".into(), s(&c, "cardholderName")));
                values.push(("Expiry".into(), ablauf(&s(&c, "expMonth"), &s(&c, "expYear"))));
                values.push(("CVV".into(), s(&c, "code")));
                if let Some(n) = netz(&s(&c, "brand")) { values.push(("Network".into(), n.into())); }
                if !notes.is_empty() { values.push(("Notes".into(), notes)); }
                values.retain(|(_, v)| !v.is_empty());
                others.push(Other { type_id: "credit_card".into(), title: titel, values, extra, group, created, favorite: fav, ..Default::default() });
            }
            4 => {
                let d = it.get("identity").cloned().unwrap_or(Value::Null);
                let name: Vec<String> = ["title", "firstName", "middleName", "lastName"].iter().map(|k| s(&d, k)).filter(|x| !x.is_empty()).collect();
                let ort = [s(&d, "postalCode"), s(&d, "city")].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" ");
                let adresse: Vec<String> = [s(&d, "address1"), s(&d, "address2"), s(&d, "address3"), ort, s(&d, "state"), s(&d, "country")].into_iter().filter(|x| !x.is_empty()).collect();
                let mut values = vec![("Full Name".to_string(), name.join(" ")), ("Organization".into(), s(&d, "company")), ("Email".into(), s(&d, "email")),
                                      ("Phone".into(), s(&d, "phone")), ("Address".into(), adresse.join("\n")), ("Notes".into(), notes)];
                values.retain(|(_, v)| !v.is_empty());
                for (k, label, geheim) in [("ssn", "SSN", true), ("passportNumber", "Passport Number", false), ("licenseNumber", "License Number", false), ("username", "Username", false)] {
                    let v = s(&d, k);
                    if !v.is_empty() { extra.push((label.into(), v, geheim)); }
                }
                others.push(Other { type_id: "contact".into(), title: titel, values, extra, group, created, favorite: fav, ..Default::default() });
            }
            _ => { skipped += 1; }
        }
    }
    Gelesen { quelle: Quelle::Bitwarden, logins, others, lines: items.len(), skipped }
}

// ---- 1Password (1PUX) -----------------------------------------------------------------------

/// Text eines 1PUX-Feldwerts und ob er geschützt ist (concealed).
fn pux_wert(v: &Value) -> (String, bool, &'static str) {
    let Some(o) = v.as_object() else { return (String::new(), false, "") };
    let Some((art, w)) = o.iter().next() else { return (String::new(), false, "") };
    let text = match w {
        Value::String(x) => x.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Object(m) => {
            // E-Mail {email_address}, Adresse {street, city, zip, state, country}
            if let Some(e) = m.get("email_address").and_then(Value::as_str) { e.to_string() }
            else { ["street", "zip", "city", "state", "country"].iter().filter_map(|k| m.get(*k).and_then(Value::as_str)).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ") }
        }
        _ => String::new(),
    };
    let kind: &'static str = match art.as_str() { "concealed" => "concealed", "totp" => "totp", "monthYear" => "monthYear", "date" => "date", "creditCardType" => "cardType", _ => "" };
    (text, kind == "concealed", kind)
}

/// Abschnittsfeld: (Kennung, Bezeichnung, Wert, geschützt, Art).
type Feld = (String, String, String, bool, &'static str);

fn eins_pux(t: &str) -> Result<Gelesen, Fehler> {
    let j: Value = serde_json::from_str(t).map_err(|_| Fehler::Unbekannt)?;
    let accounts = j.get("accounts").and_then(Value::as_array).ok_or(Fehler::Unbekannt)?;
    let (mut logins, mut others, mut skipped, mut lines) = (vec![], vec![], 0, 0);
    for a in accounts {
        for v in a.get("vaults").and_then(Value::as_array).into_iter().flatten() {
            let tresor = v.get("attrs").map(|x| s(x, "name")).unwrap_or_default();
            for it in v.get("items").and_then(Value::as_array).into_iter().flatten() {
                lines += 1;
                if it.get("state").and_then(Value::as_str).is_some_and(|st| st != "active") { skipped += 1; continue; }
                let ov = it.get("overview").cloned().unwrap_or(Value::Null);
                let d = it.get("details").cloned().unwrap_or(Value::Null);
                let titel = s(&ov, "title");
                let notes = s(&d, "notesPlain");
                let group = if tresor.is_empty() { vec![] } else { vec![tresor.clone()] };
                let created = secs(it.get("createdAt"));
                let changed = secs(it.get("updatedAt"));
                let fav = it.get("favIndex").and_then(Value::as_i64).unwrap_or(0) > 0;
                let tags: Vec<String> = ov.get("tags").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                // Abschnittsfelder: (Kennung, Bezeichnung, Wert, geschützt, Art)
                let mut felder: Vec<Feld> = vec![];
                for sec in d.get("sections").and_then(Value::as_array).into_iter().flatten() {
                    for f in sec.get("fields").and_then(Value::as_array).into_iter().flatten() {
                        let (w, geheim, art) = pux_wert(f.get("value").unwrap_or(&Value::Null));
                        if w.is_empty() { continue; }
                        felder.push((s(f, "id"), s(f, "title"), w, geheim, art));
                    }
                }
                let otp = felder.iter().find(|f| f.4 == "totp").map(|f| f.2.clone()).unwrap_or_default();
                let nimm = |felder: &mut Vec<Feld>, ids: &[&str]| -> String {
                    match felder.iter().position(|f| ids.contains(&f.0.as_str())) { Some(i) => felder.remove(i).2, None => String::new() }
                };
                let rest = |felder: Vec<Feld>| -> Vec<(String, String, bool)> {
                    felder.into_iter().filter(|f| f.4 != "totp").map(|f| (if f.1.is_empty() { f.0 } else { f.1 }, f.2, f.3)).collect()
                };
                let kat = s(it, "categoryUuid");
                let url = s(&ov, "url");
                let mut user = String::new();
                let mut pw = String::new();
                for lf in d.get("loginFields").and_then(Value::as_array).into_iter().flatten() {
                    match lf.get("designation").and_then(Value::as_str) {
                        Some("username") => user = s(lf, "value"),
                        Some("password") => pw = s(lf, "value"),
                        _ => {}
                    }
                }
                if kat == "005" { pw = s(&d, "password"); }
                match kat.as_str() {
                    "001" | "005" => {
                        if pw.is_empty() { skipped += 1; continue; }
                        let mut l = login(&url, &user, &pw);
                        l.title = titel.clone();
                        l.notes = notes;
                        l.otp = otp_uri(&otp, &titel, &user);
                        l.group = group;
                        l.favorite = fav;
                        l.tags = tags;
                        l.created = created;
                        l.changed = changed.or(created);
                        let mut alt: Vec<(Option<NaiveDateTime>, String)> = d.get("passwordHistory").and_then(Value::as_array).map(|a| a.iter()
                            .map(|h| (secs(h.get("time")), s(h, "value"))).filter(|h| !h.1.is_empty() && h.1 != pw).collect()).unwrap_or_default();
                        alt.sort_by_key(|h| h.0);
                        l.older = alt.into_iter().map(|h| h.1).collect();
                        for u in ov.get("urls").and_then(Value::as_array).into_iter().flatten().skip(1) {
                            let x = s(u, "url");
                            if !x.is_empty() { l.extra.push((format!("URL {}", l.extra.len() + 2), x, false)); }
                        }
                        l.extra.extend(rest(felder));
                        logins.push(l);
                    }
                    "002" => {
                        let mut values = vec![("Card Number".to_string(), crate::klickfeld::reiner_wert("pan", "", &nimm(&mut felder, &["ccnum"])))];
                        values.push(("Cardholder".into(), nimm(&mut felder, &["cardholder"])));
                        let exp = nimm(&mut felder, &["expiry"]);
                        if exp.len() == 6 { values.push(("Expiry".into(), ablauf(&exp[4..], &exp[..4]))); }
                        values.push(("CVV".into(), nimm(&mut felder, &["cvv"])));
                        values.push(("PIN".into(), nimm(&mut felder, &["pin"])));
                        values.push(("Issuer".into(), nimm(&mut felder, &["bank"])));
                        if let Some(n) = netz(&nimm(&mut felder, &["type"])) { values.push(("Network".into(), n.into())); }
                        values.push(("Notes".into(), notes));
                        values.retain(|(_, v)| !v.is_empty());
                        others.push(Other { type_id: "credit_card".into(), title: titel, values, extra: rest(felder), group, created, favorite: fav, tags });
                    }
                    "004" => {
                        let name: Vec<String> = [nimm(&mut felder, &["firstname"]), nimm(&mut felder, &["initial"]), nimm(&mut felder, &["lastname"])].into_iter().filter(|x| !x.is_empty()).collect();
                        let mut values = vec![("Full Name".to_string(), name.join(" ")), ("Organization".into(), nimm(&mut felder, &["company"])),
                                              ("Email".into(), nimm(&mut felder, &["email"])), ("Phone".into(), nimm(&mut felder, &["defphone", "cellphone", "homephone"])),
                                              ("Address".into(), nimm(&mut felder, &["address"])), ("Notes".into(), notes)];
                        values.retain(|(_, v)| !v.is_empty());
                        others.push(Other { type_id: "contact".into(), title: titel, values, extra: rest(felder), group, created, favorite: fav, tags });
                    }
                    "109" => {
                        let mut values = vec![("SSID".to_string(), nimm(&mut felder, &["network_name"])), ("Password".into(), nimm(&mut felder, &["wireless_password"])),
                                              ("Router Admin Password".into(), nimm(&mut felder, &["password"])), ("Notes".into(), notes)];
                        values.retain(|(_, v)| !v.is_empty());
                        others.push(Other { type_id: "wifi".into(), title: titel, values, extra: rest(felder), group, created, favorite: fav, tags });
                    }
                    "100" => {
                        let mut values = vec![("License Key".to_string(), nimm(&mut felder, &["reg_code"])), ("Product".into(), nimm(&mut felder, &["product_version"])),
                                              ("Licensed To".into(), nimm(&mut felder, &["reg_name"])), ("Registered Email".into(), nimm(&mut felder, &["reg_email"])),
                                              ("Notes".into(), notes)];
                        values.retain(|(_, v)| !v.is_empty());
                        others.push(Other { type_id: "software_license".into(), title: titel, values, extra: rest(felder), group, created, favorite: fav, tags });
                    }
                    "101" => {
                        let mut values = vec![("IBAN".to_string(), crate::klickfeld::reiner_wert("iban", "", &nimm(&mut felder, &["iban"]))), ("Issuer".into(), nimm(&mut felder, &["bankName"])),
                                              ("Account Holder".into(), nimm(&mut felder, &["owner"])), ("Account Number".into(), nimm(&mut felder, &["accountNo"])),
                                              ("Bank Code".into(), nimm(&mut felder, &["routingNo"])), ("BIC".into(), nimm(&mut felder, &["swift"])), ("Notes".into(), notes)];
                        values.retain(|(_, v)| !v.is_empty());
                        others.push(Other { type_id: "bank_account".into(), title: titel, values, extra: rest(felder), group, created, favorite: fav, tags });
                    }
                    _ => {
                        // Notiz und alles andere: Notiz mit den Feldern als eigene Felder
                        if titel.trim().is_empty() && notes.trim().is_empty() && felder.is_empty() { skipped += 1; continue; }
                        let mut extra = rest(felder);
                        if !user.is_empty() { extra.insert(0, ("Username".into(), user, false)); }
                        if !pw.is_empty() { extra.insert(0, ("password".into(), pw, true)); }
                        others.push(Other { type_id: "secure_note".into(), title: titel, values: vec![("Notes".into(), notes)], extra, group, created, favorite: fav, tags });
                    }
                }
            }
        }
    }
    Ok(Gelesen { quelle: Quelle::EinsPassword, logins, others, lines, skipped })
}

// ---- ZIP (nur Lesen einer Datei) ------------------------------------------------------------

/// Inhalt einer Datei im ZIP-Archiv (gespeichert oder Deflate), über das zentrale Verzeichnis.
pub fn zip_datei(zip: &[u8], name: &str) -> Option<Vec<u8>> {
    let u16_at = |i: usize| -> Option<usize> { Some(u16::from_le_bytes(zip.get(i..i + 2)?.try_into().ok()?) as usize) };
    let u32_at = |i: usize| -> Option<usize> { Some(u32::from_le_bytes(zip.get(i..i + 4)?.try_into().ok()?) as usize) };
    // Ende des zentralen Verzeichnisses (am Dateiende, höchstens 64 KiB Kommentar)
    let start = zip.len().saturating_sub(22 + 65_535);
    let eocd = (start..zip.len().saturating_sub(21)).rev().find(|i| zip[*i..].starts_with(b"PK\x05\x06"))?;
    let (anzahl, mut p) = (u16_at(eocd + 10)?, u32_at(eocd + 16)?);
    for _ in 0..anzahl {
        if !zip.get(p..)?.starts_with(b"PK\x01\x02") { return None; }
        let (methode, csize, nlen, xlen, clen, lokal) = (u16_at(p + 10)?, u32_at(p + 20)?, u16_at(p + 28)?, u16_at(p + 30)?, u16_at(p + 32)?, u32_at(p + 42)?);
        let n = zip.get(p + 46..p + 46 + nlen)?;
        if n == name.as_bytes() {
            if !zip.get(lokal..)?.starts_with(b"PK\x03\x04") { return None; }
            let daten_ab = lokal + 30 + u16_at(lokal + 26)? + u16_at(lokal + 28)?;
            let daten = zip.get(daten_ab..daten_ab + csize)?;
            return match methode {
                0 => Some(daten.to_vec()),
                8 => miniz_oxide::inflate::decompress_to_vec(daten).ok(),
                _ => None,
            };
        }
        p += 46 + nlen + xlen + clen;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::{plan_mit, Match};

    fn testdatei(name: &str) -> Vec<u8> {
        std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdaten/import").join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    #[test]
    fn chrome_und_edge() {
        let g = lesen("Chrome Passwords.csv", &testdatei("chrome.csv")).unwrap();
        assert_eq!(g.quelle, Quelle::Chrome);
        assert_eq!((g.logins.len(), g.lines, g.skipped), (3, 4, 1));
        assert_eq!(g.logins[0].host, "shop.example.com");
        assert_eq!(g.logins[0].notes, "Kundennummer 4711");
        assert_eq!(lesen("Microsoft Edge Passwords.csv", &testdatei("chrome.csv")).unwrap().quelle, Quelle::Edge);
    }

    #[test]
    fn bitwarden_csv() {
        let g = lesen("bitwarden_export.csv", &testdatei("bitwarden.csv")).unwrap();
        assert_eq!(g.quelle, Quelle::Bitwarden);
        assert_eq!((g.logins.len(), g.others.len(), g.lines), (2, 1, 3));
        let l = &g.logins[0];
        assert_eq!((l.title.as_str(), l.user.as_str(), l.group.clone()), ("Testbank Online", "erika", vec!["Banken".to_string()]));
        assert!(l.otp.starts_with("otpauth://totp/Testbank%20Online:erika?secret=JBSWY3DPEHPK3PXP"), "{}", l.otp);
        assert_eq!(l.extra, vec![("Kundennummer".to_string(), "12345".to_string(), false), ("URL 2".to_string(), "https://app.testbank.example".to_string(), false)]);
        assert!(l.favorite);
        assert_eq!(g.others[0].type_id, "secure_note");
    }

    #[test]
    fn bitwarden_json_alle_arten() {
        let g = lesen("bitwarden_export.json", &testdatei("bitwarden.json")).unwrap();
        assert_eq!(g.quelle, Quelle::Bitwarden);
        assert_eq!((g.logins.len(), g.others.len(), g.lines, g.skipped), (2, 3, 5, 0));
        let l = g.logins.iter().find(|l| l.title == "Mail").unwrap();
        assert_eq!(l.older, vec!["Mail-alt-1".to_string(), "Mail-alt-2".to_string()]);
        assert_eq!(l.otp, "otpauth://totp/Mail:erika?secret=JBSWY3DPEHPK3PXP&issuer=Mail");
        assert!(l.extra.contains(&("PIN-Hinweis".to_string(), "geheim-123".to_string(), true)));
        assert!(l.changed.is_some());
        let k = g.others.iter().find(|o| o.type_id == "credit_card").unwrap();
        assert_eq!(k.values.iter().find(|v| v.0 == "Expiry").unwrap().1, "08/29");
        assert_eq!(k.values.iter().find(|v| v.0 == "Network").unwrap().1, "visa");
        assert_eq!(k.values[0], ("Card Number".to_string(), "4000056655665556".to_string()));
        let c = g.others.iter().find(|o| o.type_id == "contact").unwrap();
        assert_eq!(c.values.iter().find(|v| v.0 == "Full Name").unwrap().1, "Erika Musterfrau");
        assert!(c.extra.iter().any(|e| e.0 == "Passport Number"));
    }

    #[test]
    fn bitwarden_verschluesselt() {
        assert_eq!(lesen("x.json", br#"{"encrypted": true, "encKeyValidation_DO_NOT_EDIT": "2.x", "data": "2.abc"}"#).unwrap_err(), Fehler::Verschluesselt);
        assert_eq!(lesen("x.json", br#"{"passwordProtected": true, "salt": "x", "data": "y"}"#).unwrap_err(), Fehler::Verschluesselt);
        assert_eq!(lesen("x.json", br#"{"hallo": 1}"#).unwrap_err(), Fehler::Unbekannt);
        assert_eq!(lesen("x.txt", b"irgendwas\nohne Kopf").unwrap_err(), Fehler::Unbekannt);
    }

    #[test]
    fn einspassword_1pux_und_csv() {
        let g = lesen("1PasswordExport.1pux", &testdatei("1password.1pux")).unwrap();
        assert_eq!(g.quelle, Quelle::EinsPassword);
        assert_eq!((g.logins.len(), g.others.len(), g.lines, g.skipped), (2, 3, 6, 1));
        let l = g.logins.iter().find(|l| l.title == "Testbank Online").unwrap();
        assert_eq!((l.user.as_str(), l.password.as_str()), ("erika", "Bank-Kennwort-1"));
        assert!(l.otp.starts_with("otpauth://"));
        assert_eq!(l.older, vec!["Bank-alt".to_string()]);
        assert_eq!(l.group, vec!["Privat".to_string()]);
        assert!(l.extra.iter().any(|e| e.0 == "Sicherheitsfrage" && e.2));
        let k = g.others.iter().find(|o| o.type_id == "credit_card").unwrap();
        assert_eq!(k.values.iter().find(|v| v.0 == "Expiry").unwrap().1, "12/28");
        assert_eq!(k.values.iter().find(|v| v.0 == "Network").unwrap().1, "mastercard");
        assert!(g.others.iter().any(|o| o.type_id == "wifi" && o.values.iter().any(|v| v.0 == "SSID" && v.1 == "Musternetz")));
        // Dasselbe als export.data ohne ZIP
        let roh = zip_datei(&testdatei("1password.1pux"), "export.data").unwrap();
        assert_eq!(lesen("export.data", &roh).unwrap().logins.len(), 2);
        let c = lesen("1Password.csv", &testdatei("1password.csv")).unwrap();
        assert_eq!(c.quelle, Quelle::EinsPassword);
        assert_eq!((c.logins.len(), c.others.len(), c.skipped), (2, 1, 1));
        assert!(c.logins[0].otp.starts_with("otpauth://totp/"));
        assert_eq!(c.logins[1].tags, vec!["Arbeit".to_string(), "Wichtig".to_string()]);
    }

    #[test]
    fn keepass_beide() {
        let g = lesen("keepassxc.csv", &testdatei("keepassxc.csv")).unwrap();
        assert_eq!(g.quelle, Quelle::KeePassXC);
        assert_eq!((g.logins.len(), g.others.len(), g.lines), (3, 1, 4));
        let l = g.logins.iter().find(|l| l.title == "Router").unwrap();
        assert!(l.host.is_empty() && l.group.is_empty());
        let m = g.logins.iter().find(|l| l.title == "Mail").unwrap();
        assert_eq!(m.group, vec!["Internet".to_string(), "E-Mail".to_string()]);
        assert!(m.otp.starts_with("otpauth://totp/Mail"));
        assert_eq!(m.changed.map(|t| t.to_string()), Some("2024-03-05 10:20:30".to_string()));
        let k = lesen("keepass.csv", &testdatei("keepass2.csv")).unwrap();
        assert_eq!(k.quelle, Quelle::KeePass);
        assert_eq!((k.logins.len(), k.skipped), (2, 1));
        assert_eq!(k.logins[0].notes, "Zeile 1\nZeile 2");
    }

    #[test]
    fn firefox_weiter_erkannt() {
        let t = "\"url\",\"username\",\"password\",\"httpRealm\",\"formActionOrigin\",\"guid\",\"timeCreated\",\"timeLastUsed\",\"timePasswordChanged\"\n\
\"https://www.example.com\",\"erika\",\"alt\",,\"\",\"{1}\",\"1600000000000\",\"1600000000000\",\"1600000000000\"\n";
        let g = lesen("logins.csv", t.as_bytes()).unwrap();
        assert_eq!((g.quelle, g.logins.len()), (Quelle::Firefox, 1));
        assert_eq!(Quelle::Bitwarden.ordner(), "Bitwarden-Import");
    }

    #[test]
    fn otp_bloesses_geheimnis() {
        assert_eq!(otp_uri("jbsw y3dp ehpk 3pxp", "Mail", "erika@example.com"), "otpauth://totp/Mail:erika%40example.com?secret=JBSWY3DPEHPK3PXP&period=30&digits=6&issuer=Mail");
        assert_eq!(otp_uri("otpauth://totp/X?secret=A", "t", "u"), "otpauth://totp/X?secret=A");
        assert_eq!(otp_uri("  ", "t", "u"), "");
    }

    /// Plan: ohne Website über Titel und Benutzer, Karten und Notizen neu bzw. schon vorhanden.
    #[test]
    fn plan_ohne_website_und_sonstige() {
        let t = chrono::NaiveDate::from_ymd_opt(2026, 1, 2).unwrap().and_hms_opt(3, 4, 5).unwrap();
        let mk = |ty: &str, title: &str, vals: &[(&str, &str)]| crate::vault::Entry { uuid: format!("u-{title}"), type_id: ty.into(), title: title.into(),
            values: vals.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), design: None, attachments: vec![], tags: vec![], favorite: false,
            in_trash: false, created: t, modified: t, moved: None, folder: String::new(), protected: Default::default() };
        let live = vec![mk("login", "Router", &[("UserName", "admin"), ("Password", "alt")]), mk("secure_note", "WLAN-Gast", &[("Notes", "Gastnetz")])];
        let g = lesen("keepassxc.csv", &testdatei("keepassxc.csv")).unwrap();
        let mut others = g.others.clone();
        others.push(Other { type_id: "secure_note".into(), title: "wlan-gast".into(), values: vec![("Notes".into(), "Anderes Netz".into())], ..Default::default() });
        let p = plan_mit(g.logins, others, g.lines, g.skipped, &live, |e| e.type_id != "login");
        let r = p.rows.iter().find(|r| r.login.title == "Router").unwrap();
        assert!(matches!(r.m, Match::Differs { .. }));
        assert_eq!(p.others.iter().filter(|o| o.1).count(), 1);
        assert_eq!(p.other_new(), 1);
    }
}
