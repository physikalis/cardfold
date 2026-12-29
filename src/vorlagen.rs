//! Ausweisvorlagen als Daten (JSON): Land, Dokumentart, MRZ-Format, diskrete Kachel, Farben, Staatsbezeichnung,
//! Titel, Format und Kästen (Feld, Beschriftung, Lage und Größe in mm, Schrift). Eingebaute Vorlagen liegen unter
//! `data/doc_templates/`, eigene unter `%APPDATA%\Cardfold\vorlagen\*.json` (portabel: `Daten\vorlagen`).
//! Eine eigene Vorlage mit derselben `id` ersetzt die eingebaute.
//!
//! Der Renderer zeichnet Vorlage + Werte als SVG mit denselben Bausteinen wie `doks.rs`
//! (Verlauf, Guilloche, Foto, MRZ-Band); die Werte liefert `doks` (Name, Kode, Staatsangehörigkeit …).

use crate::doks::{self, Doc, DocKind};
use serde_json::{Map, Value, json};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Mutex;

/// Eingebaute Vorlagen aus `data/doc_templates/<name>.json` (Reihenfolge = Reihenfolge der Übersicht):
/// Deutschland, Peru, EU, Allgemein, dann alle Länder aus `laender.json` (Reisepass, Ausweis, Aufenthaltstitel, Führerschein).
macro_rules! eingebaut {
    ($($n:literal,)*) => { &[$(($n, include_str!(concat!("../data/doc_templates/", $n, ".json"))),)*] };
}
const EINGEBAUT: &[(&str, &str)] = eingebaut![
    "de-reisepass", "de-personalausweis", "de-aufenthaltstitel", "pe-pasaporte", "pe-dni", "pe-carne-extranjeria",
    "pe-fuehrerschein", "eu-fuehrerschein", "allgemein-pass", "allgemein-ausweis", "allgemein-aufenthaltstitel", "allgemein-fuehrerschein",
    "us-reisepass", "us-ausweis", "us-aufenthaltstitel", "us-fuehrerschein", "at-reisepass", "at-ausweis",
    "at-aufenthaltstitel", "ch-reisepass", "ch-ausweis", "ch-aufenthaltstitel", "ch-fuehrerschein", "es-reisepass",
    "es-ausweis", "es-aufenthaltstitel", "mx-reisepass", "mx-ausweis", "mx-aufenthaltstitel", "mx-fuehrerschein",
    "ca-reisepass", "ca-ausweis", "ca-aufenthaltstitel", "ca-fuehrerschein", "au-reisepass", "au-ausweis",
    "au-aufenthaltstitel", "au-fuehrerschein", "nz-reisepass", "nz-ausweis", "nz-aufenthaltstitel", "gb-reisepass",
    "gb-ausweis", "gb-aufenthaltstitel", "gb-fuehrerschein", "ie-reisepass", "ie-ausweis", "ie-aufenthaltstitel",
    "fr-reisepass", "fr-ausweis", "fr-aufenthaltstitel", "be-reisepass", "be-ausweis", "be-aufenthaltstitel",
    "lu-reisepass", "lu-ausweis", "lu-aufenthaltstitel", "it-reisepass", "it-ausweis", "it-aufenthaltstitel",
    "nl-reisepass", "nl-ausweis", "nl-aufenthaltstitel", "pt-reisepass", "pt-ausweis", "pt-aufenthaltstitel",
    "br-reisepass", "br-ausweis", "br-aufenthaltstitel", "br-fuehrerschein", "pl-reisepass", "pl-ausweis",
    "pl-aufenthaltstitel", "se-reisepass", "se-ausweis", "se-aufenthaltstitel", "no-reisepass", "no-ausweis",
    "no-aufenthaltstitel", "dk-reisepass", "dk-ausweis", "dk-aufenthaltstitel", "fi-reisepass", "fi-ausweis",
    "fi-aufenthaltstitel", "ar-reisepass", "ar-ausweis", "ar-aufenthaltstitel", "ar-fuehrerschein", "cl-reisepass",
    "cl-ausweis", "cl-aufenthaltstitel", "cl-fuehrerschein", "co-reisepass", "co-ausweis", "co-aufenthaltstitel",
    "co-fuehrerschein", "ec-reisepass", "ec-ausweis", "ec-aufenthaltstitel", "bo-reisepass", "bo-ausweis",
    "bo-aufenthaltstitel", "uy-reisepass", "uy-ausweis", "uy-aufenthaltstitel", "gr-reisepass", "gr-ausweis",
    "gr-aufenthaltstitel", "cy-reisepass", "cy-ausweis", "cy-aufenthaltstitel", "cz-reisepass", "cz-ausweis",
    "cz-aufenthaltstitel", "sk-reisepass", "sk-ausweis", "sk-aufenthaltstitel", "hu-reisepass", "hu-ausweis",
    "hu-aufenthaltstitel", "ro-reisepass", "ro-ausweis", "ro-aufenthaltstitel", "bg-reisepass", "bg-ausweis",
    "bg-aufenthaltstitel", "hr-reisepass", "hr-ausweis", "hr-aufenthaltstitel", "si-reisepass", "si-ausweis",
    "si-aufenthaltstitel", "ee-reisepass", "ee-ausweis", "ee-aufenthaltstitel", "lv-reisepass", "lv-ausweis",
    "lv-aufenthaltstitel", "lt-reisepass", "lt-ausweis", "lt-aufenthaltstitel", "mt-reisepass", "mt-ausweis",
    "mt-aufenthaltstitel", "is-reisepass", "is-ausweis", "is-aufenthaltstitel", "li-reisepass", "li-ausweis",
    "li-aufenthaltstitel", "ve-reisepass", "ve-ausweis", "ve-aufenthaltstitel", "py-reisepass", "py-ausweis",
    "py-aufenthaltstitel", "gt-reisepass", "gt-ausweis", "gt-aufenthaltstitel", "hn-reisepass", "hn-ausweis",
    "hn-aufenthaltstitel", "sv-reisepass", "sv-ausweis", "sv-aufenthaltstitel", "ni-reisepass", "ni-ausweis",
    "ni-aufenthaltstitel", "cr-reisepass", "cr-ausweis", "cr-aufenthaltstitel", "pa-reisepass", "pa-ausweis",
    "pa-aufenthaltstitel", "cu-reisepass", "cu-ausweis", "cu-aufenthaltstitel", "do-reisepass", "do-ausweis",
    "do-aufenthaltstitel", "ht-reisepass", "ht-ausweis", "ht-aufenthaltstitel",
];

/// Mitgliedstaaten der EU (MRZ-Kodes) für Vorlagen mit `"land": "EU"`.
const EU: &[&str] = &["D", "AUT", "BEL", "BGR", "HRV", "CYP", "CZE", "DNK", "EST", "FIN", "FRA", "GRC", "HUN", "IRL", "ITA", "LVA", "LTU",
    "LUX", "MLT", "NLD", "POL", "PRT", "ROU", "SVK", "SVN", "ESP", "SWE"];

/// Dokumentarten in der Reihenfolge der Auswahlliste.
pub const ARTEN: &[(&str, DocKind)] = &[("passport", DocKind::Passport), ("id", DocKind::IdCard), ("residence", DocKind::Residence), ("driving", DocKind::Driving)];
/// MRZ-Formate in der Reihenfolge der Auswahlliste.
pub const MRZ_FORMATE: &[&str] = &["TD1", "TD2", "TD3", "keins"];
/// Diskrete Kachel: Umschlag (Pass) oder Karte mit Punkten.
pub const KACHELN: &[&str] = &["umschlag", "karte"];
/// Schriften: Name in der Vorlage, Familie, Stärke.
pub const SCHRIFTEN: &[(&str, &str, u32)] = &[("Manrope fett", "Manrope", 700), ("Manrope extrafett", "Manrope", 800), ("Manrope halbfett", "Manrope", 600),
    ("Manrope mittel", "Manrope", 500), ("Mono", "DejaVu Sans Mono", 400)];
/// Rasterweite des Designgenerators in mm.
pub const RASTER: f64 = 2.0;

pub fn art_name(k: DocKind) -> &'static str { ARTEN.iter().find(|a| a.1 == k).map(|a| a.0).unwrap_or("id") }
pub fn art_von(s: &str) -> DocKind { ARTEN.iter().find(|a| a.0 == s).map(|a| a.1).unwrap_or(DocKind::IdCard) }

// ---- Datenmodell ----------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Kasten {
    /// Cardfold-Feldschlüssel („Surname“, „Date of Birth“ …) oder Sonderfeld („Photo“, „MRZ“, „State“, „Title“, „Code“,
    /// „Badge“, „Signature“, „Text“, „Date and Place of Birth“).
    pub feld: String,
    /// Darstellung: feld (Beschriftung über Wert), zeile (Beschriftung links), wert, beschriftung, foto, mrz, klassen, marke.
    pub art: String,
    pub beschriftung: String,
    pub x: f64,
    pub y: f64,
    pub b: f64,
    pub h: f64,
    pub groesse: f64,
    pub schrift: String,
    pub gross: bool,
    pub rechts: bool,
    /// In der diskreten Kachel als Punkte.
    pub geheim: bool,
    /// Weitere Angaben (Sperrung, Abstände, Farben, Ersetzungen …) werden unverändert gelesen und geschrieben.
    pub mehr: Map<String, Value>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seite { pub muster: Option<(f64, f64)>, pub kaesten: Vec<Kasten> }

#[derive(Clone, Debug, PartialEq)]
pub struct Vorlage {
    pub id: String,
    pub name: String,
    /// MRZ-Kode des Landes („D“, „PER“), „EU“ für alle EU-Staaten oder „*“ für Länder ohne eigene Vorlage.
    pub land: String,
    pub art: DocKind,
    pub mrz: String,
    pub kachel: String,
    /// Für Land und Dokumentart verwenden („Für dieses Land verwenden“). Eingebaute Vorlagen sind aktiv,
    /// Kopien starten inaktiv und haben erst nach dem Einschalten Vorrang vor der eingebauten.
    pub aktiv: bool,
    pub b: f64,
    pub h: f64,
    pub verlauf: Vec<u32>,
    pub winkel: f64,
    pub schrift: u32,
    pub umschlag: u32,
    pub umschlag_schrift: u32,
    pub staat: String,
    pub titel: String,
    pub vorn: Seite,
    pub hinten: Option<Seite>,
    /// Eigene Vorlage (Datei im Benutzerordner) statt eingebauter.
    pub eigene: bool,
    pub pfad: Option<PathBuf>,
}

fn farbe(s: &str) -> Option<u32> { u32::from_str_radix(s.trim().trim_start_matches('#'), 16).ok() }
fn hexs(c: u32) -> String { format!("#{:06x}", c & 0xFFFFFF) }
fn zahl(v: &Value, k: &str, d: f64) -> f64 { v.get(k).and_then(Value::as_f64).unwrap_or(d) }
fn text(v: &Value, k: &str) -> String { v.get(k).and_then(Value::as_str).unwrap_or("").to_string() }
/// Zahl für JSON: ganze Zahlen ohne Nachkommastellen, sonst auf 0,01 mm gerundet.
fn mm(x: f64) -> Value {
    let r = (x * 100.0).round() / 100.0;
    if r.fract() == 0.0 && r.abs() < 1e9 { json!(r as i64) } else { json!(r) }
}

/// JSON in einer Zeile mit „, “ und „: “ (Objektschlüssel alphabetisch, damit die Ausgabe nicht von serde_json abhängt).
fn kompakt(v: &Value) -> String {
    match v {
        Value::Object(m) => {
            let mut e: Vec<_> = m.iter().collect();
            e.sort_by(|a, b| a.0.cmp(b.0));
            format!("{{{}}}", e.iter().map(|(k, v)| format!("{}: {}", json!(k), kompakt(v))).collect::<Vec<_>>().join(", "))
        }
        Value::Array(a) => format!("[{}]", a.iter().map(kompakt).collect::<Vec<_>>().join(", ")),
        _ => v.to_string(),
    }
}

const KASTEN_SCHLUESSEL: &[&str] = &["feld", "art", "beschriftung", "x", "y", "b", "h", "schriftgröße", "schrift", "großschreibung", "ausrichtung", "geheim"];

impl Kasten {
    pub fn neu(feld: &str, x: f64, y: f64) -> Kasten {
        let art = match feld { "Photo" => "foto", "MRZ" => "mrz", _ => "feld" };
        let (b, h) = match art { "foto" => (20.0, 26.0), "mrz" => (80.0, 20.0), _ => (30.0, 6.0) };
        Kasten { feld: feld.into(), art: art.into(), beschriftung: String::new(), x, y, b, h, groesse: 2.5, schrift: "Manrope fett".into(),
                 gross: true, rechts: false, geheim: false, mehr: Map::new() }
    }

    fn lesen(v: &Value) -> Kasten {
        let mut mehr = v.as_object().cloned().unwrap_or_default();
        for k in KASTEN_SCHLUESSEL { mehr.remove(*k); }
        let feld = text(v, "feld");
        let art = { let a = text(v, "art"); if a.is_empty() { match feld.as_str() { "Photo" => "foto".into(), "MRZ" => "mrz".into(), _ => "feld".into() } } else { a } };
        Kasten {
            feld, art, beschriftung: text(v, "beschriftung"),
            x: zahl(v, "x", 0.0), y: zahl(v, "y", 0.0), b: zahl(v, "b", 20.0), h: zahl(v, "h", 5.0),
            groesse: zahl(v, "schriftgröße", 2.5), schrift: { let s = text(v, "schrift"); if s.is_empty() { "Manrope fett".into() } else { s } },
            gross: text(v, "großschreibung") == "immer", rechts: text(v, "ausrichtung") == "rechts",
            geheim: v.get("geheim").and_then(Value::as_bool).unwrap_or(false), mehr,
        }
    }

    /// Schlüssel in fester Reihenfolge: Grundangaben, dann weitere Angaben alphabetisch.
    fn json(&self) -> Vec<(String, Value)> {
        let mut m: Vec<(String, Value)> = vec![
            ("feld".into(), json!(self.feld)), ("art".into(), json!(self.art)), ("beschriftung".into(), json!(self.beschriftung)),
            ("x".into(), mm(self.x)), ("y".into(), mm(self.y)), ("b".into(), mm(self.b)), ("h".into(), mm(self.h)),
            ("schriftgröße".into(), mm(self.groesse)), ("schrift".into(), json!(self.schrift)),
            ("großschreibung".into(), json!(if self.gross { "immer" } else { "wie eingegeben" })),
        ];
        if self.rechts { m.push(("ausrichtung".into(), json!("rechts"))); }
        if self.geheim { m.push(("geheim".into(), json!(true))); }
        let mut rest: Vec<_> = self.mehr.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        rest.sort_by(|a, b| a.0.cmp(&b.0));
        m.extend(rest);
        m
    }

    fn opt(&self, k: &str) -> Option<f64> { self.mehr.get(k).and_then(Value::as_f64) }
    fn opt_s(&self, k: &str) -> Option<&str> { self.mehr.get(k).and_then(Value::as_str) }
}

impl Seite {
    fn lesen(v: &Value) -> Seite {
        let muster = v.get("muster").and_then(Value::as_array).and_then(|a| Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?)));
        let kaesten = v.get("kästen").and_then(Value::as_array).map(|a| a.iter().map(Kasten::lesen).collect()).unwrap_or_default();
        Seite { muster, kaesten }
    }
}

impl Vorlage {
    pub fn lesen(s: &str) -> Option<Vorlage> {
        let v: Value = serde_json::from_str(s).ok()?;
        let id = text(&v, "id");
        if id.is_empty() { return None; }
        let f = v.get("farben").cloned().unwrap_or(Value::Null);
        let verlauf: Vec<u32> = f.get("hintergrund").and_then(Value::as_array).map(|a| a.iter().filter_map(|c| c.as_str().and_then(farbe)).collect()).unwrap_or_default();
        let fmt = v.get("format").cloned().unwrap_or(Value::Null);
        Some(Vorlage {
            name: { let n = text(&v, "name"); if n.is_empty() { id.clone() } else { n } },
            id,
            land: text(&v, "land"),
            art: art_von(&text(&v, "dokumentart")),
            mrz: { let m = text(&v, "mrz"); if m.is_empty() { "keins".into() } else { m } },
            kachel: { let k = text(&v, "kachel"); if k.is_empty() { "karte".into() } else { k } },
            aktiv: v.get("aktiv").and_then(Value::as_bool).unwrap_or(false),
            b: zahl(&fmt, "b", doks::CARD_W), h: zahl(&fmt, "h", doks::CARD_H),
            verlauf: if verlauf.is_empty() { vec![0xe6ebf0, 0xeeeef2] } else { verlauf },
            winkel: zahl(&f, "winkel", 135.0),
            schrift: f.get("schrift").and_then(Value::as_str).and_then(farbe).unwrap_or(0x1e2a3a),
            umschlag: f.get("umschlag").and_then(Value::as_str).and_then(farbe).unwrap_or(0x1f2f4f),
            umschlag_schrift: f.get("umschlag_schrift").and_then(Value::as_str).and_then(farbe).unwrap_or(0xe2c77a),
            staat: text(&v, "staat"),
            titel: text(&v, "titel"),
            vorn: v.get("vorderseite").map(Seite::lesen).unwrap_or_default(),
            hinten: v.get("rückseite").map(Seite::lesen),
            eigene: false,
            pfad: None,
        })
    }

    /// JSON-Text: Kopf je Zeile, jeder Kasten in einer Zeile (gut lesbar und vergleichbar).
    pub fn json_text(&self) -> String {
        let obj = |m: &[(String, Value)]| format!("{{{}}}", m.iter().map(|(k, v)| format!("{}: {}", json!(k), kompakt(v))).collect::<Vec<_>>().join(", "));
        let farben: Vec<(String, Value)> = vec![
            ("hintergrund".into(), json!(self.verlauf.iter().map(|c| hexs(*c)).collect::<Vec<_>>())), ("winkel".into(), mm(self.winkel)),
            ("schrift".into(), json!(hexs(self.schrift))), ("umschlag".into(), json!(hexs(self.umschlag))), ("umschlag_schrift".into(), json!(hexs(self.umschlag_schrift))),
        ];
        let kopf: Vec<(&str, String)> = vec![
            ("id", kompakt(&json!(self.id))), ("name", kompakt(&json!(self.name))), ("land", kompakt(&json!(self.land))),
            ("dokumentart", kompakt(&json!(art_name(self.art)))), ("mrz", kompakt(&json!(self.mrz))), ("kachel", kompakt(&json!(self.kachel))), ("aktiv", kompakt(&json!(self.aktiv))),
            ("format", obj(&[("b".into(), mm(self.b)), ("h".into(), mm(self.h))])), ("farben", obj(&farben)),
            ("staat", kompakt(&json!(self.staat))), ("titel", kompakt(&json!(self.titel))),
        ];
        let mut z: Vec<String> = kopf.iter().map(|(n, v)| format!("  \"{n}\": {v}")).collect();
        let seite = |name: &str, s: &Seite| {
            let mut t = format!("  \"{name}\": {{\n");
            if let Some((x, y)) = s.muster { let _ = writeln!(t, "    \"muster\": [{}, {}],", mm(x), mm(y)); }
            t.push_str("    \"kästen\": [\n");
            t.push_str(&s.kaesten.iter().map(|b| format!("      {}", obj(&b.json()))).collect::<Vec<_>>().join(",\n"));
            t.push_str("\n    ]\n  }");
            t
        };
        z.push(seite("vorderseite", &self.vorn));
        if let Some(h) = &self.hinten { z.push(seite("rückseite", h)); }
        format!("{{\n{}\n}}\n", z.join(",\n"))
    }

    pub fn seite(&self, hinten: bool) -> &Seite { if hinten { self.hinten.as_ref().unwrap_or(&self.vorn) } else { &self.vorn } }
    pub fn seite_mut(&mut self, hinten: bool) -> &mut Seite {
        if hinten && self.hinten.is_some() { self.hinten.as_mut().unwrap() } else { &mut self.vorn }
    }

    /// Passt die Vorlage zu Land (MRZ-Kode, leer = unbekannt) und Dokumentart? 3 = genau, 2 = EU, 1 = allgemein
    /// (Länder ohne eigene Vorlage dieser Dokumentart, z. B. der Führerschein Norwegens).
    pub fn passt(&self, code: &str, art: DocKind) -> u8 {
        if self.art != art { return 0; }
        match self.land.as_str() {
            l if !code.is_empty() && l.eq_ignore_ascii_case(code) => 3,
            "EU" if EU.contains(&code) => 2,
            "*" | "" => 1,
            _ => 0,
        }
    }
}

// ---- Laden und Speichern --------------------------------------------------------------------------

/// Ordner der eigenen Vorlagen.
pub fn ordner() -> PathBuf {
    // In Tests nie die echten eigenen Vorlagen des Benutzers lesen.
    if cfg!(test) {
        return std::env::var_os("CARDFOLD_VORLAGEN").map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("cardfold-test-vorlagen-leer"));
    }
    crate::datenort::config_dir().join("vorlagen")
}

fn eingebaut() -> Vec<Vorlage> { EINGEBAUT.iter().filter_map(|(_, s)| Vorlage::lesen(s)).collect() }

/// Eingebaute Vorlagen, darüber die importierten (Paket „Ausweisvorlagen“); gleiche `id` ersetzt.
/// In Tests nie die echten Dateien des Benutzers lesen. Der Browser-Leser hat keinen Import.
#[cfg(not(target_arch = "wasm32"))]
fn eingebaut_und_paket() -> Vec<Vorlage> {
    let mut liste = eingebaut();
    if cfg!(test) { return liste; }
    for (_, text) in crate::datenpaket::gespeichert(crate::datenpaket::Art::Vorlagen, &crate::datenort::config_dir()).map(|p| p.dateien).unwrap_or_default() {
        let Some(t) = Vorlage::lesen(&text) else { continue };
        match liste.iter_mut().find(|x| x.id == t.id) { Some(x) => *x = t, None => liste.push(t) }
    }
    liste
}

#[cfg(target_arch = "wasm32")]
fn eingebaut_und_paket() -> Vec<Vorlage> { eingebaut() }

fn eigene() -> Vec<Vorlage> {
    let mut v: Vec<Vorlage> = std::fs::read_dir(ordner()).map(|r| r.flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("json")))
        .filter_map(|p| { let mut t = Vorlage::lesen(&std::fs::read_to_string(&p).ok()?)?; t.eigene = true; t.pfad = Some(p); Some(t) }).collect())
        .unwrap_or_default();
    v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    v
}

static ZWISCHEN: Mutex<Option<Vec<Vorlage>>> = Mutex::new(None);

/// Alle Vorlagen: eingebaute (ggf. durch eigene mit gleicher id ersetzt), danach die übrigen eigenen.
pub fn alle() -> Vec<Vorlage> {
    let mut g = ZWISCHEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(v) = g.as_ref() { return v.clone(); }
    let mut liste = eingebaut_und_paket();
    for e in eigene() {
        match liste.iter_mut().find(|t| t.id == e.id) { Some(t) => *t = e, None => liste.push(e) }
    }
    *g = Some(liste.clone());
    liste
}

static AKTIV: Mutex<Option<Vec<Vorlage>>> = Mutex::new(None);

/// Vorlagen, die beim Zeichnen gelten: eingebaute (aktiv) und eigene, die ausdrücklich aktiv sind.
/// Eine aktive eigene Vorlage mit derselben id ersetzt die eingebaute; eine inaktive lässt sie stehen.
fn aktive() -> Vec<Vorlage> {
    let mut g = AKTIV.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(v) = g.as_ref() { return v.clone(); }
    let mut liste: Vec<Vorlage> = eingebaut_und_paket().into_iter().filter(|t| t.aktiv).collect();
    for e in eigene().into_iter().filter(|t| t.aktiv) {
        match liste.iter_mut().find(|t| t.id == e.id) { Some(t) => *t = e, None => liste.push(e) }
    }
    *g = Some(liste.clone());
    liste
}

/// Nach dem Speichern neu einlesen.
pub fn neu_laden() {
    *ZWISCHEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *AKTIV.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Beste aktive Vorlage für Land und Dokumentart (bei Gleichstand die eigene).
pub fn passend(code: &str, art: DocKind) -> Option<Vorlage> {
    aktive().into_iter().map(|t| (t.passt(code, art), t)).filter(|(p, _)| *p > 0).max_by_key(|(p, t)| (*p, t.eigene)).map(|(_, t)| t)
}

fn dateiname(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { ' ' }).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.is_empty() { "Vorlage".into() } else { s }
}

/// Speichert eine Vorlage als eigene Datei (eingebaute werden dabei zur eigenen Fassung) und gibt den Pfad zurück.
pub fn speichern(t: &mut Vorlage) -> std::io::Result<PathBuf> {
    let dir = ordner();
    std::fs::create_dir_all(&dir)?;
    let pfad = match &t.pfad {
        Some(p) => p.clone(),
        None => {
            let base = dateiname(&t.name);
            let mut p = dir.join(format!("{base}.json"));
            let mut n = 2;
            while p.exists() { p = dir.join(format!("{base} {n}.json")); n += 1; }
            p
        }
    };
    std::fs::write(&pfad, t.json_text())?;
    t.eigene = true;
    t.pfad = Some(pfad.clone());
    neu_laden();
    Ok(pfad)
}

/// Löscht eine eigene Vorlage (eingebaute bleiben; eine ersetzte eingebaute gilt danach wieder).
pub fn loeschen(t: &Vorlage) -> std::io::Result<()> {
    if let Some(p) = &t.pfad { std::fs::remove_file(p)?; }
    neu_laden();
    Ok(())
}

/// Neue eigene Vorlage als Kopie (neue id, Name „Kopie von …“ wird von der Oberfläche gesetzt).
pub fn kopie(t: &Vorlage, name: &str) -> Vorlage {
    let mut k = t.clone();
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    k.id = format!("eigene-{ms:x}");
    k.name = name.to_string();
    k.eigene = true;
    k.aktiv = false;
    k.pfad = None;
    k
}

// ---- Zeichnen -----------------------------------------------------------------------------------

/// Was der Renderer zum Zeichnen braucht: Werte (fertig aufbereitet, ohne Großschreibung), MRZ-Zeilen, Foto.
pub struct Werte<'a> {
    pub get: &'a dyn Fn(&str) -> String,
    pub mrz: Vec<String>,
    pub photo: Option<&'a str>,
}

/// Wie das Bild gezeichnet wird.
#[derive(Clone, Copy, Default)]
pub struct Optionen {
    pub hinten: bool,
    /// Diskrete Kachel: Umschlag bzw. Punkte statt geheimer Werte.
    pub diskret: bool,
    /// Ohne seitlichen Rand (Designgenerator); sonst steht die Seite im Kartenformat.
    pub ohne_rand: bool,
    /// Raster und Kastenumrisse (Designgenerator).
    pub raster: bool,
}

const PUNKTE: &str = "••••••";

fn schrift_von(name: &str) -> (&'static str, u32) {
    SCHRIFTEN.iter().find(|s| s.0 == name).map(|s| (s.1, s.2)).unwrap_or(("Manrope", 700))
}

/// SVG einer Vorlage mit Werten.
pub fn render(t: &Vorlage, w: &Werte, o: Optionen) -> String {
    let mut d = Doc::new(t.b, t.h);
    if !o.ohne_rand { d.pad_x = ((t.h * 1.5858 - t.b) / 2.0).max(0.0); }
    // Umschlag: diskrete Kachel des Passes und Rückseite einer Vorlage ohne Rückseite.
    if t.kachel == "umschlag" && (o.diskret || (o.hinten && t.hinten.is_none())) {
        let staat = if t.staat.is_empty() { (w.get)("State") } else { t.staat.clone() };
        let titel = if t.titel.is_empty() { (w.get)("Title") } else { t.titel.clone() };
        // Passart: Dienst-/Diplomatenpass ersetzt die erste Zeile; Übersetzungen („PASSPORT · PASSEPORT“) bleiben
        let mut zeilen: Vec<String> = titel.split(" · ").map(String::from).collect();
        let art = (w.get)("Document Type");
        for (i, z) in zeilen.iter_mut().enumerate() { *z = if i == 0 { doks::pass_titel(&t.land, &art, z) } else { doks::pass_titel_uebersetzt(&art, z) }; }
        doks::cover_page(&mut d, t.umschlag, t.umschlag_schrift, &t.land, &staat, &zeilen);
        return d.finish();
    }
    let seite = t.seite(o.hinten);
    let bg = d.gradient(&t.verlauf, t.winkel);
    d.rect(0.0, 0.0, t.b, t.h, &bg, "");
    if let Some((cx, cy)) = seite.muster { d.guilloche(t.schrift, cx, cy); }
    // Hoheitszeichen des Landes blass im Sicherheitsdruck der Vorderseite (Pass-Datenseite, Ausweis, Aufenthaltstitel)
    if !o.hinten && t.art != DocKind::Driving {
        if let Some(src) = doks::wappen(&t.land) {
            let f = doks::einfarbig(&mut d, t.schrift);
            let (eh, ew) = (t.h * 0.62, t.b * 0.34);
            let (cx, cy) = (t.b * 0.64, t.h * 0.40);
            let _ = write!(d.body, "<image x=\"{:.2}\" y=\"{:.2}\" width=\"{ew:.2}\" height=\"{eh:.2}\" preserveAspectRatio=\"xMidYMid meet\" opacity=\"0.11\" filter=\"url(#{f})\" xlink:href=\"{}\"/>",
                cx - ew / 2.0, cy - eh / 2.0, doks::esc_attr(&src));
        }
    }
    if o.raster { raster(&mut d, t.b, t.h); }
    let ink = doks::hex(t.schrift);
    for k in &seite.kaesten { kasten(&mut d, t, k, w, o.diskret, &ink); }
    d.finish()
}

/// Wert eines Kastens: Sonderfelder, Vorgabe, Ersetzungen, Großschreibung, Punkte in der diskreten Kachel.
fn wert_von(t: &Vorlage, k: &Kasten, w: &Werte, diskret: bool) -> String {
    let mut v = match k.feld.as_str() {
        "State" if !t.staat.is_empty() => t.staat.clone(),
        "Title" if !t.titel.is_empty() => t.titel.clone(),
        "Text" => k.beschriftung.clone(),
        f => (w.get)(f),
    };
    if v.is_empty() { v = k.opt_s("vorgabe").unwrap_or("").to_string(); }
    if let Some(e) = k.mehr.get("ersetzen").and_then(Value::as_object) {
        if let Some(n) = e.get(&v).and_then(Value::as_str) { v = n.to_string(); }
    }
    if k.gross { v = v.to_uppercase(); }
    if diskret && k.geheim && !v.is_empty() { v = PUNKTE.into(); }
    v
}

fn kasten(d: &mut Doc, t: &Vorlage, k: &Kasten, w: &Werte, diskret: bool, ink_vorlage: &str) {
    let ink = k.opt_s("farbe").map(String::from).unwrap_or_else(|| ink_vorlage.to_string());
    let (fam, gew) = schrift_von(&k.schrift);
    let mut extra = String::new();
    if fam != "Manrope" { let _ = write!(extra, "font-family=\"{fam}\" "); }
    let x = if k.rechts { k.x + k.b } else { k.x };
    if k.rechts { extra.push_str("text-anchor=\"end\" "); }
    if let Some(s) = k.opt("sperrung") { let _ = write!(extra, "letter-spacing=\"{s}\" "); }
    let deck = k.opt("deckkraft").unwrap_or(0.72);
    let lab_extra = format!("{}opacity=\"{deck}\"", if k.rechts { "text-anchor=\"end\" " } else { "" });
    let extra = extra.trim_end().to_string();
    match k.art.as_str() {
        "foto" => d.photo(k.x, k.y, k.b, k.h, if diskret { None } else { w.photo }),
        "mrz" => {
            d.rect(k.x, k.y, k.b, k.h, "#ffffff", "opacity=\"0.82\"");
            let einzug = k.opt("einzug").unwrap_or(4.0);
            let zl = k.opt("zeilenabstand").unwrap_or(k.groesse * 1.875);
            let n = w.mrz.len().max(1) as f64;
            let erste = k.opt("abstand").unwrap_or((k.h - (n - 1.0) * zl) / 2.0 + k.groesse * 0.36);
            for (i, l) in w.mrz.iter().enumerate() {
                d.mono(k.x + einzug, k.y + erste + i as f64 * zl, k.groesse, k.b - 2.0 * einzug, "#1a1a1a", l);
            }
        }
        "klassen" => {
            let v = wert_von(t, k, w, false);
            let je = ((k.b + 1.5) / 11.0).floor().max(1.0) as usize;
            for (i, c) in v.split([',', ' ', ';']).filter(|s| !s.is_empty()).take(je * 2).enumerate() {
                let (cx, cy) = (k.x + (i % je) as f64 * 11.0, k.y + 4.2 + (i / je) as f64 * 8.0);
                d.rect(cx, cy - 4.2, 9.5, 6.0, "#ffffff", "opacity=\"0.6\" rx=\"0.6\"");
                d.text(cx + 4.75, cy, k.groesse, gew, &ink, c, "text-anchor=\"middle\"");
            }
        }
        "marke" => {
            let fill = k.opt_s("farbe").unwrap_or("#1f3c88").to_string();
            let _ = write!(d.body, "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" rx=\"0.6\" fill=\"{fill}\"/>", k.x, k.y, k.b, k.h);
            let v = wert_von(t, k, w, diskret);
            d.text(k.x + k.b / 2.0, k.y + k.h * 0.8, k.groesse, gew, k.opt_s("schriftfarbe").unwrap_or("#f5d548"), &v, "text-anchor=\"middle\"");
        }
        "beschriftung" => {
            // Nur Beschriftung (z. B. „Unterschrift“); mit echtem Feld nur, wenn es einen Wert hat (z. B. „CAN“).
            let sonder = matches!(k.feld.as_str(), "Signature" | "Text" | "");
            if sonder || !(w.get)(&k.feld).is_empty() {
                d.text(x, k.y + 0.8 * k.groesse, k.groesse, gew, &ink, &k.beschriftung, &lab_extra);
            }
        }
        "wert" => {
            let v = wert_von(t, k, w, diskret);
            d.text(x, k.y + 0.8 * k.groesse, k.groesse, gew, &ink, &v, &extra);
        }
        "zeile" => {
            let base = k.y + 0.8 * k.groesse;
            let bg = k.opt("beschriftungsgröße").unwrap_or(k.groesse * 0.8);
            d.text(k.x, base, bg, 500, &ink, &k.beschriftung, &format!("opacity=\"{deck}\""));
            let v = wert_von(t, k, w, diskret);
            d.text(k.x + k.opt("einzug").unwrap_or(5.0), base, k.groesse, gew, &ink, &v, &extra);
        }
        _ => {
            // „feld“: Beschriftung klein, Wert darunter fett (mehrzeilig an Kommas geteilt).
            let bg = k.opt("beschriftungsgröße").unwrap_or(k.groesse * 0.52);
            let yl = k.y + 0.8 * bg;
            d.text(x, yl, bg, 500, &ink, &k.beschriftung, &lab_extra);
            let v = wert_von(t, k, w, diskret);
            let zeilen = k.opt("zeilen").unwrap_or(1.0).max(1.0) as usize;
            let ab = k.opt("abstand").unwrap_or(k.groesse * 1.05);
            let zl = k.opt("zeilenabstand").unwrap_or(k.groesse * 1.27);
            if zeilen > 1 {
                for (i, z) in v.splitn(zeilen, ',').enumerate() { d.text(x, yl + ab + i as f64 * zl, k.groesse, gew, &ink, z.trim(), &extra); }
            } else {
                d.text(x, yl + ab, k.groesse, gew, &ink, &v, &extra);
            }
        }
    }
}

/// Raster 2 mm (jede fünfte Linie kräftiger) für den Designgenerator.
fn raster(d: &mut Doc, b: f64, h: f64) {
    d.body.push_str("<g stroke=\"#00696e\" fill=\"none\">");
    let mut x = 0.0;
    let mut i = 0;
    while x <= b + 0.01 {
        let _ = write!(d.body, "<line x1=\"{x:.2}\" y1=\"0\" x2=\"{x:.2}\" y2=\"{h:.2}\" stroke-width=\"0.06\" opacity=\"{}\"/>", if i % 5 == 0 { 0.28 } else { 0.13 });
        x += RASTER; i += 1;
    }
    let (mut y, mut j) = (0.0, 0);
    while y <= h + 0.01 {
        let _ = write!(d.body, "<line x1=\"0\" y1=\"{y:.2}\" x2=\"{b:.2}\" y2=\"{y:.2}\" stroke-width=\"0.06\" opacity=\"{}\"/>", if j % 5 == 0 { 0.28 } else { 0.13 });
        y += RASTER; j += 1;
    }
    d.body.push_str("</g>");
}

/// Auf das Raster runden.
pub fn einrasten(x: f64) -> f64 { (x / RASTER).round() * RASTER }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eingebaute_vorlagen_lesbar() {
        let v = eingebaut();
        assert_eq!(v.len(), EINGEBAUT.len(), "jede eingebaute Vorlage muss sich lesen lassen");
        let ids: std::collections::HashSet<_> = v.iter().map(|t| t.id.clone()).collect();
        assert_eq!(ids.len(), v.len(), "ids eindeutig");
        for t in &v {
            assert!(!t.vorn.kaesten.is_empty(), "{}", t.id);
            // Speichern und wieder lesen ergibt dieselbe Vorlage (bis auf Rundung auf 0,01 mm).
            let wieder = Vorlage::lesen(&t.json_text()).expect(&t.id);
            assert_eq!(&wieder, t, "{}", t.id);
        }
    }

    #[test]
    fn eingebaute_dateien_im_speicherformat() {
        // Die Dateien unter data/doc_templates stehen so da, wie der Designgenerator speichert.
        for (n, s) in EINGEBAUT {
            let t = Vorlage::lesen(s).unwrap();
            assert_eq!(t.json_text().replace("\r\n", "\n"), s.replace("\r\n", "\n"), "{}", t.id);
            assert_eq!(&t.id, n, "Dateiname und id");
        }
    }

    #[test]
    fn alle_dateien_eingebaut() {
        // Jede JSON-Datei unter data/doc_templates (außer der Länderliste) steht in EINGEBAUT.
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().map(|a| a.join("data/doc_templates")).find(|p| p.is_dir()).unwrap();
        let mut dateien: Vec<String> = std::fs::read_dir(dir).unwrap().flatten().filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".json")).map(String::from))
            .filter(|n| n != "laender").collect();
        dateien.sort();
        let mut liste: Vec<String> = EINGEBAUT.iter().map(|(n, _)| n.to_string()).collect();
        liste.sort();
        assert_eq!(dateien, liste);
    }

    #[test]
    fn auswahl_nach_land_und_art() {
        let w = |c: &str, a| passend(c, a).map(|t| t.id).unwrap_or_default();
        assert_eq!(w("D", DocKind::Passport), "de-reisepass");
        assert_eq!(w("D", DocKind::IdCard), "de-personalausweis");
        assert_eq!(w("PER", DocKind::Residence), "pe-carne-extranjeria");
        assert_eq!(w("ESP", DocKind::Driving), "eu-fuehrerschein");
        assert_eq!(w("", DocKind::Passport), "allgemein-pass");
        assert_eq!(w("USA", DocKind::Passport), "us-reisepass");
        assert_eq!(w("USA", DocKind::Driving), "us-fuehrerschein");
        assert_eq!(w("NOR", DocKind::Driving), "allgemein-fuehrerschein", "Länder ohne eigenen Führerschein: allgemeine Vorlage");
        assert_eq!(w("GRC", DocKind::Driving), "eu-fuehrerschein");
    }

    #[test]
    fn kopie_erst_aktiv_mit_vorrang() {
        let d = eingebaut().into_iter().find(|t| t.id == "de-reisepass").unwrap();
        assert!(d.aktiv);
        let mut k = kopie(&d, "Kopie");
        assert!(!k.aktiv);
        let mut v = vec![d.clone()];
        // Auswahl wie passend(), aber auf einer eigenen Liste (die echte Liste ist zwischengespeichert)
        let beste = |l: &[Vorlage]| l.iter().filter(|t| t.aktiv).map(|t| (t.passt("D", DocKind::Passport), t)).filter(|(p, _)| *p > 0)
            .max_by_key(|(p, t)| (*p, t.eigene)).map(|(_, t)| t.id.clone());
        v.push(k.clone());
        assert_eq!(beste(&v).as_deref(), Some("de-reisepass"));
        k.aktiv = true;
        v[1] = k.clone();
        assert_eq!(beste(&v), Some(k.id.clone()));
        // „aktiv“ übersteht Speichern und Lesen
        assert!(Vorlage::lesen(&k.json_text()).unwrap().aktiv);
    }

    #[test]
    fn raster_einrasten() {
        assert_eq!(einrasten(10.2), 10.0);
        assert_eq!(einrasten(11.1), 12.0);
    }
}
