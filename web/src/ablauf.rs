//! Ablaufhinweise und Kategorien im Leser – dieselben Regeln wie am PC (`expiry_status`, `warn_kind`,
//! `expiry_banner` in src/main.rs, Kategorien in src/baum_ui.rs) und auf dem Handy (android/rust/src/ablauf.rs),
//! hier mit wählbarer Sprache und festen Vorgaben (der Leser hat keine Einstellungen).

use crate::i18n;
use crate::types::CardType;
use crate::vault::{Entry, Folder, Vault};
use serde_json::Value;
use std::collections::HashSet;

/// Vorgaben wie am PC: Bankkarten 8 Wochen, Pässe 9 Monate, Ausweise 3 Monate, Rest 4 Wochen, Abos 2 Wochen.
pub const WARN_DEFAULT: [i64; 7] = [56, 274, 91, 28, 14, 28, 28];

pub const ALL: &str = "_all";
pub const FAVS: &str = "_favorites";
pub const CARDS: &str = "_cards";
pub const EXPIRING: &str = "_expiring";
const KEY_CATS: &str = "cardfold.categories";
const KEY_ARCHIVE: &str = "cardfold.archiveFolders";

pub fn today() -> chrono::NaiveDate { chrono::Local::now().date_naive() }

/// Datumseingaben vereinheitlichen: `ddmmyyyy`, `ddmmyy`, `d.m.yy`, `d/m/yyyy`, `d-m-yyyy`, `yyyy-mm-dd` → `dd.mm.yyyy`.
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
fn days_left(expiry: &str) -> Option<i64> {
    let n = crate::templates::normalize_expiry(expiry)?;
    let (m, y) = n.split_once('/')?;
    let (m, y): (u32, i32) = (m.parse().ok()?, 2000 + y.parse::<i32>().ok()?);
    let first_next = if m == 12 { chrono::NaiveDate::from_ymd_opt(y + 1, 1, 1)? } else { chrono::NaiveDate::from_ymd_opt(y, m + 1, 1)? };
    Some((first_next - chrono::Duration::days(1) - today()).num_days())
}

/// Art der Vorwarnzeit (Index in WARN_DEFAULT).
fn warn_kind(t: &CardType, doc: Option<&str>) -> usize {
    if t.is_payment_card { 0 }
        else if t.id == "passport" || (t.id == "identity_card" && doc == Some("passport")) { 1 }
        else if t.id == "identity_card" || t.id == "visa" { 2 }
        else if t.id == "subscription" { 4 }
        else if matches!(t.id.as_str(), "payment_service" | "membership" | "customer_card" | "insurance_card") { 5 }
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

/// Ablaufzustand: Some((abgelaufen, Tage bis Ablauf)), wenn abgelaufen oder innerhalb der Vorwarnzeit. Archiv meldet nichts.
pub fn status(t: &CardType, e: &Entry, archive: &HashSet<String>) -> Option<(bool, i64)> {
    if archive.contains(&e.folder) { return None; }
    let (days, window) = deadline(t, e)?;
    if days < 0 { Some((true, days)) } else if days <= window { Some((false, days)) } else { None }
}

/// Tage bis zum maßgeblichen Termin und Vorwarnzeit. Abos zählen ab dem letzten Kündigungstag.
fn deadline(t: &CardType, e: &Entry) -> Option<(i64, i64)> {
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
        return Some(((deadline - today()).num_days(), t.warn_days.unwrap_or(WARN_DEFAULT[4])));
    }
    let days = if let Some(x) = e.get("Expiry").filter(|x| !x.trim().is_empty()) { days_left(x)? }
        else {
            let raw = ["Expiry Date", "Valid Until"].iter().find_map(|k| e.get(k).filter(|v| !v.trim().is_empty()))?;
            let n = normalize_date(raw, "Expiry Date").unwrap_or_else(|| raw.to_string());
            let d = chrono::NaiveDate::parse_from_str(&n, "%d.%m.%Y").ok()?;
            (d - today()).num_days()
        };
    Some((days, t.warn_days.unwrap_or(WARN_DEFAULT[warn_kind(t, e.get("Document Type"))])))
}

/// Warnstufe: 0 nichts, 1 läuft bald ab (gelb), 2 abgelaufen (rot).
pub fn level(s: Option<(bool, i64)>) -> i32 { match s { Some((true, _)) => 2, Some(_) => 1, None => 0 } }

/// Kurzer Hinweis an Zeilen.
pub fn badge(e: &Entry, s: Option<(bool, i64)>, lang: usize) -> String {
    let trf = |k: &str, a: &[(&str, &str)]| i18n::trf(k, lang, a);
    match s {
        Some((true, _)) if e.type_id == "subscription" => i18n::tr("noticeMissed", lang),
        Some((false, d)) if e.type_id == "subscription" => trf("noticeInDays", &[("days", &d.to_string())]),
        Some((true, _)) => i18n::tr("expired", lang),
        Some((false, d)) if d > 60 => trf("expiresInMonths", &[("months", &(d / 30).to_string())]),
        Some((false, d)) if d >= 14 => trf("expiresInWeeks", &[("weeks", &(d / 7).to_string())]),
        Some((false, d)) => trf("expiresInDays", &[("days", &d.to_string())]),
        None => String::new(),
    }
}

fn is_passport(t: &CardType, e: &Entry) -> bool { t.id == "passport" || e.get("Document Type") == Some("passport") }

/// Ablaufbanner: gelb „Läuft in 7 Wochen ab“, rot „Abgelaufen seit 31.10.2026“; beim Pass der Hinweis auf 6 Monate.
pub fn banner(t: &CardType, e: &Entry, s: Option<(bool, i64)>, lang: usize) -> (String, bool) {
    let Some((expired, days)) = s else { return (String::new(), false) };
    let trf = |k: &str, a: &[(&str, &str)]| i18n::trf(k, lang, a);
    let date = (today() + chrono::Duration::days(days)).format("%d.%m.%Y").to_string();
    let mut text = if e.type_id == "subscription" {
        if expired { trf("noticeMissedSince", &[("date", &date)]) } else { trf("noticeUntil", &[("date", &date), ("days", &days.to_string())]) }
    } else if expired { trf("expiredSince", &[("date", &date)]) }
    else if days > 60 { trf("expiresInMonths", &[("months", &(days / 30).to_string())]) }
    else if days >= 14 { trf("expiresInWeeks", &[("weeks", &(days / 7).to_string())]) }
    else { trf("expiresInDays", &[("days", &days.max(0).to_string())]) };
    if !expired && is_passport(t, e) && days < 183 { text = format!("{text} · {}", i18n::tr("passport6Months", lang)); }
    (text, expired)
}

/// Hinweis am Feld „Gültig bis“: Ablauftext, beim Pass zusätzlich die 6-Monats-Regel.
pub fn field_warn(t: &CardType, e: &Entry, key: &str, raw: &str, s: Option<(bool, i64)>, lang: usize) -> String {
    let mut warn = if matches!(key, "Expiry" | "Expiry Date" | "Valid Until") { badge(e, s, lang) } else { String::new() };
    if key == "Expiry Date" && is_passport(t, e) {
        if let Some(d) = normalize_date(raw, "Expiry Date").and_then(|n| chrono::NaiveDate::parse_from_str(&n, "%d.%m.%Y").ok()) {
            let left = (d - today()).num_days();
            let six = i18n::tr("passport6Months", lang);
            if (0..183).contains(&left) { warn = if warn.is_empty() { six } else { format!("{warn} · {six}") }; }
        }
    }
    warn
}

// ---- Kategorien ---------------------------------------------------------------------------------

/// Kategorie: Filter über eine Regel (`auto`) und/oder einen KeePass-Tag (Liste in den Meta-Daten des Tresors).
#[derive(Clone, Debug)]
pub struct Cat { pub id: String, pub name: String, pub icon: String, pub auto: String, pub tag: String, pub hidden: bool }

impl Cat {
    fn from_json(v: &Value) -> Option<Cat> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let id = s("id");
        if id.is_empty() { return None; }
        Some(Cat { id, name: s("name"), icon: s("icon"), auto: s("auto"), tag: s("tag"), hidden: v.get("hidden").and_then(Value::as_bool).unwrap_or(false) })
    }
}

/// Vorgegebene Kategorien in der abgesprochenen Reihenfolge.
fn default_cats() -> Vec<Cat> {
    let c = |id: &str, icon: &str, auto: &str, tag: &str| Cat { id: id.into(), name: String::new(), icon: icon.into(), auto: auto.into(), tag: tag.into(), hidden: false };
    vec![
        c(ALL, "apps", "all", ""),
        c(FAVS, "star", "favs", ""),
        c(CARDS, "credit_card", "bank", "Bankkarte"),
        c("_pay", "smartphone_outlined", "type:payment_service", ""),
        c("_ids", "badge_outlined", "ids", ""),
        c("_logins", "key", "type:login", ""),
        c("_wifi", "wifi", "type:wifi", ""),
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

pub fn cat_name(c: &Cat, lang: usize) -> String {
    if !c.name.trim().is_empty() { return c.name.clone(); }
    i18n::tr(match c.id.as_str() {
        ALL => "sectionAll", FAVS => "sectionFavorites", CARDS => "catBank", "_pay" => "catPay", "_ids" => "catIds",
        "_logins" => "catLogins", "_wifi" => "catWifi", EXPIRING => "sectionExpiring", _ => "untitled",
    }, lang)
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
