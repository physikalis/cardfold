//! Bankdaten: Banken und Kartenherausgeber aus `data/banken/`, Erkennung von Kartennetz
//! und Bank, Vorbelegung neuer Einträge, Vergleich mit gespeicherten Einträgen und
//! Nachladen einer signierten Liste. Format: `data/banken/README.md`,
//! Einbindung in die Oberfläche: `data/banken/Einbindung.md`.
//!
//! Die Nummernbereiche folgen der Tabelle unter
//! https://en.wikipedia.org/wiki/Payment_card_number (Stand 13.12.2026); der Bereich 68
//! für girocard stammt aus der offenen BIN-Sammlung (dort ausnahmslos girocard).

use crate::templates::{digits, luhn_valid, network_family};
use std::collections::HashMap;
use std::path::Path;

macro_rules! dateien {
    ($($name:literal),* $(,)?) => { &[$(($name, include_str!(concat!("../data/banken/", $name)))),*] };
}

/// Mit dem Programm ausgelieferter Stand.
const EINGEBAUT: &[(&str, &str)] = dateien!(
    "at.md", "be.md", "bg.md", "ch.md", "cy.md", "cz.md", "de.md", "dk.md", "ee.md", "es.md", "fi.md",
    "fr.md", "gb.md", "gr.md", "hr.md", "hu.md", "ie.md", "is.md", "it.md", "li.md", "lt.md", "lu.md",
    "lv.md", "mt.md", "nl.md", "no.md", "pe.md", "pl.md", "pt.md", "ro.md", "se.md", "si.md", "sk.md",
    "bins.csv",
);

const LAENDER: &[(&str, &str)] = &[
    ("AT", "Österreich"), ("BE", "Belgien"), ("BG", "Bulgarien"), ("CH", "Schweiz"), ("CY", "Zypern"),
    ("CZ", "Tschechien"), ("DE", "Deutschland"), ("DK", "Dänemark"), ("EE", "Estland"), ("ES", "Spanien"),
    ("FI", "Finnland"), ("FR", "Frankreich"), ("GB", "Vereinigtes Königreich"), ("GR", "Griechenland"),
    ("HR", "Kroatien"), ("HU", "Ungarn"), ("IE", "Irland"), ("IS", "Island"), ("IT", "Italien"),
    ("LI", "Liechtenstein"), ("LT", "Litauen"), ("LU", "Luxemburg"), ("LV", "Lettland"), ("MT", "Malta"),
    ("NL", "Niederlande"), ("NO", "Norwegen"), ("PE", "Peru"), ("PL", "Polen"), ("PT", "Portugal"),
    ("RO", "Rumänien"), ("SE", "Schweden"), ("SI", "Slowenien"), ("SK", "Slowakei"),
];

/// Name des Landes in der Sprache der App (Schlüssel design_country_…); unbekannte Länder als Kürzel.
pub fn landesname(code: &str) -> String {
    if !LAENDER.iter().any(|(c, _)| *c == code) { return code.to_string(); }
    let k = format!("design_country_{code}");
    if crate::i18n::has(&k) { crate::i18n::t(&k) } else { code.to_string() }
}

// ---- Kartennetz --------------------------------------------------------------------

/// Netz allein aus den öffentlich bekannten Nummernbereichen.
pub fn netz_aus_bereich(pan: &str) -> Option<&'static str> {
    // längere Anfänge zuerst
    const BEREICHE: &[(u32, u32, &str)] = &[
        (2221, 2720, "mastercard"), (3528, 3589, "jcb"), (6011, 6011, "discover"), (6304, 6304, "maestro"),
        (644, 649, "discover"), (639, 639, "maestro"),
        (30, 30, "diners"), (34, 34, "amex"), (36, 36, "diners"), (37, 37, "amex"), (38, 39, "diners"),
        (50, 50, "maestro"), (51, 55, "mastercard"), (56, 59, "maestro"), (62, 62, "unionpay"),
        (65, 65, "discover"), (67, 67, "maestro"), (68, 68, "girocard"),
        (4, 4, "visa"),
    ];
    let d = digits(pan);
    BEREICHE.iter().find(|(von, bis, _)| {
        let n = von.to_string().len();
        d.len() >= n && d[..n].parse::<u32>().is_ok_and(|kopf| kopf >= *von && kopf <= *bis)
    }).map(|(_, _, netz)| *netz)
}

/// Prüfziffer nach Luhn. `None`, solange die Nummer noch nicht vollständig sein kann.
pub fn pruefziffer(pan: &str) -> Option<bool> {
    let d = digits(pan);
    let vollstaendig = match netz_aus_bereich(&d) {
        Some("amex") => d.len() == 15,
        Some("diners") => (14..=19).contains(&d.len()),
        Some("visa") => matches!(d.len(), 13 | 16 | 19),
        Some("maestro") | None => (12..=19).contains(&d.len()),
        Some(_) => (16..=19).contains(&d.len()),
    };
    vollstaendig.then(|| luhn_valid(&d))
}

/// Passt das gewählte Netz zu einem erkannten? `pan` nur für Sonderbereiche.
fn vertraeglich(gewaehlt: &str, erkannt: &str, pan: &str) -> bool {
    let (g, e) = (network_family(gewaehlt), network_family(erkannt));
    if g.is_empty() || g == "other" || g == e { return true; }
    match g {
        // girocard ist meist mit einem zweiten Netz gepaart, dessen Nummer aufgedruckt sein kann.
        "girocard" => matches!(e, "maestro" | "visa" | "mastercard"),
        "maestro" => e == "girocard",
        // gemeinsamer Bereich 622126–622925
        "discover" => e == "unionpay" && pan.get(..6).and_then(|k| k.parse::<u32>().ok()).is_some_and(|k| (622126..=622925).contains(&k)),
        // Diners Club USA und Kanada: 54 und 55
        "diners" => e == "mastercard" && (pan.starts_with("54") || pan.starts_with("55")),
        _ => false,
    }
}

pub fn netzname(netz: &str) -> &str {
    match netz {
        "visa" => "Visa", "visa_debit" => "Visa Debit", "vpay" => "V Pay", "mastercard" => "Mastercard",
        "debit_mastercard" => "Debit Mastercard", "maestro" => "Maestro", "girocard" => "girocard",
        "amex" => "American Express", "diners" => "Diners Club", "discover" => "Discover", "jcb" => "JCB",
        "unionpay" => "UnionPay", _ => netz,
    }
}

// ---- Liste ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status { Belegt, Unsicher, Offen, Alt }

impl Status {
    fn lesen(s: &str) -> Option<Status> {
        match s { "belegt" => Some(Status::Belegt), "unsicher" => Some(Status::Unsicher), "offen" => Some(Status::Offen), "alt" => Some(Status::Alt), _ => None }
    }
}

#[derive(Clone, Debug)]
pub struct Angabe {
    pub feld: String,
    pub wert: String,
    pub status: Status,
    /// TT.MM.JJJJ
    pub geprueft: String,
    pub quelle: String,
    pub anmerkung: String,
}

#[derive(Clone, Debug)]
pub struct Produkt { pub bezeichnung: String, pub netz: Option<String>, pub art: Option<String> }

#[derive(Debug)]
pub struct Bank {
    pub id: String,
    /// Länderkürzel aus dem Dateinamen
    pub land: String,
    pub angaben: Vec<Angabe>,
}

impl Bank {
    /// Geltende Angaben zu einem Feld (ohne offene und überholte), in Dateireihenfolge.
    pub fn gueltig<'a>(&'a self, feld: &'a str) -> impl Iterator<Item = &'a Angabe> {
        self.angaben.iter().filter(move |a| a.feld == feld && !a.wert.is_empty() && matches!(a.status, Status::Belegt | Status::Unsicher))
    }

    pub fn angabe<'a>(&'a self, feld: &'a str) -> Option<&'a Angabe> { self.gueltig(feld).next() }

    pub fn wert(&self, feld: &str) -> Option<&str> {
        self.angaben.iter().find(|a| a.feld == feld && !a.wert.is_empty() && matches!(a.status, Status::Belegt | Status::Unsicher)).map(|a| a.wert.as_str())
    }

    pub fn name(&self) -> &str { self.wert("name").unwrap_or(&self.id) }

    pub fn kurz(&self) -> &str { self.wert("kurz").unwrap_or_else(|| self.name()) }

    fn teile<'a>(&'a self, feld: &'a str) -> impl Iterator<Item = &'a str> {
        self.gueltig(feld).flat_map(|a| a.wert.split(';')).map(str::trim).filter(|s| !s.is_empty())
    }

    pub fn produkte(&self) -> Vec<Produkt> {
        self.gueltig("produkt").map(|a| {
            let mut t = a.wert.split(';').map(str::trim);
            let bezeichnung = t.next().unwrap_or("").to_string();
            let mut naechstes = || t.next().filter(|s| !s.is_empty() && *s != "?").map(String::from);
            Produkt { bezeichnung, netz: naechstes(), art: naechstes() }
        }).filter(|p| !p.bezeichnung.is_empty()).collect()
    }

    /// Gilt für dieses Feld keine Nummer allgemein (Zeile `je_nach`)?
    pub fn haengt_ab(&self, feld: &str) -> bool { self.teile("je_nach").any(|f| f == feld) }

    pub fn hinweise(&self) -> Vec<&str> { self.gueltig("hinweis").map(|a| a.wert.as_str()).collect() }

    fn passt_zu_name(&self, gesucht: &str) -> bool {
        [self.name(), self.kurz(), self.id.as_str()].into_iter()
            .chain(self.teile("alias")).chain(self.teile("frueher"))
            .any(|n| vereinfacht(n) == gesucht)
    }
}

#[derive(Clone, Debug)]
pub struct BinInfo {
    pub netz: Option<String>,
    pub art: Option<String>,
    pub kategorie: String,
    /// Kennung der Bank; leer, wenn nur das Netz bekannt ist
    pub bank: String,
}

pub struct Treffer<'a> {
    pub bank: Option<&'a Bank>,
    pub netz: Option<String>,
    pub art: Option<String>,
    pub kategorie: String,
    /// aus den eigenen Einträgen gelernt statt aus der Liste
    pub gelernt: bool,
}

pub struct Bankdaten {
    /// JJJJ-MM-TT, bei nachgeladenen Listen auch mit Uhrzeit
    pub stand: String,
    pub banken: Vec<Bank>,
    bins: HashMap<String, BinInfo>,
}

/// Zum Vergleichen von Namen: klein, ohne Akzente und Satzzeichen.
pub fn vereinfacht(s: &str) -> String {
    s.to_lowercase().chars().map(|c| match c {
        'á' | 'à' | 'â' | 'ã' | 'å' | 'ä' => 'a', 'é' | 'è' | 'ê' | 'ë' => 'e', 'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'ø' => 'o', 'ú' | 'ù' | 'û' | 'ü' => 'u', 'ñ' => 'n', 'ç' => 'c', c => c,
    }).filter(|c| c.is_alphanumeric()).collect()
}

/// Spalten einer Tabellenzeile; `\|` ist ein Strich im Text.
fn spalten(zeile: &str) -> Vec<String> {
    let z = zeile.trim().trim_start_matches('|');
    let z = z.strip_suffix('|').unwrap_or(z);
    z.replace("\\|", "\u{1}").split('|').map(|s| s.trim().replace('\u{1}', "|")).collect()
}

fn datum_sortierbar(d: &str) -> Option<String> {
    let t: Vec<&str> = d.split('.').collect();
    match t[..] { [tt, mm, jjjj] if tt.len() == 2 && mm.len() == 2 && jjjj.len() == 4 => Some(format!("{jjjj}-{mm}-{tt}")), _ => None }
}

fn land_lesen(land: &str, text: &str, banken: &mut Vec<Bank>) {
    let mut offen: Option<Bank> = None;
    for zeile in text.lines() {
        if let Some(id) = zeile.strip_prefix("## ") {
            banken.extend(offen.take());
            offen = Some(Bank { id: id.trim().to_string(), land: land.to_string(), angaben: vec![] });
        } else if zeile.starts_with('|') {
            let Some(bank) = offen.as_mut() else { continue };
            let s = spalten(zeile);
            // Kopf- und Trennzeile haben keinen gültigen Status.
            let Some(status) = s.get(2).and_then(|x| Status::lesen(x)) else { continue };
            let sp = |i: usize| s.get(i).cloned().unwrap_or_default();
            bank.angaben.push(Angabe { feld: sp(0), wert: sp(1), status, geprueft: sp(3), quelle: sp(4), anmerkung: sp(5) });
        }
    }
    banken.extend(offen);
}

fn bins_lesen(text: &str, bins: &mut HashMap<String, BinInfo>) {
    for zeile in text.lines().filter(|z| !z.starts_with('#')) {
        let s: Vec<&str> = zeile.split(';').map(str::trim).collect();
        let [bin, netz, art, kategorie, bank] = s[..] else { continue };
        if !(6..=8).contains(&bin.len()) || !bin.bytes().all(|b| b.is_ascii_digit()) { continue; }
        let opt = |v: &str| (!v.is_empty()).then(|| v.to_string());
        bins.insert(bin.to_string(), BinInfo { netz: opt(netz), art: opt(art), kategorie: kategorie.to_string(), bank: bank.to_string() });
    }
}

impl Bankdaten {
    pub fn eingebaut() -> Bankdaten { Bankdaten::aus_dateien(EINGEBAUT.iter().copied()) }

    fn aus_dateien<'a>(dateien: impl Iterator<Item = (&'a str, &'a str)>) -> Bankdaten {
        let mut banken = vec![];
        let mut bins = HashMap::new();
        for (name, text) in dateien {
            if name == "bins.csv" {
                bins_lesen(text, &mut bins);
            } else if let Some(land) = name.strip_suffix(".md").filter(|l| l.len() == 2) {
                land_lesen(&land.to_uppercase(), text, &mut banken);
            }
        }
        // Von Banken selbst veröffentlichte Nummernanfänge gehen der Sammlung vor.
        for b in &banken {
            for a in b.gueltig("bin") {
                let bin = digits(&a.wert);
                if (6..=8).contains(&bin.len()) {
                    bins.insert(bin, BinInfo { netz: None, art: None, kategorie: String::new(), bank: b.id.clone() });
                }
            }
        }
        let stand = banken.iter().flat_map(|b| &b.angaben).filter_map(|a| datum_sortierbar(&a.geprueft)).max().unwrap_or_default();
        Bankdaten { stand, banken, bins }
    }

    pub fn bank(&self, id: &str) -> Option<&Bank> { self.banken.iter().find(|b| b.id == id) }

    /// Derselbe Herausgeber (gleicher Kurzname) im Land des Benutzers, sonst `bank` selbst.
    /// Die Nummer verrät nur, wo die Karte ausgegeben ist; Nummern und Seiten gelten je Markt.
    pub fn im_land<'a>(&'a self, bank: &'a Bank, land: Option<&str>) -> &'a Bank {
        if Some(bank.land.as_str()) == land { return bank; }
        let kurz = vereinfacht(bank.kurz());
        self.banken.iter().find(|b| Some(b.land.as_str()) == land && vereinfacht(b.kurz()) == kurz).unwrap_or(bank)
    }

    /// Auswahlliste: Länder nach Namen (Sprache der App), `bevorzugt` (Kürzel) zuerst, Banken nach Namen.
    pub fn banken_nach_laendern(&self, bevorzugt: &[&str]) -> Vec<(&str, String, Vec<&Bank>)> {
        let mut je_land: HashMap<&str, Vec<&Bank>> = HashMap::new();
        for b in &self.banken { je_land.entry(b.land.as_str()).or_default().push(b); }
        let mut v: Vec<(&str, String, Vec<&Bank>)> = je_land.into_iter().map(|(code, mut banken)| {
            banken.sort_by_cached_key(|b| vereinfacht(b.name()));
            (code, landesname(code), banken)
        }).collect();
        v.sort_by_cached_key(|(code, name, _)| (bevorzugt.iter().position(|c| c == code).unwrap_or(usize::MAX), vereinfacht(name)));
        v
    }

    /// Bank über ihren Namen, früheren Namen oder eine andere Schreibweise; `land` entscheidet bei Gleichstand.
    pub fn bank_aus_name(&self, text: &str, land: Option<&str>) -> Option<&Bank> {
        let gesucht = vereinfacht(text);
        if gesucht.is_empty() { return None; }
        let mut alle = self.banken.iter().filter(|b| b.passt_zu_name(&gesucht));
        let erste = alle.next()?;
        if Some(erste.land.as_str()) == land { return Some(erste); }
        Some(alle.find(|b| Some(b.land.as_str()) == land).unwrap_or(erste))
    }

    /// Längster passender Nummernanfang. `gelernt` (Anfang → Kennung) geht vor.
    pub fn aus_nummer(&self, pan: &str, gelernt: &HashMap<String, String>) -> Option<Treffer<'_>> {
        let d = digits(pan);
        for n in (4..=d.len().min(11)).rev() {
            let anfang = &d[..n];
            let info = self.bins.get(anfang);
            let eigene = gelernt.get(anfang).and_then(|id| self.bank(id));
            if info.is_none() && eigene.is_none() { continue; }
            return Some(Treffer {
                gelernt: eigene.is_some(),
                bank: eigene.or_else(|| info.and_then(|i| self.bank(&i.bank))),
                netz: info.and_then(|i| i.netz.clone()),
                art: info.and_then(|i| i.art.clone()),
                kategorie: info.map(|i| i.kategorie.clone()).unwrap_or_default(),
            });
        }
        None
    }

    /// Netz aus der Nummer: zuerst die BIN-Liste, sonst die Nummernbereiche.
    pub fn netz(&self, pan: &str) -> Option<String> {
        self.aus_nummer(pan, &HashMap::new()).and_then(|t| t.netz).or_else(|| netz_aus_bereich(pan).map(String::from))
    }

    /// Für das Warnzeichen: `Some(erkanntes Netz)`, wenn die Auswahl nicht zur Nummer passt.
    pub fn netz_konflikt(&self, gewaehlt: &str, pan: &str) -> Option<String> {
        let d = digits(pan);
        let erkannt = self.netz(&d)?;
        (!vertraeglich(gewaehlt, &erkannt, &d)).then_some(erkannt)
    }
}

// ---- Vorbelegung ----------------------------------------------------------------------

/// Vorschlag für ein Feld des Eintrags.
#[derive(Debug)]
pub struct Feld {
    /// Schlüssel des Eintragsfelds wie in `data/builtin_types.json`
    pub schluessel: &'static str,
    pub wert: String,
    /// nicht auf der Seite der Bank bestätigt; in der Oberfläche kennzeichnen
    pub unsicher: bool,
}

/// Mehrere Werte für ein Feld (je Region oder Kartenart).
#[derive(Debug)]
pub struct Auswahl {
    pub schluessel: &'static str,
    /// Es wurde nichts vorausgefüllt, weil keine Nummer allgemein gilt.
    pub noetig: bool,
    /// (Wert, Anmerkung aus der Liste, unsicher)
    pub optionen: Vec<(String, String, bool)>,
}

pub struct Vorbelegung<'a> {
    pub bank: Option<&'a Bank>,
    pub netz: Option<String>,
    pub art: Option<String>,
    /// z. B. „BCP Visa Debit“
    pub kartenname: String,
    pub felder: Vec<Feld>,
    pub auswahl: Vec<Auswahl>,
    /// Kartenprodukte der Bank zur Auswahl, die zum Netz der Nummer passen
    pub produkte: Vec<Produkt>,
    pub hinweise: Vec<String>,
    pub pruefziffer: Option<bool>,
}

#[derive(Default)]
pub struct Eingabe<'a> {
    pub nummer: &'a str,
    /// in der Liste gewählte Bank (Kennung); geht der Erkennung vor
    pub bank: Option<&'a str>,
    /// der Benutzer hat keine oder eine unbekannte Bank angegeben: keine aus der Nummer nehmen
    pub ohne_bank: bool,
    /// gewähltes Produkt (Bezeichnung)
    pub produkt: Option<&'a str>,
    /// Land des Benutzers (Kürzel), für Herausgeber mit mehreren Märkten
    pub land: Option<&'a str>,
    pub gelernt: Option<&'a HashMap<String, String>>,
}

impl Bankdaten {
    pub fn vorbelegen(&self, e: &Eingabe) -> Vorbelegung<'_> {
        let pan = digits(e.nummer);
        let leer = HashMap::new();
        let treffer = self.aus_nummer(&pan, e.gelernt.unwrap_or(&leer));
        let bank = e.bank.and_then(|id| self.bank(id))
            .or_else(|| treffer.as_ref().and_then(|t| if t.gelernt { t.bank } else { t.bank.map(|b| self.im_land(b, e.land)) }))
            .filter(|_| !e.ohne_bank);
        let mut netz = treffer.as_ref().and_then(|t| t.netz.clone()).or_else(|| netz_aus_bereich(&pan).map(String::from));
        let mut art = treffer.as_ref().and_then(|t| t.art.clone());

        let alle = bank.map(Bank::produkte).unwrap_or_default();
        let gewaehlt = e.produkt.and_then(|n| alle.iter().find(|p| p.bezeichnung == n)).cloned();
        if let Some(p) = &gewaehlt {
            // Das Produkt verfeinert das Netz, widerspricht aber nie der Nummer.
            if let Some(n) = &p.netz && netz.as_deref().is_none_or(|erkannt| vertraeglich(n, erkannt, &pan)) { netz = Some(n.clone()); }
            if p.art.is_some() { art = p.art.clone(); }
        }
        let produkte: Vec<Produkt> = alle.into_iter()
            .filter(|p| match (&p.netz, &netz) { (Some(a), Some(b)) => vertraeglich(a, b, &pan), _ => true })
            .collect();

        let netzteil = netz.as_deref().map(netzname).unwrap_or("").to_string();
        let produktname = match &gewaehlt {
            Some(p) => p.bezeichnung.clone(),
            None if art.as_deref() == Some("prepaid") => format!("{netzteil} Prepaid").trim().to_string(),
            None => netzteil,
        };
        let kurz = bank.map(Bank::kurz).unwrap_or("");
        let kartenname = if !kurz.is_empty() && vereinfacht(&produktname).contains(&vereinfacht(kurz)) {
            produktname.clone()
        } else {
            format!("{kurz} {produktname}").trim().to_string()
        };

        let mut felder = vec![];
        let mut auswahl = vec![];
        let mut setze = |schluessel: &'static str, wert: &str, unsicher: bool| {
            if !wert.is_empty() { felder.push(Feld { schluessel, wert: wert.to_string(), unsicher }); }
        };
        // Netz und Art aus der offenen BIN-Sammlung sind nicht amtlich.
        setze("Network", netz.as_deref().unwrap_or(""), false);
        setze("Card Kind", art.as_deref().unwrap_or(""), treffer.is_some() && gewaehlt.is_none());
        setze("Product", &produktname, false);
        if let Some(b) = bank {
            setze("Issuer", b.kurz(), false);
            for (schluessel, feld) in [("Block Hotline Domestic", "sperrnotruf_inland"), ("Block Hotline Abroad", "sperrnotruf_ausland"), ("Service Phone", "service_inland")] {
                let optionen: Vec<(String, String, bool)> = b.gueltig(feld)
                    .map(|a| (a.wert.clone(), a.anmerkung.clone(), a.status == Status::Unsicher)).collect();
                let noetig = b.haengt_ab(feld);
                if let Some((wert, _, unsicher)) = optionen.first() && !noetig { setze(schluessel, wert, *unsicher); }
                if optionen.len() > 1 { auswahl.push(Auswahl { schluessel, noetig, optionen }); }
            }
            // Eine falsche Adresse wäre eine Einladung zum Phishing: nur Belegtes übernehmen.
            let belegt = |feld| b.angaben.iter().find(|a| a.feld == feld && a.status == Status::Belegt && !a.wert.is_empty());
            let je = b.haengt_ab("login");
            if let Some(a) = belegt("login").filter(|_| !je).or_else(|| belegt("website")) { setze("URL", &a.wert, false); }
            if je {
                let optionen = b.angaben.iter().filter(|a| a.feld == "login" && a.status == Status::Belegt && !a.wert.is_empty())
                    .map(|a| (a.wert.clone(), a.anmerkung.clone(), false)).collect();
                auswahl.push(Auswahl { schluessel: "URL", noetig: false, optionen });
            }
            if let Some(a) = ["app_play", "app_fdroid", "app_appstore"].into_iter().find_map(|f| b.angabe(f)) {
                setze("Banking App", &a.wert, a.status == Status::Unsicher);
            }
        }
        Vorbelegung {
            hinweise: bank.map(|b| b.hinweise().into_iter().map(String::from).collect()).unwrap_or_default(),
            pruefziffer: pruefziffer(&pan),
            bank, netz, art, kartenname, felder, auswahl, produkte,
        }
    }
}

// ---- Vergleich „gespeicherter Eintrag ↔ Liste“ ------------------------------------------

#[derive(Debug, PartialEq)]
pub struct Abweichung {
    pub schluessel: &'static str,
    pub vorher: String,
    pub nachher: String,
    pub unsicher: bool,
    pub quelle: String,
}

fn gleicher_wert(a: &str, b: &str) -> bool {
    if a.starts_with("http") || b.starts_with("http") {
        let k = |s: &str| s.trim().trim_end_matches('/').to_lowercase();
        k(a) == k(b)
    } else {
        // Telefonnummern: nur Ziffern, „+49“ und „0049“ gleich
        let k = |s: &str| digits(s).trim_start_matches("00").to_string();
        !digits(a).is_empty() && k(a) == k(b)
    }
}

/// Merkmal eines Hinweises; die Oberfläche speichert es, wenn der Hinweis abgelehnt wird.
pub fn merkmal(abweichungen: &[Abweichung]) -> String {
    abweichungen.iter().map(|a| format!("{}={}", a.schluessel, a.nachher)).collect::<Vec<_>>().join("; ")
}

impl Bankdaten {
    /// Bank eines gespeicherten Eintrags: über die Nummer, wenn der Herausgeber dazu passt, sonst über den Namen.
    pub fn bank_des_eintrags(&self, feld: &dyn Fn(&str) -> Option<String>, land: Option<&str>) -> Option<&Bank> {
        let name = vereinfacht(&feld("Issuer").unwrap_or_default());
        let nummer = feld("Card Number").unwrap_or_default();
        let aus_nummer = self.aus_nummer(&nummer, &HashMap::new()).and_then(|t| t.bank).map(|b| self.im_land(b, land));
        match aus_nummer {
            Some(b) if name.is_empty() || b.passt_zu_name(&name) => Some(b),
            _ => self.bank_aus_name(&name, land),
        }
    }

    /// Veraltete Angaben eines Eintrags. Veraltet ist nur, was in der Liste als `alt` steht,
    /// ein früherer Name ist oder in der bisherigen Liste (`bisher`) galt; selbst
    /// eingetragene Werte werden nie beanstandet.
    pub fn vergleichen(&self, feld: &dyn Fn(&str) -> Option<String>, bisher: Option<&Bankdaten>, land: Option<&str>) -> Vec<Abweichung> {
        let Some(bank) = self.bank_des_eintrags(feld, land) else { return vec![] };
        let frueher = bisher.and_then(|d| d.bank(&bank.id));
        let mut v: Vec<Abweichung> = vec![];

        if let Some(name) = feld("Issuer") {
            let n = vereinfacht(&name);
            let aktuell = [bank.name(), bank.kurz()].iter().any(|x| vereinfacht(x) == n);
            let zeile = bank.gueltig("frueher").find(|a| a.wert.split(';').any(|x| vereinfacht(x) == n));
            if let Some(a) = zeile && !aktuell {
                v.push(Abweichung { schluessel: "Issuer", vorher: name, nachher: bank.kurz().to_string(),
                    unsicher: a.status == Status::Unsicher, quelle: a.quelle.clone() });
            }
        }

        const PAARE: &[(&str, &str)] = &[
            ("Block Hotline Domestic", "sperrnotruf_inland"), ("Block Hotline Abroad", "sperrnotruf_ausland"),
            ("Service Phone", "service_inland"), ("URL", "login"), ("URL", "website"),
            ("Banking App", "app_play"), ("Banking App", "app_appstore"),
        ];
        for &(schluessel, f) in PAARE {
            if v.iter().any(|a| a.schluessel == schluessel) { continue; }
            let Some(wert) = feld(schluessel).filter(|w| !w.trim().is_empty()) else { continue };
            if bank.gueltig(f).any(|a| gleicher_wert(&a.wert, &wert)) { continue; }
            let ueberholt = bank.angaben.iter().any(|a| a.feld == f && a.status == Status::Alt && gleicher_wert(&a.wert, &wert))
                || frueher.is_some_and(|b| b.gueltig(f).any(|a| gleicher_wert(&a.wert, &wert)));
            if !ueberholt { continue; }
            let Some(neu) = bank.gueltig(f).find(|a| schluessel != "URL" || a.status == Status::Belegt) else { continue };
            let unsicher = neu.status == Status::Unsicher || bank.haengt_ab(f);
            v.push(Abweichung { schluessel, vorher: wert, nachher: neu.wert.clone(), unsicher, quelle: neu.quelle.clone() });
        }
        v
    }
}

// ---- Nachladen ohne Programm-Update ----------------------------------------------------

/// Ein Paket aus allen Länderdateien (`data/banken/paket_bauen.py`), daneben `.minisig`.
/// Eigenes öffentliches Repository nur für die Daten; der Programmcode bleibt privat.
pub const PAKET_ADRESSE: &str = "https://raw.githubusercontent.com/physikalis/cardfold-bankdaten/main/bankdaten.paket";

/// Öffentlicher minisign-Schlüssel (Zeile 2 der `.pub`-Datei). Ohne Schlüssel wird nichts nachgeladen.
pub const PRUEFSCHLUESSEL: Option<&str> = None;

const PAKET_KOPF: &str = "cardfold-bankdaten 1";
const PAKET_DATEI: &str = "bankdaten.paket";
/// Obergrenze gegen unsinnig große Antworten
const PAKET_HOECHSTENS: usize = 8 * 1024 * 1024;

#[derive(Debug, PartialEq)]
pub enum Fehler { KeinSchluessel, Abruf(String), Signatur, Format, Veraltet, Speichern(String) }

impl std::fmt::Display for Fehler {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Fehler::KeinSchluessel => write!(f, "{}", crate::i18n::t("errBankNoKey")),
            Fehler::Abruf(e) => write!(f, "{}", crate::i18n::tf("errBankDownload", &[("error", &e.to_string())])),
            Fehler::Signatur => write!(f, "{}", crate::i18n::t("errBankSignature")),
            Fehler::Format => write!(f, "{}", crate::i18n::t("errBankFormat")),
            Fehler::Veraltet => write!(f, "{}", crate::i18n::t("errBankOutdated")),
            Fehler::Speichern(e) => write!(f, "{}", crate::i18n::tf("saveFailed", &[("error", &e.to_string())])),
        }
    }
}

fn signatur_pruefen(inhalt: &[u8], signatur: &str, schluessel: &str) -> Result<(), Fehler> {
    let key = minisign_verify::PublicKey::from_base64(schluessel).map_err(|_| Fehler::Signatur)?;
    let sig = minisign_verify::Signature::decode(signatur).map_err(|_| Fehler::Signatur)?;
    key.verify(inhalt, &sig, false).map_err(|_| Fehler::Signatur)
}

fn paket_lesen(inhalt: &[u8]) -> Result<Bankdaten, Fehler> {
    let text = std::str::from_utf8(inhalt).map_err(|_| Fehler::Format)?;
    let mut zeilen = text.lines();
    if zeilen.next() != Some(PAKET_KOPF) { return Err(Fehler::Format); }
    let stand = zeilen.next().and_then(|z| z.strip_prefix("stand: ")).ok_or(Fehler::Format)?.trim().to_string();
    let mut dateien: Vec<(&str, String)> = vec![];
    for z in zeilen {
        if let Some(name) = z.strip_prefix("=== ") {
            dateien.push((name.trim(), String::new()));
        } else if let Some((_, inhalt)) = dateien.last_mut() {
            inhalt.push_str(z);
            inhalt.push('\n');
        }
    }
    let mut daten = Bankdaten::aus_dateien(dateien.iter().map(|(n, t)| (*n, t.as_str())));
    if daten.banken.is_empty() { return Err(Fehler::Format); }
    daten.stand = stand;
    Ok(daten)
}

/// Signatur, Aufbau und Alter prüfen (Schutz vor dem Unterschieben eines alten Pakets).
fn paket_pruefen(inhalt: &[u8], signatur: &str, schluessel: &str, mindestens: &str) -> Result<Bankdaten, Fehler> {
    signatur_pruefen(inhalt, signatur, schluessel)?;
    let daten = paket_lesen(inhalt)?;
    if daten.stand.as_str() < mindestens { return Err(Fehler::Veraltet); }
    Ok(daten)
}

fn schreiben(ziel: &Path, inhalt: &[u8]) -> Result<(), Fehler> {
    let neu = ziel.with_extension("neu");
    std::fs::write(&neu, inhalt).and_then(|()| std::fs::rename(&neu, ziel)).map_err(|e| Fehler::Speichern(e.to_string()))
}

/// Einstellung „Bankdaten aktualisieren“. `holen` lädt eine HTTPS-Adresse (stellt das Programm bereit).
/// Gespeichert und zurückgegeben wird nur ein Paket mit gültiger Signatur.
pub fn nachladen(holen: &dyn Fn(&str) -> Result<Vec<u8>, String>, ordner: &Path, bisher: &Bankdaten) -> Result<Bankdaten, Fehler> {
    let schluessel = PRUEFSCHLUESSEL.ok_or(Fehler::KeinSchluessel)?;
    let inhalt = holen(PAKET_ADRESSE).map_err(Fehler::Abruf)?;
    if inhalt.len() > PAKET_HOECHSTENS { return Err(Fehler::Format); }
    let signatur = holen(&format!("{PAKET_ADRESSE}.minisig")).map_err(Fehler::Abruf)?;
    let signatur = String::from_utf8(signatur).map_err(|_| Fehler::Signatur)?;
    let daten = paket_pruefen(&inhalt, &signatur, schluessel, &bisher.stand)?;
    std::fs::create_dir_all(ordner).map_err(|e| Fehler::Speichern(e.to_string()))?;
    schreiben(&ordner.join(PAKET_DATEI), &inhalt)?;
    schreiben(&ordner.join(format!("{PAKET_DATEI}.minisig")), signatur.as_bytes())?;
    Ok(daten)
}

/// Beim Start: das gespeicherte Paket, wenn es echt und nicht älter als der eingebaute Stand ist.
pub fn laden(ordner: Option<&Path>) -> Bankdaten {
    let eingebaut = Bankdaten::eingebaut();
    let gespeichert = || {
        let ordner = ordner?;
        let inhalt = std::fs::read(ordner.join(PAKET_DATEI)).ok()?;
        let signatur = std::fs::read_to_string(ordner.join(format!("{PAKET_DATEI}.minisig"))).ok()?;
        paket_pruefen(&inhalt, &signatur, PRUEFSCHLUESSEL?, &eingebaut.stand).ok()
    };
    gespeichert().unwrap_or(eingebaut)
}

// ---- Tests -------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Offizielle Testnummern: https://docs.stripe.com/testing und
    /// https://docs.adyen.com/development-resources/test-cards-and-credentials/test-card-numbers
    const TESTNUMMERN: &[(&str, &str)] = &[
        ("4242424242424242", "visa"), ("4000056655665556", "visa"),
        ("5555555555554444", "mastercard"), ("2223003122003222", "mastercard"), ("5105105105105100", "mastercard"),
        ("378282246310005", "amex"), ("371449635398431", "amex"),
        ("6011111111111117", "discover"), ("3056930009020004", "diners"), ("36227206271667", "diners"),
        ("3566002020360505", "jcb"), ("6200000000000005", "unionpay"),
        ("6771798021000008", "maestro"),
    ];

    /// Erfundene Banken; 424242 und 400005 sind Anfänge der Testnummern.
    const DE: &str = "# Probeland
## musterbank
| Feld | Wert | Status | Geprüft | Quelle | Anmerkung |
|---|---|---|---|---|---|
| name | Musterbank AG | belegt | 01.12.2026 | https://muster.example/ | |
| kurz | Musterbank | belegt | 01.12.2026 | https://muster.example/ | |
| frueher | Altbank; Alt Card | belegt | 01.12.2026 | https://muster.example/ | |
| produkt | Gold; visa; credit | belegt | 01.12.2026 | https://muster.example/ | |
| produkt | Alltag; visa_debit; debit | belegt | 01.12.2026 | https://muster.example/ | |
| sperrnotruf_inland | 030 111 | alt | 01.11.2026 | https://muster.example/ | |
| sperrnotruf_inland | 030 222 | belegt | 01.12.2026 | https://muster.example/ | |
| sperrnotruf_ausland | +49 30 222 | unsicher | 01.12.2026 | https://muster.example/ | |
| login | https://boese.example/ | unsicher | 01.12.2026 | https://muster.example/ | |
| website | https://muster.example/ | belegt | 02.12.2026 | https://muster.example/ | A \\| B |
";
    const BINS: &str = "# Kommentar\n424242;visa_debit;debit;CLASSIC;musterbank\n680000;girocard;debit;;\n";

    fn probe() -> Bankdaten { Bankdaten::aus_dateien([("de.md", DE), ("bins.csv", BINS)].into_iter()) }

    fn wert<'a>(v: &'a Vorbelegung, schluessel: &str) -> Option<&'a str> {
        v.felder.iter().find(|f| f.schluessel == schluessel).map(|f| f.wert.as_str())
    }

    #[test]
    fn testnummern_werden_erkannt() {
        for (nummer, netz) in TESTNUMMERN {
            assert_eq!(netz_aus_bereich(nummer), Some(*netz), "{nummer}");
            assert_eq!(pruefziffer(nummer), Some(true), "{nummer}");
        }
        // V Pay (Adyen) hat Visa-Nummern und ist an der Nummer nicht zu unterscheiden.
        assert_eq!(netz_aus_bereich("4013250000000000006"), Some("visa"));
        assert_eq!(netz_aus_bereich("680000"), Some("girocard"));
        assert_eq!(netz_aus_bereich("9"), None);
    }

    #[test]
    fn grenzen_der_bereiche() {
        for (anfang, netz) in [("2220", None), ("2221", Some("mastercard")), ("2720", Some("mastercard")), ("2721", None),
                               ("50", Some("maestro")), ("51", Some("mastercard")), ("55", Some("mastercard")), ("56", Some("maestro")),
                               ("643", None), ("644", Some("discover")), ("3527", None), ("3528", Some("jcb"))] {
            assert_eq!(netz_aus_bereich(anfang), netz, "{anfang}");
        }
    }

    #[test]
    fn pruefziffer_erst_bei_vollstaendiger_nummer() {
        assert_eq!(pruefziffer("42424242"), None);
        assert_eq!(pruefziffer("4242424242424241"), Some(false));
        assert_eq!(pruefziffer("4242 4242 4242 4242"), Some(true));
    }

    #[test]
    fn warnzeichen_bei_falschem_netz() {
        let d = probe();
        let visa = "4000056655665556";
        for passt in ["visa", "visa_debit", "vpay", "girocard", "other", ""] {
            assert_eq!(d.netz_konflikt(passt, visa), None, "{passt}");
        }
        assert_eq!(d.netz_konflikt("mastercard", visa).as_deref(), Some("visa"));
        assert_eq!(d.netz_konflikt("debit_mastercard", "5555555555554444"), None);
        assert_eq!(d.netz_konflikt("girocard", "378282246310005").as_deref(), Some("amex"));
        assert_eq!(d.netz_konflikt("visa", ""), None);
        assert_eq!(d.netz_konflikt("diners", "5555555555554444"), None);
    }

    #[test]
    fn bank_aus_nummer_und_name() {
        let d = probe();
        let t = d.aus_nummer("4242 4242 4242 4242", &HashMap::new()).unwrap();
        assert_eq!(t.bank.unwrap().id, "musterbank");
        assert_eq!(t.netz.as_deref(), Some("visa_debit"));
        assert!(d.aus_nummer("680000", &HashMap::new()).unwrap().bank.is_none());
        for name in ["Musterbank", "MUSTERBANK AG", "altbank", "Alt-Card"] {
            assert_eq!(d.bank_aus_name(name, None).map(|b| b.id.as_str()), Some("musterbank"), "{name}");
        }
        assert!(d.bank_aus_name("", None).is_none());
        let gelernt = HashMap::from([("555555".to_string(), "musterbank".to_string())]);
        assert!(d.aus_nummer("5555555555554444", &gelernt).unwrap().gelernt);
    }

    #[test]
    fn vorbelegung_aus_der_nummer() {
        let d = probe();
        let v = d.vorbelegen(&Eingabe { nummer: "4242424242424242", ..Default::default() });
        assert_eq!(v.kartenname, "Musterbank Visa Debit");
        assert_eq!(wert(&v, "Issuer"), Some("Musterbank"));
        assert_eq!(wert(&v, "Product"), Some("Visa Debit"));
        assert_eq!(wert(&v, "Network"), Some("visa_debit"));
        assert_eq!(wert(&v, "Card Kind"), Some("debit"));
        assert_eq!(wert(&v, "Block Hotline Domestic"), Some("030 222"));
        assert!(v.felder.iter().any(|f| f.schluessel == "Block Hotline Abroad" && f.unsicher));
        // unbestätigte Anmeldeseite wird nicht übernommen, die belegte Website schon
        assert_eq!(wert(&v, "URL"), Some("https://muster.example/"));
        assert_eq!(v.pruefziffer, Some(true));
        assert_eq!(v.produkte.len(), 2);
    }

    #[test]
    fn vorbelegung_mit_gewaehltem_produkt() {
        let d = probe();
        let v = d.vorbelegen(&Eingabe { bank: Some("musterbank"), produkt: Some("Gold"), ..Default::default() });
        assert_eq!(v.kartenname, "Musterbank Gold");
        assert_eq!(wert(&v, "Network"), Some("visa"));
        // Die Nummer geht vor: eine Mastercard-Nummer wird nicht zu Visa.
        let v = d.vorbelegen(&Eingabe { nummer: "5555555555554444", bank: Some("musterbank"), produkt: Some("Gold"), ..Default::default() });
        assert_eq!(wert(&v, "Network"), Some("mastercard"));
    }

    #[test]
    fn herausgeber_im_eigenen_land() {
        let at = DE.replace("## musterbank", "## musterbank-at").replace("030 222", "0800 999");
        let d = Bankdaten::aus_dateien([("de.md", DE), ("at.md", at.as_str()), ("bins.csv", BINS)].into_iter());
        let nummer = "4242424242424242";
        let v = d.vorbelegen(&Eingabe { nummer, land: Some("AT"), ..Default::default() });
        assert_eq!(v.bank.unwrap().id, "musterbank-at");
        assert_eq!(wert(&v, "Block Hotline Domestic"), Some("0800 999"));
        assert_eq!(d.vorbelegen(&Eingabe { nummer, land: Some("PE"), ..Default::default() }).bank.unwrap().id, "musterbank");
    }

    #[test]
    fn keine_vorbelegung_wenn_die_nummer_je_region_gilt() {
        let regional = DE.replace("| sperrnotruf_inland | 030 222 |", "| je_nach | sperrnotruf_inland | belegt | 01.12.2026 | https://muster.example/ | |
| sperrnotruf_inland | 030 222 | belegt | 01.12.2026 | https://muster.example/ | Nord |
| sperrnotruf_inland | 030 333 |");
        let d = Bankdaten::aus_dateien([("de.md", regional.as_str())].into_iter());
        let v = d.vorbelegen(&Eingabe { bank: Some("musterbank"), ..Default::default() });
        assert_eq!(wert(&v, "Block Hotline Domestic"), None);
        let a = v.auswahl.iter().find(|a| a.schluessel == "Block Hotline Domestic").unwrap();
        assert!(a.noetig);
        assert_eq!(a.optionen.iter().map(|o| o.0.as_str()).collect::<Vec<_>>(), ["030 222", "030 333"]);

        let zwei = DE.replace("| login |", "| je_nach | login | belegt | 01.12.2026 | https://muster.example/ | |\n| login |");
        let d = Bankdaten::aus_dateien([("de.md", zwei.as_str())].into_iter());
        let v = d.vorbelegen(&Eingabe { bank: Some("musterbank"), ..Default::default() });
        assert_eq!(wert(&v, "URL"), d.bank("musterbank").unwrap().wert("website"));
    }

    /// Stichproben gegen die ausgelieferte Liste (nur Nummernanfänge, keine Kartennummern).
    #[test]
    fn ausgelieferte_liste_erkennt_banken() {
        let d = Bankdaten::eingebaut();
        let anfang = d.bins.iter().filter(|(_, i)| i.bank == "bcp" && i.netz.as_deref() == Some("visa_debit")).map(|(b, _)| b).min().unwrap();
        let v = d.vorbelegen(&Eingabe { nummer: anfang, land: Some("DE"), ..Default::default() });
        assert_eq!(v.kartenname, "BCP Visa Debit");
        let norwegisch = d.bins.iter().filter(|(_, i)| i.bank == "bank-norwegian-no").map(|(b, _)| b).min().unwrap();
        let v = d.vorbelegen(&Eingabe { nummer: norwegisch, land: Some("DE"), ..Default::default() });
        assert_eq!(v.bank.unwrap().id, "bank-norwegian");
        assert_eq!(d.bank_aus_name("Barclays", Some("DE")).unwrap().id, "easybank-de");
    }

    #[test]
    fn veraltete_eintraege() {
        let d = probe();
        let eintrag = |k: &str| match k {
            "Issuer" => Some("Altbank".to_string()),
            "Block Hotline Domestic" => Some("030/111".to_string()),
            "Service Phone" => Some("0800 eigene Nummer 1".to_string()),
            _ => None,
        };
        let v = d.vergleichen(&eintrag, None, None);
        let kurz: Vec<(&str, &str)> = v.iter().map(|a| (a.schluessel, a.nachher.as_str())).collect();
        assert_eq!(kurz, [("Issuer", "Musterbank"), ("Block Hotline Domestic", "030 222")]);
        assert_eq!(merkmal(&v), "Issuer=Musterbank; Block Hotline Domestic=030 222");
        // geänderte Nummer ohne `alt`-Zeile: die bisherige Liste verrät sie
        let neu = Bankdaten::aus_dateien([("de.md", DE.replace("030 222 | belegt", "030 333 | belegt").as_str())].into_iter());
        let alt_eintrag = |k: &str| (k == "Block Hotline Domestic").then(|| "030 222".to_string()).or_else(|| (k == "Issuer").then(|| "Musterbank".to_string()));
        assert!(neu.vergleichen(&alt_eintrag, None, None).is_empty());
        assert_eq!(neu.vergleichen(&alt_eintrag, Some(&d), None)[0].nachher, "030 333");
    }

    #[test]
    fn paket_und_signatur() {
        let paket = format!("{PAKET_KOPF}\nstand: 2026-12-20\n=== de.md\n{DE}=== bins.csv\n{BINS}");
        let d = paket_lesen(paket.as_bytes()).unwrap();
        assert_eq!((d.stand.as_str(), d.banken.len()), ("2026-12-20", 1));
        assert!(d.aus_nummer("424242", &HashMap::new()).is_some());
        assert_eq!(paket_lesen(b"etwas anderes").err(), Some(Fehler::Format));
        // Beispiel aus der Dokumentation von minisign-verify (signierter Inhalt: „test“)
        let schluessel = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
        let signatur = "untrusted comment: signature from minisign secret key
RUQf6LRCGA9i559r3g7V1qNyJDApGip8MfqcadIgT9CuhV3EMhHoN1mGTkUidF/z7SrlQgXdy8ofjb7bNJJylDOocrCo8KLzZwo=
trusted comment: timestamp:1556193335\tfile:test
y/rUw2y8/hOUYjZU71eHp/Wo1KZ40fGy2VJEDl34XMJM+TX48Ss/17u3IvIfbVR1FkZZSNCisQbuQY+bHwhEBg==";
        assert_eq!(signatur_pruefen(b"test", signatur, schluessel), Ok(()));
        assert_eq!(signatur_pruefen(b"Test", signatur, schluessel), Err(Fehler::Signatur));
        assert_eq!(paket_pruefen(paket.as_bytes(), signatur, schluessel, "").err(), Some(Fehler::Signatur));
    }

    #[test]
    fn ohne_schluessel_wird_nichts_geladen() {
        if PRUEFSCHLUESSEL.is_some() { return; }
        let holen = |_: &str| -> Result<Vec<u8>, String> { panic!("darf nicht abgerufen werden") };
        assert_eq!(nachladen(&holen, Path::new("unbenutzt"), &probe()).err(), Some(Fehler::KeinSchluessel));
    }

    /// Die ausgelieferte Liste selbst: Aufbau, Kennungen, Quellen.
    #[test]
    fn ausgelieferte_liste_ist_stimmig() {
        // Auch aus android/rust und web heraus: aufwärts bis zum Repo-Ordner mit data/banken
        let ordner = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().map(|a| a.join("data/banken")).find(|p| p.is_dir()).unwrap();
        for datei in std::fs::read_dir(&ordner).unwrap() {
            let name = datei.unwrap().file_name().to_string_lossy().into_owned();
            if name.len() == 5 && name.ends_with(".md") {
                assert!(EINGEBAUT.iter().any(|(n, _)| *n == name), "{name} fehlt in EINGEBAUT");
            }
        }
        let mut fehler = vec![];
        for (name, text) in EINGEBAUT.iter().filter(|(n, _)| n.ends_with(".md")) {
            for zeile in text.lines().filter(|z| z.starts_with('|') && !z.starts_with("|---") && !z.starts_with("| Feld ")) {
                let s = spalten(zeile);
                if s.len() != 6 || Status::lesen(&s[2]).is_none() { fehler.push(format!("{name}: Aufbau: {zeile}")); }
            }
        }
        const FELDER: &[&str] = &["name", "kurz", "frueher", "alias", "produkt", "bin", "bin_herausgeber", "sperrnotruf_inland",
            "sperrnotruf_ausland", "service_inland", "service_ausland", "login", "website", "app_play", "app_appstore",
            "app_fdroid", "app_huawei", "app_sonst", "hinweis", "je_nach"];
        let d = Bankdaten::eingebaut();
        let mut kennungen = std::collections::HashSet::new();
        for b in &d.banken {
            if !kennungen.insert(b.id.as_str()) { fehler.push(format!("Kennung doppelt: {}", b.id)); }
            if b.wert("name").is_none() { fehler.push(format!("{}: ohne Namen", b.id)); }
            for a in &b.angaben {
                let wo = || format!("{} ({}): {} {}", b.id, b.land, a.feld, a.wert);
                if !FELDER.contains(&a.feld.as_str()) { fehler.push(format!("unbekanntes Feld: {}", wo())); }
                if datum_sortierbar(&a.geprueft).is_none() { fehler.push(format!("Datum: {}", wo())); }
                match a.status {
                    Status::Offen => if !a.wert.is_empty() { fehler.push(format!("offen, aber mit Wert: {}", wo())); },
                    _ => if a.wert.is_empty() || !a.quelle.starts_with("http") { fehler.push(format!("ohne Wert oder Quelle: {}", wo())); },
                }
                let adresse = a.feld == "login" || a.feld == "website" || a.feld.starts_with("app_");
                if adresse && !a.wert.is_empty() && !a.wert.starts_with("https://") { fehler.push(format!("keine HTTPS-Adresse: {}", wo())); }
            }
            for p in b.produkte() {
                if p.netz.as_deref().is_some_and(|n| !crate::templates::NETWORKS.contains(&n)) { fehler.push(format!("{}: Netz {:?}", b.id, p.netz)); }
                if p.art.as_deref().is_some_and(|a| !crate::templates::CARD_KINDS.contains(&a)) { fehler.push(format!("{}: Art {:?}", b.id, p.art)); }
            }
        }
        for (bin, info) in &d.bins {
            if !info.bank.is_empty() && d.bank(&info.bank).is_none() { fehler.push(format!("BIN {bin}: unbekannte Bank {}", info.bank)); }
        }
        assert!(fehler.is_empty(), "{} Fehler:\n{}", fehler.len(), fehler.join("\n"));
    }
}
