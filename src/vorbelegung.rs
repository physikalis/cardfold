//! Vorausfüllen im Eintragseditor: welche Felder Cardfold schreiben darf und was hineinkommt.
//! Grundsatz: nur leere Felder und solche, die Cardfold selbst gefüllt hat. Von Hand
//! Getipptes wird nie überschrieben.

use crate::bankdaten::{Bank, Vorbelegung, vereinfacht};
use crate::types::CardType;
use crate::vault::Entry;
use std::collections::{HashMap, HashSet};

/// Felder, die sich aus Kartennummer, Bank und Produkt ergeben.
pub const VERWALTET: [&str; 9] = ["Issuer", "Product", "Card Kind", "Network", "Block Hotline Domestic",
    "Block Hotline Abroad", "Service Phone", "URL", "Banking App"];

/// Felder, deren Vorgabe „116 116“ nur für deutsche Karten gilt.
const SPERRNOTRUF: [&str; 2] = ["Block Hotline Domestic", "Block Hotline Abroad"];

/// Merkt, welche Werte von Cardfold stammen: Feld → geschriebener Wert (auch „geleert“).
#[derive(Default, Debug)]
pub struct Herkunft {
    eigene: HashMap<String, String>,
    /// Von Hand überschriebene automatische Werte, für „↺ zurücksetzen“.
    frueher: HashMap<String, String>,
}

impl Herkunft {
    /// Für einen neuen Eintrag: die Vorgaben des Kartentyps gelten als von Cardfold geschrieben.
    pub fn neu(e: &Entry, t: &CardType) -> Herkunft {
        let mut h = Herkunft::default();
        for key in VERWALTET {
            if let (Some(vorgabe), Some(wert)) = (vorgabe(t, key), e.get(key)) {
                if vorgabe == wert { h.eigene.insert(key.into(), wert.into()); }
            }
        }
        h
    }

    /// Der Benutzer hat das Feld selbst bearbeitet.
    pub fn von_hand(&mut self, key: &str) {
        if let Some(v) = self.eigene.remove(key).filter(|v| !v.trim().is_empty()) { self.frueher.insert(key.into(), v); }
    }

    /// Automatischer Wert, den der Benutzer überschrieben hat (für „↺“).
    pub fn zurueck(&self, e: &Entry, key: &str) -> Option<&str> {
        self.frueher.get(key).map(String::as_str).filter(|v| *v != e.get(key).unwrap_or(""))
    }

    /// Stammt der jetzige Wert von Cardfold?
    pub fn ist_eigen(&self, e: &Entry, key: &str) -> bool {
        self.eigene.get(key).map(String::as_str) == Some(e.get(key).unwrap_or(""))
    }

    pub fn darf(&self, e: &Entry, key: &str) -> bool {
        e.get(key).is_none_or(|v| v.trim().is_empty()) || self.ist_eigen(e, key)
    }

    /// Schreibt `wert` und merkt ihn als eigenen. `true`, wenn sich der Eintrag geändert hat.
    pub fn schreiben(&mut self, e: &mut Entry, key: &str, wert: &str) -> bool {
        self.eigene.insert(key.into(), wert.into());
        self.frueher.remove(key);
        let geaendert = e.get(key).unwrap_or("") != wert;
        e.set(key, wert);
        geaendert
    }
}

fn vorgabe<'a>(t: &'a CardType, key: &str) -> Option<&'a str> {
    t.field(key).and_then(|f| f.default_value.as_deref()).filter(|v| !v.is_empty())
}

/// Gilt der voreingestellte Sperr-Notruf 116 116 für Karten dieser Bank?
pub fn notruf_116_gilt(bank: Option<&Bank>) -> bool {
    bank.is_none_or(|b| b.land == "DE" && !b.hinweise().iter().any(|h| h.contains("116 116 gilt nicht")))
}

/// Schreibt den Vorschlag in den Eintrag und gibt die geänderten Felder zurück. Fällt ein
/// Vorschlag weg (andere Bank, Nummer gelöscht), kehrt ein von Cardfold gefülltes Feld zur
/// Vorgabe zurück. `gerade` ist das Feld, in dem getippt wird; es bleibt unangetastet.
pub fn anwenden(e: &mut Entry, t: &CardType, h: &mut Herkunft, v: &Vorbelegung, gerade: Option<&str>) -> HashSet<&'static str> {
    let mut geaendert = HashSet::new();
    for key in VERWALTET {
        if t.field(key).is_none() || gerade == Some(key) || !h.darf(e, key) { continue; }
        // Ohne Bank wäre das Produkt nur der Netzname.
        let vorschlag = v.felder.iter().find(|f| f.schluessel == key).map(|f| f.wert.as_str())
            .filter(|_| key != "Product" || v.bank.is_some());
        let wert = match vorschlag {
            Some(w) => w,
            // Zurück zur Vorgabe nur, wenn der Benutzer das Feld nicht selbst geleert hat.
            None if h.eigene.contains_key(key) => {
                let gilt = !SPERRNOTRUF.contains(&key) || notruf_116_gilt(v.bank);
                vorgabe(t, key).filter(|_| gilt).unwrap_or("")
            }
            None => continue,
        };
        if h.schreiben(e, key, wert) { geaendert.insert(key); }
    }
    geaendert
}

/// Felder, deren vorausgefüllter Wert nicht auf der Seite der Bank bestätigt ist.
pub fn unsichere(e: &Entry, h: &Herkunft, v: &Vorbelegung) -> HashSet<String> {
    v.felder.iter()
        .filter(|f| f.unsicher && e.get(f.schluessel) == Some(f.wert.as_str()) && h.ist_eigen(e, f.schluessel))
        .map(|f| f.schluessel.to_string()).collect()
}

/// Titelvorschlag aus Bank und Produkt, z. B. „BCP Visa Debit“; der Bankname steht nur einmal.
pub fn kartenname(bank: &str, produkt: &str) -> String {
    let (bank, produkt) = (bank.trim(), produkt.trim());
    if !bank.is_empty() && vereinfacht(produkt).contains(&vereinfacht(bank)) { return produkt.to_string(); }
    format!("{bank} {produkt}").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bankdaten::{Bankdaten, Eingabe};
    use crate::types::builtin_type;

    fn neu() -> (Entry, &'static CardType, Herkunft) {
        let t = builtin_type("credit_card").unwrap();
        let t0 = chrono::DateTime::from_timestamp(0, 0).unwrap().naive_utc();
        let mut e = Entry { uuid: String::new(), type_id: t.id.clone(), title: String::new(), values: HashMap::new(), design: None,
            attachments: vec![], tags: vec![], favorite: false, in_trash: false, created: t0, modified: t0, moved: None, folder: String::new(), protected: Default::default() };
        for f in &t.fields {
            if let Some(d) = f.default_value.as_deref() { e.set(&f.key, d); }
        }
        let h = Herkunft::neu(&e, t);
        (e, t, h)
    }

    fn waehlen(d: &Bankdaten, e: &mut Entry, t: &CardType, h: &mut Herkunft, nummer: &str, bank: Option<&str>) {
        let v = d.vorbelegen(&Eingabe { nummer, bank, land: Some("DE"), ..Default::default() });
        anwenden(e, t, h, &v, None);
    }

    const VISA: &str = "4000056655665556";

    #[test]
    fn nummer_und_bank_fuellen_die_felder() {
        let d = Bankdaten::eingebaut();
        let (mut e, t, mut h) = neu();
        assert_eq!(e.get("Block Hotline Domestic"), Some("116 116"));
        waehlen(&d, &mut e, t, &mut h, VISA, Some("bcp"));
        assert_eq!(e.get("Issuer"), Some("BCP"));
        assert_eq!(e.get("Network"), Some("visa"));
        assert_eq!(e.get("Product"), Some("Visa"));
        assert_eq!(e.get("Block Hotline Domestic"), Some("(01) 311-9898"));
        // Die Bankkarte hat nur noch eine Sperrnummer (Entscheidung E); ins Ausland-Feld schreibt Cardfold nichts.
        assert_eq!(e.get("Block Hotline Abroad"), None);
        assert_eq!(kartenname(e.get("Issuer").unwrap(), e.get("Product").unwrap()), "BCP Visa");
    }

    #[test]
    fn ohne_bank_nur_das_netz() {
        let d = Bankdaten::eingebaut();
        let (mut e, t, mut h) = neu();
        waehlen(&d, &mut e, t, &mut h, "5555555555554444", None);
        assert_eq!(e.get("Network"), Some("mastercard"));
        assert_eq!(e.get("Product"), None);
        assert_eq!(e.get("Issuer"), None);
        assert_eq!(e.get("Block Hotline Domestic"), Some("116 116"));
    }

    #[test]
    fn von_hand_getipptes_bleibt() {
        let d = Bankdaten::eingebaut();
        let (mut e, t, mut h) = neu();
        e.set("Block Hotline Domestic", "0123 eigene");
        h.von_hand("Block Hotline Domestic");
        e.set("Network", "maestro");
        h.von_hand("Network");
        waehlen(&d, &mut e, t, &mut h, VISA, Some("bcp"));
        assert_eq!(e.get("Block Hotline Domestic"), Some("0123 eigene"));
        assert_eq!(e.get("Network"), Some("maestro"));
        assert_eq!(e.get("Issuer"), Some("BCP"));
    }

    #[test]
    fn selbst_geleerte_vorgabe_kehrt_nicht_zurueck() {
        let d = Bankdaten::eingebaut();
        let (mut e, t, mut h) = neu();
        e.set("Block Hotline Domestic", "");
        h.von_hand("Block Hotline Domestic");
        waehlen(&d, &mut e, t, &mut h, VISA, None);
        assert_eq!(e.get("Block Hotline Domestic"), None);
    }

    #[test]
    fn bankwechsel_nimmt_fremde_nummern_wieder_heraus() {
        let d = Bankdaten::eingebaut();
        let (mut e, t, mut h) = neu();
        waehlen(&d, &mut e, t, &mut h, "", Some("bcp"));
        // Nummer je Kartenart: 116 116 bleibt stehen, die Banknummern stehen zur Wahl.
        let v = d.vorbelegen(&Eingabe { bank: Some("deutsche-bank"), ..Default::default() });
        anwenden(&mut e, t, &mut h, &v, None);
        assert_eq!(e.get("Block Hotline Domestic"), Some("116 116"));
        assert!(v.auswahl.iter().any(|a| a.schluessel == "Block Hotline Domestic" && a.noetig));
        waehlen(&d, &mut e, t, &mut h, "", None);
        assert_eq!(e.get("Issuer"), None);
        assert_eq!(e.get("URL"), None);
        assert_eq!(e.get("Block Hotline Domestic"), Some("116 116"));
    }

    #[test]
    fn deutscher_notruf_nur_wo_er_gilt() {
        let d = Bankdaten::eingebaut();
        let (mut e, t, mut h) = neu();
        waehlen(&d, &mut e, t, &mut h, "", Some("easybank-de"));
        assert_eq!(e.get("Block Hotline Domestic"), None);
        assert_eq!(e.get("Block Hotline Abroad"), None);
        // Zurück auf „ohne Bank“: die Vorgabe kommt wieder.
        waehlen(&d, &mut e, t, &mut h, "", None);
        assert_eq!(e.get("Block Hotline Domestic"), Some("116 116"));
    }

    #[test]
    fn bestehender_eintrag_fuellt_nur_leeres() {
        let d = Bankdaten::eingebaut();
        let (mut e, t, _) = neu();
        e.set("Network", "maestro");
        let mut h = Herkunft::default();
        waehlen(&d, &mut e, t, &mut h, VISA, Some("bcp"));
        assert_eq!(e.get("Network"), Some("maestro"));
        assert_eq!(e.get("Block Hotline Domestic"), Some("116 116"));
        assert_eq!(e.get("Issuer"), Some("BCP"));
    }

    #[test]
    fn name_ohne_doppelte_bank() {
        assert_eq!(kartenname("BCP", "Visa Debit"), "BCP Visa Debit");
        assert_eq!(kartenname("BCP", "Tarjeta de Débito Visa Clásica BCP"), "Tarjeta de Débito Visa Clásica BCP");
        assert_eq!(kartenname("", "Visa"), "Visa");
        assert_eq!(kartenname("BCP", ""), "BCP");
    }
}
