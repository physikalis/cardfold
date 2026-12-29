//! Designvorlagen (base_patterns.json, banks_*.json), BIN-Register und
//! Netz-Erkennung – wie template_repository.dart, bin_registry.dart, network.dart.

use crate::design::*;
use serde_json::Value;
use std::collections::HashMap;

pub struct BankProduct {
    pub product: String,
    pub network: Option<String>,
    pub kind: Option<String>,
    pub design: CardDesign,
}

pub struct BankProfile {
    pub id: String,
    pub name: String,
    pub country: String,
    pub bins: Vec<String>,
    pub products: Vec<BankProduct>,
}

pub struct BinEntry { pub bank_id: String, pub network: Option<String>, pub kind: Option<String> }

pub struct BinMatch { pub prefix: String, pub bank_id: String, pub learned: bool, pub network: Option<String>, pub kind: Option<String> }

pub struct Templates {
    pub base: Vec<CardDesign>,
    pub banks: Vec<BankProfile>,
    bins: HashMap<String, BinEntry>,
}

const BASE: &str = include_str!("../data/designs/base_patterns.json");
const BANKS: [&str; 47] = [
    include_str!("../data/designs/banks_de.json"),
    include_str!("../data/designs/banks_eigene.json"),
    include_str!("../data/designs/banks_pe.json"),
    include_str!("../data/designs/banks_at.json"),
    include_str!("../data/designs/banks_au.json"),
    include_str!("../data/designs/banks_be.json"),
    include_str!("../data/designs/banks_bg.json"),
    include_str!("../data/designs/banks_br.json"),
    include_str!("../data/designs/banks_ca.json"),
    include_str!("../data/designs/banks_ch.json"),
    include_str!("../data/designs/banks_cy.json"),
    include_str!("../data/designs/banks_cz.json"),
    include_str!("../data/designs/banks_dk.json"),
    include_str!("../data/designs/banks_ee.json"),
    include_str!("../data/designs/banks_es.json"),
    include_str!("../data/designs/banks_fi.json"),
    include_str!("../data/designs/banks_fr.json"),
    include_str!("../data/designs/banks_gb.json"),
    include_str!("../data/designs/banks_gr.json"),
    include_str!("../data/designs/banks_hk.json"),
    include_str!("../data/designs/banks_hr.json"),
    include_str!("../data/designs/banks_hu.json"),
    include_str!("../data/designs/banks_ie.json"),
    include_str!("../data/designs/banks_il.json"),
    include_str!("../data/designs/banks_international.json"),
    include_str!("../data/designs/banks_is.json"),
    include_str!("../data/designs/banks_it.json"),
    include_str!("../data/designs/banks_jp.json"),
    include_str!("../data/designs/banks_kr.json"),
    include_str!("../data/designs/banks_li.json"),
    include_str!("../data/designs/banks_lt.json"),
    include_str!("../data/designs/banks_lu.json"),
    include_str!("../data/designs/banks_lv.json"),
    include_str!("../data/designs/banks_mt.json"),
    include_str!("../data/designs/banks_mx.json"),
    include_str!("../data/designs/banks_nl.json"),
    include_str!("../data/designs/banks_no.json"),
    include_str!("../data/designs/banks_nz.json"),
    include_str!("../data/designs/banks_pl.json"),
    include_str!("../data/designs/banks_pt.json"),
    include_str!("../data/designs/banks_ro.json"),
    include_str!("../data/designs/banks_se.json"),
    include_str!("../data/designs/banks_sg.json"),
    include_str!("../data/designs/banks_si.json"),
    include_str!("../data/designs/banks_sk.json"),
    include_str!("../data/designs/banks_tw.json"),
    include_str!("../data/designs/banks_us.json"),
];
/// Marken mit weltweit gleicher Kartenserie (siehe [`Templates::bank`]).
const WELTWEIT: [&str; 14] = ["amex", "revolut", "n26", "bunq", "traderepublic", "bank-norwegian", "tf-bank", "advanzia", "vivid", "klarna", "wise", "openbank", "diners", "miles-and-more"];
const BINS: &str = include_str!("../data/bins/bins.json");

fn logo_position(raw: Option<&Value>) -> Option<LogoPosition> {
    let norm: String = raw?.as_str()?.to_lowercase().chars().filter(|c| !matches!(c, '-' | '_' | ' ')).collect();
    LogoPosition::ALL.iter().copied().find(|p| p.name().to_lowercase() == norm)
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() { out.push(c) } else if !out.ends_with('-') { out.push('-') }
    }
    out.trim_matches('-').to_string()
}

impl Templates {
    pub fn load() -> Templates { Templates::load_mit(&[]) }

    /// Mit zusätzlichen Bankdateien (`banks_*.json`, z. B. aus einem importierten Designpaket).
    /// Eine Bank mit gleicher Kennung ersetzt die eingebaute.
    pub fn load_mit(extra: &[String]) -> Templates {
        let base: Vec<CardDesign> = serde_json::from_str::<Value>(BASE).ok()
            .and_then(|r| r.get("designs").and_then(Value::as_array).map(|a| a.iter().filter_map(CardDesign::from_json).collect()))
            .unwrap_or_default();
        let by_id: HashMap<&str, &CardDesign> = base.iter().map(|d| (d.id.as_str(), d)).collect();
        let mut banks: Vec<BankProfile> = vec![];
        for (nr, text) in BANKS.iter().copied().chain(extra.iter().map(String::as_str)).enumerate() {
            let nachgeladen = nr >= BANKS.len();
            let Ok(root) = serde_json::from_str::<Value>(text) else { continue };
            let country = root.get("country").and_then(Value::as_str).unwrap_or("").to_string();
            for b in root.get("banks").and_then(Value::as_array).into_iter().flatten() {
                let id = b.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                let bank_id = if id.is_empty() { "unknown".to_string() } else { id.clone() };
                let products = b.get("products").and_then(Value::as_array).into_iter().flatten().filter(|p| p.is_object()).map(|j| {
                    let name = j.get("product").and_then(Value::as_str).unwrap_or("").to_string();
                    let based_on = j.get("basedOn").and_then(Value::as_str);
                    let design = match j.get("design").filter(|d| d.is_object()) {
                        Some(dj) => {
                            let mut d = CardDesign::from_json(dj).unwrap_or_else(CardDesign::fallback);
                            if let Some(p) = logo_position(dj.get("bankLogoPosition").or(dj.get("logoPosition")).or(j.get("logoPosition"))) { d.bank_logo_position = p; }
                            d
                        }
                        None => {
                            let mut d = based_on.and_then(|b| by_id.get(b)).map(|d| (*d).clone()).unwrap_or_else(CardDesign::fallback);
                            d.id = format!("bank.{bank_id}.{}", slug(&name));
                            d.name = name.clone();
                            if let Some(p) = logo_position(j.get("logoPosition")) { d.bank_logo_position = p; }
                            d
                        }
                    };
                    BankProduct {
                        product: name,
                        network: j.get("network").and_then(Value::as_str).map(Into::into),
                        kind: j.get("kind").and_then(Value::as_str).map(Into::into),
                        design,
                    }
                }).collect();
                if nachgeladen && !id.is_empty() { banks.retain(|x| x.id != id); }
                banks.push(BankProfile {
                    id,
                    name: b.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
                    country: b.get("country").and_then(Value::as_str).map(Into::into).unwrap_or(country.clone()),
                    bins: b.get("bins").and_then(Value::as_array).into_iter().flatten().map(|v| v.as_str().map(Into::into).unwrap_or(v.to_string())).collect(),
                    products,
                });
            }
        }
        let mut bins = HashMap::new();
        if let Ok(root) = serde_json::from_str::<Value>(BINS) {
            for e in root.get("entries").and_then(Value::as_array).into_iter().flatten() {
                let prefix = digits(e.get("prefix").and_then(Value::as_str).unwrap_or(""));
                let bank_id = e.get("bankId").and_then(Value::as_str).unwrap_or("").to_string();
                if prefix.is_empty() || bank_id.is_empty() { continue; }
                bins.insert(prefix, BinEntry { bank_id, network: e.get("network").and_then(Value::as_str).map(Into::into), kind: e.get("kind").and_then(Value::as_str).map(Into::into) });
            }
        }
        Templates { base, banks, bins }
    }

    /// Vorlagen einer Bank. Marken, deren Karten überall gleich aussehen (American Express, Revolut, N26 …),
    /// stehen nur einmal in den Daten: „revolut-ch“ findet „revolut“, „amex-fr“ findet „amex“ oder „amex-de“.
    pub fn bank(&self, id: &str) -> Option<&BankProfile> {
        let genau = |id: &str| self.banks.iter().find(|b| b.id == id && !b.products.is_empty());
        genau(id).or_else(|| {
            let (marke, land) = id.rsplit_once('-')?;
            if land.len() != 2 || !WELTWEIT.contains(&marke) { return None; }
            genau(marke).or_else(|| genau(&format!("{marke}-de")))
        }).or_else(|| self.banks.iter().find(|b| b.id == id))
    }

    /// Banken für „Weitere Vorlagen“: die des eigenen Landes, des Landes der gewählten Bank und die weltweiten Marken
    /// (`INT`), nach Land und Name sortiert. Alle Länder zugleich wären weit über tausend Kartenbilder.
    pub fn weitere(&self, bank: Option<&str>, land: Option<&str>) -> Vec<&BankProfile> {
        let gewaehlt = bank.and_then(|b| self.bank(b));
        let bank_land = bank.and_then(|b| b.rsplit_once('-')).map(|(_, l)| l.to_uppercase()).filter(|l| self.banks.iter().any(|b| b.country == *l));
        let land = land.map(str::to_uppercase).filter(|l| self.banks.iter().any(|b| b.country == *l)).unwrap_or_else(|| "DE".into());
        let zeigen = |c: &str| c == land || c == "INT" || gewaehlt.is_some_and(|g| g.country == c) || bank_land.as_deref() == Some(c);
        let mut v: Vec<&BankProfile> = self.banks.iter()
            .filter(|b| !b.products.is_empty() && gewaehlt.is_none_or(|g| g.id != b.id) && zeigen(&b.country)).collect();
        v.sort_by(|a, b| (a.country != land).cmp(&(b.country != land)).then(a.country.cmp(&b.country)).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        v
    }

    pub fn design_by_id(&self, id: &str) -> Option<&CardDesign> {
        self.base.iter().find(|d| d.id == id)
            .or_else(|| self.banks.iter().flat_map(|b| &b.products).map(|p| &p.design).find(|d| d.id == id))
    }

    /// Vorlagen: zuerst die Kartenfamilie der erkannten Bank, dann alle Grundmuster.
    pub fn suggestions_for(&self, bank_id: Option<&str>) -> Vec<&CardDesign> {
        let mut v: Vec<&CardDesign> = vec![];
        if let Some(id) = bank_id {
            v.extend(self.banks.iter().filter(|b| b.id == id).flat_map(|b| &b.products).map(|p| &p.design));
        }
        v.extend(self.base.iter());
        v
    }

    pub fn bank_for_number(&self, pan: &str) -> Option<&BankProfile> {
        let d = digits(pan);
        let mut best = None;
        let mut best_len = 0;
        for b in &self.banks {
            for bin in &b.bins {
                if bin.len() > best_len && d.starts_with(bin.as_str()) { best = Some(b); best_len = bin.len(); }
            }
        }
        best
    }

    /// BIN-Suche: gelernte Zuordnungen vor dem mitgelieferten Register, längster Anfang zuerst.
    pub fn lookup_bin(&self, pan: &str, learned: &HashMap<String, String>) -> Option<BinMatch> {
        let d = digits(pan);
        if d.len() < 4 { return None; }
        for len in (4..=d.len().min(11)).rev() {
            let prefix = &d[..len];
            let bundled = self.bins.get(prefix);
            if let Some(bank) = learned.get(prefix).filter(|b| !b.is_empty()) {
                return Some(BinMatch { prefix: prefix.into(), bank_id: bank.clone(), learned: true,
                    network: bundled.and_then(|b| b.network.clone()), kind: bundled.and_then(|b| b.kind.clone()) });
            }
            if let Some(b) = bundled {
                return Some(BinMatch { prefix: prefix.into(), bank_id: b.bank_id.clone(), learned: false, network: b.network.clone(), kind: b.kind.clone() });
            }
        }
        None
    }
}

pub fn is_valid_bin_prefix(p: &str) -> bool { (6..=8).contains(&p.len()) && p.chars().all(|c| c.is_ascii_digit()) }

pub fn digits(s: &str) -> String { s.chars().filter(|c| c.is_ascii_digit()).collect() }

pub const NETWORKS: [&str; 13] = ["visa", "visa_debit", "vpay", "mastercard", "debit_mastercard", "maestro", "girocard", "amex", "diners", "discover", "jcb", "unionpay", "other"];
pub const CARD_KINDS: [&str; 4] = ["credit", "debit", "prepaid", "charge"];

pub fn network_family(n: &str) -> &str {
    match n { "visa_debit" | "vpay" => "visa", "debit_mastercard" => "mastercard", _ => n }
}

/// Netz aus öffentlich bekannten IIN-Bereichen (längere Präfixe zuerst).
pub fn detect_network(pan: &str) -> Option<&'static str> {
    let d = digits(pan);
    if d.is_empty() { return None; }
    const R: &[(&str, &str, &str)] = &[
        ("676770", "676770", "maestro"), ("676774", "676774", "maestro"), ("622126", "622925", "unionpay"),
        ("3528", "3589", "jcb"), ("2221", "2720", "mastercard"), ("6011", "6011", "discover"), ("6304", "6304", "maestro"),
        ("6759", "6759", "maestro"), ("6761", "6763", "maestro"), ("3095", "3095", "diners"),
        ("300", "305", "diners"), ("644", "649", "discover"), ("639", "639", "maestro"),
        ("34", "34", "amex"), ("37", "37", "amex"), ("36", "36", "diners"), ("38", "39", "diners"), ("51", "55", "mastercard"),
        ("50", "50", "maestro"), ("56", "58", "maestro"), ("65", "65", "discover"), ("62", "62", "unionpay"),
        ("4", "4", "visa"),
    ];
    for (from, to, net) in R {
        let n = from.len();
        if d.len() < n { continue; }
        let head: u64 = d[..n].parse().unwrap_or(0);
        if head >= from.parse().unwrap() && head <= to.parse().unwrap() { return Some(net); }
    }
    None
}

pub fn luhn_valid(pan: &str) -> bool {
    let d = digits(pan);
    if d.len() < 12 || d.len() > 19 { return false; }
    let mut sum = 0;
    for (i, c) in d.bytes().rev().enumerate() {
        let mut n = (c - b'0') as u32;
        if i % 2 == 1 { n *= 2; if n > 9 { n -= 9; } }
        sum += n;
    }
    sum % 10 == 0
}

/// Ablaufdatum normalisieren auf MM/JJ; None = ungültig.
pub fn normalize_expiry(s: &str) -> Option<String> {
    let s = s.trim();
    let (m, y) = if let Some(i) = s.find(['/', '-', '.', ' ']) {
        (s[..i].trim(), s[i + 1..].trim())
    } else if s.len() == 4 || s.len() == 6 { (&s[..2], &s[2..]) } else { return None };
    if !(1..=2).contains(&m.len()) || !(y.len() == 2 || y.len() == 4) { return None; }
    let month: u32 = m.parse().ok()?;
    let mut year: u32 = y.parse().ok()?;
    if !(1..=12).contains(&month) { return None; }
    if y.len() == 2 { year += 2000; }
    Some(format!("{month:02}/{:02}", year % 100))
}

/// (abgelaufen, läuft in 60 Tagen ab) bezogen auf (Jahr, Monat) von heute.
pub fn expiry_state(expiry: &str, today: (i32, u32)) -> (bool, bool) {
    let Some(n) = normalize_expiry(expiry) else { return (false, false) };
    let m: i32 = n[..2].parse().unwrap();
    let y: i32 = 2000 + n[3..].parse::<i32>().unwrap();
    let months_left = (y - today.0) * 12 + (m - today.1 as i32);
    (months_left < 0, (0..=1).contains(&months_left))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weltweite_marken_finden_die_gemeinsame_serie() {
        let t = Templates::load();
        assert_eq!(t.bank("revolut-ch").unwrap().id, "revolut");
        assert_eq!(t.bank("amex-fr").unwrap().id, "amex-de");
        assert_eq!(t.bank("sparkasse").unwrap().id, "sparkasse");
        assert!(t.bank("sparkasse-fr").is_none());
        assert!(t.bank("gibtsnicht").is_none());
    }

    #[test]
    fn weitere_vorlagen_nach_land() {
        let t = Templates::load();
        let de = t.weitere(Some("sparkasse"), Some("DE"));
        assert!(!de.is_empty() && de.iter().all(|b| b.id != "sparkasse" && (b.country == "DE" || b.country == "INT")));
        let pe = t.weitere(Some("bcp"), Some("DE"));
        assert!(pe.iter().any(|b| b.country == "PE") && pe.iter().any(|b| b.country == "DE"));
        assert_eq!(pe[0].country, "DE");
        assert!(t.weitere(None, Some("XX")).iter().any(|b| b.country == "DE"));
    }

    /// Jede Vorlage aller Länder: eindeutige Kennung, zur Bank passend, bekanntes Netz, lesbare Flächen.
    #[test]
    fn vorlagen_aller_laender_sind_gueltig() {
        let t = Templates::load();
        let (mut banken, mut designs) = (std::collections::HashSet::new(), std::collections::HashSet::new());
        for b in &t.banks {
            assert!(!b.id.is_empty() && banken.insert(b.id.clone()), "Bank doppelt: {}", b.id);
            assert!(!b.name.is_empty() && (b.country.len() == 2 || b.country == "INT"), "{}", b.id);
            for p in &b.products {
                assert!(p.design.id.starts_with(&format!("bank.{}.", b.id)), "{} bei {}", p.design.id, b.id);
                assert!(designs.insert(p.design.id.clone()), "Design doppelt: {}", p.design.id);
                assert!(p.kind.as_deref().is_none_or(|k| CARD_KINDS.contains(&k)), "{}: {:?}", p.design.id, p.kind);
                assert!(p.network.as_deref().is_none_or(|n| NETWORKS.contains(&n)), "{}: {:?}", p.design.id, p.network);
                let wieder = CardDesign::from_json(&p.design.to_json()).unwrap();
                assert_eq!(wieder.areas, p.design.areas, "{}", p.design.id);
            }
        }
        for text in BANKS {
            for b in serde_json::from_str::<Value>(text).unwrap()["banks"].as_array().unwrap() {
                for p in b["products"].as_array().unwrap() {
                    let roh = p["design"]["areas"].as_array().map_or(0, Vec::len);
                    let id = p["design"]["id"].as_str().unwrap_or("?");
                    assert_eq!(t.design_by_id(id).map(|d| d.areas.len()), Some(roh), "Fläche verworfen: {id}");
                }
            }
        }
    }
}
