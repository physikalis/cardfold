//! Ablaufhinweise und Kategorien auf dem Handy – dieselben Regeln wie in der PC-Fassung
//! (`expiry_status`, `warn_kind`, `expiry_banner` in src/main.rs, Kategorien in src/baum_ui.rs).
//! Dort hängen sie am PC-Zustand `App`, deshalb hier als eigenständige Funktionen.

use crate::types::CardType;
use crate::vault::{Entry, Folder, Vault};
use crate::{i18n, Cfg};
use serde_json::Value;
use std::collections::HashSet;

/// Wählbare Vorwarnzeiten in Tagen (2, 4, 6, 8 Wochen; 2, 3, 6, 9, 12 Monate) wie am PC.
pub const WARN_DAYS: [i64; 9] = [14, 28, 42, 56, 61, 91, 183, 274, 365];
/// Arten der Vorwarnzeit (Index wie `Cfg::warn_days`).
pub const WARN_KIND_KEYS: [&str; 7] = ["warnBank", "warnPassport", "warnId", "warnOther", "warnNotice", "warnServices", "warnSoftware"];
/// Vorgaben wie am PC: Bankkarten 8 Wochen, Pässe 9 Monate, Ausweise 3 Monate, Rest 4 Wochen, Abos 2 Wochen.
pub const WARN_DEFAULT: [i64; 7] = [56, 274, 91, 28, 14, 28, 28];

pub const ALL: &str = "_all";
pub const FAVS: &str = "_favorites";
pub const CARDS: &str = "_cards";
pub const EXPIRING: &str = "_expiring";
pub const KEY_CATS: &str = "cardfold.categories";
const KEY_ARCHIVE: &str = "cardfold.archiveFolders";

fn tr(k: &str) -> String { i18n::tr(k, crate::sprache::aktuell()) }
fn trf(k: &str, a: &[(&str, &str)]) -> String { i18n::trf(k, crate::sprache::aktuell(), a) }

pub fn today() -> chrono::NaiveDate { chrono::Local::now().date_naive() }

/// Datumseingaben vereinheitlichen: `ddmmyyyy`, `ddmmyy`, `d.m.yy`, `d/m/yyyy`, `d-m-yyyy` → `dd.mm.yyyy`.
/// Zweistellige Jahre: bei Geburtsdaten das letzte passende Jahrhundert, sonst 20xx. Unklares bleibt unverändert.
pub fn normalize_date(v: &str, key: &str) -> Option<String> {
    use chrono::Datelike;
    let v = v.trim();
    if v.is_empty() { return None; }
    let parts: Vec<&str> = if v.chars().all(|c| c.is_ascii_digit()) {
        match v.len() { 8 => vec![&v[0..2], &v[2..4], &v[4..8]], 6 => vec![&v[0..2], &v[2..4], &v[4..6]], _ => return None }
    } else {
        let p: Vec<&str> = v.split(['.', '/', '-', ' ']).filter(|s| !s.is_empty()).collect();
        if p.len() != 3 || !p.iter().all(|s| s.chars().all(|c| c.is_ascii_digit())) { return None; }
        // ISO-Schreibweise JJJJ-MM-TT (z. B. aus Importen)
        if p[0].len() == 4 { vec![p[2], p[1], p[0]] } else { p }
    };
    let (d, m): (u32, u32) = (parts[0].parse().ok()?, parts[1].parse().ok()?);
    let mut y: i32 = parts[2].parse().ok()?;
    if parts[2].len() == 2 {
        let now = today().year();
        let k = key.to_lowercase();
        let birth = k.contains("birth") || k.contains("geburt") || k.contains("nacimiento");
        y += 2000;
        if birth && y > now { y -= 100; }
    } else if parts[2].len() != 4 { return None; }
    chrono::NaiveDate::from_ymd_opt(y, m, d)?;
    Some(format!("{d:02}.{m:02}.{y:04}"))
}

/// Tage bis zum Monatsende des Ablaufs (Feld „Gültig bis“ MM/JJ).
pub fn days_left(expiry: &str) -> Option<i64> {
    let n = crate::templates::normalize_expiry(expiry)?;
    let (m, y) = n.split_once('/')?;
    let (m, y): (u32, i32) = (m.parse().ok()?, 2000 + y.parse::<i32>().ok()?);
    let first_next = if m == 12 { chrono::NaiveDate::from_ymd_opt(y + 1, 1, 1)? } else { chrono::NaiveDate::from_ymd_opt(y, m + 1, 1)? };
    Some((first_next - chrono::Duration::days(1) - today()).num_days())
}

/// Art der Vorwarnzeit (Index in den Einstellungen).
pub fn warn_kind(t: &CardType, doc: Option<&str>) -> usize {
    if t.is_payment_card { 0 }
        else if t.id == "passport" || (t.id == "identity_card" && doc == Some("passport")) { 1 }
        else if t.id == "identity_card" || t.id == "visa" { 2 }
        else if t.id == "subscription" { 4 }
        else if matches!(t.id.as_str(), "payment_service" | "membership" | "customer_card" | "insurance_card" | "frequent_flyer") { 5 }
        else if t.id == "software_license" { 6 } else { 3 }
}

/// Ordner, die als Archiv gelten: per Schalter markiert oder namens „Archiv“, jeweils samt Unterordnern.
pub fn archive_folders(v: &Vault, folders: &[Folder]) -> HashSet<String> {
    let marked: HashSet<String> = v.meta_text(KEY_ARCHIVE)
        .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok()).unwrap_or_default().into_iter().collect();
    let is_arch = |n: &str| matches!(n.trim().to_lowercase().as_str(), "archiv" | "archive" | "archivo" | "archivio" | "arquivados" | "arquivo" | "archief" | "archiwum" | "アーカイブ" | "아카이브" | "alte karten" | "old cards");
    let mut out: HashSet<String> = folders.iter().filter(|f| is_arch(&f.name) || marked.contains(&f.uuid)).map(|f| f.uuid.clone()).collect();
    loop {
        let before = out.len();
        for f in folders { if out.contains(&f.parent) { out.insert(f.uuid.clone()); } }
        if out.len() == before { break; }
    }
    out
}

/// Archivierte nur, wenn es sonst nichts gibt (Regel wie am PC): Ein archivierter Eintrag fällt weg, sobald ein aktueller
/// ihn nach `ersetzt(aktuell, archiviert)` ersetzt.
pub fn archivierte_weg<T>(liste: &mut Vec<T>, archiviert: impl Fn(&T) -> bool, ersetzt: impl Fn(&T, &T) -> bool) {
    let bleibt: Vec<bool> = liste.iter().map(|x| !archiviert(x) || !liste.iter().any(|a| !archiviert(a) && ersetzt(a, x))).collect();
    let mut i = bleibt.into_iter();
    liste.retain(|_| i.next().unwrap_or(true));
}

/// Ordner als Archiv markieren (Schalter „Archivordner“) – gespeichert in den Meta-Daten des Tresors wie am PC.
pub fn set_folder_archive(v: &mut Vault, uuid: &str, on: bool) {
    let mut list: Vec<String> = v.meta_text(KEY_ARCHIVE).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    list.retain(|u| u != uuid);
    if on { list.push(uuid.to_string()); }
    v.set_meta_text(KEY_ARCHIVE, if list.is_empty() { None } else { Some(serde_json::json!(list).to_string()) });
}

/// Zielordner für „Ins Archiv verschieben“ (Kennung, Name): oberster Archivordner, sonst ein neuer. Der neue wird
/// markiert, denn am Namen erkennt [`archive_folders`] nur wenige Sprachen.
pub fn archive_target(v: &mut Vault, name: &str) -> Result<(String, String), crate::vault::VaultError> {
    let folders = v.folders();
    let arch = archive_folders(v, &folders);
    if let Some(f) = folders.iter().find(|f| arch.contains(&f.uuid) && !arch.contains(&f.parent)) { return Ok((f.uuid.clone(), f.name.clone())); }
    let u = v.create_folder(name, "", "sym:inventory_2_outlined", None)?;
    set_folder_archive(v, &u, true);
    Ok((u, name.to_string()))
}

pub fn folder_marked_archive(v: &Vault, uuid: &str) -> bool {
    v.meta_text(KEY_ARCHIVE).and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok()).unwrap_or_default().iter().any(|u| u == uuid)
}

/// Ablaufzustand: Some((abgelaufen, Tage bis Ablauf)), wenn abgelaufen oder innerhalb der Vorwarnzeit.
/// Abos zählen ab dem letzten Kündigungstag („Läuft bis“ minus Kündigungsfrist). Archiv meldet nichts.
pub fn status(cfg: &Cfg, t: &CardType, e: &Entry, archive: &HashSet<String>) -> Option<(bool, i64)> {
    if cfg.archive_silent && archive.contains(&e.folder) { return None; }
    let (days, window) = deadline(cfg, t, e)?;
    if days < 0 { Some((true, days)) } else if days <= window { Some((false, days)) } else { None }
}

/// Tage bis zum maßgeblichen Termin und Vorwarnzeit (ohne Archivprüfung).
pub fn deadline(cfg: &Cfg, t: &CardType, e: &Entry) -> Option<(i64, i64)> {
    if e.type_id == "subscription" {
        let raw = e.get("Valid Until").filter(|v| !v.trim().is_empty())?;
        let n = normalize_date(raw, "Valid Until").unwrap_or_else(|| raw.to_string());
        let end = chrono::NaiveDate::parse_from_str(&n, "%d.%m.%Y").ok()?;
        let deadline = match e.get("Notice Period").unwrap_or("") {
            "1w" => end - chrono::Duration::days(7), "2w" => end - chrono::Duration::days(14),
            "1m" => end.checked_sub_months(chrono::Months::new(1))?, "2m" => end.checked_sub_months(chrono::Months::new(2))?,
            "3m" => end.checked_sub_months(chrono::Months::new(3))?, "6m" => end.checked_sub_months(chrono::Months::new(6))?,
            _ => end,
        };
        let window = t.warn_days.unwrap_or(cfg.warn_days[4]);
        return Some(((deadline - today()).num_days(), window));
    }
    let days = if let Some(x) = e.get("Expiry").filter(|x| !x.trim().is_empty()) { days_left(x)? }
        else {
            let raw = ["Expiry Date", "Valid Until"].iter().find_map(|k| e.get(k).filter(|v| !v.trim().is_empty()))?;
            let n = normalize_date(raw, "Expiry Date").unwrap_or_else(|| raw.to_string());
            let d = chrono::NaiveDate::parse_from_str(&n, "%d.%m.%Y").ok()?;
            (d - today()).num_days()
        };
    let window = t.warn_days.unwrap_or(cfg.warn_days[warn_kind(t, e.get("Document Type"))]);
    Some((days, window))
}

/// Warnstufe: 0 nichts, 1 läuft bald ab (gelb), 2 abgelaufen (rot).
pub fn level(s: Option<(bool, i64)>) -> i32 { match s { Some((true, _)) => 2, Some(_) => 1, None => 0 } }

/// Kurzer Hinweis an Kacheln und Zeilen.
pub fn badge(e: &Entry, s: Option<(bool, i64)>) -> String {
    match s {
        Some((true, _)) if e.type_id == "subscription" => tr("noticeMissed"),
        Some((false, d)) if e.type_id == "subscription" => trf("noticeInDays", &[("days", &d.to_string())]),
        Some((true, _)) => tr("expired"),
        Some((false, d)) if d > 60 => trf("expiresInMonths", &[("months", &(d / 30).to_string())]),
        Some((false, d)) if d >= 14 => trf("expiresInWeeks", &[("weeks", &(d / 7).to_string())]),
        Some((false, d)) => trf("expiresInDays", &[("days", &d.to_string())]),
        None => String::new(),
    }
}

fn is_passport(t: &CardType, e: &Entry) -> bool { t.id == "passport" || e.get("Document Type") == Some("passport") }

/// Ablaufbanner: gelb „Läuft in 7 Wochen ab“, rot „Abgelaufen seit 31.10.2026“; beim Pass der Hinweis auf 6 Monate.
pub fn banner(t: &CardType, e: &Entry, s: Option<(bool, i64)>) -> (String, bool) {
    let Some((expired, days)) = s else { return (String::new(), false) };
    let date = (today() + chrono::Duration::days(days)).format("%d.%m.%Y").to_string();
    let mut text = if e.type_id == "subscription" {
        if expired { trf("noticeMissedSince", &[("date", &date)]) } else { trf("noticeUntil", &[("date", &date), ("days", &days.to_string())]) }
    } else if expired { trf("expiredSince", &[("date", &date)]) }
    else if days > 60 { trf("expiresInMonths", &[("months", &(days / 30).to_string())]) }
    else if days >= 14 { trf("expiresInWeeks", &[("weeks", &(days / 7).to_string())]) }
    else { trf("expiresInDays", &[("days", &days.max(0).to_string())]) };
    if !expired && is_passport(t, e) && days < 183 { text = format!("{text} · {}", tr("passport6Months")); }
    (text, expired)
}

/// Hinweis am Feld „Gültig bis“: Ablauftext, beim Pass zusätzlich die 6-Monats-Regel.
pub fn field_warn(t: &CardType, e: &Entry, key: &str, raw: &str, s: Option<(bool, i64)>) -> String {
    let mut warn = if matches!(key, "Expiry" | "Expiry Date" | "Valid Until") { badge(e, s) } else { String::new() };
    if key == "Expiry Date" && is_passport(t, e) {
        if let Some(d) = normalize_date(raw, "Expiry Date").and_then(|n| chrono::NaiveDate::parse_from_str(&n, "%d.%m.%Y").ok()) {
            let left = (d - today()).num_days();
            if (0..183).contains(&left) { warn = if warn.is_empty() { tr("passport6Months") } else { format!("{warn} · {}", tr("passport6Months")) }; }
        }
    }
    warn
}

/// Bezeichnung einer Vorwarnzeit („8 Wochen vorher“, „9 Monate vorher“).
pub fn warn_label(d: i64) -> String {
    if d > 56 { trf("warnMonths", &[("n", &((d + 15) / 30).to_string())]) } else { trf("warnWeeks", &[("n", &(d / 7).to_string())]) }
}

// ---- Kategorien ---------------------------------------------------------------------------------

/// Kategorie: Filter über eine Regel (`auto`) und/oder einen KeePass-Tag (Liste in den Meta-Daten des Tresors).
#[derive(Clone, Debug, PartialEq)]
pub struct Cat { pub id: String, pub name: String, pub icon: String, pub auto: String, pub tag: String, pub hidden: bool }

impl Cat {
    fn from_json(v: &Value) -> Option<Cat> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let id = s("id");
        if id.is_empty() { return None; }
        Some(Cat { id, name: s("name"), icon: s("icon"), auto: s("auto"), tag: s("tag"), hidden: v.get("hidden").and_then(Value::as_bool).unwrap_or(false) })
    }
}

/// Kategorien im Tresor ablegen (Format wie am PC); gespeichert wird danach.
pub fn set_categories(v: &mut Vault, l: &[Cat]) {
    let j: Vec<Value> = l.iter().map(|c| serde_json::json!({ "id": c.id, "name": c.name, "icon": c.icon, "auto": c.auto, "tag": c.tag, "hidden": c.hidden })).collect();
    v.set_meta_text(KEY_CATS, Some(Value::Array(j).to_string()));
}

/// Vorgegebene Kategorien in der abgesprochenen Reihenfolge.
pub fn default_cats() -> Vec<Cat> {
    let c = |id: &str, icon: &str, auto: &str, tag: &str| Cat { id: id.into(), name: String::new(), icon: icon.into(), auto: auto.into(), tag: tag.into(), hidden: false };
    vec![
        c(ALL, "apps", "all", ""),
        c(FAVS, "star", "favs", ""),
        c(CARDS, "credit_card", "bank", "Bankkarte"),
        c("_pay", "smartphone_outlined", "type:payment_service", ""),
        c("_ids", "badge_outlined", "ids", ""),
        c("_logins", "key", "type:login", ""),
        c("_wifi", "wifi", "type:wifi", ""),
        c("_flyer", "flight", "type:frequent_flyer", ""),
        c(EXPIRING, "schedule", "expiring", ""),
    ]
}

/// Kategorien des Tresors (am PC festgelegt), sonst die vorgegebenen.
pub fn categories(v: &Vault) -> Vec<Cat> {
    let out: Vec<Cat> = match v.meta_text(KEY_CATS).and_then(|s| serde_json::from_str::<Value>(&s).ok()) {
        Some(Value::Array(a)) => a.iter().filter_map(Cat::from_json).collect(),
        _ => vec![],
    };
    if out.is_empty() { default_cats() } else { out }
}

pub fn cat_name(c: &Cat) -> String {
    if !c.name.trim().is_empty() { return c.name.clone(); }
    tr(match c.id.as_str() {
        ALL => "sectionAll", FAVS => "sectionFavorites", CARDS => "catBank", "_pay" => "catPay", "_ids" => "catIds",
        "_logins" => "catLogins", "_wifi" => "catWifi", "_flyer" => "catFlyer", EXPIRING => "sectionExpiring", _ => "untitled",
    })
}

pub fn cat_matches(c: &Cat, e: &Entry, t: &CardType, s: Option<(bool, i64)>) -> bool {
    let auto = match c.auto.as_str() {
        "" => false,
        "all" => true,
        "favs" => e.favorite,
        "bank" => t.is_payment_card,
        "ids" => matches!(e.type_id.as_str(), "identity_card" | "passport" | "visa"),
        "expiring" => s.is_some(),
        a => a.strip_prefix("type:").is_some_and(|x| x == e.type_id),
    };
    auto || (!c.tag.is_empty() && e.tags.iter().any(|x| x.eq_ignore_ascii_case(&c.tag)))
}

// ---- Fälligkeitsliste für die Benachrichtigung ----------------------------------------------------

/// Unverschlüsselte Liste für die tägliche Prüfung (Kotlin, `Faellig.kt`), auch bei gesperrtem Tresor.
/// Je Eintrag nur: ab wann gewarnt wird, wann er abläuft, und – nur mit „Namen zeigen“ – der Titel.
/// Archiv und Einträge ohne Termin fehlen. Ohne den Schalter „Benachrichtigung“ wird die Liste geleert.
pub fn faellig_json(cfg: &Cfg, entries: &[Entry], type_of: &dyn Fn(&str) -> CardType, archive: &HashSet<String>) -> Value {
    let mut out = vec![];
    if cfg.notify_locked {
        for e in entries {
            if cfg.archive_silent && archive.contains(&e.folder) { continue; }
            let t = type_of(&e.type_id);
            let Some((days, window)) = deadline(cfg, &t, e) else { continue };
            let ab = today() + chrono::Duration::days(days - window);
            let bis = today() + chrono::Duration::days(days);
            let mut j = serde_json::json!({ "ab": ab.format("%Y-%m-%d").to_string(), "bis": bis.format("%Y-%m-%d").to_string(), "abo": e.type_id == "subscription" });
            if cfg.notify_names { j["name"] = Value::from(if e.title.trim().is_empty() { tr("untitled") } else { e.title.clone() }); }
            out.push(j);
        }
    }
    serde_json::json!({ "eintraege": out })
}

/// `faellig.json` nach Tresoren getrennt: {"tresore": {"<Datei>": {"eintraege": [...]}}}. Ältere Fassungen schrieben nur
/// die Einträge des zuletzt geöffneten Tresors; `merker::start` ordnet sie zu.
fn faellig_je_tresor(json: &str) -> serde_json::Map<String, Value> {
    let mut j: Value = serde_json::from_str(json).unwrap_or_default();
    if j["eintraege"].is_array() { return [(String::new(), j)].into_iter().collect(); }
    j["tresore"].as_object_mut().map(std::mem::take).unwrap_or_default()
}

/// Einträge eines Tresors bzw. aller (`None`).
pub fn faellig_liste(json: &str, tresor: Option<&str>) -> Vec<Value> {
    faellig_je_tresor(json).into_iter().filter(|(n, _)| tresor.is_none_or(|t| t == n))
        .flat_map(|(_, t)| t["eintraege"].as_array().cloned().unwrap_or_default()).collect()
}

/// Liste eines Tresors ersetzen (`None` = entfernen), die der anderen behalten.
pub fn faellig_mit(json: &str, tresor: &str, liste: Option<Value>) -> String {
    let mut m = faellig_je_tresor(json);
    m.remove("");
    match liste { Some(l) => { m.insert(tresor.to_string(), l); } None => { m.remove(tresor); } }
    if m.is_empty() && json.is_empty() { return String::new(); }
    serde_json::json!({ "tresore": m }).to_string()
}

/// Eine geplante Mitteilung (iPhone und iPad): Tag, Schlüssel der Lage, Titel und Text.
#[derive(Debug, Clone, PartialEq)]
pub struct Meldung { pub tag: chrono::NaiveDate, pub lage: String, pub titel: String, pub text: String }

/// iOS prüft nicht täglich im Hintergrund wie `Faellig.kt`, sondern nimmt höchstens 64 Mitteilungen im Voraus an.
/// Deshalb hier dieselbe Regel für jeden Tag ab `ab` durchspielen: melden, wenn sich die Lage ändert oder die
/// letzte gleiche Meldung mindestens sieben Tage zurückliegt. `zuletzt` = letzte schon gezeigte Meldung.
#[cfg_attr(not(any(target_os = "ios", test)), allow(dead_code))]
pub fn meldeplan(json: &str, ab: chrono::NaiveDate, zuletzt: Option<(chrono::NaiveDate, String)>) -> Vec<Meldung> {
    let liste: Vec<(chrono::NaiveDate, bool, String)> = faellig_liste(json, None).iter().filter_map(|e| {
        let tag = chrono::NaiveDate::parse_from_str(e["ab"].as_str()?, "%Y-%m-%d").ok()?;
        Some((tag, e["abo"].as_bool().unwrap_or(false), e["name"].as_str().unwrap_or("").trim().to_string()))
    }).collect();
    let mut plan: Vec<Meldung> = vec![];
    let mut alt = zuletzt;
    for tag in ab.iter_days().take(730) {
        if plan.len() == 60 { break; }
        let da: Vec<_> = liste.iter().filter(|e| e.0 <= tag).collect();
        if da.is_empty() { alt = None; continue; }
        let abos = da.iter().filter(|e| e.1).count();
        let namen = da.iter().filter(|e| !e.2.is_empty()).map(|e| e.2.as_str()).collect::<Vec<_>>().join(", ");
        let lage = format!("{}|{abos}|{namen}", da.len());
        if alt.as_ref().is_some_and(|(t, l)| *l == lage && (tag - *t).num_days() < 7) { continue; }
        let titel = crate::trf(if abos == da.len() { "andKtDueSubs" } else { "andKtDueCards" }, &[("n", &da.len().to_string())]);
        let hinweis = tr("andKtDueUnlockHint");
        let text = if namen.is_empty() { hinweis } else { format!("{namen} · {hinweis}") };
        alt = Some((tag, lage.clone()));
        plan.push(Meldung { tag, lage, titel, text });
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meldeplan_wie_die_taegliche_pruefung() {
        let t = |s: &str| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        let j = r#"{"eintraege":[{"ab":"2027-01-10","bis":"2027-03-01","abo":false,"name":"Testkarte"},{"ab":"2027-01-12","bis":"2027-02-01","abo":true}]}"#;
        let p = meldeplan(j, t("2027-01-01"), None);
        // erste Karte, dann neue Lage durch das Abo, danach wöchentlich
        assert_eq!(p.iter().take(4).map(|m| m.tag).collect::<Vec<_>>(), [t("2027-01-10"), t("2027-01-12"), t("2027-01-19"), t("2027-01-26")]);
        assert!(p[0].text.starts_with("Testkarte · "), "{}", p[0].text);
        assert_eq!(p.len(), 60);
        // gestern schon gemeldet: erst nach einer Woche wieder; andere Lage: sofort
        let q = meldeplan(j, t("2027-01-13"), Some((t("2027-01-12"), p[1].lage.clone())));
        assert_eq!(q[0].tag, t("2027-01-19"));
        assert_eq!(meldeplan(j, t("2027-01-13"), Some((t("2027-01-12"), p[0].lage.clone())))[0].tag, t("2027-01-13"));
        assert!(meldeplan(r#"{"eintraege":[]}"#, t("2027-01-01"), None).is_empty());
        assert!(meldeplan("kaputt", t("2027-01-01"), None).is_empty());
    }

    #[test]
    fn faellige_je_tresor() {
        let alt = r#"{"eintraege":[{"ab":"2027-01-10"}]}"#;
        assert_eq!(faellig_liste(alt, None).len(), 1);
        let l = |n: usize| serde_json::json!({ "eintraege": vec![serde_json::json!({"ab": "2027-01-10"}); n] });
        let t = faellig_mit(&faellig_mit("", "A.kdbx", Some(l(2))), "B.kdbx", Some(l(1)));
        assert_eq!([Some("A.kdbx"), Some("B.kdbx"), Some("C.kdbx"), None].map(|n| faellig_liste(&t, n).len()), [2, 1, 0, 3]);
        let t = faellig_mit(&t, "B.kdbx", None);
        assert_eq!(faellig_liste(&t, None).len(), 2);
        assert_eq!(faellig_mit("", "A.kdbx", None), "");
    }

    /// Der Archivordner gilt auch mit einem Namen außerhalb der festen Liste als Archiv (nachgeladene Sprache) und wird nur einmal angelegt.
    #[test]
    fn archiv_in_jeder_sprache() {
        let d = std::env::temp_dir().join(format!("cardfold-archiv-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("A.kdbx");
        let mut v = Vault::create(&p, "Testpasswort 1", "A").unwrap();
        let mut e = v.new_entry("login");
        e.title = "Probe".into();
        v.upsert(&e).unwrap();
        let (u, name) = archive_target(&mut v, "Архив").unwrap();
        v.move_entry(&e.uuid, &u).unwrap();
        assert_eq!(name, "Архив");
        let mut v = Vault::open(&p, "Testpasswort 1").unwrap();
        assert!(archive_folders(&v, &v.folders()).contains(&u), "Archivordner nicht erkannt");
        // Auch nach einem Sprachwechsel kein zweiter Ordner, sondern der vorhandene unter seinem Namen.
        assert_eq!(archive_target(&mut v, "보관").unwrap(), (u, "Архив".to_string()));
        assert_eq!(v.folders().len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn datum_wie_am_pc() {
        assert_eq!(normalize_date("12081984", "Date of Birth").as_deref(), Some("12.08.1984"));
        assert_eq!(normalize_date("120884", "Date of Birth").as_deref(), Some("12.08.1984"));
        assert_eq!(normalize_date("1.2.2031", "Expiry Date").as_deref(), Some("01.02.2031"));
        assert_eq!(normalize_date("310299", "Expiry Date"), None);
    }
}
