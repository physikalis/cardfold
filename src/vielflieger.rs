//! Vielfliegerprogramme: Stufen, Farben, Vorteile und Allianzen aus `data/vielflieger/vielflieger.json`.
//! Die Datei erzeugt `data/vielflieger/vielflieger_bauen.py` aus den gepflegten Markdown-Tabellen; sie ist eingebaut,
//! die App braucht also kein Internet. Gemeinsam für Windows, Android und den Leser.

use serde_json::Value;
use std::sync::OnceLock;

#[derive(Clone, Default, Debug)]
pub struct Stufe {
    pub name: String,
    pub rang: i64,
    pub allianzstufe: String,
    pub farbe: String,
    pub qualifikation: Vec<String>,
    pub vorteile: Vec<String>,
    pub vorteile_partner: Vec<String>,
    pub unsicher: bool,
}

#[derive(Clone, Default, Debug)]
pub struct Airline {
    pub iata: String,
    pub name: String,
    pub rolle: String,
    pub logo: String,
}

#[derive(Clone, Default, Debug)]
pub struct Service {
    pub nummer: String,
    pub anmerkung: String,
}

#[derive(Clone, Default, Debug)]
pub struct Programm {
    pub id: String,
    pub name: String,
    pub kurz: String,
    pub frueher: Vec<String>,
    pub allianz: String,
    pub waehrung: String,
    pub statuswaehrung: String,
    pub airlines: Vec<Airline>,
    pub stufen: Vec<Stufe>,
    pub gueltigkeit: String,
    pub verfall: String,
    pub barcode: String,
    pub website: String,
    pub login: String,
    pub app_play: String,
    pub app_appstore: String,
    pub hinweis: String,
    pub service: Vec<Service>,
    pub geprueft: String,
}

#[derive(Clone, Default, Debug)]
pub struct AllianzStufe {
    pub id: String,
    pub name: String,
    pub vorteile: Vec<String>,
}

#[derive(Clone, Default, Debug)]
pub struct Allianz {
    pub id: String,
    pub name: String,
    pub stufen: Vec<AllianzStufe>,
}

#[derive(Clone, Default, Debug)]
pub struct Daten {
    pub stand: String,
    pub allianzen: Vec<Allianz>,
    pub programme: Vec<Programm>,
}

// ---- Einlesen ohne serde-Derive (nur serde_json ist eingebunden)
fn t(v: &Value, k: &str) -> String {
    match v.get(k) { Some(Value::String(s)) => s.clone(), Some(Value::Number(n)) => n.to_string(), _ => String::new() }
}
fn n(v: &Value, k: &str) -> i64 { v.get(k).and_then(|x| x.as_i64().or_else(|| x.as_str().and_then(|s| s.trim().parse().ok()))).unwrap_or(0) }
fn b(v: &Value, k: &str) -> bool { v.get(k).and_then(Value::as_bool).unwrap_or(false) }
fn ts(v: &Value, k: &str) -> Vec<String> {
    v.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default()
}
fn liste<T>(v: &Value, k: &str, f: fn(&Value) -> T) -> Vec<T> {
    v.get(k).and_then(Value::as_array).map(|a| a.iter().map(f).collect()).unwrap_or_default()
}
fn lies_stufe(v: &Value) -> Stufe {
    Stufe { name: t(v, "name"), rang: n(v, "rang"), allianzstufe: t(v, "allianzstufe"), farbe: t(v, "farbe"),
        qualifikation: ts(v, "qualifikation"), vorteile: ts(v, "vorteile"), vorteile_partner: ts(v, "vorteile_partner"), unsicher: b(v, "unsicher") }
}
fn lies_airline(v: &Value) -> Airline { Airline { iata: t(v, "iata"), name: t(v, "name"), rolle: t(v, "rolle"), logo: t(v, "logo") } }
fn lies_service(v: &Value) -> Service { Service { nummer: t(v, "nummer"), anmerkung: t(v, "anmerkung") } }
fn lies_programm(v: &Value) -> Programm {
    Programm { id: t(v, "id"), name: t(v, "name"), kurz: t(v, "kurz"), frueher: ts(v, "frueher"), allianz: t(v, "allianz"),
        waehrung: t(v, "waehrung"), statuswaehrung: t(v, "statuswaehrung"), airlines: liste(v, "airlines", lies_airline),
        stufen: liste(v, "stufen", lies_stufe), gueltigkeit: t(v, "gueltigkeit"), verfall: t(v, "verfall"), barcode: t(v, "barcode"),
        website: t(v, "website"), login: t(v, "login"), app_play: t(v, "app_play"), app_appstore: t(v, "app_appstore"),
        hinweis: t(v, "hinweis"), service: liste(v, "service", lies_service), geprueft: t(v, "geprueft") }
}
fn lies_allianzstufe(v: &Value) -> AllianzStufe { AllianzStufe { id: t(v, "id"), name: t(v, "name"), vorteile: ts(v, "vorteile") } }
fn lies_allianz(v: &Value) -> Allianz { Allianz { id: t(v, "id"), name: t(v, "name"), stufen: liste(v, "stufen", lies_allianzstufe) } }
fn lies_daten(v: &Value) -> Daten { Daten { stand: t(v, "stand"), allianzen: liste(v, "allianzen", lies_allianz), programme: liste(v, "programme", lies_programm) } }

/// Alle Programme, nach Name sortiert.
pub fn daten() -> &'static Daten {
    static D: OnceLock<Daten> = OnceLock::new();
    D.get_or_init(|| {
        let mut d = serde_json::from_str::<Value>(include_str!("../data/vielflieger/vielflieger.json")).map(|v| lies_daten(&v)).unwrap_or_default();
        d.programme.sort_by_key(|p| p.name.to_lowercase());
        for p in &mut d.programme { p.stufen.sort_by_key(|s| s.rang); }
        d
    })
}

pub fn programm(id: &str) -> Option<&'static Programm> {
    let id = id.trim();
    if id.is_empty() { return None; }
    daten().programme.iter().find(|p| p.id == id)
        .or_else(|| daten().programme.iter().find(|p| p.name.eq_ignore_ascii_case(id) || p.kurz.eq_ignore_ascii_case(id)))
}

impl Programm {
    /// Stufe nach Name (ohne Groß-/Kleinschreibung; „Gold“ findet auch „LATAM Pass Gold“).
    pub fn stufe(&self, name: &str) -> Option<&Stufe> {
        let n = name.trim().to_lowercase();
        if n.is_empty() { return None; }
        self.stufen.iter().find(|s| s.name.to_lowercase() == n)
            .or_else(|| self.stufen.iter().find(|s| n.ends_with(&s.name.to_lowercase()) || s.name.to_lowercase().ends_with(&n)))
    }
    /// Die nächsthöhere Stufe.
    pub fn naechste(&self, s: &Stufe) -> Option<&Stufe> { self.stufen.iter().find(|x| x.rang > s.rang) }
    pub fn allianz(&self) -> Option<&'static Allianz> { daten().allianzen.iter().find(|a| a.id == self.allianz) }
    /// Markenfarbe des Programms: Farbe der Einstiegsstufe, sonst Nachtblau.
    pub fn markenfarbe(&self) -> u32 {
        self.stufen.first().and_then(|s| farbe(&s.farbe)).filter(|c| crate_luminance(*c) < 0.45).unwrap_or(0x0A1D3D)
    }
}

/// Name der Allianzstufe, z. B. („SkyTeam“, „Elite Plus“).
pub fn allianzstufe(id: &str) -> Option<(&'static Allianz, &'static AllianzStufe)> {
    if id.trim().is_empty() { return None; }
    daten().allianzen.iter().find_map(|a| a.stufen.iter().find(|s| s.id == id).map(|s| (a, s)))
}

/// Kurzname einer Allianzstufe ohne Allianznamen davor („oneworld Sapphire“ → „Sapphire“).
pub fn allianzstufe_kurz(a: &Allianz, s: &AllianzStufe) -> String {
    s.name.strip_prefix(&a.name).map(str::trim).filter(|x| !x.is_empty()).unwrap_or(&s.name).to_string()
}

/// „#RRGGBB“ → 0xRRGGBB
pub fn farbe(hex: &str) -> Option<u32> {
    let h = hex.trim().trim_start_matches('#');
    (h.len() == 6).then(|| u32::from_str_radix(h, 16).ok()).flatten()
}

fn crate_luminance(c: u32) -> f64 {
    let (r, g, b) = (((c >> 16) & 0xff) as f64, ((c >> 8) & 0xff) as f64, (c & 0xff) as f64);
    (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0
}

/// Farbe einer Stufe für die Karte. Fehlt sie, nach dem Namen raten (Gold, Silber, Platin, Schwarz …).
pub fn stufenfarbe(s: &Stufe) -> u32 {
    if let Some(c) = farbe(&s.farbe) { return c; }
    let n = s.name.to_lowercase();
    if n.contains("gold") || n.contains("senator") { 0xC5A253 }
    else if n.contains("silver") || n.contains("silber") || n.contains("plata") || n.contains("prata") { 0xA8A9AD }
    else if n.contains("platin") { 0x4D4D4D }
    else if n.contains("black") || n.contains("schwarz") || n.contains("negro") || n.contains("diamond") || n.contains("hon") { 0x1C1C1C }
    else if n.contains("emerald") { 0x1F6F4A }
    else if n.contains("sapphire") { 0x1F3F8F }
    else if n.contains("ruby") { 0x8E1B2E }
    else { 0x3C4A5E }
}

/// Programme für die Auswahl: Kennung und Anzeigename.
pub fn auswahl() -> Vec<(&'static str, &'static str)> {
    daten().programme.iter().map(|p| (p.id.as_str(), p.name.as_str())).collect()
}

/// Daten für die Vielfliegerkarte aus den Feldern eines Eintrags. `logo` sucht die erste vorhandene Logo-Datei
/// unter den angegebenen Namen (ohne „.svg“).
pub fn karte(get: &dyn Fn(&str) -> Option<String>, ersatzname: &str, logo: &dyn Fn(&[String]) -> Option<String>) -> crate::doks::Flyer {
    let design = match get("Card Design").as_deref().unwrap_or("") { "brand" => 1, "boarding" => 2, _ => 0 };
    let level = get("Status Level").unwrap_or_default().trim().to_string();
    let Some(p) = get("Program").as_deref().and_then(programm) else {
        let s = Stufe { name: level.clone(), ..Default::default() };
        return crate::doks::Flyer { design, programm: ersatzname.to_string(), stufe: level, stufenfarbe: stufenfarbe(&s), markenfarbe: 0x0A1D3D, ..Default::default() };
    };
    let stufe = p.stufe(&level).or(if level.is_empty() { p.stufen.first() } else { None });
    let stufen_name = stufe.map(|s| s.name.clone()).unwrap_or(level.clone());
    let farbe = stufe.map(stufenfarbe).unwrap_or_else(|| stufenfarbe(&Stufe { name: level.clone(), ..Default::default() }));
    let (allianz, allianz_stufe) = stufe.and_then(|s| allianzstufe(&s.allianzstufe)).map(|(a, s)| (a.name.clone(), allianzstufe_kurz(a, s))).unwrap_or_default();
    let lname = p.name.to_lowercase();
    let logo_p = logo(&[format!("{} weiss", p.id), format!("{lname} weiss"), p.id.clone(), lname.clone()]);
    let airlines = p.airlines.iter().filter(|a| a.rolle == "eigen").filter_map(|a| logo(&[format!("airline-{}", a.iata.to_lowercase())])).take(3).collect();
    crate::doks::Flyer { design, programm: p.name.clone(), stufe: stufen_name, stufenfarbe: farbe, markenfarbe: p.markenfarbe(), allianz, allianzstufe: allianz_stufe,
        logo: logo_p, airlines, vorteile: stufe.map(|s| s.vorteile.clone()).unwrap_or_default(), waehrung: p.waehrung.clone(), stand: p.geprueft.clone() }
}

/// Zeilen (Bezeichnung, Text) für die Detailansicht: Vorteile der Stufe, bei Partnern, Allianz, nächste Stufe,
/// Gültigkeit, Verfall, Hinweis, Fluggesellschaften, Stand. `tf` übersetzt einen Schlüssel mit Platzhaltern.
pub fn vorteil_zeilen(get: &dyn Fn(&str) -> Option<String>, tf: &dyn Fn(&str, &[(&str, &str)]) -> String) -> Vec<(String, String)> {
    let Some(p) = get("Program").as_deref().and_then(programm) else { return vec![] };
    let liste = |v: &[String]| v.iter().map(|x| format!("• {x}")).collect::<Vec<_>>().join("\n");
    let mut out = vec![];
    let level = get("Status Level").unwrap_or_default();
    let stufe = p.stufe(&level).or(if level.trim().is_empty() { p.stufen.first() } else { None });
    if let Some(s) = stufe {
        if !s.vorteile.is_empty() { out.push((tf("ffBenefits", &[("tier", &s.name)]), liste(&s.vorteile))); }
        if !s.vorteile_partner.is_empty() { out.push((tf("ffPartnerBenefits", &[]), liste(&s.vorteile_partner))); }
        if let Some((a, als)) = allianzstufe(&s.allianzstufe) {
            if !als.vorteile.is_empty() { out.push((tf("ffAllianceBenefits", &[("alliance", &a.name), ("tier", &allianzstufe_kurz(a, als))]), liste(&als.vorteile))); }
        }
        if s.unsicher { out.push((tf("ffNote", &[]), tf("ffUnsure", &[]))); }
        if let Some(n) = p.naechste(s) {
            let mut v = n.qualifikation.join("\n");
            if !n.vorteile.is_empty() { if !v.is_empty() { v.push('\n'); } v.push_str(&liste(&n.vorteile)); }
            if !v.is_empty() { out.push((tf("ffNextTier", &[("tier", &n.name)]), v)); }
        }
    }
    if !p.gueltigkeit.is_empty() { out.push((tf("ffValidity", &[]), p.gueltigkeit.clone())); }
    if !p.verfall.is_empty() { out.push((tf("ffMilesRule", &[]), p.verfall.clone())); }
    if !p.hinweis.is_empty() { out.push((tf("ffNote", &[]), p.hinweis.clone())); }
    let airl: Vec<String> = p.airlines.iter().map(|a| a.name.clone()).collect();
    if !airl.is_empty() { out.push((tf("ffAirlines", &[]), airl.join(", "))); }
    if !p.geprueft.is_empty() { out.push((tf("ffDataLabel", &[]), p.geprueft.clone())); }
    out
}

/// Auswahlliste eines Felds: Programme (nach Name, zuletzt „other“) bzw. Stufen des gewählten Programms.
pub fn optionen(key: &str, programm_id: Option<&str>) -> Option<Vec<String>> {
    match key {
        "Program" => { let mut o: Vec<String> = auswahl().into_iter().map(|(id, _)| id.to_string()).collect(); o.push("other".into()); Some(o) }
        "Status Level" => Some(programm(programm_id?)?.stufen.iter().map(|s| s.name.clone()).collect()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daten_sind_eingebaut_und_lesbar() {
        let d = daten();
        assert!(d.programme.len() > 100, "nur {} Programme", d.programme.len());
        let latam = programm("latam-pass").expect("LATAM Pass");
        let gold = latam.stufe("gold").expect("Gold");
        assert!(!gold.vorteile.is_empty());
        assert_eq!(latam.naechste(gold).map(|s| s.name.as_str()), Some("Platinum"));
        let fb = programm("flying-blue").expect("Flying Blue");
        let pl = fb.stufe("Platinum").unwrap();
        let (a, s) = allianzstufe(&pl.allianzstufe).expect("SkyTeam-Stufe");
        assert_eq!(a.id, "skyteam");
        assert!(!allianzstufe_kurz(a, s).is_empty());
        assert_eq!(stufenfarbe(&Stufe { name: "Gold".into(), ..Default::default() }), 0xC5A253);
        assert_eq!(programm("Flying Blue").map(|p| p.id.as_str()), Some("flying-blue"));
        let felder = |k: &str| match k { "Program" => Some("latam-pass".to_string()), "Status Level" => Some("Gold".into()), "Card Design" => Some("brand".into()), _ => None };
        let k = karte(&felder, "x", &|_: &[String]| None);
        assert_eq!((k.design, k.stufe.as_str(), k.programm.as_str()), (1, "Gold", "LATAM Pass"));
        let z = vorteil_zeilen(&felder, &|k: &str, a: &[(&str, &str)]| format!("{k}{a:?}"));
        assert!(z.iter().any(|(l, _)| l.starts_with("ffBenefits")), "{z:?}");
        assert!(z.iter().any(|(l, _)| l.starts_with("ffNextTier")), "{z:?}");
        assert_eq!(optionen("Status Level", Some("latam-pass")).unwrap()[1], "Gold");
    }
}
