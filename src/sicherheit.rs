//! Sicherheitsübersicht (PC und Android), komplett offline: schwache, mehrfach verwendete, sehr alte und
//! abgelaufene Passwörter. Keine Netzverbindung, keine Leak-Prüfung. Passwörter werden nur im Speicher
//! verglichen und nie protokolliert; der Bericht enthält keine Passwörter.

use crate::staerke;
use crate::types::{parse_extra_fields, CardType, EXTRA_FIELDS_KEY};
use crate::vault::{Entry, PwZeiten};
use chrono::NaiveDateTime;
use std::collections::HashMap;

/// Wählbare Grenzen für „sehr alt“ in Tagen (0 = nicht prüfen); Vorgabe 2 Jahre.
pub const ALT_TAGE: [i64; 6] = [182, 365, 730, 1095, 1825, 0];
pub const ALT_VORGABE: i64 = 730;

/// Art eines Befunds (Reihenfolge = Kacheln).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Art { Schwach, Mehrfach, Alt, Abgelaufen }

pub const ARTEN: [Art; 4] = [Art::Schwach, Art::Mehrfach, Art::Alt, Art::Abgelaufen];

impl Art {
    pub fn index(self) -> usize { ARTEN.iter().position(|a| *a == self).unwrap_or(0) }
}

/// Ein Passwortfeld eines Eintrags, das geprüft wird.
pub struct Kandidat<'a> {
    /// Kennung für den Sprung zum Eintrag (am PC „Tresor::uuid“, am Handy die uuid).
    pub schluessel: String,
    pub feld: String,
    pub wert: &'a str,
    /// Titel, Benutzername, Website: Wörter, die ein gezielter Angreifer zuerst probiert.
    pub eigene: Vec<String>,
    pub geaendert: Option<NaiveDateTime>,
    pub ablauf: Option<NaiveDateTime>,
}

/// Ein Befund (ohne Passwort).
#[derive(Clone, Debug, PartialEq)]
pub struct Befund {
    pub schluessel: String,
    pub feld: String,
    pub art: Art,
    /// Schwach: Stufe 0 (sehr schwach) oder 1 (schwach).
    pub stufe: u8,
    /// Mehrfach: Nummer der Gruppe gleicher Passwörter und Zahl der Einträge darin.
    pub gruppe: usize,
    pub anzahl: usize,
    /// Alt: seit wann der Wert gilt; abgelaufen: Ablaufdatum.
    pub zeit: Option<NaiveDateTime>,
}

#[derive(Clone, Debug, Default)]
pub struct Bericht {
    pub befunde: Vec<Befund>,
    /// Geprüfte Passwortfelder.
    pub geprueft: usize,
}

impl Bericht {
    /// Zahl der Befunde einer Art (je Passwortfeld).
    pub fn anzahl(&self, a: Art) -> usize { self.befunde.iter().filter(|b| b.art == a).count() }
    /// Befunde einer Art (`None` = alle), sortiert wie in `pruefen`.
    pub fn liste(&self, a: Option<Art>) -> Vec<&Befund> { self.befunde.iter().filter(|b| a.is_none_or(|a| b.art == a)).collect() }
}

/// Passwortfelder eines Eintrags: Felder der Art „password“ aus Typ und eigenen Zusatzfeldern, dazu immer „Password“.
pub fn pw_felder(e: &Entry, t: &CardType) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    let mut nimm = |k: &str| { if e.get(k).is_some() && !v.iter().any(|x| x == k) { v.push(k.to_string()); } };
    nimm("Password");
    for f in &t.fields { if f.kind == "password" { nimm(&f.key); } }
    for f in parse_extra_fields(e.values.get(EXTRA_FIELDS_KEY).map(String::as_str)) { if f.kind == "password" { nimm(&f.key); } }
    v
}

/// Kandidaten aus den Einträgen eines Tresors. `typ` liefert den Kartentyp, `schluessel` die Kennung zum Springen.
pub fn kandidaten<'a>(eintraege: &'a [Entry], zeiten: &HashMap<String, PwZeiten>, typ: impl Fn(&Entry) -> CardType,
                      schluessel: impl Fn(&Entry) -> String) -> Vec<Kandidat<'a>> {
    let mut out = vec![];
    for e in eintraege.iter().filter(|e| !e.in_trash) {
        let t = typ(e);
        let z = zeiten.get(&e.uuid);
        let eigene = staerke::eigene_woerter(&[&e.title, e.get("UserName").unwrap_or(""), e.get("URL").unwrap_or("")]);
        for f in pw_felder(e, &t) {
            let Some(wert) = e.values.get(&f).map(String::as_str).filter(|w| !w.is_empty()) else { continue };
            out.push(Kandidat {
                schluessel: schluessel(e), wert, eigene: eigene.clone(),
                geaendert: z.and_then(|z| z.geaendert.get(&f).copied()).or(Some(e.modified)),
                ablauf: z.and_then(|z| z.ablauf),
                feld: f,
            });
        }
    }
    out
}

/// Alle Prüfungen. `alt_tage` = 0 schaltet „sehr alt“ ab.
pub fn pruefen(k: &[Kandidat], jetzt: NaiveDateTime, alt_tage: i64) -> Bericht {
    let mut befunde = vec![];
    let leer = |k: &Kandidat, art: Art| Befund { schluessel: k.schluessel.clone(), feld: k.feld.clone(), art, stufe: 0, gruppe: 0, anzahl: 0, zeit: None };
    // Schwach (schwächste zuerst)
    let mut schwach: Vec<(f64, Befund)> = vec![];
    for x in k {
        let s = staerke::schaetzen_mit(x.wert, &x.eigene);
        if s.schwach() { schwach.push((s.bits, Befund { stufe: s.stufe, ..leer(x, Art::Schwach) })); }
    }
    schwach.sort_by(|a, b| a.0.total_cmp(&b.0));
    befunde.extend(schwach.into_iter().map(|(_, b)| b));
    // Mehrfach: gleiche Werte in verschiedenen Einträgen (größte Gruppe zuerst)
    let mut gleich: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, x) in k.iter().enumerate() { gleich.entry(x.wert).or_default().push(i); }
    let mut gruppen: Vec<Vec<usize>> = gleich.into_values().filter(|g| {
        let mut s: Vec<&str> = g.iter().map(|i| k[*i].schluessel.as_str()).collect();
        s.sort();
        s.dedup();
        s.len() >= 2
    }).collect();
    gruppen.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| k[a[0]].schluessel.cmp(&k[b[0]].schluessel)));
    for (n, g) in gruppen.iter().enumerate() {
        for i in g { befunde.push(Befund { gruppe: n + 1, anzahl: g.len(), ..leer(&k[*i], Art::Mehrfach) }); }
    }
    // Sehr alt (älteste zuerst)
    if alt_tage > 0 {
        let grenze = jetzt - chrono::Duration::days(alt_tage);
        let mut alt: Vec<Befund> = k.iter().filter_map(|x| x.geaendert.filter(|t| *t < grenze).map(|t| Befund { zeit: Some(t), ..leer(x, Art::Alt) })).collect();
        alt.sort_by_key(|b| b.zeit);
        befunde.extend(alt);
    }
    // Abgelaufen (am längsten abgelaufen zuerst)
    let mut ab: Vec<Befund> = k.iter().filter_map(|x| x.ablauf.filter(|t| *t <= jetzt).map(|t| Befund { zeit: Some(t), ..leer(x, Art::Abgelaufen) })).collect();
    ab.sort_by_key(|b| b.zeit);
    befunde.extend(ab);
    Bericht { befunde, geprueft: k.len() }
}

/// Ganze Jahre bzw. Monate seit `t` (für „seit 3 Jahren“): (Jahre, Monate).
pub fn alter(t: NaiveDateTime, jetzt: NaiveDateTime) -> (i64, i64) {
    let tage = (jetzt - t).num_days().max(0);
    (tage / 365, tage / 30)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn tag(y: i32, m: u32, d: u32) -> NaiveDateTime { NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(12, 0, 0).unwrap() }

    fn k<'a>(s: &str, wert: &'a str, geaendert: NaiveDateTime, ablauf: Option<NaiveDateTime>) -> Kandidat<'a> {
        Kandidat { schluessel: s.into(), feld: "Password".into(), wert, eigene: vec![], geaendert: Some(geaendert), ablauf }
    }

    #[test]
    fn alle_arten() {
        let jetzt = tag(2026, 12, 21);
        let ks = vec![
            k("a", "Sommer2024!", tag(2026, 6, 1), None),
            k("b", "k8#Lm2pQ-vX7!rT9", tag(2026, 6, 1), None),
            k("c", "k8#Lm2pQ-vX7!rT9", tag(2021, 1, 1), None),
            k("d", "Zq7&uLp3^Vn8*Ks1", tag(2026, 1, 1), Some(tag(2026, 11, 30))),
            k("e", "tKw9-mZp4-Ld7x-QrA2", tag(2026, 1, 1), Some(tag(2027, 5, 1))),
        ];
        let b = pruefen(&ks, jetzt, 730);
        assert_eq!((b.anzahl(Art::Schwach), b.anzahl(Art::Mehrfach), b.anzahl(Art::Alt), b.anzahl(Art::Abgelaufen)), (1, 2, 1, 1));
        assert_eq!(b.liste(Some(Art::Schwach))[0].schluessel, "a");
        assert_eq!(b.liste(Some(Art::Alt))[0].schluessel, "c");
        assert_eq!(b.liste(Some(Art::Abgelaufen))[0].schluessel, "d");
        assert!(b.liste(Some(Art::Mehrfach)).iter().all(|x| x.anzahl == 2 && x.gruppe == 1));
        assert_eq!(b.geprueft, 5);
        // „sehr alt“ abgeschaltet
        assert_eq!(pruefen(&ks, jetzt, 0).anzahl(Art::Alt), 0);
        // Der Bericht enthält keine Passwörter
        assert!(!format!("{b:?}").contains("k8#Lm2pQ"));
    }

    #[test]
    fn gleicher_eintrag_zaehlt_nicht_doppelt() {
        let jetzt = tag(2026, 12, 21);
        let mut a = k("a", "k8#Lm2pQ-vX7!rT9", jetzt, None);
        let mut b = k("a", "k8#Lm2pQ-vX7!rT9", jetzt, None);
        a.feld = "Password".into();
        b.feld = "Router Admin Password".into();
        assert_eq!(pruefen(&[a, b], jetzt, 730).anzahl(Art::Mehrfach), 0);
    }

    #[test]
    fn alter_in_jahren() {
        assert_eq!(alter(tag(2023, 12, 1), tag(2026, 12, 21)).0, 3);
        assert_eq!(alter(tag(2026, 12, 22), tag(2026, 12, 21)), (0, 0));
    }
}
