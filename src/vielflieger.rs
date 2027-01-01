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
    /// Hausfarbe der Airline „#RRGGBB“ (aus ihrem Logo), leer = unbekannt
    pub markenfarbe: String,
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
        hinweis: t(v, "hinweis"), service: liste(v, "service", lies_service), geprueft: t(v, "geprueft"), markenfarbe: t(v, "markenfarbe") }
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
        // Fremde Schriftzeichen kann die mitgelieferte Schrift (Karte, Handy) nicht zeichnen: überall der lateinische Name.
        let latein = |n: &mut String| { let k = druckbar(n); if !k.is_empty() { *n = k; } };
        for p in &mut d.programme { latein(&mut p.name); latein(&mut p.waehrung); latein(&mut p.statuswaehrung); p.stufen.sort_by_key(|s| s.rang); p.stufen.iter_mut().for_each(|s| latein(&mut s.name)); }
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
        // Einträge von früher tragen noch den Namen mit fremden Schriftzeichen („Silver (银卡)“).
        let n = Some(druckbar(name)).filter(|k| !k.is_empty()).unwrap_or_else(|| name.to_string()).trim().to_lowercase();
        if n.is_empty() { return None; }
        self.stufen.iter().find(|s| s.name.to_lowercase() == n)
            .or_else(|| self.stufen.iter().find(|s| n.ends_with(&s.name.to_lowercase()) || s.name.to_lowercase().ends_with(&n)))
    }
    /// Die nächsthöhere Stufe.
    pub fn naechste(&self, s: &Stufe) -> Option<&Stufe> { self.stufen.iter().find(|x| x.rang > s.rang) }
    pub fn allianz(&self) -> Option<&'static Allianz> { daten().allianzen.iter().find(|a| a.id == self.allianz) }
    /// Markenfarbe des Programms: Farbe der Einstiegsstufe, sonst Hausfarbe der Airline, sonst Nachtblau.
    pub fn markenfarbe(&self) -> u32 {
        self.stufen.first().and_then(|s| farbe(&s.farbe)).filter(|c| crate_luminance(*c) < 0.45)
            .or_else(|| farbe(&self.markenfarbe)).unwrap_or(0x0A1D3D)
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

/// Nur der Teil eines Namens, den die Kartenschrift zeichnen kann: „Silver (银卡)“ → „Silver“,
/// „ソラシド … (Solaseed Smile Club)“ → „Solaseed Smile Club“, rein chinesische Namen → leer.
pub fn druckbar(name: &str) -> String {
    let fremd = |s: &str| s.chars().any(|c| ('\u{2E80}'..='\u{9FFF}').contains(&c) || ('\u{AC00}'..='\u{D7AF}').contains(&c) || ('\u{F900}'..='\u{FAFF}').contains(&c));
    if !fremd(name) { return name.to_string(); }
    name.split(['(', ')', '（', '）']).map(str::trim).find(|t| !t.is_empty() && !fremd(t)).unwrap_or_default().to_string()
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
    else { UNBEKANNTE_STUFE }
}

const UNBEKANNTE_STUFE: u32 = 0x3C4A5E;

/// Programme für die Auswahl: Kennung und Anzeigename.
pub fn auswahl() -> Vec<(&'static str, &'static str)> {
    daten().programme.iter().map(|p| (p.id.as_str(), p.name.as_str())).collect()
}

/// Daten für die Vielfliegerkarte aus den Feldern eines Eintrags. `logo` sucht die erste vorhandene Logo-Datei
/// unter den angegebenen Namen (ohne „.svg“).
pub fn karte(get: &dyn Fn(&str) -> Option<String>, ersatzname: &str, logo: &dyn Fn(&[String]) -> Option<String>) -> crate::doks::Flyer {
    let design = match get("Card Design").as_deref().unwrap_or("") { "brand" => 1, "boarding" => 2, "original" => 3, _ => 0 };
    let level = get("Status Level").unwrap_or_default().trim().to_string();
    let Some(p) = get("Program").as_deref().and_then(programm) else {
        let s = Stufe { name: level.clone(), ..Default::default() };
        return crate::doks::Flyer { design, programm: ersatzname.to_string(), stufe: level, stufenfarbe: stufenfarbe(&s), markenfarbe: 0x0A1D3D, ..Default::default() };
    };
    let stufe = p.stufe(&level).or(if level.is_empty() { p.stufen.first() } else { None });
    let stufen_name = stufe.map(|s| s.name.clone()).unwrap_or(level.clone());
    // Kennt die Stufe keine eigene Farbe, trägt die Karte die Hausfarbe (nicht beim Design mit Band: dort muss sich das Band abheben).
    let farbe = stufe.map(stufenfarbe).unwrap_or_else(|| stufenfarbe(&Stufe { name: level.clone(), ..Default::default() }));
    let farbe = if farbe == UNBEKANNTE_STUFE && matches!(design, 0 | 2) { p.markenfarbe() } else { farbe };
    let (allianz, allianz_stufe) = stufe.and_then(|s| allianzstufe(&s.allianzstufe)).map(|(a, s)| (a.name.clone(), allianzstufe_kurz(a, s))).unwrap_or_default();
    let lname = p.name.to_lowercase();
    let logo_p = logo(&[format!("{} weiss", p.id), format!("{lname} weiss"), p.id.clone(), lname.clone()]);
    let eigene = p.airlines.iter().filter(|a| a.rolle == "eigen").count();
    let mut airlines: Vec<String> = p.airlines.iter().filter(|a| a.rolle == "eigen" || eigene == 0).filter_map(|a| { let n = format!("airline-{}", a.iata.to_lowercase()); logo(&[format!("{n} weiss"), n]) }).take(3).collect();
    // Design „wie die echte Karte“ bleibt genau so, wie es nachgebildet wurde: kein Ersatzlogo, keine Ersatzfarbe.
    let logo_airline = design != 3 && logo_p.is_none() && !airlines.is_empty();
    let logo_p = logo_p.or_else(|| logo_airline.then(|| airlines.remove(0)));
    crate::doks::Flyer { logo_airline, design, programm_id: p.id.clone(), programm: druckbar(&p.name), stufe: druckbar(&stufen_name), stufenfarbe: farbe, markenfarbe: p.markenfarbe(), allianz, allianzstufe: allianz_stufe,
        logo: logo_p, airlines, vorteile: stufe.map(|s| s.vorteile.clone()).unwrap_or_default(), waehrung: p.waehrung.clone(), stand: p.geprueft.clone(),
        // Nur die erste Nummer, ohne Zusätze („+51 1 213 8200, LATAM Contact Center …“ → „+51 1 213 8200“).
        service: p.service.first().map(|s| s.nummer.split([',', '(', ';']).next().unwrap_or("").trim().to_string()).unwrap_or_default(),
        website: p.website.clone() }
}

/// Programme, für die es das Design „wie die echte Karte“ gibt.
pub const ORIGINAL: &[&str] = &["flying-blue", "latam-pass"];

/// QR-Code einer Flying-Blue-Karte (Plastikkarte, App, Webkonto) in den Eintrag übernehmen.
/// Festbreitenformat: „FP“ + ICAO-Code der ausgebenden Airline (AFR, KLM …), Nummer (20 Zeichen), Nachname (20),
/// Vorname (20), Stufe als Text (40, „FLYING BLUE SILVER“), Stufenziffer + Ablauf JJJJMMTT, danach eine Karten-ID.
/// Der Code selbst bleibt unverändert (auch die Leerzeichen), damit ihn Lesegeräte am Flughafen weiter erkennen.
/// `false`, wenn der Text kein solcher Code ist.
pub fn qr_fuellen(e: &mut crate::vault::Entry, code: &str) -> bool {
    let z: Vec<char> = code.chars().collect();
    if z.len() < 114 || !code.starts_with("FP") { return false; }
    let feld = |a: usize, b: usize| z[a..b].iter().collect::<String>().trim().to_string();
    let airline = feld(2, 5);
    if !matches!(airline.as_str(), "AFR" | "KLM" | "KLC" | "TRA" | "TVF" | "HOP") { return false; }
    let nummer = feld(5, 25);
    if nummer.is_empty() || !nummer.chars().all(|c| c.is_ascii_digit()) { return false; }
    let Some(p) = programm("flying-blue") else { return false };
    let gross = |s: &str| s.split(' ').filter(|w| !w.is_empty()).map(|w| w.split('-').map(|t| {
        let mut c = t.chars();
        c.next().map(|f| f.to_uppercase().chain(c.flat_map(|x| x.to_lowercase())).collect::<String>()).unwrap_or_default()
    }).collect::<Vec<_>>().join("-")).collect::<Vec<_>>().join(" ");
    let name = format!("{} {}", gross(&feld(45, 65)), gross(&feld(25, 45))).trim().to_string();
    let stufe_text = feld(65, 105).to_lowercase().replace("flying blue", "").trim().to_string();
    let stufe = p.stufe(&stufe_text).map(|s| s.name.clone()).unwrap_or_else(|| gross(&stufe_text));
    let datum = feld(106, 114);
    if e.title.trim().is_empty() { e.title = p.name.clone(); }
    e.set("Program", &p.id);
    e.set("Member Number", &nummer);
    if !name.is_empty() { e.set("Cardholder", &name); }
    if !stufe.is_empty() { e.set("Status Level", &stufe); }
    if datum.len() == 8 && datum.chars().all(|c| c.is_ascii_digit()) {
        e.set("Valid Until", &format!("{}.{}.{}", &datum[6..8], &datum[4..6], &datum[0..4]));
    }
    e.set("Barcode Value", code);
    e.set("Barcode Format", "qr");
    if e.get("Card Design").is_none_or(|d| d.is_empty() || d == "status") { e.set("Card Design", "original"); }
    if e.get("URL").is_none_or(|u| u.trim().is_empty()) && !p.login.is_empty() { e.set("URL", &p.login); }
    true
}

/// Webadresse zum Anmelden beim Programm (für das Feld „Webadresse“, wenn es leer ist).
pub fn login_url(programm_id: &str) -> Option<String> {
    programm(programm_id).map(|p| if p.login.is_empty() { p.website.clone() } else { p.login.clone() }).filter(|u| !u.is_empty())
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

    fn leer() -> crate::vault::Entry {
        let t = chrono::NaiveDateTime::default();
        crate::vault::Entry { uuid: String::new(), type_id: "frequent_flyer".into(), title: String::new(), values: Default::default(), design: None,
            attachments: vec![], tags: vec![], favorite: false, in_trash: false, created: t, modified: t, moved: None, folder: String::new(), protected: Default::default() }
    }

    #[test]
    fn flying_blue_qr_wird_uebernommen() {
        // Muster im Format der echten Karte (keine echten Daten)
        let code = format!("{:<25}{:<20}{:<20}{:<40}{:<49}{:<47}", "FPAFR1234567890", "MUSTERFRAU", "ERIKA", "FLYING BLUE GOLD", "120280229", "00000000-0000-0000-0000-000000000000");
        let mut e = leer();
        assert!(qr_fuellen(&mut e, &code));
        assert_eq!(e.get("Program"), Some("flying-blue"));
        assert_eq!(e.get("Member Number"), Some("1234567890"));
        assert_eq!(e.get("Cardholder"), Some("Erika Musterfrau"));
        assert_eq!(e.get("Status Level"), Some("Gold"));
        assert_eq!(e.get("Valid Until"), Some("29.02.2028"));
        assert_eq!(e.get("Barcode Value"), Some(code.as_str()), "QR-Inhalt muss unverändert bleiben");
        assert_eq!(e.get("Card Design"), Some("original"));
        assert_eq!(e.title, "Flying Blue");
        assert!(!qr_fuellen(&mut leer(), "WIFI:S:x;;"));
    }

    /// Ohne eigenes Programmlogo steht das Airline-Zeichen groß auf der Karte, der Programmname darunter; nur druckbare Namen.
    #[test]
    fn airline_logo_und_druckbare_namen() {
        assert_eq!(druckbar("Silver (银卡)"), "Silver");
        assert_eq!(druckbar("ソラシド スマイルクラブ (Solaseed Smile Club)"), "Solaseed Smile Club");
        assert_eq!((druckbar("金鵬卡"), druckbar("Aerolíneas (Plus)")), (String::new(), "Aerolíneas (Plus)".to_string()));
        let get = |k: &str| match k { "Program" => Some("juneyao".to_string()), "Status Level" => Some("Silver (银卡)".into()), _ => None };
        let k = karte(&get, "x", &|n: &[String]| n.contains(&"airline-ho".to_string()).then(|| "ho.svg".to_string()));
        assert!(k.logo_airline && k.airlines.is_empty());
        assert_eq!((k.logo.as_deref(), k.stufe.as_str(), k.programm.as_str()), (Some("ho.svg"), "Silver", "Juneyao Air Club"));
        // Echte Karten (Flying Blue, LATAM Pass) bleiben unangetastet
        for id in ORIGINAL {
            for s in &programm(id).unwrap().stufen {
                let get = |k: &str| match k { "Program" => Some(id.to_string()), "Status Level" => Some(s.name.clone()), "Card Design" => Some("original".into()), _ => None };
                let k = karte(&get, "x", &|n: &[String]| n[0].starts_with("airline-").then(|| "a.svg".to_string()));
                assert!(k.design == 3 && k.logo.is_none() && !k.logo_airline && !k.airlines.is_empty());
                assert_eq!((k.stufenfarbe, k.stufe.as_str()), (stufenfarbe(s), s.name.as_str()));
            }
        }
        let k = karte(&get, "x", &|n: &[String]| (n[0] == "juneyao weiss").then(|| "eigen.svg".to_string()));
        assert!(!k.logo_airline && k.logo.as_deref() == Some("eigen.svg"));
        let fremd = |s: &str| druckbar(s) != s;
        for p in &daten().programme {
            assert!(!fremd(&p.name) && !fremd(&p.waehrung) && !fremd(&p.statuswaehrung), "{}", p.id);
            for s in &p.stufen { assert!(!fremd(&s.name) && !s.vorteile.iter().chain(&s.vorteile_partner).chain(&s.qualifikation).any(|x| fremd(x)), "{} {}", p.id, s.name); }
        }
        for p in &daten().programme { assert!(p.markenfarbe.is_empty() || farbe(&p.markenfarbe).is_some(), "{}", p.id); }
    }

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
