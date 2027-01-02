//! Import von Passwörtern (Firefox-CSV; weitere Formate liest `import_formate`), dublettenfrei.
//!
//! Schlüssel einer Anmeldung = Website (ohne „www.“) + Benutzername (ohne Groß/klein);
//! ohne Website zählt der Titel statt der Website.
//! Webzugänge von Karten (Kreditkarte, Konto, Versicherung …) haben Vorrang:
//! Passt eine Anmeldung zu einer Karte, wird sie nur dort eingetragen.

use crate::vault::{Entry, ImportOp, Vault};
use chrono::{DateTime, NaiveDateTime};
use std::collections::HashMap;

#[derive(Clone, Debug, Default)]
pub struct Login {
    pub url: String,
    pub host: String,
    pub user: String,
    pub password: String,
    pub created: Option<NaiveDateTime>,
    pub changed: Option<NaiveDateTime>,
    /// Ältere Passwörter derselben Anmeldung aus der Datei (älteste zuerst).
    pub older: Vec<String>,
    /// Titel aus dem anderen Programm (leer = Website).
    pub title: String,
    pub notes: String,
    /// Einmalkennwort wie bei KeePassXC (`otpauth://…`).
    pub otp: String,
    /// Ordner bzw. Gruppe im anderen Programm (Teile des Pfads).
    pub group: Vec<String>,
    /// Weitere Felder: (Name, Wert, geschützt).
    pub extra: Vec<(String, String, bool)>,
    pub favorite: bool,
    pub tags: Vec<String>,
}

/// Ein Eintrag ohne Anmeldung aus einem anderen Programm (Karte, Notiz, Identität …), wird nur neu angelegt.
#[derive(Clone, Debug, Default)]
pub struct Other {
    pub type_id: String,
    pub title: String,
    /// Felder des Cardfold-Typs; das erste dient zum Erkennen schon vorhandener Einträge.
    pub values: Vec<(String, String)>,
    /// Weitere Felder: (Name, Wert, geschützt).
    pub extra: Vec<(String, String, bool)>,
    pub group: Vec<String>,
    pub created: Option<NaiveDateTime>,
    pub favorite: bool,
    pub tags: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Match {
    /// Noch nicht in Cardfold.
    New,
    /// Schon vorhanden, gleiches Passwort.
    Same { uuid: String, card: bool },
    /// Vorhanden mit anderem Passwort.
    Differs { uuid: String, card: bool, title: String, modified: NaiveDateTime },
}

#[derive(Clone, Debug)]
pub struct Row {
    pub login: Login,
    pub m: Match,
    /// true = Firefox-Passwort übernehmen, false = Cardfold behalten.
    pub take_browser: bool,
    /// Gleicher Tag geändert: Wahl offen gelassen (Vorschlag: Cardfold behalten).
    pub undecided: bool,
}

#[derive(Default, Debug)]
pub struct Plan {
    pub rows: Vec<Row>,
    /// Einträge ohne Anmeldung: (Eintrag, schon vorhanden).
    pub others: Vec<(Other, bool)>,
    /// Zeilen in der Datei (ohne Kopfzeile).
    pub lines: usize,
    /// In der Datei selbst doppelt (zusammengefasst).
    pub merged: usize,
    /// Übersprungen: unvollständig oder browserintern.
    pub skipped: usize,
}

impl Plan {
    pub fn count(&self, f: impl Fn(&Row) -> bool) -> usize { self.rows.iter().filter(|r| f(r)).count() }
    pub fn new_count(&self) -> usize { self.count(|r| r.m == Match::New) + self.others.iter().filter(|o| !o.1).count() }
    pub fn same_count(&self) -> usize { self.count(|r| matches!(r.m, Match::Same { .. })) + self.others.iter().filter(|o| o.1).count() }
    /// Neue Einträge ohne Anmeldung (Karten, Notizen …).
    pub fn other_new(&self) -> usize { self.others.iter().filter(|o| !o.1).count() }
    pub fn differs_count(&self) -> usize { self.count(|r| matches!(r.m, Match::Differs { .. })) }
    pub fn card_count(&self) -> usize { self.count(|r| matches!(r.m, Match::Same { card: true, .. } | Match::Differs { card: true, .. })) }
}

// ---- CSV ----------------------------------------------------------------------------------

/// CSV nach RFC 4180: Anführungszeichen, verdoppelte "" und Zeilenumbrüche im Feld.
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rows = vec![];
    let mut row = vec![];
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') { field.push('"'); chars.next(); } else { quoted = false; }
            } else if c == '\r' && chars.peek() == Some(&'\n') {
                // Zeilenumbruch im Feld aus Windows-Exporten (CRLF) wie überall als \n speichern
            } else { field.push(c); }
            continue;
        }
        match c {
            '"' => quoted = true,
            ',' => row.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => { row.push(std::mem::take(&mut field)); rows.push(std::mem::take(&mut row)); }
            _ => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() { row.push(field); rows.push(row); }
    rows.retain(|r| !(r.len() == 1 && r[0].trim().is_empty()));
    rows
}

fn ms_time(s: &str) -> Option<NaiveDateTime> {
    let ms: i64 = s.trim().parse().ok().filter(|v| *v > 0)?;
    DateTime::from_timestamp_millis(ms).map(|d| d.naive_utc())
}

/// Liest die exportierte Datei. Fehler = Text für die Oberfläche.
pub fn read_logins(text: &str) -> Result<(Vec<Login>, usize, usize), String> {
    let rows = parse_csv(text);
    let Some((head, body)) = rows.split_first() else { return Err("empty".into()) };
    let col = |names: &[&str]| head.iter().position(|h| names.contains(&h.trim().to_lowercase().as_str()));
    let (Some(cu), Some(cn), Some(cp)) = (col(&["url", "origin"]), col(&["username", "login", "benutzername"]), col(&["password", "passwort"])) else {
        return Err("columns".into());
    };
    let (cc, cch) = (col(&["timecreated"]), col(&["timepasswordchanged"]));
    let get = |r: &Vec<String>, i: Option<usize>| i.and_then(|i| r.get(i)).map(|s| s.trim().to_string()).unwrap_or_default();
    let (mut out, mut skipped) = (vec![], 0);
    for r in body {
        let url = get(r, Some(cu));
        let password = r.get(cp).cloned().unwrap_or_default();
        let host = host_of(&url);
        if url.is_empty() || password.is_empty() || host.is_empty() || is_internal(&url) { skipped += 1; continue; }
        let changed = ms_time(&get(r, cch));
        let created = ms_time(&get(r, cc));
        out.push(Login { url, host, user: get(r, Some(cn)), password, created, changed: changed.or(created), ..Default::default() });
    }
    Ok((out, body.len(), skipped))
}

pub fn is_internal(url: &str) -> bool {
    let u = url.to_lowercase();
    u.starts_with("chrome://") || u.starts_with("about:") || u.starts_with("moz-extension://") || u.starts_with("chrome-extension://")
}

// ---- Adressen -----------------------------------------------------------------------------

/// Rechnername ohne Schema, Pfad, Benutzerteil und „www.“, klein geschrieben.
pub fn host_of(url: &str) -> String {
    let s = url.trim();
    let s = s.split_once("://").map(|(_, r)| r).unwrap_or(s);
    let s = s.split(['/', '?', '#']).next().unwrap_or("");
    let s = s.rsplit_once('@').map(|(_, h)| h).unwrap_or(s);
    let s = s.trim_end_matches('.').to_lowercase();
    s.strip_prefix("www.").map(String::from).unwrap_or(s)
}

/// Endungen, unter denen sich jeder einen eigenen Namen holen kann, außer den allgemeinen in `base_domain`. Auszug aus der
/// Public-Suffix-Liste (die ganze hat rund 10 000 Zeilen): Zwischenstufen der Länder und Anbieter, bei denen fremde Leute
/// Seiten mit eigener Anmeldung betreiben. Fehlt eine, gelten dort zwei Seiten als verwandt, die es nicht sind.
const ENDUNGEN: &str = " \
    mil.pe gouv.fr asso.fr gv.at priv.at ltd.uk plc.uk me.uk nhs.uk police.uk id.au asn.au govt.nz geek.nz gen.nz school.nz \
    ad.jp ed.jp go.jp gr.jp lg.jp ne.jp go.kr ne.kr pe.kr re.kr go.th in.th go.id web.id sch.id my.id biz.id art.br blog.br eco.br ind.br jus.br leg.br \
    gen.in firm.in ind.in nic.in res.in web.za law.za school.za mil.ar int.ar tur.ar mil.br mil.co gov.it k12.il muni.il go.ke ne.ke go.tz go.ug gc.ca on.ca qc.ca bc.ca ab.ca \
    biz.tr info.tr bel.tr k12.tr gen.tr web.tr name.tr gob.cl mil.cl mil.ec fin.ec info.ec mil.ve web.ve info.ve biz.pl info.pl waw.pl idv.tw idv.hk \
    github.io gitlab.io pages.dev workers.dev vercel.app netlify.app web.app firebaseapp.com appspot.com herokuapp.com onrender.com fly.dev \
    azurewebsites.net cloudapp.net blogspot.com wordpress.com weebly.com wixsite.com webflow.io myshopify.com neocities.org glitch.me repl.co surge.sh \
    duckdns.org no-ip.org ddns.net hopto.org zapto.org sytes.net dynu.net freeddns.org dyndns.org homeip.net myfritz.net synology.me diskstation.me myds.me \
    myqnapcloud.com spdns.de dnshome.de ngrok.io ngrok.app ngrok-free.app trycloudflare.com ts.net cloudfront.net ";

/// Registrierbare Domain: bcp.com.pe, example.co.uk, example.com, name.github.io.
pub fn base_domain(host: &str) -> String {
    let h = host.split(':').next().unwrap_or(host);
    if h.parse::<std::net::IpAddr>().is_ok() || !h.contains('.') { return h.to_string(); }
    let l: Vec<&str> = h.split('.').collect();
    let n = l.len();
    const SLD: [&str; 10] = ["com", "co", "org", "net", "gob", "gov", "edu", "ac", "nom", "or"];
    let zwei = l[n - 2..].join(".");
    let endung = (l[n - 1].len() == 2 && SLD.contains(&l[n - 2])) || ENDUNGEN.contains(&format!(" {zwei} "));
    // Dort steht noch eine Zwischenstufe vor dem Namen: dienst.a.run.app, schule.grafschaft.sch.uk
    let stufen = if ["run.app", "sch.uk"].contains(&zwei.as_str()) { 4 } else if endung { 3 } else { 2 };
    l[n - n.min(stufen)..].join(".")
}

fn norm_user(u: &str) -> String { u.trim().to_lowercase() }

/// Schlüssel einer Anmeldung: Website (ohne Website: „#“ + Titel) und Benutzername.
fn login_key(l: &Login) -> (String, String) {
    let site = if l.host.is_empty() { format!("#{}", l.title.trim().to_lowercase()) } else { l.host.clone() };
    (site, norm_user(&l.user))
}

// ---- Plan ---------------------------------------------------------------------------------

/// Gleiche Anmeldung mehrfach in der Datei → die zuletzt geänderte gilt, ältere Passwörter in den Verlauf.
pub fn dedupe(list: Vec<Login>) -> (Vec<Login>, usize) {
    let mut by_key: HashMap<(String, String), Vec<Login>> = HashMap::new();
    let mut order = vec![];
    for l in list {
        let k = login_key(&l);
        if !by_key.contains_key(&k) { order.push(k.clone()); }
        by_key.entry(k).or_default().push(l);
    }
    let mut merged = 0;
    let out = order.into_iter().map(|k| {
        let mut v = by_key.remove(&k).unwrap();
        merged += v.len() - 1;
        v.sort_by_key(|l| l.changed);
        let mut last = v.pop().unwrap();
        let mut older: Vec<String> = vec![];
        for l in v { if l.password != last.password && !older.contains(&l.password) { older.push(l.password); } }
        last.older = older;
        last
    }).collect();
    (out, merged)
}

/// Ordnet jede Anmeldung einem vorhandenen Eintrag zu. `is_card` sagt, ob ein Eintrag eine Karte
/// (kein reiner Login) ist. Karten zuerst, genaue Website vor gleicher Domain (nur bei Karten).
pub fn plan(logins: Vec<Login>, lines: usize, skipped: usize, entries: &[Entry], is_card: impl Fn(&Entry) -> bool) -> Plan {
    plan_mit(logins, vec![], lines, skipped, entries, is_card)
}

/// Wie `plan`, dazu Einträge ohne Anmeldung (gleicher Typ, Titel und erstes Feld = schon vorhanden).
pub fn plan_mit(logins: Vec<Login>, others: Vec<Other>, lines: usize, skipped: usize, entries: &[Entry], is_card: impl Fn(&Entry) -> bool) -> Plan {
    let (logins, merged) = dedupe(logins);
    // Anmeldungen ohne Website: gleicher Titel und Benutzername bei einem Eintrag ohne Website
    let ohne_url: Vec<(&Entry, String, String)> = entries.iter().filter(|e| e.get("URL").is_none_or(|u| host_of(u).is_empty()) && e.get("Password").is_some())
        .map(|e| (e, e.title.trim().to_lowercase(), norm_user(e.get("UserName").unwrap_or("")))).collect();
    struct Cand<'a> { e: &'a Entry, host: String, base: String, user: String, card: bool }
    let cands: Vec<Cand> = entries.iter().filter_map(|e| {
        let url = e.get("URL")?;
        let user = norm_user(e.get("UserName")?);
        let host = host_of(url);
        if host.is_empty() || user.is_empty() { return None; }
        Some(Cand { base: base_domain(&host), host, user, card: is_card(e), e })
    }).collect();
    let rows = logins.into_iter().map(|l| {
        let u = norm_user(&l.user);
        let base = base_domain(&l.host);
        let found: Option<(&Entry, bool)> = if l.host.is_empty() {
            let t = l.title.trim().to_lowercase();
            ohne_url.iter().find(|(_, et, eu)| !t.is_empty() && *et == t && *eu == u).map(|(e, _, _)| (*e, is_card(e)))
        } else {
            cands.iter().find(|c| c.card && c.host == l.host && c.user == u)
                .or_else(|| cands.iter().find(|c| !c.card && c.host == l.host && c.user == u))
                .or_else(|| cands.iter().find(|c| c.card && c.base == base && c.user == u)).map(|c| (c.e, c.card))
        };
        let (m, take_browser, undecided) = match found {
            None => (Match::New, true, false),
            Some((e, card)) if e.get("Password") == Some(l.password.as_str()) => (Match::Same { uuid: e.uuid.clone(), card }, false, false),
            Some((e, card)) => {
                let mine = e.modified;
                let (take, open) = match l.changed {
                    Some(t) if t.date() == mine.date() => (false, true),
                    Some(t) => (t > mine, false),
                    None => (false, true),
                };
                (Match::Differs { uuid: e.uuid.clone(), card, title: e.title.clone(), modified: mine }, take, open)
            }
        };
        Row { login: l, m, take_browser, undecided }
    }).collect();
    let others = others.into_iter().map(|o| {
        let t = o.title.trim().to_lowercase();
        let erstes = o.values.first().cloned();
        let da = entries.iter().any(|e| e.type_id == o.type_id && e.title.trim().to_lowercase() == t
            && erstes.as_ref().is_none_or(|(k, v)| e.get(k).map(str::trim) == Some(v.trim())));
        (o, da)
    }).collect();
    Plan { rows, others, lines, merged, skipped }
}

/// Weitere Felder als eigene Felder des Eintrags (Cardfold Fields), geschützte als „geheim“.
fn put_extra(e: &mut Entry, extra: &[(String, String, bool)]) {
    if extra.is_empty() { return; }
    let mut defs: Vec<crate::types::FieldDef> = crate::types::parse_extra_fields(e.values.get(crate::types::EXTRA_FIELDS_KEY).map(String::as_str));
    for (k, v, geheim) in extra {
        if v.trim().is_empty() || ["Title", "UserName", "Password", "URL", "Notes"].contains(&k.as_str()) { continue; }
        let mut key = k.trim().to_string();
        if key.is_empty() { continue; }
        // gleicher Name schon belegt: Nummer anhängen
        let mut n = 2;
        while e.values.contains_key(&key) { key = format!("{} {n}", k.trim()); n += 1; }
        e.set(&key, v);
        if !defs.iter().any(|d| d.key == key) {
            let kind = if *geheim { "secret" } else if v.contains('\n') { "multiline" } else { "text" };
            defs.push(crate::types::FieldDef::custom(&key, kind));
        }
    }
    if !defs.is_empty() {
        let json = serde_json::Value::Array(defs.iter().map(crate::types::FieldDef::to_json).collect()).to_string();
        e.set(crate::types::EXTRA_FIELDS_KEY, &json);
    }
}

/// Einmalkennwort als Feld „otp“ (wie KeePassXC), geschützt.
fn put_otp(e: &mut Entry, otp: &str) {
    if otp.trim().is_empty() { return; }
    e.set("otp", otp.trim());
    let mut defs = crate::types::parse_extra_fields(e.values.get(crate::types::EXTRA_FIELDS_KEY).map(String::as_str));
    if !defs.iter().any(|d| d.key == "otp") {
        let mut f = crate::types::FieldDef::custom("otp", "secret");
        f.custom_label = Some("TOTP".into());
        defs.push(f);
        e.set(crate::types::EXTRA_FIELDS_KEY, &serde_json::Value::Array(defs.iter().map(crate::types::FieldDef::to_json).collect()).to_string());
    }
}

/// Änderungen für den Tresor: (Schritte, neu, aktualisiert, behalten).
pub fn build_ops(plan: &Plan, v: &mut Vault, live: &[Entry], folder: &str) -> (Vec<ImportOp>, usize, usize, usize) {
    build_ops_mit(plan, v, live, |_, _| folder.to_string())
}

/// Wie `build_ops`; `ordner` liefert den Zielordner zum Gruppenpfad des anderen Programms.
pub fn build_ops_mit(plan: &Plan, v: &mut Vault, live: &[Entry], mut ordner: impl FnMut(&mut Vault, &[String]) -> String) -> (Vec<ImportOp>, usize, usize, usize) {
    let mut ops = vec![];
    let (mut created, mut updated, mut kept) = (0, 0, 0);
    for r in &plan.rows {
        let l = &r.login;
        match &r.m {
            Match::Same { .. } => {}
            Match::New => {
                let mut e = v.new_entry("login");
                e.title = if l.title.trim().is_empty() { l.host.clone() } else { l.title.trim().to_string() };
                e.set("URL", &l.url);
                e.set("UserName", &l.user);
                e.set("Password", &l.password);
                e.set("Notes", &l.notes);
                put_otp(&mut e, &l.otp);
                put_extra(&mut e, &l.extra);
                e.favorite = l.favorite;
                e.tags = l.tags.clone();
                e.folder = ordner(v, &l.group);
                if let Some(c) = l.created { e.created = c; }
                ops.push(ImportOp { entry: e, write: true, snapshot: false, old_passwords: l.older.clone() });
                created += 1;
            }
            Match::Differs { uuid, .. } => {
                let Some(mut e) = live.iter().find(|e| &e.uuid == uuid).cloned() else { continue };
                if r.take_browser {
                    // Nur das Passwort ändert sich – bei Karten bleibt alles andere, wie es ist.
                    e.set("Password", &l.password);
                    ops.push(ImportOp { entry: e, write: true, snapshot: true, old_passwords: vec![] });
                    updated += 1;
                } else {
                    let mut old = l.older.clone();
                    old.push(l.password.clone());
                    ops.push(ImportOp { entry: e, write: false, snapshot: false, old_passwords: old });
                    kept += 1;
                }
            }
        }
    }
    for (o, da) in &plan.others {
        if *da { continue; }
        let mut e = v.new_entry(&o.type_id);
        e.title = o.title.trim().to_string();
        for (k, val) in &o.values { e.set(k, val); }
        put_extra(&mut e, &o.extra);
        e.favorite = o.favorite;
        e.tags = o.tags.clone();
        e.folder = ordner(v, &o.group);
        if let Some(c) = o.created { e.created = c; }
        ops.push(ImportOp { entry: e, write: true, snapshot: false, old_passwords: vec![] });
        created += 1;
    }
    (ops, created, updated, kept)
}

/// Anmeldungen für Firefox (about:logins → „Aus Datei importieren“), Spalten wie Firefox' eigener Export.
/// Mit dabei sind alle Einträge mit Website und Passwort, auch Webzugänge von Karten.
/// Firefox übernimmt bei gleicher Website und gleichem Benutzernamen den neueren Stand (timePasswordChanged).
pub fn firefox_csv(entries: &[Entry]) -> (String, usize) {
    fn q(s: &str) -> String { format!("\"{}\"", s.replace('"', "\"\"")) }
    let mut out = String::from("\"url\",\"username\",\"password\",\"httpRealm\",\"formActionOrigin\",\"guid\",\"timeCreated\",\"timeLastUsed\",\"timePasswordChanged\"\r\n");
    let mut n = 0;
    for roh in entries {
        // KeePass-Feldverweise und Platzhalter: Firefox bekommt die aufgelösten Werte.
        let e = &crate::verweise::aufgeloest(entries, roh).0;
        let (Some(url), Some(pw)) = (e.get("URL"), e.get("Password")) else { continue };
        let url = url.trim();
        if url.is_empty() || is_internal(url) { continue; }
        let full = if url.contains("://") { url.to_string() } else { format!("https://{url}") };
        let origin = match full.find("://").map(|i| i + 3) {
            Some(s) => { let rest = &full[s..]; let end = rest.find(['/', '?', '#']).unwrap_or(rest.len()); format!("{}{}", &full[..s], &rest[..end]) }
            None => full.clone(),
        };
        let ms = |t: NaiveDateTime| t.and_utc().timestamp_millis().to_string();
        let user = e.get("UserName").unwrap_or("");
        out.push_str(&[q(&full), q(user), q(pw), String::new(), q(&origin), String::new(), q(&ms(e.created)), q(&ms(e.modified)), q(&ms(e.modified))].join(","));
        out.push_str("\r\n");
        n += 1;
    }
    (out, n)
}

/// Datei überschreiben, dann löschen (auf SSDs ohne Gewähr, dass nichts zurückbleibt).
pub fn wipe_file(p: &std::path::Path) -> std::io::Result<()> {
    use std::io::Write;
    let len = std::fs::metadata(p)?.len() as usize;
    {
        let mut f = std::fs::OpenOptions::new().write(true).open(p)?;
        f.write_all(&vec![0u8; len])?;
        f.sync_all()?;
    }
    std::fs::remove_file(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts() {
        assert_eq!(host_of("https://www.Example.com/login?x=1"), "example.com");
        assert_eq!(host_of("http://user@shop.example.com:8080/"), "shop.example.com:8080");
        assert_eq!(host_of("bcp.com.pe"), "bcp.com.pe");
        assert_eq!(base_domain("zonasegura.viabcp.com"), "viabcp.com");
        assert_eq!(base_domain("www.bcp.com.pe"), "bcp.com.pe");
        assert_eq!(base_domain("192.168.0.1"), "192.168.0.1");
        assert_eq!(base_domain("a.erika.github.io"), "erika.github.io");
        assert_eq!(base_domain("dienst.a.run.app"), "dienst.a.run.app");
        assert_eq!(base_domain("www.schule.kent.sch.uk"), "schule.kent.sch.uk");
    }

    #[test]
    fn csv_quotes() {
        let t = "\u{feff}\"url\",\"username\",\"password\"\r\n\"https://a.example\",\"x\",\"p,\"\"q\"\"\nz\"\r\n";
        let r = parse_csv(t);
        assert_eq!(r.len(), 2);
        assert_eq!(r[1][2], "p,\"q\"\nz");
    }

    #[test]
    fn firefox_export_roundtrip() {
        let t = chrono::NaiveDate::from_ymd_opt(2026, 1, 2).unwrap().and_hms_opt(3, 4, 5).unwrap();
        let mk = |url: &str, user: &str, pw: &str| Entry { uuid: "u".into(), type_id: "login".into(), title: "t".into(),
            values: [("URL", url), ("UserName", user), ("Password", pw)].iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            design: None, attachments: vec![], tags: vec![], favorite: false, in_trash: false, created: t, modified: t, moved: None, folder: String::new(), protected: Default::default() };
        let list = vec![mk("shop.example.com/login", "erika", "p,\"q\"\nz"), mk("https://a.example/x?y=1", "", "geheim"), mk("https://ohne.example", "x", ""), mk("chrome://x", "a", "b")];
        let (csv, n) = firefox_csv(&list);
        assert_eq!(n, 2);
        let (logins, lines, skipped) = read_logins(&csv).unwrap();
        assert_eq!((lines, skipped, logins.len()), (2, 0, 2));
        assert_eq!(logins[0].url, "https://shop.example.com/login");
        assert_eq!(logins[0].password, "p,\"q\"\nz");
        assert_eq!(logins[0].changed, Some(t));
        assert!(csv.contains("\"https://a.example\""), "formActionOrigin = Herkunft ohne Pfad");
    }

    #[test]
    fn firefox_export_loest_verweise_auf() {
        use base64::Engine;
        let t = chrono::NaiveDate::from_ymd_opt(2026, 1, 2).unwrap().and_hms_opt(3, 4, 5).unwrap();
        let mk = |n: u8, title: &str, f: &[(&str, &str)]| Entry { uuid: base64::engine::general_purpose::STANDARD.encode([n; 16]), type_id: "login".into(), title: title.into(),
            values: f.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            design: None, attachments: vec![], tags: vec![], favorite: false, in_trash: false, created: t, modified: t, moved: None, folder: String::new(), protected: Default::default() };
        let list = vec![mk(1, "Haupt", &[("UserName", "erika"), ("Password", "Geheim-1")]),
                        mk(2, "Zweit", &[("URL", "https://b.example"), ("UserName", "{REF:U@T:Haupt}"), ("Password", "{REF:P@I:01010101010101010101010101010101}")])];
        let (csv, n) = firefox_csv(&list);
        assert_eq!(n, 1);
        let (logins, _, _) = read_logins(&csv).unwrap();
        assert_eq!((logins[0].user.as_str(), logins[0].password.as_str()), ("erika", "Geheim-1"));
        assert!(!csv.contains("{REF:"));
    }

    #[test]
    fn firefox_file() {
        let t = "\"url\",\"username\",\"password\",\"httpRealm\",\"formActionOrigin\",\"guid\",\"timeCreated\",\"timeLastUsed\",\"timePasswordChanged\"\n\
\"https://www.example.com\",\"erika\",\"alt\",,\"\",\"{1}\",\"1600000000000\",\"1600000000000\",\"1600000000000\"\n\
\"https://example.com\",\"Erika\",\"neu\",,\"\",\"{2}\",\"1700000000000\",\"1700000000000\",\"1700000000000\"\n\
\"chrome://FirefoxAccounts\",\"x\",\"y\",,,\"{3}\",\"1\",\"1\",\"1\"\n\
\"https://leer.example\",\"a\",\"\",,,\"{4}\",\"1\",\"1\",\"1\"\n";
        let (l, lines, skipped) = read_logins(t).unwrap();
        assert_eq!((l.len(), lines, skipped), (2, 4, 2));
        let (d, merged) = dedupe(l);
        assert_eq!((d.len(), merged), (1, 1));
        assert_eq!(d[0].password, "neu");
        assert_eq!(d[0].older, vec!["alt".to_string()]);
    }

    /// Ganzer Ablauf mit echtem Tresor. Pfad über CARDFOLD_IMPORT_TEST (sonst übersprungen),
    /// der Tresor bleibt dort zum Nachprüfen mit keepassxc-cli liegen (Passwort „Test-Passwort 123!“).
    #[test]
    fn with_vault() {
        let Some(dir) = std::env::var_os("CARDFOLD_IMPORT_TEST") else { return };
        let path = std::path::Path::new(&dir).join("Importtest.kdbx");
        let _ = std::fs::remove_file(&path);
        let mut v = Vault::create(&path, "Test-Passwort 123!", "Importtest").unwrap();
        let add = |v: &mut Vault, ty: &str, title: &str, url: &str, user: &str, pw: &str| {
            let mut e = v.new_entry(ty);
            e.title = title.into();
            e.set("URL", url); e.set("UserName", user); e.set("Password", pw);
            if ty == "credit_card" { e.set("Card Number", "4000056655665556"); e.set("Cardholder", "ERIKA MUSTERFRAU"); }
            v.upsert(&e).unwrap();
        };
        add(&mut v, "credit_card", "Visa Testbank", "https://banco.example.com.pe/login", "erika", "karte-alt");
        add(&mut v, "bank_account", "Konto Bank2", "bank2.example.de", "max", "konto-gleich");
        add(&mut v, "login", "Shop", "https://shop.example.com", "erika@example.com", "shop-cardfold");
        add(&mut v, "login", "Forum", "https://forum.example.org", "erika_m", "forum-gleich");
        let csv = "\"url\",\"username\",\"password\",\"httpRealm\",\"formActionOrigin\",\"guid\",\"timeCreated\",\"timeLastUsed\",\"timePasswordChanged\"\n\
\"https://banco.example.com.pe\",\"Erika\",\"karte-neu\",,\"\",\"{1}\",\"1800000000000\",\"1800000000000\",\"1800000000000\"\n\
\"https://login.bank2.example.de\",\"max\",\"konto-gleich\",,\"\",\"{2}\",\"1600000000000\",\"1600000000000\",\"1600000000000\"\n\
\"https://www.shop.example.com\",\"erika@example.com\",\"shop-firefox-alt\",,\"\",\"{3}\",\"1600000000000\",\"1600000000000\",\"1600000000000\"\n\
\"https://forum.example.org\",\"erika_m\",\"forum-gleich\",,\"\",\"{4}\",\"1600000000000\",\"1600000000000\",\"1600000000000\"\n\
\"https://neu.example.net\",\"anna\",\"neu-alt\",,\"\",\"{5}\",\"1500000000000\",\"1500000000000\",\"1500000000000\"\n\
\"https://neu.example.net\",\"anna\",\"neu-aktuell\",,\"\",\"{6}\",\"1700000000000\",\"1700000000000\",\"1700000000000\"\n";
        let (logins, lines, skipped) = read_logins(csv).unwrap();
        let (live, _) = v.entries();
        let p = plan(logins, lines, skipped, &live, |e| e.type_id != "login");
        assert_eq!((p.new_count(), p.same_count(), p.differs_count(), p.card_count(), p.merged), (1, 2, 2, 2, 1));
        let folder = v.create_folder("Firefox-Import", "", "sym:public_outlined", None).unwrap();
        let (ops, c, u, k) = build_ops(&p, &mut v, &live, &folder);
        assert_eq!((c, u, k), (1, 1, 1));
        v.import_batch(&ops).unwrap();
        drop(v);
        let mut v = Vault::open(&path, "Test-Passwort 123!").unwrap();
        let (live, _) = v.entries();
        assert_eq!(live.len(), 5, "nur ein neuer Eintrag, keiner für die Karte");
        let card = live.iter().find(|e| e.title == "Visa Testbank").unwrap();
        assert_eq!(card.get("Password"), Some("karte-neu"));
        assert_eq!(card.get("Card Number"), Some("4000056655665556"));
        assert_eq!(live.iter().find(|e| e.title == "Shop").unwrap().get("Password"), Some("shop-cardfold"));
        let n = live.iter().find(|e| e.title == "neu.example.net").unwrap();
        assert_eq!((n.get("Password"), n.folder.as_str()), (Some("neu-aktuell"), folder.as_str()));
    }
}
