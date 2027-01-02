//! Dokumente und Sonderkarten: Reisepass, Ausweis, Aufenthaltstitel, Führerschein (mit MRZ nach ICAO 9303),
//! WLAN-Karte mit QR-Code, Allzweckkarte und Bezahldienst. Gezeichnet als SVG im Kartenformat (85,6 × 53,98 mm);
//! die Passdatenseite misst wie im Original 125 × 88 mm und steht mit seitlichem Rand im Kartenformat.
//! Hoheitszeichen und Sicherheitsmerkmale werden bewusst nicht nachgebildet.

use std::fmt::Write;

// ---- Maschinenlesbare Zone ------------------------------------------------------------------

pub mod mrz {
    fn val(c: char) -> u32 {
        match c { '0'..='9' => c as u32 - '0' as u32, 'A'..='Z' => c as u32 - 'A' as u32 + 10, _ => 0 }
    }

    /// Prüfziffer nach ICAO 9303 (Gewichte 7-3-1).
    pub fn check(s: &str) -> char {
        const W: [u32; 3] = [7, 3, 1];
        let sum: u32 = s.chars().enumerate().map(|(i, c)| val(c) * W[i % 3]).sum();
        char::from_digit(sum % 10, 10).unwrap_or('0')
    }

    fn pad(s: &str, n: usize) -> String {
        let mut t: String = s.chars().take(n).collect();
        while t.chars().count() < n { t.push('<'); }
        t
    }

    /// Umschrift nach ICAO 9303 Teil 3 (Auszug): Umlaute, ß, Akzente; Leerzeichen, Binde- und Apostroph → „<“.
    pub fn translit(t: &str) -> String {
        let mut o = String::new();
        for c in t.trim().to_uppercase().chars() {
            match c {
                'Ä' | 'Æ' => o.push_str("AE"),
                'Ö' | 'Ø' | 'Œ' => o.push_str("OE"),
                'Ü' => o.push_str("UE"),
                'ß' | 'ẞ' => o.push_str("SS"),
                'Å' => o.push_str("AA"),
                'À' | 'Á' | 'Â' | 'Ã' | 'Ā' | 'Ą' => o.push('A'),
                'Ç' | 'Ć' | 'Č' => o.push('C'),
                'Ð' | 'Ď' => o.push('D'),
                'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ę' | 'Ě' => o.push('E'),
                'Ì' | 'Í' | 'Î' | 'Ï' => o.push('I'),
                'Ł' => o.push('L'),
                'Ñ' | 'Ń' | 'Ň' => o.push('N'),
                'Ò' | 'Ó' | 'Ô' | 'Õ' => o.push('O'),
                'Ř' => o.push('R'),
                'Ś' | 'Š' => o.push('S'),
                'Ť' => o.push('T'),
                'Ù' | 'Ú' | 'Û' | 'Ů' => o.push('U'),
                'Ý' | 'Ÿ' => o.push('Y'),
                'Ź' | 'Ż' | 'Ž' => o.push('Z'),
                ' ' | '-' | '\'' | ',' => o.push('<'),
                'A'..='Z' | '0'..='9' | '<' => o.push(c),
                _ => {}
            }
        }
        o
    }

    /// „12.08.1964“, „12081964“ oder „120864“ → „640812“; unbekannt → „<<<<<<“.
    pub fn yymmdd(d: &str) -> String {
        let z: String = d.chars().filter(char::is_ascii_digit).collect();
        match z.len() {
            8 => format!("{}{}{}", &z[6..8], &z[2..4], &z[0..2]),
            6 => format!("{}{}{}", &z[4..6], &z[2..4], &z[0..2]),
            _ => "<<<<<<".into(),
        }
    }

    pub fn sex(g: &str) -> char {
        match g.trim().to_uppercase().as_str() { "M" => 'M', "W" | "F" => 'F', _ => '<' }
    }

    fn name_line(surname: &str, given: &str, n: usize) -> String {
        let g = translit(given);
        pad(&format!("{}<<{}", translit(surname), g), n)
    }

    fn code(s: &str) -> String { pad(&translit(s), 3) }
    fn ident(s: &str) -> String { translit(s).replace('<', "") }

    pub struct Td3<'a> { pub kind: &'a str, pub state: &'a str, pub surname: &'a str, pub given: &'a str, pub number: &'a str,
                         pub nationality: &'a str, pub birth: &'a str, pub sex: &'a str, pub expiry: &'a str, pub personal: &'a str }

    /// Reisepass (TD3, 2 × 44 Zeichen).
    pub fn td3(d: &Td3) -> [String; 2] {
        let l1 = pad(&ident(if d.kind.is_empty() { "P" } else { d.kind }), 2) + &code(d.state) + &name_line(d.surname, d.given, 39);
        let nr = pad(&ident(d.number), 9);
        let (geb, ab) = (yymmdd(d.birth), yymmdd(d.expiry));
        let pn = pad(&ident(d.personal), 14);
        let pn_pz = if pn.chars().all(|c| c == '<') { '<' } else { check(&pn) };
        let nat = code(if d.nationality.trim().is_empty() { d.state } else { d.nationality });
        let composite = format!("{nr}{}{geb}{}{ab}{}{pn}{pn_pz}", check(&nr), check(&geb), check(&ab));
        let l2 = format!("{nr}{}{nat}{geb}{}{}{ab}{}{pn}{pn_pz}{}", check(&nr), check(&geb), sex(d.sex), check(&ab), check(&composite));
        [l1, l2]
    }

    pub struct Td1<'a> { pub kind: &'a str, pub state: &'a str, pub number: &'a str, pub birth: &'a str, pub sex: &'a str, pub expiry: &'a str,
                         pub nationality: &'a str, pub surname: &'a str, pub given: &'a str, pub opt1: &'a str, pub opt2: &'a str }

    /// Ausweiskarte (TD1, 3 × 30 Zeichen).
    pub fn td1(d: &Td1) -> [String; 3] {
        let nr = pad(&ident(d.number), 9);
        let z1 = pad(&ident(d.opt1), 15);
        let l1 = pad(&ident(if d.kind.is_empty() { "ID" } else { d.kind }), 2) + &code(d.state) + &nr + &check(&nr).to_string() + &z1;
        let (geb, ab) = (yymmdd(d.birth), yymmdd(d.expiry));
        let z2 = pad(&ident(d.opt2), 11);
        let nat = code(if d.nationality.trim().is_empty() { d.state } else { d.nationality });
        let total = check(&format!("{nr}{}{z1}{geb}{}{ab}{}{z2}", check(&nr), check(&geb), check(&ab)));
        let l2 = format!("{geb}{}{}{ab}{}{nat}{z2}{total}", check(&geb), sex(d.sex), check(&ab));
        [l1, l2, name_line(d.surname, d.given, 30)]
    }

    /// Ausweis im Format TD2 (2 × 36 Zeichen), z. B. ältere Aufenthaltstitel und Visa.
    pub fn td2(d: &Td1) -> [String; 2] {
        let l1 = pad(&ident(if d.kind.is_empty() { "I" } else { d.kind }), 2) + &code(d.state) + &name_line(d.surname, d.given, 31);
        let nr = pad(&ident(d.number), 9);
        let (geb, ab) = (yymmdd(d.birth), yymmdd(d.expiry));
        let opt = pad(&ident(d.opt1), 7);
        let nat = code(if d.nationality.trim().is_empty() { d.state } else { d.nationality });
        let comp = format!("{nr}{}{geb}{}{ab}{}{opt}", check(&nr), check(&geb), check(&ab));
        let l2 = format!("{nr}{}{nat}{geb}{}{}{ab}{}{opt}{}", check(&nr), check(&geb), sex(d.sex), check(&ab), check(&comp));
        [l1, l2]
    }

    /// Prüft gelesene Zeilen: (Nummer, Geburt, Ablauf, Gesamt) – None, wenn das Format unbekannt ist.
    pub fn verify(lines: &[&str]) -> Option<[bool; 4]> {
        let ok = |s: &str, c: char| check(s) == c;
        let ch = |s: &str, i: usize| s.chars().nth(i).unwrap_or(' ');
        let sub = |s: &str, a: usize, b: usize| s.chars().skip(a).take(b - a).collect::<String>();
        if lines.len() == 2 && lines[1].chars().count() == 44 {
            let l = lines[1];
            let comp = sub(l, 0, 10) + &sub(l, 13, 20) + &sub(l, 21, 43);
            return Some([ok(&sub(l, 0, 9), ch(l, 9)), ok(&sub(l, 13, 19), ch(l, 19)), ok(&sub(l, 21, 27), ch(l, 27)), ok(&comp, ch(l, 43))]);
        }
        if lines.len() == 2 && lines[1].chars().count() == 36 {
            let l = lines[1];
            let comp = sub(l, 0, 10) + &sub(l, 13, 20) + &sub(l, 21, 35);
            return Some([ok(&sub(l, 0, 9), ch(l, 9)), ok(&sub(l, 13, 19), ch(l, 19)), ok(&sub(l, 21, 27), ch(l, 27)), ok(&comp, ch(l, 35))]);
        }
        if lines.len() == 3 && lines[0].chars().count() == 30 {
            let (a, b) = (lines[0], lines[1]);
            let comp = sub(a, 5, 30) + &sub(b, 0, 7) + &sub(b, 8, 15) + &sub(b, 18, 29);
            return Some([ok(&sub(a, 5, 14), ch(a, 14)), ok(&sub(b, 0, 6), ch(b, 6)), ok(&sub(b, 8, 14), ch(b, 14)), ok(&comp, ch(b, 29))]);
        }
        None
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn icao_td3() {
            let r = td3(&Td3 { kind: "P", state: "UTO", surname: "Eriksson", given: "Anna Maria", number: "L898902C3", nationality: "UTO",
                               birth: "12.08.1974", sex: "W", expiry: "15.04.2012", personal: "ZE184226B" });
            assert_eq!(r[0], "P<UTOERIKSSON<<ANNA<MARIA<<<<<<<<<<<<<<<<<<<");
            assert_eq!(r[1], "L898902C36UTO7408122F1204159ZE184226B<<<<<10");
            assert_eq!(verify(&[&r[0], &r[1]]), Some([true; 4]));
        }

        #[test]
        fn icao_td1() {
            let r = td1(&Td1 { kind: "I", state: "UTO", number: "D23145890", birth: "12.08.1974", sex: "W", expiry: "15.04.2012",
                               nationality: "UTO", surname: "Eriksson", given: "Anna Maria", opt1: "", opt2: "" });
            assert_eq!(r, ["I<UTOD231458907<<<<<<<<<<<<<<<", "7408122F1204159UTO<<<<<<<<<<<6", "ERIKSSON<<ANNA<MARIA<<<<<<<<<<"]);
            assert_eq!(verify(&[&r[0], &r[1], &r[2]]), Some([true; 4]));
        }

        #[test]
        fn muster_reisepass_de() {
            let r = td3(&Td3 { kind: "P", state: "D", surname: "Mustermann", given: "Erika", number: "C01X00T47", nationality: "D",
                               birth: "12.08.1964", sex: "W", expiry: "28.02.2027", personal: "" });
            assert_eq!(r[0], "P<D<<MUSTERMANN<<ERIKA<<<<<<<<<<<<<<<<<<<<<<");
            assert_eq!(r[1], "C01X00T478D<<6408125F2702283<<<<<<<<<<<<<<<4");
        }

        #[test]
        fn muster_personalausweis_de() {
            let r = td1(&Td1 { kind: "ID", state: "D", number: "T22000129", birth: "12081964", sex: "", expiry: "311020",
                               nationality: "D", surname: "Mustermann", given: "Erika", opt1: "", opt2: "" });
            assert_eq!(r, ["IDD<<T220001293<<<<<<<<<<<<<<<", "6408125<2010315D<<<<<<<<<<<<<4", "MUSTERMANN<<ERIKA<<<<<<<<<<<<<"]);
        }

        #[test]
        fn td2_pruefziffern() {
            let r = td2(&Td1 { kind: "I", state: "UTO", number: "D23145890", birth: "12.08.1974", sex: "M", expiry: "15.04.2012",
                               nationality: "UTO", surname: "Eriksson", given: "Anna Maria", opt1: "", opt2: "" });
            assert_eq!(r[0], "I<UTOERIKSSON<<ANNA<MARIA<<<<<<<<<<<");
            assert_eq!(r[1], "D231458907UTO7408122M1204159<<<<<<<6");
            assert_eq!(verify(&[&r[0], &r[1]]), Some([true; 4]));
        }

        #[test]
        fn umschrift() {
            assert_eq!(translit("Müller-Lüdenscheidt"), "MUELLER<LUEDENSCHEIDT");
            assert_eq!(translit("Peña Ñuñez"), "PENA<NUNEZ");
            assert_eq!(translit("Strauß"), "STRAUSS");
        }
    }
}

// ---- Vorlagen nach Land ------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DocKind { Passport, IdCard, Residence, Driving }

/// Land aus `data/doc_templates/laender.json`: MRZ-Kode, Staat, weitere Schreibweisen (Kürzel, Namen),
/// Staatsangehörigkeit als Vorgabe und Dokumenttitel je Dokumentart. Farben, Beschriftungen, Feldreihenfolge
/// und MRZ-Format stehen in den Vorlagen (`vorlagen.rs`).
pub struct Land {
    pub code: String,
    /// Deutscher Name (Vorlagennamen, Auswahl).
    pub name: String,
    pub staat: String,
    namen: Vec<String>,
    nat: String,
    /// Titel für Reisepass, Ausweis, Aufenthaltstitel, Führerschein.
    titel: [String; 4],
}

const LAENDER_JSON: &str = include_str!("../data/doc_templates/laender.json");

/// Alle Länder mit eingebauten Vorlagen, in der Reihenfolge der Auswahl „Land/Vorlage“.
pub fn laender() -> &'static [Land] {
    static L: std::sync::OnceLock<Vec<Land>> = std::sync::OnceLock::new();
    L.get_or_init(|| {
        let v: serde_json::Value = serde_json::from_str(LAENDER_JSON).unwrap_or_default();
        let s = |x: &serde_json::Value, k: &str| x.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        v.as_array().map(|a| a.iter().map(|x| Land {
            code: s(x, "code"), name: s(x, "name"), staat: s(x, "staat"),
            namen: x.get("namen").and_then(|n| n.as_array()).map(|n| n.iter().filter_map(|t| t.as_str().map(String::from)).collect()).unwrap_or_default(),
            nat: s(x, "staatsangehörigkeit"),
            titel: ["passport", "id", "residence", "driving"].map(|k| x.get("titel").map(|t| s(t, k)).unwrap_or_default()),
        }).collect()).unwrap_or_default()
    })
}

/// Länder mit eigener Vorlage: (Kode, Staatsbezeichnung) für die Auswahl „Land/Vorlage“.
pub fn template_countries() -> Vec<(&'static str, &'static str)> { laender().iter().map(|c| (c.code.as_str(), c.staat.as_str())).collect() }

/// Land zu einem Kode, Kürzel oder Namen („D“, „DE“, „Deutschland“, „deutsch“); None = ohne eigene Vorlage.
pub fn land(s: &str) -> Option<&'static Land> {
    let t = mrz::translit(s);
    if t.is_empty() { return None; }
    laender().iter().find(|l| l.code == t || l.namen.iter().any(|n| *n == t))
}

/// MRZ-Kode des Landes (leer, wenn unbekannt).
fn code_of(s: &str) -> &'static str { land(s).map(|l| l.code.as_str()).unwrap_or("") }

fn art_index(k: DocKind) -> usize { match k { DocKind::Passport => 0, DocKind::IdCard => 1, DocKind::Residence => 2, DocKind::Driving => 3 } }

/// Dokumenttitel: aus der Länderliste, sonst international.
fn title_of(k: DocKind, l: Option<&Land>) -> String {
    match l.map(|l| l.titel[art_index(k)].as_str()).filter(|t| !t.is_empty()) {
        Some(t) => t.to_string(),
        None => match k {
            DocKind::Passport => "PASSPORT · PASSEPORT", DocKind::IdCard => "IDENTITY CARD · CARTE D'IDENTITÉ",
            DocKind::Residence => "RESIDENCE PERMIT", DocKind::Driving => "DRIVING LICENCE",
        }.to_string(),
    }
}

/// Feldnummern eines Dokuments aus seiner Vorlage („1. Name/Surname“ → Surname = „1“, „4d DLN“ → „4d“).
/// „Date and Place of Birth“ gilt für Geburtstag und Geburtsort; Dokumente ohne Nummern liefern nichts.
pub fn field_numbers(kind: DocKind, v: &Values) -> Vec<(String, String)> {
    let code = code_of(&v.any(&["Issuing State", "Nationality"]));
    let Some(t) = crate::vorlagen::passend(code, kind) else { return vec![] };
    let mut out: Vec<(String, String)> = vec![];
    for k in t.vorn.kaesten.iter().chain(t.hinten.iter().flat_map(|h| h.kaesten.iter())) {
        if !matches!(k.art.as_str(), "feld" | "zeile") { continue; }
        let b = k.beschriftung.trim_start();
        let n: String = b.chars().take_while(|c| c.is_ascii_digit()).collect();
        if n.is_empty() || n.len() > 2 { continue; }
        let rest = &b[n.len()..];
        let buchstabe = rest.chars().next().filter(|c| c.is_ascii_lowercase() && rest.chars().nth(1).is_none_or(|d| d == '.' || d == ' '));
        let nr = format!("{n}{}", buchstabe.map(String::from).unwrap_or_default());
        let rest = &rest[buchstabe.map(|c| c.len_utf8()).unwrap_or(0)..];
        if !(rest.is_empty() || rest.starts_with('.') || rest.starts_with(' ') || rest.starts_with(',')) { continue; }
        let felder: &[&str] = match k.feld.as_str() { "Date and Place of Birth" => &["Date of Birth", "Place of Birth"], "Full Name" => &["Surname", "Given Names"], f => &[f] };
        for f in felder { if !out.iter().any(|(x, _)| x == f) { out.push((f.to_string(), nr.clone())); } }
    }
    out
}


// ---- Eingaben ---------------------------------------------------------------------------------

/// Werte eines Eintrags (Schlüssel wie im Kartentyp).
pub struct Values<'a> { pub get: &'a dyn Fn(&str) -> Option<String> }

impl Values<'_> {
    fn s(&self, k: &str) -> String { (self.get)(k).map(|v| v.trim().to_string()).unwrap_or_default() }
    fn any(&self, ks: &[&str]) -> String { ks.iter().map(|k| self.s(k)).find(|v| !v.is_empty()).unwrap_or_default() }
    /// Name und Vornamen; ältere Einträge haben nur „Full Name“ („Erika Musterfrau“ oder „MUSTERFRAU, ERIKA“).
    fn names(&self) -> (String, String) {
        let (s, g) = (self.s("Surname"), self.s("Given Names"));
        if !s.is_empty() || !g.is_empty() { return (s, g); }
        let full = self.s("Full Name");
        if let Some((a, b)) = full.split_once(',') { return (a.trim().into(), b.trim().into()); }
        match full.rsplit_once(' ') { Some((g, s)) => (s.into(), g.into()), None => (full, String::new()) }
    }
}

/// Art des Dokuments aus Kartentyp und Feld „Document Type“.
pub fn doc_kind(type_id: &str, doc_type: Option<&str>) -> Option<DocKind> {
    match (type_id, doc_type.unwrap_or("")) {
        ("passport", _) => Some(DocKind::Passport),
        ("identity_card", "passport") => Some(DocKind::Passport),
        ("identity_card", "residence_permit") => Some(DocKind::Residence),
        ("identity_card", "driving_licence") => Some(DocKind::Driving),
        ("identity_card", _) => Some(DocKind::IdCard),
        _ => None,
    }
}

/// MRZ eines Dokuments aus seinen Feldern; das Format (TD1/TD2/TD3/keins) kommt aus der passenden Vorlage.
pub fn mrz_lines(kind: DocKind, v: &Values) -> Vec<String> {
    match crate::vorlagen::passend(code_of(&v.any(&["Issuing State", "Nationality"])), kind) {
        Some(t) => mrz_lines_fmt(&t.mrz, kind, v),
        None => mrz_lines_fmt(default_mrz(kind), kind, v),
    }
}

/// MRZ-Format ohne Vorlage: Pass TD3, Ausweis und Aufenthaltstitel TD1, Führerschein keine.
pub fn default_mrz(kind: DocKind) -> &'static str {
    match kind { DocKind::Passport => "TD3", DocKind::IdCard | DocKind::Residence => "TD1", DocKind::Driving => "keins" }
}

/// MRZ in einem bestimmten Format.
pub(crate) fn mrz_lines_fmt(fmt: &str, kind: DocKind, v: &Values) -> Vec<String> {
    let (sn, gn) = v.names();
    let state = v.any(&["Issuing State", "Nationality"]);
    let c = code_of(&state);
    let state_code = if c.is_empty() { mrz::translit(&state) } else { c.to_string() };
    let nat = { let n = v.s("Nationality"); let k = code_of(&n); if !k.is_empty() { k.to_string() } else if n.chars().count() <= 3 { n } else { state_code.clone() } };
    let mtype = v.s("MRZ Type");
    let default = match (kind, state_code.as_str()) { (DocKind::Passport, _) => "P", (DocKind::Residence, _) => "AR", (_, "USA") => "C", (_, "D") => "ID", _ => "I" };
    let kind_s = if mtype.is_empty() { default } else { &mtype };
    let td1 = mrz::Td1 { kind: kind_s, state: &state_code, number: &v.s("Document Number"), birth: &v.s("Date of Birth"), sex: &v.s("Sex"),
        expiry: &v.s("Expiry Date"), nationality: &nat, surname: &sn, given: &gn, opt1: &v.s("Personal Number"), opt2: "" };
    match fmt {
        "TD3" => mrz::td3(&mrz::Td3 { kind: kind_s, state: &state_code, surname: &sn, given: &gn,
            number: &v.s("Document Number"), nationality: &nat, birth: &v.s("Date of Birth"), sex: &v.s("Sex"), expiry: &v.s("Expiry Date"),
            personal: &v.s("Personal Number") }).to_vec(),
        "TD1" => mrz::td1(&td1).to_vec(),
        "TD2" => mrz::td2(&td1).to_vec(),
        _ => vec![],
    }
}

/// Stellen der Prüfziffern (Zeile, Spalte) in einer MRZ: TD3 (2 × 44), TD2 (2 × 36), TD1 (3 × 30).
pub fn mrz_check_positions(lines: &[String]) -> Vec<(usize, usize)> {
    match (lines.len(), lines.first().map(|l| l.chars().count()).unwrap_or(0)) {
        (2, 44) => vec![(1, 9), (1, 19), (1, 27), (1, 42), (1, 43)],
        (2, 36) => vec![(1, 9), (1, 19), (1, 27), (1, 35)],
        (3, 30) => vec![(0, 14), (1, 6), (1, 14), (1, 29)],
        _ => vec![],
    }
}

/// MRZ als Bild für das Bearbeiten: Festbreitenschrift, Prüfziffern grün hervorgehoben.
pub fn mrz_strip_svg(lines: &[String], green: &str, ink: &str) -> String {
    let cols = lines.iter().map(|l| l.chars().count()).max().unwrap_or(30).max(1);
    let cw = 6.0;
    let lh = 11.0;
    let (w, h) = (cols as f64 * cw + 8.0, lines.len() as f64 * lh + 6.0);
    let checks = mrz_check_positions(lines);
    let mut o = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">");
    for (r, l) in lines.iter().enumerate() {
        for (c, ch) in l.chars().enumerate() {
            let x = 4.0 + c as f64 * cw + cw / 2.0;
            let y = 3.0 + (r as f64 + 1.0) * lh - 2.5;
            let hit = checks.contains(&(r, c));
            if hit { let _ = write!(o, "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{cw}\" height=\"{lh}\" rx=\"1.2\" fill=\"{green}\" opacity=\"0.22\"/>", x - cw / 2.0, y - lh + 2.5); }
            let _ = write!(o, "<text x=\"{x:.2}\" y=\"{y:.2}\" font-family=\"DejaVu Sans Mono\" font-size=\"9.6\" text-anchor=\"middle\" font-weight=\"{}\" fill=\"{}\">{}</text>",
                if hit { 700 } else { 400 }, if hit { green } else { ink }, if ch == '<' { "&lt;".to_string() } else { ch.to_string() });
        }
    }
    o.push_str("</svg>");
    o
}

// ---- SVG-Bausteine ----------------------------------------------------------------------------

pub const CARD_W: f64 = 85.6;
pub const CARD_H: f64 = 53.98;

pub(crate) fn esc_attr(s: &str) -> String { esc(s) }
fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
pub(crate) fn hex(c: u32) -> String { format!("#{:06x}", c & 0xFFFFFF) }

pub(crate) struct Doc { pub(crate) w: f64, pub(crate) h: f64, pub(crate) defs: String, pub(crate) body: String, n: u32, pub(crate) pad_x: f64 }

impl Doc {
    pub(crate) fn new(w: f64, h: f64) -> Self { Doc { w, h, defs: String::new(), body: String::new(), n: 0, pad_x: 0.0 } }
    fn id(&mut self) -> String { self.n += 1; format!("d{}", self.n) }
    pub(crate) fn finish(self) -> String {
        let r = 3.18 * self.w / CARD_W;
        // Passdatenseite 125 × 88 mm: seitlich durchsichtiger Rand, damit das Bild Kartenformat behält.
        let (vx, vw) = (-self.pad_x, self.w + 2.0 * self.pad_x);
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{vw:.2}\" height=\"{h}\" viewBox=\"{vx:.2} 0 {vw:.2} {h}\"><defs><clipPath id=\"c\"><rect width=\"{w}\" height=\"{h}\" rx=\"{r:.2}\"/></clipPath>{}</defs><g clip-path=\"url(#c)\">{}</g></svg>",
            self.defs, self.body, w = self.w, h = self.h)
    }
    pub(crate) fn gradient(&mut self, colors: &[u32], angle: f64) -> String {
        let id = self.id();
        let a = angle.to_radians();
        let (x, y) = (a.cos() * 0.5, a.sin() * 0.5);
        let _ = write!(self.defs, "<linearGradient id=\"{id}\" x1=\"{:.3}\" y1=\"{:.3}\" x2=\"{:.3}\" y2=\"{:.3}\">", 0.5 - x, 0.5 - y, 0.5 + x, 0.5 + y);
        let n = colors.len().max(2) - 1;
        for (i, c) in colors.iter().enumerate() { let _ = write!(self.defs, "<stop offset=\"{:.3}\" stop-color=\"{}\"/>", i as f64 / n as f64, hex(*c)); }
        self.defs.push_str("</linearGradient>");
        format!("url(#{id})")
    }
    pub(crate) fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, fill: &str, extra: &str) {
        let _ = write!(self.body, "<rect x=\"{x:.2}\" y=\"{y:.2}\" width=\"{w:.2}\" height=\"{h:.2}\" fill=\"{fill}\" {extra}/>");
    }
    pub(crate) fn text(&mut self, x: f64, y: f64, size: f64, weight: u32, color: &str, s: &str, extra: &str) {
        if s.is_empty() { return; }
        let fam = if extra.contains("font-family") { "" } else { "font-family=\"Manrope\" " };
        let _ = write!(self.body, "<text x=\"{x:.2}\" y=\"{y:.2}\" {fam}font-size=\"{size:.2}\" font-weight=\"{weight}\" fill=\"{color}\" {extra}>{}</text>", esc(s));
    }
    /// Einfarbige Zeile, auf feste Breite gezogen (für MRZ und lange Werte).
    pub(crate) fn mono(&mut self, x: f64, y: f64, size: f64, width: f64, color: &str, s: &str) {
        let _ = write!(self.body, "<text x=\"{x:.2}\" y=\"{y:.2}\" font-family=\"DejaVu Sans Mono\" font-size=\"{size:.2}\" fill=\"{color}\" textLength=\"{width:.2}\" lengthAdjust=\"spacingAndGlyphs\">{}</text>", esc(s));
    }
    /// Feine Linien und Kreise als Hintergrund (eigene Gestaltung, keine Nachbildung echter Sicherheitsmuster).
    pub(crate) fn guilloche(&mut self, ink: u32, cx: f64, cy: f64) {
        let c = hex(ink);
        let _ = write!(self.body, "<g fill=\"none\" stroke=\"{c}\" stroke-width=\"0.09\" opacity=\"0.16\">");
        for i in 1..=18 { let _ = write!(self.body, "<circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{:.2}\"/>", i as f64 * 2.6); }
        for k in 0..22 {
            let y0 = k as f64 * self.h / 21.0;
            let mut d = format!("M0 {y0:.2}");
            let steps = 40;
            for s in 1..=steps {
                let x = s as f64 * self.w / steps as f64;
                let y = y0 + (x / 7.0 + k as f64 * 0.7).sin() * 1.4;
                let _ = write!(d, " L{x:.2} {y:.2}");
            }
            let _ = write!(self.body, "<path d=\"{d}\"/>");
        }
        self.body.push_str("</g>");
    }
    pub(crate) fn photo(&mut self, x: f64, y: f64, w: f64, h: f64, photo: Option<&str>) {
        let id = self.id();
        let _ = write!(self.defs, "<clipPath id=\"{id}\"><rect x=\"{x:.2}\" y=\"{y:.2}\" width=\"{w:.2}\" height=\"{h:.2}\" rx=\"0.6\"/></clipPath>");
        match photo {
            Some(src) => { let _ = write!(self.body, "<image x=\"{x:.2}\" y=\"{y:.2}\" width=\"{w:.2}\" height=\"{h:.2}\" preserveAspectRatio=\"xMidYMid slice\" clip-path=\"url(#{id})\" xlink:href=\"{}\"/>", esc(src)); }
            None => {
                self.rect(x, y, w, h, "#c9d0d8", "rx=\"0.6\"");
                let (cx, r) = (x + w / 2.0, w * 0.2);
                let _ = write!(self.body, "<g clip-path=\"url(#{id})\" fill=\"#98a3b0\"><circle cx=\"{cx:.2}\" cy=\"{:.2}\" r=\"{r:.2}\"/><ellipse cx=\"{cx:.2}\" cy=\"{:.2}\" rx=\"{:.2}\" ry=\"{:.2}\"/></g>",
                    y + h * 0.36, y + h * 1.02, w * 0.46, h * 0.34);
            }
        }
    }
}


// ---- Reisepass ----------------------------------------------------------------------------------

const PASS_W: f64 = 125.0;
const PASS_H: f64 = 88.0;
/// Seitlicher Rand der Passseite im Kartenformat (125 × 88 mm in 139,6 × 88 mm).
const PASS_PAD: f64 = (PASS_H * 1.5858 - PASS_W) / 2.0;


/// Ordner mit Logos und Wappen („wappen <MRZ-Kode>.svg“, lokal, nicht im Repository); setzt jede App beim Start.
pub static LOGO_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Holt ein noch gepacktes Logo in den Logoordner (setzt logolager.rs; der Leser im Browser braucht das nicht).
pub static LOGO_HOLEN: std::sync::OnceLock<fn(&std::path::Path, &str) -> Option<std::path::PathBuf>> = std::sync::OnceLock::new();

/// Selbst importierte Wappen (siehe wappen.rs); sie gehen denen im Logo-Ordner vor.
pub static WAPPEN_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Wappen nur im Speicher (Leser im Browser, dort gibt es keine Dateien): MRZ-Kode → data-URI.
pub static WAPPEN_MEM: std::sync::Mutex<std::collections::BTreeMap<String, String>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// Wappen eines Landes für den Passumschlag und das Wasserzeichen, falls vorhanden.
pub(crate) fn wappen(code: &str) -> Option<String> {
    if let Some(u) = WAPPEN_MEM.lock().unwrap_or_else(|e| e.into_inner()).get(code) { return Some(u.clone()); }
    let name = format!("wappen {code}");
    let in_ordner = |d: Option<&std::path::PathBuf>| d.map(|d| d.join(format!("{name}.svg"))).filter(|p| p.exists());
    let p = in_ordner(WAPPEN_DIR.get()).or_else(|| LOGO_HOLEN.get()?(LOGO_DIR.get()?, &name)).or_else(|| in_ordner(LOGO_DIR.get()))?;
    Some(p.to_string_lossy().into_owned())
}

/// Sprache der Umschlagbeschriftung nach Land (für Staatenbund und Passart).
fn umschlag_sprache(code: &str) -> &'static str {
    match code {
        "D" | "AUT" | "CHE" | "LIE" => "de",
        "ESP" | "ARG" | "BOL" | "CHL" | "COL" | "CRI" | "CUB" | "DOM" | "ECU" | "GTM" | "HND" | "MEX" | "NIC" | "PAN" | "PER" | "PRY" | "SLV" | "URY" | "VEN" => "es",
        "FRA" | "BEL" | "LUX" | "HTI" => "fr",
        "ITA" => "it",
        "PRT" | "BRA" => "pt",
        _ => "en",
    }
}

/// Zeile über dem Staat: Staatenbund in der Sprache des Umschlags (nur, wo sicher bekannt).
fn staatenbund(code: &str) -> &'static str {
    match code {
        "D" | "AUT" => "EUROPÄISCHE UNION",
        "ESP" => "UNIÓN EUROPEA",
        "FRA" | "BEL" | "LUX" => "UNION EUROPÉENNE",
        "ITA" => "UNIONE EUROPEA",
        "PRT" => "UNIÃO EUROPEIA",
        "NLD" => "EUROPESE UNIE",
        "POL" => "UNIA EUROPEJSKA",
        "SWE" => "EUROPEISKA UNIONEN",
        "DNK" => "DEN EUROPÆISKE UNION",
        "FIN" => "EUROOPAN UNIONI",
        "CZE" => "EVROPSKÁ UNIE",
        "SVK" => "EURÓPSKA ÚNIA",
        "HUN" => "EURÓPAI UNIÓ",
        "ROU" => "UNIUNEA EUROPEANĂ",
        "HRV" => "EUROPSKA UNIJA",
        "SVN" => "EVROPSKA UNIJA",
        "EST" => "EUROOPA LIIT",
        "LVA" => "EIROPAS SAVIENĪBA",
        "LTU" => "EUROPOS SĄJUNGA",
        "GRC" | "CYP" => "ΕΥΡΩΠΑΪΚΗ ΕΝΩΣΗ",
        "BGR" => "ЕВРОПЕЙСКИ СЪЮЗ",
        "MLT" => "UNJONI EWROPEA",
        "IRL" => "AN tAONTAS EORPACH",
        "PER" | "BOL" | "COL" | "ECU" => "COMUNIDAD ANDINA",
        "ARG" | "PRY" | "URY" | "VEN" => "MERCOSUR",
        "BRA" => "MERCOSUL",
        "GTM" | "HND" | "NIC" | "SLV" => "CENTROAMÉRICA",
        "HTI" => "COMMUNAUTÉ CARIBÉENNE",
        _ => "",
    }
}

/// Passart auf dem Umschlag: Dienst- und Diplomatenpass statt des Vorlagentitels.
pub(crate) fn pass_titel(code: &str, doktyp: &str, vorgabe: &str) -> String { pass_titel_in(umschlag_sprache(code), doktyp, vorgabe) }

/// Übersetzungszeile des Titels („PASSPORT“, „PASSEPORT“ …) passend zur Passart; Sprache am Wort erkannt.
pub(crate) fn pass_titel_uebersetzt(doktyp: &str, vorgabe: &str) -> String {
    let sprache = match vorgabe.trim() { "PASSPORT" => "en", "PASSEPORT" => "fr", "PASAPORTE" => "es", "PASSAPORTO" => "it", "PASSAPORTE" => "pt", "REISEPASS" => "de", _ => return vorgabe.to_string() };
    pass_titel_in(sprache, doktyp, vorgabe)
}

fn pass_titel_in(sprache: &str, doktyp: &str, vorgabe: &str) -> String {
    let t = match (doktyp, sprache) {
        ("service_passport", "de") => "DIENSTPASS",
        ("diplomatic_passport", "de") => "DIPLOMATENPASS",
        ("temporary_passport", "de") => "VORLÄUFIGER REISEPASS",
        ("child_passport", "de") => "KINDERREISEPASS",
        ("service_passport", "es") => "PASAPORTE ESPECIAL",
        ("diplomatic_passport", "es") => "PASAPORTE DIPLOMÁTICO",
        ("service_passport", "fr") => "PASSEPORT DE SERVICE",
        ("diplomatic_passport", "fr") => "PASSEPORT DIPLOMATIQUE",
        ("service_passport", "it") => "PASSAPORTO DI SERVIZIO",
        ("diplomatic_passport", "it") => "PASSAPORTO DIPLOMATICO",
        ("service_passport", "pt") => "PASSAPORTE OFICIAL",
        ("diplomatic_passport", "pt") => "PASSAPORTE DIPLOMÁTICO",
        ("service_passport", _) => "SERVICE PASSPORT",
        ("diplomatic_passport", _) => "DIPLOMATIC PASSPORT",
        _ => return vorgabe.to_string(),
    };
    t.to_string()
}

/// Passumschlag (diskrete Kachel), hochkant wie ein echter Pass (88 × 125 mm) mittig in der Kachel, aufgebaut
/// wie die Vorbilder: Staatenbund, Staat (lang: zwei Zeilen), Wappen als Goldstrichzeichnung, Passart groß
/// mit den Übersetzungen klein darunter, Biometrie-Zeichen. Ohne Wappendatei ein schlichter Doppelkreis.
pub(crate) fn cover_page(d: &mut Doc, cover: u32, cover_ink: u32, code: &str, state: &str, titel: &[String]) {
    let (w, h) = (d.w, d.h);
    let s = h / PASS_H;
    let cw = h * 88.0 / 125.0;
    let x0 = (w - cw) / 2.0;
    let bg = d.gradient(&[cover, darker(cover, 0.75)], 120.0);
    let _ = write!(d.body, "<rect x=\"{x0:.2}\" y=\"0\" width=\"{cw:.2}\" height=\"{h:.2}\" rx=\"{:.2}\" fill=\"{bg}\"/>", 2.5 * s);
    let ink = hex(cover_ink);
    let mitte = w / 2.0;
    // Schriftgröße so, dass die Zeile in den Umschlag passt (Großbuchstaben, fett ≈ 0,68 em je Zeichen)
    let zeile = |d: &mut Doc, y: f64, t: &str, max: f64, gew: u32| {
        if t.is_empty() { return; }
        let n = t.chars().count().max(1) as f64;
        let fs = (cw * 0.84 / (n * 0.68)).min(max * s);
        d.text(mitte, y * s, fs, gew, &ink, t, &format!("text-anchor=\"middle\" letter-spacing=\"{:.2}\"", fs * 0.08));
    };
    zeile(d, 9.5, staatenbund(code), 2.6, 500);
    // Langer Staatsname auf zwei Zeilen, an der Leerstelle nahe der Mitte getrennt (BUNDESREPUBLIK / DEUTSCHLAND)
    let n = state.chars().count();
    let teilung = (n > 18).then(|| state.match_indices(' ').map(|(i, _)| i).min_by_key(|i| (*i as i64 - state.len() as i64 / 2).abs())).flatten();
    match teilung {
        Some(i) => { zeile(d, 15.0, &state[..i], 3.2, 700); zeile(d, 19.5, state[i..].trim(), 3.2, 700); }
        None => zeile(d, 17.0, state, 3.6, 700),
    }
    // Wappen bzw. Ersatz
    let (ey, eh) = (25.0 * s, 31.0 * s);
    match wappen(code) {
        Some(src) => {
            let f = einfarbig(d, cover_ink);
            let ew = cw * 0.6;
            let _ = write!(d.body, "<image x=\"{:.2}\" y=\"{ey:.2}\" width=\"{ew:.2}\" height=\"{eh:.2}\" preserveAspectRatio=\"xMidYMid meet\" filter=\"url(#{f})\" xlink:href=\"{}\"/>", mitte - ew / 2.0, esc(&src));
        }
        None => {
            let _ = write!(d.body, "<circle cx=\"{mitte:.1}\" cy=\"{:.1}\" r=\"{:.2}\" fill=\"none\" stroke=\"{ink}\" stroke-width=\"{:.2}\"/><circle cx=\"{mitte:.1}\" cy=\"{:.1}\" r=\"{:.2}\" fill=\"none\" stroke=\"{ink}\" stroke-width=\"{:.2}\"/>",
                ey + eh / 2.0, 13.0 * s, 0.8 * s, ey + eh / 2.0, 10.5 * s, 0.35 * s);
        }
    }
    // Passart groß, Übersetzungen klein darunter
    let mut y = 66.0;
    for (i, t) in titel.iter().filter(|t| !t.trim().is_empty()).take(3).enumerate() {
        if i == 0 { zeile(d, y, t.trim(), 4.4, 700); y += 4.2; } else { zeile(d, y, t.trim(), 2.4, 500); y += 3.0; }
    }
    // Biometrie-Zeichen (Chip im Pass)
    let _ = write!(d.body, "<g fill=\"none\" stroke=\"{ink}\" stroke-width=\"0.6\" transform=\"translate({mitte:.1} {:.1}) scale({:.3})\"><rect x=\"-4\" y=\"0\" width=\"8\" height=\"5\" rx=\"0.4\"/><circle cx=\"0\" cy=\"2.5\" r=\"1.6\"/><line x1=\"-4\" y1=\"2.5\" x2=\"-1.6\" y2=\"2.5\"/><line x1=\"1.6\" y1=\"2.5\" x2=\"4\" y2=\"2.5\"/></g>", 78.5 * s, s);
}

pub(crate) fn darker(c: u32, f: f64) -> u32 {
    let ch = |s: u32| (((c >> s) & 0xFF) as f64 * f).round() as u32;
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

// ---- Vorlagen (JSON) -------------------------------------------------------------------------------

/// Datenseite bzw. Karte nach der passenden Vorlage (Land + Dokumentart; Länder ohne eigene Vorlage
/// nutzen die allgemeine im internationalen Format).
fn document(kind: DocKind, v: &Values, photo: Option<&str>, back: bool, masked: bool) -> String {
    let code = code_of(&v.any(&["Issuing State", "Nationality"]));
    match crate::vorlagen::passend(code, kind) {
        Some(t) => template_svg(&t, v, photo, crate::vorlagen::Optionen { hinten: back, diskret: masked, ..Default::default() }),
        None => Doc::new(CARD_W, CARD_H).finish(),
    }
}

/// Vorlage mit den Werten eines Eintrags zeichnen.
pub(crate) fn template_svg(t: &crate::vorlagen::Vorlage, v: &Values, photo: Option<&str>, o: crate::vorlagen::Optionen) -> String {
    let get = |k: &str| field_value(t.art, v, k);
    let w = crate::vorlagen::Werte { get: &get, mrz: mrz_lines_fmt(&t.mrz, t.art, v), photo };
    crate::vorlagen::render(t, &w, o)
}

/// Wert eines Vorlagenfelds: Feldschlüssel des Kartentyps oder Sonderfeld (State, Title, Code, Badge, Sex normiert,
/// Nationality mit Vorgabe des Landes, „Date and Place of Birth“).
pub(crate) fn field_value(kind: DocKind, v: &Values, key: &str) -> String {
    let c = land(&v.any(&["Issuing State", "Nationality"]));
    match key {
        "Surname" => v.names().0,
        "Given Names" => v.names().1,
        // Name in einer Zeile („ERIKA MUSTERFRAU“), z. B. auf Führerscheinen in Lateinamerika
        "Full Name" => { let (s, g) = v.names(); format!("{g} {s}").trim().to_string() }
        "State" => c.map(|c| c.staat.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| v.s("Issuing State").to_uppercase()),
        "Title" => title_of(kind, c),
        "Code" => c.map(|c| c.code.clone()).unwrap_or_else(|| v.s("Issuing State").to_uppercase()),
        "Badge" => c.map(|c| c.code.clone()).unwrap_or_else(|| mrz::translit(&v.s("Issuing State"))),
        "Sex" => match v.s("Sex").to_uppercase().as_str() { "W" | "F" => "F", "M" => "M", "X" | "D" => "X", _ => "" }.to_string(),
        "Nationality" => {
            let n = v.s("Nationality");
            if !n.is_empty() { n.to_uppercase() } else { c.map(|c| if c.nat.is_empty() { c.code.clone() } else { c.nat.clone() }).unwrap_or_default() }
        }
        "Date and Place of Birth" => format!("{} {}", v.s("Date of Birth"), v.s("Place of Birth").to_uppercase()).trim().to_string(),
        "Photo" | "MRZ" | "Signature" | "Text" => String::new(),
        k => v.s(k),
    }
}

/// Musterdaten (ERIKA MUSTERFRAU, erfundene Nummern) passend zum Land einer Vorlage.
fn sample(land: &str, k: &str) -> Option<String> {
    let peru = land == "PER";
    // Bundesstaat bzw. Provinz für die Führerscheine je Land
    if k == "Issuing Region" {
        return Some(match land {
            "USA" => "California", "CAN" => "Ontario", "AUS" => "New South Wales", "MEX" => "Ciudad de México", "BRA" => "SP", "ARG" => "Buenos Aires",
            "PER" => "Lima", "CHL" => "Santiago", "COL" => "Bogotá D.C.", "CHE" => "ZH", _ => return None,
        }.to_string());
    }
    Some(match k {
        "Issuing State" => land, "Document Number" => "C4J9TK2R7", "Surname" => "Musterfrau", "Given Names" => "Erika",
        "Date of Birth" => "12.08.1984", "Sex" => "W", "Place of Birth" => if peru { "Lima" } else { "Berlin" },
        "Nationality" => match land { "D" => "DEUTSCH", "PER" => "PERUANA", _ => "" },
        "Issue Date" => "21.07.2017", "Expiry Date" => "20.07.2027", "Issuing Authority" => if peru { "Lima" } else { "Stadt Musterhausen" },
        "CAN" => "123456", "Address" => "Musterstraße 12, 10115 Musterstadt", "Height" => "168 cm", "Eye Color" => "grün",
        "License Classes" => "AM, B, BE", _ => return None,
    }.to_string())
}

/// Vorlage mit Musterdaten (Übersicht „Vorlagen“ und Designgenerator).
pub(crate) fn sample_svg(t: &crate::vorlagen::Vorlage, o: crate::vorlagen::Optionen) -> String {
    let land = match t.land.as_str() { "EU" => "D".to_string(), "*" | "" => "UTO".to_string(), l => l.to_string() };
    let get = move |k: &str| sample(&land, k);
    template_svg(t, &Values { get: &get }, None, o)
}

// ---- QR-Code ------------------------------------------------------------------------------------

/// QR-Code als SVG-Pfad in einem Quadrat (x, y, Kante), mit weißem Rand.
fn qr(d: &mut Doc, x: f64, y: f64, size: f64, data: &str) -> bool {
    let Ok(code) = qrcode::QrCode::with_error_correction_level(data.as_bytes(), qrcode::EcLevel::M) else { return false };
    let n = code.width();
    let colors = code.to_colors();
    // Ruhezone 4 Module rundum (ISO/IEC 18004); früher 2, das lasen manche Kassenscanner nicht.
    let quiet = 4.0;
    let m = size / (n as f64 + 2.0 * quiet);
    d.rect(x, y, size, size, "#ffffff", "rx=\"1\"");
    let mut p = String::new();
    for (i, c) in colors.iter().enumerate() {
        if *c == qrcode::Color::Dark {
            let (cx, cy) = (x + (quiet + (i % n) as f64) * m, y + (quiet + (i / n) as f64) * m);
            let _ = write!(p, "M{cx:.3} {cy:.3}h{m:.3}v{m:.3}h-{m:.3}z");
        }
    }
    let _ = write!(d.body, "<path d=\"{p}\" fill=\"#111111\" shape-rendering=\"crispEdges\"/>");
    true
}

fn wifi_escape(s: &str) -> String {
    s.chars().flat_map(|c| if matches!(c, '\\' | ';' | ',' | ':' | '"') { vec!['\\', c] } else { vec![c] }).collect()
}

/// Felder, die nur Firmennetze (WPA2-/WPA3-Enterprise, 802.1X) brauchen.
pub const WIFI_EAP_FIELDS: [&str; 4] = ["Identity", "EAP Method", "Phase 2", "Anonymous Identity"];

/// Firmennetz (802.1X mit Benutzeranmeldung)? Werte des Felds „WiFi Security“.
pub fn wifi_enterprise(security: &str) -> bool { matches!(security, "wpa2-enterprise" | "wpa3-enterprise") }

/// Anzeige der Sicherheitsart (ohne „none“, das übersetzt der Aufrufer).
pub fn wifi_security_label(security: &str) -> String {
    match security { "wpa2-enterprise" => "WPA2-Enterprise".into(), "wpa3-enterprise" => "WPA3-Enterprise".into(), s => s.to_uppercase() }
}

/// Anzeige des Verfahrens der inneren Authentifizierung (Phase 2; ohne „none“, das übersetzt der Aufrufer).
pub fn wifi_phase2_label(v: &str) -> String { if v == "mschapv2" { "MSCHAPv2".into() } else { v.to_uppercase() } }

/// Inhalt des WLAN-QR-Codes (Format, das Android und iOS beim Scannen erkennen).
/// Für Firmennetze gibt es keinen genormten Inhalt (`T:WPA2-EAP` lesen iPhones nicht): Aufrufer prüfen vorher
/// [`wifi_enterprise`] und zeigen dann keinen QR-Code.
pub fn wifi_qr(ssid: &str, password: &str, security: &str, hidden: bool) -> String {
    let t = match security { "none" => "nopass", "wep" => "WEP", _ => "WPA" };
    let mut s = format!("WIFI:T:{t};S:{};", wifi_escape(ssid));
    if t != "nopass" { let _ = write!(s, "P:{};", wifi_escape(password)); }
    if hidden { s.push_str("H:true;"); }
    s.push(';');
    s
}

// ---- Sonderkarten ---------------------------------------------------------------------------------

/// Farben einer Sonderkarte: Grund (Verlauf) und Schrift.
pub struct Look { pub base: Vec<u32>, pub text: u32, pub logo: Option<String> }

fn header(d: &mut Doc, look: &Look, title: &str, ink: &str) {
    if let Some(src) = &look.logo {
        let _ = write!(d.body, "<image x=\"5\" y=\"4\" width=\"22\" height=\"8\" preserveAspectRatio=\"xMinYMid meet\" xlink:href=\"{}\"/>", esc(src));
        d.text(CARD_W - 5.0, 9.0, 3.2, 700, ink, title, "text-anchor=\"end\"");
    } else {
        d.text(5.0, 9.5, 4.2, 800, ink, title, "");
    }
}

fn base(d: &mut Doc, look: &Look) {
    let cols: Vec<u32> = look.base.iter().map(|c| c & 0xFFFFFF).collect();
    let fill = if cols.len() > 1 { d.gradient(&cols, 135.0) } else { hex(*cols.first().unwrap_or(&0x37474f)) };
    d.rect(0.0, 0.0, CARD_W, CARD_H, &fill, "");
}

/// WLAN-Karte: links Netzname, Kennwort, Sicherheit; rechts der QR-Code zum Verbinden.
/// Firmennetze: rechts statt des QR-Codes der Benutzername (Identität), unten zusätzlich das EAP-Verfahren.
fn wifi(v: &Values, look: &Look, labels: &dyn Fn(&str) -> String, masked: bool, back: bool) -> String {
    let mut d = Doc::new(CARD_W, CARD_H);
    base(&mut d, look);
    let ink = hex(look.text);
    if back {
        d.text(5.0, 10.0, 2.4, 700, &ink, &labels("Notes"), "opacity=\"0.8\"");
        for (i, l) in v.s("Notes").lines().take(9).enumerate() { d.text(5.0, 15.0 + i as f64 * 4.0, 2.4, 500, &ink, l, ""); }
        return d.finish();
    }
    // Wellen-Zeichen
    let _ = write!(d.body, "<g fill=\"none\" stroke=\"{ink}\" stroke-width=\"0.9\" stroke-linecap=\"round\" opacity=\"0.85\" transform=\"translate(9 11)\"><path d=\"M-3.6 -1.2a5.2 5.2 0 0 1 7.2 0\"/><path d=\"M-2.2 0.4a3 3 0 0 1 4.4 0\"/><circle cx=\"0\" cy=\"2\" r=\"0.5\" fill=\"{ink}\"/></g>");
    let ssid = v.s("SSID");
    let title = if look.logo.is_some() { String::new() } else { labels("type_wifi") };
    d.text(15.0, 12.0, 2.6, 700, &ink, &title, "opacity=\"0.85\"");
    if let Some(src) = &look.logo { let _ = write!(d.body, "<image x=\"15\" y=\"6\" width=\"22\" height=\"8\" preserveAspectRatio=\"xMinYMid meet\" xlink:href=\"{}\"/>", esc(src)); }
    d.text(5.0, 22.0, 1.6, 500, &ink, &labels("SSID"), "opacity=\"0.75\"");
    d.text(5.0, 26.5, if ssid.chars().count() > 16 { 3.0 } else { 3.8 }, 800, &ink, &ssid, "");
    let pw = v.s("Password");
    d.text(5.0, 33.0, 1.6, 500, &ink, &labels("Password"), "opacity=\"0.75\"");
    let shown = if masked { "••••••••".to_string() } else { pw.clone() };
    d.text(5.0, 37.0, if shown.chars().count() > 20 { 2.3 } else { 3.0 }, 700, &ink, &shown, "font-family=\"DejaVu Sans Mono\"");
    let sec = v.s("WiFi Security");
    let firma = wifi_enterprise(&sec);
    let mut sec_l = if sec.is_empty() || sec == "none" { String::new() } else { wifi_security_label(&sec) };
    if firma {
        let eap = v.s("EAP Method").to_uppercase();
        let p2 = v.s("Phase 2");
        let p2 = if p2.is_empty() || p2 == "none" { String::new() } else { wifi_phase2_label(&p2) };
        for t in [eap, p2].into_iter().filter(|t| !t.is_empty()) { sec_l = format!("{sec_l} · {t}"); }
    }
    d.text(5.0, 47.0, 2.0, 600, &ink, &sec_l, "opacity=\"0.8\"");
    if firma {
        // Kein QR-Code: WIFI:T:WPA2-EAP ist nicht genormt. Rechts der Benutzername, so breit wie der Platz erlaubt.
        let id = v.s("Identity");
        if !id.is_empty() {
            let x = CARD_W - 36.0;
            d.text(x, 33.0, 1.6, 500, &ink, &labels("Identity"), "opacity=\"0.75\"");
            let size = (32.0 / (id.chars().count() as f64 * 0.62)).clamp(1.8, 3.0);
            d.text(x, 37.0, size, 700, &ink, &id, "");
        }
    } else if !masked && !ssid.is_empty() {
        let data = wifi_qr(&ssid, &pw, if sec.is_empty() { "wpa2" } else { &sec }, v.s("Hidden Network") == "true");
        qr(&mut d, CARD_W - 33.0, 14.0, 29.0, &data);
    } else if !ssid.is_empty() {
        d.rect(CARD_W - 33.0, 14.0, 29.0, 29.0, "#ffffff", "opacity=\"0.18\" rx=\"1\"");
        d.text(CARD_W - 18.5, 30.0, 2.4, 700, &ink, "QR", "text-anchor=\"middle\" opacity=\"0.7\"");
    }
    d.finish()
}

/// Allzweckkarte: alle Felder mit „Auf Karte“ untereinander (ab 5 Feldern zweispaltig); optional Strichcode oder QR-Code unten.
fn general(title: &str, rows: &[(String, String)], code: Option<&(String, String)>, look: &Look, back: bool, cols: u8) -> String {
    let mut d = Doc::new(CARD_W, CARD_H);
    base(&mut d, look);
    let ink = hex(look.text);
    // Strichcode (Code 128, EAN-13) als Streifen unten auf der Vorderseite, QR-Code unten rechts in der Ecke.
    let code = code.filter(|(_, v)| !v.trim().is_empty());
    let fmt = code.map(|(f, _)| if f.is_empty() { "qr" } else { f.as_str() }).unwrap_or("none");
    let strip = if !back && crate::strichcode::FORMATE_1D.contains(&fmt) { code.and_then(|(_, v)| crate::strichcode::svg(5.0, CARD_H - 15.0, CARD_W - 10.0, 12.0, fmt, v)) } else { None };
    let qr_data = if fmt == "qr" { code.map(|(_, v)| v.as_str()) } else { None };
    let bottom = if strip.is_some() { 16.0 } else { 4.0 };
    let front_max = if strip.is_some() { 4 } else { 8 };
    let (shown, rest): (Vec<_>, Vec<_>) = rows.iter().enumerate().partition(|(i, _)| *i < front_max);
    let list: Vec<&(String, String)> = if back { rest.into_iter().map(|(_, r)| r).collect() } else { shown.into_iter().map(|(_, r)| r).collect() };
    if !back { header(&mut d, look, title, &ink); }
    let has_qr = !back && qr_data.is_some_and(|q| !q.is_empty());
    let avail_w = if has_qr { CARD_W - 36.0 } else { CARD_W - 10.0 };
    let two = !has_qr && match cols { 1 => false, 2 => list.len() > 1, _ => list.len() > 4 };
    let per_col = if two { list.len().div_ceil(2) } else { list.len() };
    let top = if back { 8.0 } else { 17.0 };
    let step = ((CARD_H - top - bottom) / per_col.max(1) as f64).min(8.0);
    let vs = (step * 0.42).clamp(2.0, 3.2);
    for (i, (l, v)) in list.iter().enumerate() {
        let (col, row) = (i / per_col.max(1), i % per_col.max(1));
        let x = 5.0 + col as f64 * (avail_w / 2.0);
        let y = top + row as f64 * step;
        d.text(x, y, vs * 0.55, 500, &ink, l, "opacity=\"0.75\"");
        d.text(x, y + vs * 1.05, vs, 700, &ink, v, "");
    }
    if let Some(q) = qr_data.filter(|_| has_qr) { qr(&mut d, CARD_W - 29.0, CARD_H - 29.0, 25.0, q); }
    if let Some(g) = strip { d.body.push_str(&g); }
    d.finish()
}

/// Bezahldienste: Anbieter, Farbe und Schrift.
pub const PAYMENT_PROVIDERS: &[(&str, &str, u32, u32)] = &[
    ("yape", "Yape", 0x742284, 0xffffff), ("plin", "Plin", 0x00a0b0, 0xffffff), ("bim", "BIM", 0xe30613, 0xffffff), ("tunki", "Tunki", 0x6c2bd9, 0xffffff),
    ("paypal", "PayPal", 0x003087, 0xffffff), ("wero", "Wero", 0x1c1c2b, 0xffe14d), ("revolut", "Revolut", 0x191c1f, 0xffffff), ("wise", "Wise", 0x9fe870, 0x163300),
    ("bizum", "Bizum", 0x05c3dd, 0x0a2540), ("mbway", "MB WAY", 0xd4002a, 0xffffff), ("twint", "TWINT", 0x111111, 0xffffff), ("swish", "Swish", 0xf6f6f6, 0x1f1f1f),
    ("vipps", "Vipps MobilePay", 0xff5b24, 0xffffff), ("pix", "Pix", 0x32bcad, 0xffffff), ("mercadopago", "Mercado Pago", 0x00b1ea, 0xffffff),
    ("nequi", "Nequi", 0x210049, 0xffffff), ("daviplata", "DaviPlata", 0xe1251b, 0xffffff), ("codi", "CoDi / DiMo", 0x13322b, 0xffffff),
    ("zelle", "Zelle", 0x6d1ed4, 0xffffff), ("venmo", "Venmo", 0x008cff, 0xffffff), ("cashapp", "Cash App", 0x00d632, 0x111111),
    ("upi", "UPI", 0x097939, 0xffffff), ("alipay", "Alipay", 0x1677ff, 0xffffff), ("wechatpay", "WeChat Pay", 0x07c160, 0xffffff),
];

/// Dienste, deren Logo ein einfarbig wirkender Schriftzug ist (ohne eigene Hintergrundfläche).
const SCHRIFTZUG: &[&str] = &["paypal", "wise", "revolut", "venmo", "wero", "bizum", "zelle", "mbway", "nequi", "alipay", "wechatpay", "upi", "vipps", "pix", "codi", "zelle"];

/// Dienste, deren Logo nur ein Zeichen ist: der Name steht daneben.
const NUR_ZEICHEN: &[&str] = &["cashapp", "mercadopago", "bim", "daviplata", "yape"];

pub fn provider(id: &str) -> Option<&'static (&'static str, &'static str, u32, u32)> { PAYMENT_PROVIDERS.iter().find(|p| p.0 == id) }

/// Logo eines Bezahldienstes aus dem Logoordner (`f` liefert zu einem Namen ohne „.svg“ die Quelle).
/// Beim eigenen Anbieter wird nach dessen Namen gesucht („Klarna“ → „klarna“).
pub fn payment_logo(karte: bool, get: &dyn Fn(&str) -> Option<String>, f: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let mut id = get("Provider").unwrap_or_default();
    if provider(&id).is_none() { id = get("Provider Name")?.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("-"); }
    if id.is_empty() { return None; }
    // „<Dienst> karte“ ist die Fassung für den dunklen Kartengrund, die einfache die für helle Listen.
    let k = format!("{id} karte");
    if karte { f(&k).or_else(|| f(&id)) } else { f(&id).or_else(|| f(&k)) }
}

/// Kräftigere, hellere Fassung einer Farbe: erst satter, was darüber hinausgeht, Richtung Weiß.
fn kraeftiger(c: u32, f: f64) -> u32 {
    let c = c & 0xFFFFFF;
    let max = [16, 8, 0].iter().map(|s| (c >> s) & 0xff).max().unwrap_or(0).max(1) as f64;
    if max < 72.0 { return lighter(c, (f - 1.0) * 0.3); }
    let k = f.min(255.0 / max);
    lighter(darker(c, k), (f / k - 1.0) * 0.6)
}

use crate::card::kontrast;

/// Farbe so weit abdunkeln (helle Schrift) oder aufhellen (dunkle Schrift), bis die Schrift darauf gut lesbar ist.
fn lesbar(mut c: u32, ink: u32, ziel: f64) -> u32 {
    for _ in 0..24 { if kontrast(c, ink) >= ziel { break; } c = if lum(ink) > 0.5 { darker(c, 0.95) } else { lighter(c, 0.06) }; }
    c
}

/// Hintergrund der Bezahldienst-Karte: Verlauf in der Farbe des Anbieters, Lichtschein oben rechts, zwei Wellen.
fn payment_grund(d: &mut Doc, farben: &[u32], ink: u32) {
    let c = farben.first().copied().unwrap_or(0x37474f) & 0xFFFFFF;
    let verlauf: Vec<u32> = if farben.len() > 1 { farben.iter().map(|c| c & 0xFFFFFF).collect() } else { vec![darker(c, if lum(c) > 0.6 { 0.88 } else { 0.68 }), c, kraeftiger(c, 1.35)] };
    // Die Wellen hellen noch einmal auf, deshalb etwas mehr als die 3 : 1 für große Schrift
    let verlauf: Vec<u32> = verlauf.into_iter().map(|c| lesbar(c, ink, 3.8)).collect();
    let schein = lesbar(kraeftiger(*verlauf.last().unwrap_or(&c), 1.3), ink, 2.8);
    let g = d.gradient(&verlauf, 45.0);
    d.rect(0.0, 0.0, CARD_W, CARD_H, &g, "");
    let (r, w) = (d.id(), d.id());
    let (s, i) = (hex(schein), hex(ink));
    let _ = write!(d.defs, "<radialGradient id=\"{r}\" gradientUnits=\"userSpaceOnUse\" cx=\"74\" cy=\"4\" r=\"52\"><stop offset=\"0\" stop-color=\"{s}\" stop-opacity=\"0.75\"/><stop offset=\"1\" stop-color=\"{s}\" stop-opacity=\"0\"/></radialGradient><linearGradient id=\"{w}\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop offset=\"0\" stop-color=\"{i}\" stop-opacity=\"0.16\"/><stop offset=\"1\" stop-color=\"{i}\" stop-opacity=\"0.02\"/></linearGradient>");
    d.rect(0.0, 0.0, CARD_W, CARD_H, &format!("url(#{r})"), "");
    let _ = write!(d.body, "<path d=\"M0 41C18 31 34 50 54 38S78 20 85.6 24V54H0Z\" fill=\"url(#{w})\"/><path d=\"M0 47C22 38 36 54 58 44S80 30 85.6 33V54H0Z\" fill=\"url(#{w})\"/>");
}

/// Bezahldienst: Logo oder Name des Anbieters groß, darunter Kennung (Handy, E-Mail, Pix-Schlüssel …) und Inhaber;
/// Empfangs-QR rechts. `anbieterlogo` kommt aus `payment_logo`, ein eigenes Logo des Eintrags (`look.logo`) geht vor.
fn payment(v: &Values, labels: &dyn Fn(&str) -> String, look: &Look, anbieterlogo: Option<&str>, masked: bool, back: bool) -> String {
    let mut d = Doc::new(CARD_W, CARD_H);
    let pid = v.s("Provider");
    let p = provider(&pid);
    let (farben, text) = match p { Some(p) if look.base.is_empty() => (vec![p.2], p.3), _ => (look.base.clone(), look.text) };
    payment_grund(&mut d, &farben, text);
    let ink = hex(text);
    if back {
        d.text(5.0, 10.0, 2.4, 700, &ink, &labels("Notes"), "opacity=\"0.8\"");
        for (i, l) in v.s("Notes").lines().take(9).enumerate() { d.text(5.0, 15.0 + i as f64 * 4.0, 2.4, 500, &ink, l, ""); }
        return d.finish();
    }
    let name = p.map(|p| p.1.to_string()).unwrap_or_else(|| { let n = v.s("Provider Name"); if n.is_empty() { pid.clone() } else { n } });
    // Reine Schriftzüge werden in der Schriftfarbe gezeichnet, Zeichen mit eigener Fläche bleiben bunt.
    match look.logo.as_deref().map(|l| (l, false)).or(anbieterlogo.map(|l| (l, SCHRIFTZUG.contains(&pid.as_str())))) {
        Some((src, faerben)) => {
            let filter = if faerben { format!(" filter=\"url(#{})\"", einfarbig(&mut d, text)) } else { String::new() };
            let _ = write!(d.body, "<image x=\"5\" y=\"5\" width=\"34\" height=\"8.6\" preserveAspectRatio=\"xMinYMid meet\"{filter} xlink:href=\"{}\"/>", esc(src));
            if look.logo.is_none() && NUR_ZEICHEN.contains(&pid.as_str()) { d.text(15.4, 11.2, 5.0, 800, &ink, &name, ""); }
        }
        None => {
            let n = name.chars().count() as f64;
            d.text(5.0, 12.2, (52.0 / (n * 0.6).max(1.0)).min(6.6), 800, &ink, &name, "");
        }
    }
    d.text(CARD_W - 5.0, 9.4, 2.1, 600, &ink, &labels("type_payment_service"), "text-anchor=\"end\" opacity=\"0.75\"");
    let qr_data = v.s("Receive QR");
    let has_qr = !masked && !qr_data.is_empty();
    let breite = if has_qr { CARD_W - 40.0 } else { CARD_W - 10.0 };
    let mut y = 22.5;
    for (i, k) in ["Phone", "Email", "Pix Key", "UserName", "Linked Account"].into_iter().filter(|k| !v.s(k).is_empty()).take(3).enumerate() {
        let val = v.s(k);
        let val = if masked && k != "Linked Account" { mask_tail(&val) } else { val };
        // Die wichtigste Kennung groß, lange Adressen so klein, dass sie neben den QR-Code passen
        let size = (breite / (val.chars().count() as f64 * 0.58).max(1.0)).min(if i == 0 { 4.1 } else { 2.8 });
        d.text(5.0, y, 1.7, 600, &ink, &labels(k), "opacity=\"0.72\"");
        d.text(5.0, y + if i == 0 { 4.9 } else { 3.5 }, size, 700, &ink, &val, "");
        y += if i == 0 { 9.3 } else { 7.2 };
    }
    d.text(5.0, CARD_H - 4.6, 2.7, 700, &ink, &v.s("Account Holder").to_uppercase(), "letter-spacing=\"0.25\"");
    if has_qr { qr(&mut d, CARD_W - 32.0, 15.5, 27.0, &qr_data); }
    d.finish()
}

fn mask_tail(s: &str) -> String {
    let n = s.chars().count();
    if n <= 4 { return "••••".into(); }
    let keep: String = s.chars().skip(n - 3).collect();
    format!("•••• {keep}")
}

// ---- Vielfliegerkonto -------------------------------------------------------------------------------

/// Was die Vielfliegerkarte über Programm und Stufe weiß (aus `vielflieger.rs`, aufbereitet in main.rs).
#[derive(Clone, Default)]
pub struct Flyer {
    /// 0 Statuskarte in Stufenfarbe, 1 Programmfarbe mit Stufenband, 2 Bordkarten-Stil, 3 wie die echte Karte
    pub design: u8,
    /// Kennung aus vielflieger.json (z. B. „flying-blue“); entscheidet, welche echte Karte nachgebildet wird.
    pub programm_id: String,
    pub programm: String,
    pub stufe: String,
    pub stufenfarbe: u32,
    pub markenfarbe: u32,
    pub allianz: String,
    pub allianzstufe: String,
    /// Programmlogo (Datei oder data:-URI); wird einfarbig gezeichnet.
    pub logo: Option<String>,
    pub airlines: Vec<String>,
    /// `logo` ist das Zeichen der Airline, weil das Programm kein eigenes hat: Der Programmname steht darunter.
    pub logo_airline: bool,
    pub vorteile: Vec<String>,
    pub waehrung: String,
    pub stand: String,
    /// Service-Telefon und Webseite aus den Programmdaten (wenn der Eintrag selbst keine hat).
    pub service: String,
    pub website: String,
}

pub(crate) fn lum(c: u32) -> f64 { (0.2126 * ((c >> 16) & 0xff) as f64 + 0.7152 * ((c >> 8) & 0xff) as f64 + 0.0722 * (c & 0xff) as f64) / 255.0 }

pub(crate) fn lighter(c: u32, f: f64) -> u32 {
    let ch = |s: u32| { let v = ((c >> s) & 0xFF) as f64; (v + (255.0 - v) * f).round() as u32 };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

/// Metallischer Verlauf aus einer Stufenfarbe.
fn metall(d: &mut Doc, c: u32) -> String {
    let c = c & 0xFFFFFF;
    let dunkel = if lum(c) < 0.12 { lighter(c, 0.18) } else { darker(c, 0.68) };
    d.gradient(&[lighter(c, 0.12), dunkel, c, darker(c, 0.8), lighter(c, 0.08)], 125.0)
}

/// Filter, der ein Logo einfarbig (Farbe `c`) macht; liefert die Filter-ID.
pub(crate) fn einfarbig(d: &mut Doc, c: u32) -> String {
    let id = d.id();
    let (r, g, b) = (((c >> 16) & 0xff) as f64 / 255.0, ((c >> 8) & 0xff) as f64 / 255.0, (c & 0xff) as f64 / 255.0);
    let _ = write!(d.defs, "<filter id=\"{id}\" color-interpolation-filters=\"sRGB\"><feColorMatrix type=\"matrix\" values=\"0 0 0 0 {r:.3} 0 0 0 0 {g:.3} 0 0 0 0 {b:.3} 0 0 0 1 0\"/></filter>");
    id
}

fn flyer_logo(d: &mut Doc, f: &Flyer, x: f64, y: f64, w: f64, h: f64, farbe: u32, ink: &str) {
    match &f.logo {
        Some(src) => {
            let id = einfarbig(d, farbe);
            let _ = write!(d.body, "<image x=\"{x:.2}\" y=\"{y:.2}\" width=\"{w:.2}\" height=\"{h:.2}\" preserveAspectRatio=\"xMinYMid meet\" filter=\"url(#{id})\" xlink:href=\"{}\"/>", esc(src));
            if f.logo_airline { d.text(x, y + h + 3.3, 2.5, 700, ink, &kurz(&f.programm, 42), "opacity=\"0.9\""); }
        }
        None => {
            let size = if f.programm.chars().count() > 16 { h * 0.55 } else { h * 0.72 };
            d.text(x, y + h * 0.78, size, 800, ink, &f.programm, "");
        }
    }
}

/// Nummer gut lesbar gruppieren (12 Ziffern → 4-4-4, 10 → 4-3-3, 15 → 3-3-3-3-3), sonst wie eingegeben.
fn nummer_gruppiert(s: &str) -> String {
    let t = s.trim();
    if t.contains(' ') || !t.chars().all(|c| c.is_ascii_alphanumeric()) { return t.to_string(); }
    let n = t.chars().count();
    let teile: &[usize] = match n { 9 => &[3, 3, 3], 10 => &[4, 3, 3], 11 => &[4, 4, 3], 12 => &[4, 4, 4], 13 => &[4, 4, 5], 15 => &[3, 3, 3, 3, 3], 16 => &[4, 4, 4, 4], _ => return t.to_string() };
    let mut out = String::new();
    let mut it = t.chars();
    for (i, k) in teile.iter().enumerate() { if i > 0 { out.push(' '); } out.extend(it.by_ref().take(*k)); }
    out
}

fn kurz(s: &str, n: usize) -> String {
    if s.chars().count() <= n { return s.to_string(); }
    let mut k: String = s.chars().take(n - 1).collect();
    while k.ends_with(' ') || k.ends_with(',') { k.pop(); }
    k.push('…');
    k
}

/// Strichcode oder QR-Code in ein Feld; `false`, wenn nichts gezeichnet werden konnte.
fn flyer_code(d: &mut Doc, v: &Values, x: f64, y: f64, w: f64, h: f64, quer: bool) -> bool {
    let wert = v.s("Barcode Value");
    if wert.trim().is_empty() { return false; }
    let fmt = v.s("Barcode Format");
    let fmt = if fmt.is_empty() || fmt == "none" { "code128".to_string() } else { fmt };
    if matches!(fmt.as_str(), "qr" | "aztec" | "datamatrix" | "pdf417") {
        let s = w.min(h);
        return qr(d, x + (w - s) / 2.0, y + (h - s) / 2.0, s, &wert);
    }
    if quer {
        // senkrecht im Abschnitt der Bordkarte: um die Mitte drehen
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        if let Some(g) = crate::strichcode::svg(cx - h / 2.0, cy - w / 2.0, h, w, &fmt, &wert) {
            let _ = write!(d.body, "<g transform=\"rotate(90 {cx:.2} {cy:.2})\">{g}</g>");
            return true;
        }
        return false;
    }
    match crate::strichcode::svg(x, y, w, h, &fmt, &wert) { Some(g) => { d.body.push_str(&g); true } None => false }
}

/// „31.07.2027“ → „07/2027“ (bzw. „07/27“ mit `kurz_jahr`); anderes bleibt, wie es ist.
fn monat_jahr(datum: &str, kurz_jahr: bool) -> String {
    let t: Vec<&str> = datum.trim().split('.').collect();
    match t.as_slice() {
        [_, m, j] if j.len() == 4 => format!("{:0>2}/{}", m, if kurz_jahr { &j[2..] } else { j }),
        _ => datum.trim().to_string(),
    }
}

/// Flying Blue wie die echte Karte: Stufenfarbe, großer Schriftzug „flying blue“ als Umriss, Stufe in der Mitte,
/// unten Name, Nummer (4-3-3) und Ablauf MM/JJJJ; Rückseite: QR-Code auf weißem Feld.
fn flyer_flying_blue(d: &mut Doc, v: &Values, f: &Flyer, masked: bool, back: bool) {
    let (w, h) = (CARD_W, CARD_H);
    let c = f.stufenfarbe & 0xFFFFFF;
    d.rect(0.0, 0.0, w, h, &hex(c), "");
    let ink = if lum(c) > 0.72 { "#1b1b1b" } else { "#ffffff" };
    if back {
        let s = 37.0;
        let (x, y) = ((w - s) / 2.0, 5.0);
        d.rect(x, y, s, s, "#ffffff", "");
        if !masked { flyer_code(d, v, x + 3.6, y + 3.6, s - 7.2, s - 7.2, false); }
        let klein = flyer_kleingedruckt(v, f);
        if !klein.is_empty() { d.text(w / 2.0, h - 6.0, 1.5, 500, ink, &kurz(&klein, 90), "text-anchor=\"middle\" opacity=\"0.85\""); }
        return;
    }
    // Umrissschrift im Hintergrund (an den Rändern angeschnitten wie auf der Karte)
    let umriss = format!("stroke=\"{ink}\" stroke-opacity=\"0.42\" stroke-width=\"0.28\" font-family=\"Manrope\" letter-spacing=\"-0.6\"");
    d.text(-5.6, 25.6, 35.0, 500, "none", "flying", &umriss);
    d.text(-3.4, 61.0, 35.0, 500, "none", "blue", &umriss);
    match &f.logo {
        Some(_) => flyer_logo(d, f, 2.6, 2.6, 26.0, 6.0, if ink == "#ffffff" { 0xFFFFFF } else { 0x1B1B1B }, ink),
        None => d.text(2.6, 7.4, 5.3, 600, ink, "flyingblue", "font-family=\"Manrope\" letter-spacing=\"-0.15\""),
    }
    let stufe = f.stufe.to_uppercase();
    let size = if stufe.chars().count() > 9 { 6.8 } else { 9.6 };
    d.text(w / 2.0, 29.4, size, 400, ink, &stufe, "text-anchor=\"middle\" font-family=\"Manrope\" letter-spacing=\"0.7\"");
    let name = v.s("Cardholder").to_uppercase().replace(' ', "  ");
    d.text(6.2, 45.4, 3.5, 400, ink, &kurz(&name, 30), "font-family=\"Manrope\" letter-spacing=\"0.2\" opacity=\"0.92\"");
    let nummer = nummer_gruppiert(&v.s("Member Number"));
    let nummer = if masked { mask_tail(&nummer) } else { nummer };
    d.text(6.2, 49.6, 4.1, 300, ink, &nummer, "font-family=\"Manrope\" letter-spacing=\"0.15\" opacity=\"0.92\"");
    let bis = monat_jahr(&v.s("Valid Until"), false);
    if !bis.is_empty() { d.text(51.6, 49.6, 4.1, 300, ink, &bis, "font-family=\"Manrope\" letter-spacing=\"0.15\" opacity=\"0.92\""); }
}

/// Grundfarbe und Lichtschein der LATAM-Pass-Karten je Stufe.
fn latam_farben(stufe: &str) -> (u32, u32, u32, Option<u32>) {
    // (Grund, Licht, zweites Licht, Farbpunkt unter dem oneworld-Zeichen)
    match stufe.to_lowercase().as_str() {
        "gold" => (0x2A0D1C, 0xF0A858, 0xB03A6A, Some(0xD8345F)),
        "platinum" => (0x55606A, 0xC8D2D8, 0x7E8C96, Some(0x1F7FD0)),
        "black" => (0x2B2727, 0xD8B49A, 0x6A5550, Some(0x1FA34A)),
        "black signature" => (0x0B0B14, 0x5A3A8C, 0x1E6A7A, Some(0x1FA34A)),
        _ => (0x14105A, 0x3A55FF, 0xB0309A, None),
    }
}

/// LATAM Pass wie die echte Karte: dunkle Fläche mit Lichtschein und feinen schrägen Rillen, Logo oben links,
/// Stufe oben rechts, oneworld-Zeichen mit Farbpunkt, Name und Nummer geprägt; Rückseite wie die übrigen Designs.
fn flyer_latam(d: &mut Doc, v: &Values, f: &Flyer, masked: bool) {
    let (w, h) = (CARD_W, CARD_H);
    let (grund, licht, licht2, punkt) = latam_farben(&f.stufe);
    d.rect(0.0, 0.0, w, h, &hex(grund), "");
    let (g1, g2, rillen) = (d.id(), d.id(), d.id());
    let _ = write!(d.defs, "<radialGradient id=\"{g1}\" cx=\"0.62\" cy=\"0.55\" r=\"0.55\"><stop offset=\"0\" stop-color=\"{}\" stop-opacity=\"0.85\"/><stop offset=\"1\" stop-color=\"{}\" stop-opacity=\"0\"/></radialGradient>", hex(licht), hex(licht));
    let _ = write!(d.defs, "<radialGradient id=\"{g2}\" cx=\"0.25\" cy=\"0.85\" r=\"0.5\"><stop offset=\"0\" stop-color=\"{}\" stop-opacity=\"0.55\"/><stop offset=\"1\" stop-color=\"{}\" stop-opacity=\"0\"/></radialGradient>", hex(licht2), hex(licht2));
    let _ = write!(d.defs, "<pattern id=\"{rillen}\" width=\"1.7\" height=\"1.7\" patternUnits=\"userSpaceOnUse\" patternTransform=\"rotate(-17)\"><rect width=\"1.7\" height=\"0.62\" fill=\"#000000\" fill-opacity=\"0.5\"/><rect y=\"0.62\" width=\"1.7\" height=\"0.16\" fill=\"#ffffff\" fill-opacity=\"0.16\"/></pattern>");
    let _ = write!(d.body, "<rect width=\"{w}\" height=\"{h}\" fill=\"url(#{g2})\"/><rect width=\"{w}\" height=\"{h}\" fill=\"url(#{g1})\"/><rect width=\"{w}\" height=\"{h}\" fill=\"url(#{rillen})\"/>");
    match &f.logo {
        Some(_) => flyer_logo(d, f, 4.4, 4.0, 30.0, 8.6, 0xFFFFFF, "#ffffff"),
        None => d.text(4.4, 10.0, 5.6, 800, "#ffffff", "LATAM", "letter-spacing=\"0.3\""),
    }
    // Stufe oben rechts, „Black Signature“ zweizeilig
    let teile: Vec<&str> = f.stufe.split_whitespace().collect();
    if !f.stufe.is_empty() && !f.stufe.eq_ignore_ascii_case("latam") && !f.stufe.eq_ignore_ascii_case("latam pass") {
        if teile.len() == 2 && f.stufe.chars().count() > 10 {
            d.text(w - 4.4, 6.6, 3.5, 400, "#ffffff", teile[0], "text-anchor=\"end\" font-family=\"Manrope\"");
            d.text(w - 4.4, 10.4, 3.5, 400, "#ffffff", teile[1], "text-anchor=\"end\" font-family=\"Manrope\"");
        } else {
            d.text(w - 4.4, 7.0, 3.5, 400, "#ffffff", &f.stufe, "text-anchor=\"end\" font-family=\"Manrope\"");
        }
    }
    // oneworld-Zeichen mit Farbpunkt der Stufe
    let (cx, cy) = (w - 8.4, h - 11.4);
    let ow = d.id();
    let _ = write!(d.defs, "<radialGradient id=\"{ow}\" cx=\"0.4\" cy=\"0.3\" r=\"0.75\"><stop offset=\"0\" stop-color=\"#6a6fd8\"/><stop offset=\"1\" stop-color=\"#23246e\"/></radialGradient>");
    let _ = write!(d.body, "<circle cx=\"{cx:.2}\" cy=\"{cy:.2}\" r=\"3.4\" fill=\"url(#{ow})\" stroke=\"#ffffff\" stroke-opacity=\"0.5\" stroke-width=\"0.15\"/>");
    d.text(cx, cy + 0.5, 1.25, 700, "#ffffff", "oneworld", "text-anchor=\"middle\"");
    if let Some(p) = punkt { let _ = write!(d.body, "<ellipse cx=\"{cx:.2}\" cy=\"{:.2}\" rx=\"3.0\" ry=\"1.0\" fill=\"{}\" stroke=\"#ffffff\" stroke-opacity=\"0.4\" stroke-width=\"0.12\"/>", cy + 5.2, hex(p)); }
    // Geprägt: Schatten unten rechts, Fläche hell-gold
    let praegen = |d: &mut Doc, x: f64, y: f64, size: f64, s: &str| {
        d.text(x + 0.16, y + 0.18, size, 400, "#000000", s, "font-family=\"Kredit\" opacity=\"0.65\" letter-spacing=\"0.35\"");
        d.text(x, y, size, 400, "#e9dcb8", s, "font-family=\"Kredit\" letter-spacing=\"0.35\"");
    };
    let name = v.s("Cardholder").to_uppercase();
    praegen(d, 4.4, h - 8.6, 3.2, &kurz(&name, 22));
    let nummer = v.s("Member Number").trim().to_string();
    let nummer = if masked { mask_tail(&nummer) } else { nummer };
    praegen(d, 4.4, h - 4.0, 3.2, &nummer);
    let bis = monat_jahr(&v.s("Valid Until"), true);
    if !bis.is_empty() { praegen(d, 41.6, h - 4.0, 3.2, &bis); }
}

/// Kleingedrucktes der Vielfliegerkarte: Service-Telefon und Webseite (ohne „https://“).
fn flyer_kleingedruckt(v: &Values, f: &Flyer) -> String {
    let tel = v.s("Service Phone");
    let tel = if tel.trim().is_empty() { f.service.clone() } else { tel };
    let url = v.s("URL");
    let url = if url.trim().is_empty() { f.website.clone() } else { url };
    let url = url.trim().trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/').to_string();
    [(!tel.trim().is_empty()).then(|| format!("Service {}", tel.trim())), (!url.is_empty()).then_some(url)].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

fn flyer(v: &Values, f: &Flyer, labels: &dyn Fn(&str) -> String, masked: bool, back: bool) -> String {
    let mut d = Doc::new(CARD_W, CARD_H);
    // Design „wie die echte Karte“ (nur für nachgebildete Programme, sonst Statuskarte)
    if f.design == 3 && f.programm_id == "flying-blue" { flyer_flying_blue(&mut d, v, f, masked, back); return d.finish(); }
    if f.design == 3 && f.programm_id == "latam-pass" && !back { flyer_latam(&mut d, v, f, masked); return d.finish(); }
    let (w, h) = (CARD_W, CARD_H);
    let stufe_c = f.stufenfarbe & 0xFFFFFF;
    let marke = f.markenfarbe & 0xFFFFFF;
    // Hintergrund und Schriftfarbe je Design
    let (bg, ink_c) = match f.design {
        1 => (hex(marke), if lum(marke) > 0.6 { 0x1B1B1B } else { 0xFFFFFF }),
        2 => ("#f7f7f4".to_string(), 0x1B1B1B),
        _ => (metall(&mut d, stufe_c), if lum(stufe_c) > 0.7 { 0x1B1B1B } else { 0xFFFFFF }),
    };
    d.rect(0.0, 0.0, w, h, &bg, "");
    let ink = hex(ink_c);
    let nummer = nummer_gruppiert(&v.s("Member Number"));
    let nummer_zeige = if masked { mask_tail(&nummer) } else { nummer.clone() };
    let name = v.s("Cardholder").to_uppercase();
    let bis = v.s("Valid Until");
    let stufe = f.stufe.to_uppercase();
    let allianz = (!f.allianz.is_empty()).then(|| (f.allianz.clone(), f.allianzstufe.clone()));

    if back {
        let mut oben = 4.0;
        if !masked {
            let panel_h = 21.0;
            d.rect(4.0, 3.6, w - 8.0, panel_h, "#ffffff", "rx=\"1.6\"");
            let gezeichnet = flyer_code(&mut d, v, 7.0, 5.0, w - 14.0, panel_h - 6.2, false);
            if gezeichnet {
                let fmt = v.s("Barcode Format");
                if matches!(fmt.as_str(), "qr" | "aztec" | "datamatrix" | "pdf417") { d.text(w / 2.0, 3.6 + panel_h - 1.4, 2.0, 600, "#111111", &nummer, "text-anchor=\"middle\" font-family=\"DejaVu Sans Mono\""); }
            } else {
                d.text(w / 2.0, 3.6 + panel_h / 2.0 + 1.6, 4.4, 700, "#111111", &nummer, "text-anchor=\"middle\" font-family=\"DejaVu Sans Mono\"");
            }
            oben = 3.6 + panel_h + 4.2;
        }
        let meilen = v.s("Miles Balance");
        let einheit = if f.waehrung.is_empty() { labels("ffMiles") } else { f.waehrung.clone() };
        if !meilen.is_empty() {
            let datum = v.s("Balance Date");
            d.text(4.4, oben, 1.6, 600, &ink, &format!("{} {}", kurz(&einheit.to_uppercase(), 18), labels("ffBalance")), "opacity=\"0.8\"");
            if !datum.is_empty() { d.text(4.4, oben + 2.2, 1.5, 500, &ink, &datum, "opacity=\"0.7\""); }
            d.text(4.4, oben + 7.0, 4.2, 800, &ink, &if masked { "••••".to_string() } else { meilen }, "");
        }
        let vx = if v.s("Miles Balance").is_empty() { 4.4 } else { 34.0 };
        let max = if masked { 8 } else { 4 };
        for (i, b) in f.vorteile.iter().take(max).enumerate() {
            let y = oben + i as f64 * 3.3;
            if y > h - 6.0 { break; }
            d.text(vx, y, 2.05, 600, &ink, &format!("• {}", kurz(b, if vx > 10.0 { 44 } else { 70 })), "");
        }
        let klein = flyer_kleingedruckt(v, f);
        let fuss = [ (!klein.is_empty()).then_some(klein), (!f.stufe.is_empty()).then(|| labels("ffBenefitsAsOf").replace("{tier}", &f.stufe).replace("{date}", &f.stand)) ]
            .into_iter().flatten().collect::<Vec<_>>().join(" · ");
        d.text(4.4, h - 2.8, 1.6, 500, &ink, &kurz(&fuss, 92), "opacity=\"0.8\"");
        return d.finish();
    }

    match f.design {
        // B: Programmfarbe, rechts Band in Stufenfarbe mit senkrechtem Stufennamen
        1 => {
            let band = 12.4;
            let g = metall(&mut d, stufe_c);
            d.rect(w - band, 0.0, band, h, &g, "");
            let band_ink = if lum(stufe_c) > 0.7 { "#1b1b1b" } else { "#ffffff" };
            let size = if stufe.chars().count() > 12 { 2.6 } else { 3.8 };
            d.text(w - band / 2.0, h / 2.0, size, 800, band_ink, &stufe, &format!("text-anchor=\"middle\" dominant-baseline=\"central\" letter-spacing=\"0.7\" transform=\"rotate(-90 {:.2} {:.2})\"", w - band / 2.0, h / 2.0));
            flyer_logo(&mut d, f, 4.8, 3.8, 36.0, 6.4, ink_c, &ink);
            if let Some((a, s)) = &allianz {
                d.text(w - band - 3.4, 6.6, 1.8, 600, &ink, a, "text-anchor=\"end\" opacity=\"0.85\"");
                d.text(w - band - 3.4, 9.4, 2.3, 800, &ink, s, "text-anchor=\"end\"");
            }
            d.text(4.8, 22.6, 1.6, 600, &ink, &labels("ffMemberNo"), "opacity=\"0.7\" letter-spacing=\"0.2\"");
            d.text(4.8, 28.4, if nummer_zeige.chars().count() > 16 { 3.8 } else { 4.6 }, 700, &ink, &nummer_zeige, "font-family=\"DejaVu Sans Mono\" letter-spacing=\"0.3\"");
            d.text(4.8, 35.4, 2.8, 700, &ink, &kurz(&name, 30), "letter-spacing=\"0.25\"");
            let mut x = 4.8;
            for a in f.airlines.iter().take(3) {
                let id = einfarbig(&mut d, ink_c);
                let _ = write!(d.body, "<image x=\"{x:.2}\" y=\"{:.2}\" width=\"14\" height=\"3\" preserveAspectRatio=\"xMinYMid meet\" filter=\"url(#{id})\" opacity=\"0.85\" xlink:href=\"{}\"/>", h - 7.6, esc(a));
                x += 16.0;
            }
            if !bis.is_empty() {
                d.text(w - band - 3.4, h - 7.4, 1.5, 600, &ink, &labels("ffCardUntil"), "text-anchor=\"end\" opacity=\"0.8\"");
                d.text(w - band - 3.4, h - 4.2, 2.6, 800, &ink, &bis, "text-anchor=\"end\"");
            }
        }
        // C: Bordkarte, Kopfleiste in Stufenfarbe, Code im abgetrennten Abschnitt
        2 => {
            let kopf = 9.2;
            let g = metall(&mut d, stufe_c);
            d.rect(0.0, 0.0, w, kopf, &g, "");
            let kopf_ink = if lum(stufe_c) > 0.7 { "#1b1b1b" } else { "#ffffff" };
            d.text(4.4, 6.2, 3.2, 800, kopf_ink, &stufe, "letter-spacing=\"0.6\"");
            if let Some((a, s)) = &allianz { d.text(w - 4.4, 5.9, 2.1, 700, kopf_ink, &format!("{a} {s}"), "text-anchor=\"end\""); }
            let marke_dunkel = if lum(marke) > 0.5 { 0x1B1B1B } else { marke };
            flyer_logo(&mut d, f, 4.4, 11.6, 34.0, 5.6, marke_dunkel, &hex(marke_dunkel));
            let stub = 24.4;
            d.text(4.4, 23.6, 1.6, 600, "#666666", &labels("ffMemberNo"), "letter-spacing=\"0.2\"");
            d.text(4.4, 28.6, if nummer_zeige.chars().count() > 16 { 3.3 } else { 4.0 }, 700, &ink, &nummer_zeige, "font-family=\"DejaVu Sans Mono\" letter-spacing=\"0.25\"");
            d.text(4.4, 35.4, 2.6, 700, &ink, &kurz(&name, 26), "letter-spacing=\"0.2\"");
            let mut unten = vec![];
            if !bis.is_empty() { unten.push(format!("{} {bis}", labels("ffCardUntil"))); }
            let meilen = v.s("Miles Balance");
            if !meilen.is_empty() && !masked { unten.push(format!("{} {meilen}", if f.waehrung.is_empty() { labels("ffMiles") } else { kurz(&f.waehrung, 14) })); }
            d.text(4.4, h - 3.6, 1.9, 700, &ink, &unten.join(" · "), "");
            let _ = write!(d.body, "<line x1=\"{x:.2}\" y1=\"{:.2}\" x2=\"{x:.2}\" y2=\"{:.2}\" stroke=\"#c8c8c2\" stroke-width=\"0.4\" stroke-dasharray=\"1.2 0.9\"/>", kopf + 2.4, h - 2.4, x = w - stub);
            let gezeichnet = !masked && flyer_code(&mut d, v, w - stub + 2.2, kopf + 3.0, stub - 4.4, h - kopf - 5.6, true);
            if !gezeichnet {
                let (cx, cy) = (w - stub / 2.0, (kopf + h) / 2.0);
                d.text(cx, cy, 3.0, 800, &hex(marke_dunkel), &kurz(&f.programm.to_uppercase(), 18), &format!("text-anchor=\"middle\" dominant-baseline=\"central\" letter-spacing=\"0.5\" opacity=\"0.5\" transform=\"rotate(90 {cx:.2} {cy:.2})\""));
            }
        }
        // A: ganze Karte in Stufenfarbe
        _ => {
            // Lange Stufennamen kleiner; das Logo bekommt den Platz, der links davon bleibt.
            let zeichen = stufe.chars().count();
            let size = match zeichen { 0..=9 => 5.0, 10..=13 => 3.8, _ => 3.0 };
            let frei = w - 9.6 - zeichen as f64 * (size * 0.68 + 0.6) - 3.0;
            flyer_logo(&mut d, f, 4.8, 3.8, frei.clamp(18.0, 40.0), 6.4, ink_c, &ink);
            d.text(w - 4.8, 9.2, size, 800, &ink, &stufe, "text-anchor=\"end\" letter-spacing=\"0.6\"");
            if let Some((a, s)) = &allianz {
                d.text(w - 4.8, 13.0, 1.8, 600, &ink, a, "text-anchor=\"end\" opacity=\"0.85\"");
                d.text(w - 4.8, 15.8, 2.3, 800, &ink, s, "text-anchor=\"end\"");
            }
            d.text(4.8, 30.0, if nummer_zeige.chars().count() > 16 { 4.4 } else { 5.2 }, 700, &ink, &nummer_zeige, "font-family=\"DejaVu Sans Mono\" letter-spacing=\"0.35\"");
            d.text(4.8, h - 5.0, 2.9, 700, &ink, &kurz(&name, 28), "letter-spacing=\"0.3\"");
            if !bis.is_empty() {
                d.text(w - 4.8, h - 8.2, 1.5, 600, &ink, &labels("ffCardUntil"), "text-anchor=\"end\" opacity=\"0.85\"");
                d.text(w - 4.8, h - 5.0, 2.9, 800, &ink, &bis, "text-anchor=\"end\"");
            }
        }
    }
    d.finish()
}

// ---- Einstieg ---------------------------------------------------------------------------------------

/// Was für eine Sonderkarte ein Kartentyp zeichnet.
pub enum Special<'a> {
    Doc { kind: DocKind, photo: Option<&'a str> },
    Wifi { look: Look },
    General { title: String, rows: Vec<(String, String)>, code: Option<(String, String)>, look: Look, cols: u8 },
    /// `logo`: Logo des Anbieters aus `payment_logo`
    Payment { look: Look, logo: Option<String> },
    Flyer { flyer: Flyer },
    /// Kunden- und Mitgliedskarte mit QR- oder Strichcode (codekarte.rs)
    Code { daten: crate::codekarte::Daten },
}

pub fn is_special(type_id: &str) -> bool {
    matches!(type_id, "passport" | "identity_card" | "wifi" | "general_card" | "payment_service" | "frequent_flyer") || crate::codekarte::ist_codekarte(type_id)
}

/// SVG einer Sonderkarte; `masked` = diskrete Kachel (Pass zeigt den Umschlag, Werte als Punkte, QR aus).
pub fn special_svg(s: &Special, v: &Values, labels: &dyn Fn(&str) -> String, back: bool, masked: bool) -> String {
    match s {
        Special::Doc { kind, photo } => document(*kind, v, *photo, back, masked),
        Special::Wifi { look } => wifi(v, look, labels, masked, back),
        Special::General { title, rows, code, look, cols } => {
            let rows: Vec<(String, String)> = if masked { rows.iter().map(|(l, v)| (l.clone(), if v.is_empty() { String::new() } else { "••••••".into() })).collect() } else { rows.clone() };
            general(title, &rows, if masked { None } else { code.as_ref() }, look, back, *cols)
        }
        Special::Payment { look, logo } => payment(v, labels, look, logo.as_deref(), masked, back),
        Special::Flyer { flyer: f } => flyer(v, f, labels, masked, back),
        Special::Code { daten } => crate::codekarte::svg(daten, back, masked),
    }
}

/// Seitenverhältnis wie eine Karte; die Passseite (125 mm breit) wird beim Zeichnen nur skaliert.
pub fn svg_size(type_doc_passport: bool) -> (f64, f64) { if type_doc_passport { (PASS_W + 2.0 * PASS_PAD, PASS_H) } else { (CARD_W, CARD_H) } }

#[cfg(test)]
mod tests {
    use super::*;

    /// Bezahldienste: Logo des Anbieters in der Schriftfarbe, ohne Logo der Name; ein eigenes Logo geht vor.
    /// Mit CARDFOLD_KARTENBILDER=<Ordner> werden die Karten dort als SVG abgelegt (mit CARDFOLD_LOGOORDNER samt echten Logos).
    #[test]
    fn bezahldienst_mit_logo() {
        let karte = |werte: &[(&str, &str)], eigen: Option<&str>, da: &dyn Fn(&str) -> Option<String>, back: bool| {
            let get = |k: &str| werte.iter().find(|(n, _)| *n == k).map(|(_, w)| w.to_string());
            let look = Look { base: vec![], text: 0xffffff, logo: eigen.map(String::from) };
            let s = special_svg(&Special::Payment { look, logo: payment_logo(true, &get, da) }, &Values { get: &get }, &|k| k.to_string(), back, false);
            resvg::usvg::roxmltree::Document::parse(&s).expect("gültiges SVG");
            s
        };
        let da = |n: &str| ["paypal", "venmo karte", "klarna"].contains(&n).then(|| format!("{n}.svg"));
        let pp = [("Provider", "paypal"), ("Email", "erika@example.org"), ("Linked Account", "Girokonto"), ("Account Holder", "Erika Musterfrau")];
        let s = karte(&pp, None, &da, false);
        assert!(s.contains("href=\"paypal.svg\"") && s.contains("feColorMatrix") && !s.contains(">PayPal<"));
        assert!(s.contains("erika@example.org") && s.contains("ERIKA MUSTERFRAU"));
        assert!(karte(&[("Provider", "venmo")], None, &da, false).contains("venmo karte.svg"));
        let s = karte(&[("Provider", "other"), ("Provider Name", "Klarna")], None, &da, false);
        assert!(s.contains("href=\"klarna.svg\"") && !s.contains("feColorMatrix"), "fremde Logos bleiben bunt");
        let s = karte(&pp, Some("eigen.png"), &da, false);
        assert!(s.contains("eigen.png") && !s.contains("paypal.svg"));
        assert!(karte(&[("Provider", "yape")], None, &da, false).contains(">Yape<"));
        assert!(!karte(&[("Provider", "other")], None, &da, false).contains("<image"));
        assert!(!karte(&pp, None, &da, true).contains("<image"), "Rückseite: nur Notizen");
        if let (Ok(ziel), logos) = (std::env::var("CARDFOLD_KARTENBILDER"), std::env::var("CARDFOLD_LOGOORDNER").unwrap_or_default()) {
            let echt = |n: &str| { let p = format!("{logos}/{n}.svg"); std::path::Path::new(&p).exists().then_some(p) };
            for (id, ..) in PAYMENT_PROVIDERS {
                let mut w = vec![("Provider", *id), ("Phone", "987 654 321"), ("Email", "erika.musterfrau@example.org"), ("Linked Account", "Girokonto"), ("Account Holder", "Erika Musterfrau")];
                if *id == "yape" || *id == "wero" { w.push(("Receive QR", "https://example.org/zahlung/123456")); }
                if *id == "paypal" { w.remove(1); }
                std::fs::write(format!("{ziel}/{id}.svg"), karte(&w, None, &echt, false)).unwrap();
            }
        }
    }

    /// Blaues Visa-Logo nur, wo es sich abhebt: auf dunklen und blauen Karten weiß, auf hellen blau; eine festgelegte Farbe bleibt.
    #[test]
    fn visa_auf_dunklem_grund() {
        use crate::{card, design::CardDesign};
        let bild = |farbe: u32, ton: Option<u32>, netz: &str| {
            let mut d = CardDesign::fallback();
            d.base.colors = vec![farbe];
            d.network_tint = ton;
            let f = card::Face { network: Some(netz.into()), ..Default::default() };
            let s = card::design_to_svg(&d, &f, false, None, &card::Logos { network: Some("netz.svg".into()), ..Default::default() }, None);
            let i = s.find("netz.svg").expect("Netzlogo fehlt");
            s[i..].split("/>").next().unwrap().contains("filter=")
        };
        assert!(bild(0xFF2A2A2C, None, "visa") && bild(0xFF0A3A8C, None, "visa_debit") && bild(0xFFC00000, None, "Visa"));
        assert!(!bild(0xFFF2F2F2, None, "visa") && !bild(0xFFFFD200, None, "visa"));
        assert!(!bild(0xFF2A2A2C, None, "mastercard"));
        assert!(bild(0xFFF2F2F2, Some(0xFF111111), "visa"));
    }

    #[test]
    fn wlan_qr_inhalt() {
        assert_eq!(wifi_qr("Muster;Netz", "ab:c", "wpa2", false), "WIFI:T:WPA;S:Muster\\;Netz;P:ab\\:c;;");
        assert_eq!(wifi_qr("Gast", "", "none", true), "WIFI:T:nopass;S:Gast;H:true;;");
        assert!(wifi_enterprise("wpa2-enterprise") && wifi_enterprise("wpa3-enterprise") && !wifi_enterprise("wpa2"));
        assert_eq!(wifi_security_label("wpa3-enterprise"), "WPA3-Enterprise");
        assert_eq!(wifi_security_label("wpa2"), "WPA2");
        assert_eq!(wifi_phase2_label("mschapv2"), "MSCHAPv2");
    }

    /// Firmennetz-Karte: kein QR-Code (auch nicht im Klartext-Modus), Benutzername und EAP-Verfahren sichtbar.
    #[test]
    fn wlan_karte_firmennetz() {
        let werte = |k: &str| Some(match k {
            "SSID" => "Beispiel-Enterprise", "WiFi Security" => "wpa2-enterprise", "EAP Method" => "peap", "Phase 2" => "mschapv2",
            "Identity" => "erika.muster@example.org", "Password" => "Test-Kennwort 1", _ => return None,
        }.to_string());
        let v = Values { get: &werte };
        let lab = |k: &str| k.to_string();
        let look = Look { base: vec![0xFF0F5E63], text: 0xFFFFFFFF, logo: None };
        let svg = special_svg(&Special::Wifi { look }, &v, &lab, false, false);
        assert!(!svg.contains("crispEdges"), "Firmennetz darf keinen QR-Code bekommen");
        assert!(svg.contains("erika.muster@example.org") && svg.contains("WPA2-Enterprise · PEAP · MSCHAPv2"));
        // Privates Netz: QR-Code bleibt
        let privat = |k: &str| if k == "WiFi Security" { Some("wpa2".to_string()) } else { werte(k) };
        let look = Look { base: vec![0xFF0F5E63], text: 0xFFFFFFFF, logo: None };
        assert!(special_svg(&Special::Wifi { look }, &Values { get: &privat }, &lab, false, false).contains("crispEdges"));
    }

    #[test]
    fn mrz_aus_feldern() {
        let get = |k: &str| match k {
            "Issuing State" => Some("D".to_string()), "Document Number" => Some("C01X00T47".into()), "Surname" => Some("Mustermann".into()),
            "Given Names" => Some("Erika".into()), "Date of Birth" => Some("12.08.1964".into()), "Sex" => Some("W".into()),
            "Expiry Date" => Some("28.02.2027".into()), "Nationality" => Some("deutsch".into()), _ => None,
        };
        let v = Values { get: &get };
        let l = mrz_lines(DocKind::Passport, &v);
        assert_eq!(l[1], "C01X00T478D<<6408125F2702283<<<<<<<<<<<<<<<4");
        let svg = special_svg(&Special::Doc { kind: DocKind::Passport, photo: None }, &v, &|k| k.to_string(), false, false);
        assert!(svg.contains("MUSTERMANN") && svg.starts_with("<svg"));
    }

    #[test]
    fn alter_name_wird_geteilt() {
        let get = |k: &str| (k == "Full Name").then(|| "Erika Musterfrau".to_string());
        assert_eq!(Values { get: &get }.names(), ("Musterfrau".into(), "Erika".into()));
    }
}

/// Vorschaubilder aller Sonderkarten als PNG (nur von Hand: CARDFOLD_DOKS_PNG=<Ordner> cargo test -- --ignored vorschau).
#[cfg(test)]
mod vorschau {
    use super::*;

    #[test]
    #[ignore]
    fn vorschau() {
        let Ok(dir) = std::env::var("CARDFOLD_DOKS_PNG") else { return };
        let pass = |k: &str| Some(match k {
            "Issuing State" => "D", "Document Number" => "C4J9TK2R7", "Surname" => "Musterfrau", "Given Names" => "Erika",
            "Date of Birth" => "12.08.1984", "Sex" => "W", "Nationality" => "DEUTSCH", "Place of Birth" => "Berlin", "Issue Date" => "21.07.2017",
            "Expiry Date" => "20.07.2027", "Issuing Authority" => "Stadt Musterhausen", "CAN" => "123456", "Address" => "Musterstraße 12, 10115 Musterstadt",
            "Height" => "168 cm", "Eye Color" => "grün", "License Classes" => "AM, B, BE", "SSID" => "Musternetz-5G", "Password" => "Test-Kennwort 123",
            "WiFi Security" => "wpa2", "Provider" => "yape", "Phone" => "+51 987 654 321", "Account Holder" => "Erika Musterfrau", "Receive QR" => "0002010102111234TEST",
            "Linked Account" => "BCP Ahorros •• 4321", _ => return None,
        }.to_string());
        let peru = |k: &str| match k { "Issuing State" => Some("PER".to_string()), "Nationality" => Some("PERUANA".into()), "Surname" => Some("Pérez Muñoz".into()), _ => pass(k) };
        let dienst = |k: &str| if k == "Document Type" { Some("service_passport".to_string()) } else { pass(k) };
        let m = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        if let Some(l) = [m.join("data/logos"), m.join("../../data/logos")].into_iter().find(|p| p.is_dir()) { let _ = LOGO_DIR.set(l); }
        let v = Values { get: &pass };
        let vd = Values { get: &dienst };
        let vp = Values { get: &peru };
        let lab = |k: &str| k.to_string();
        let look = || Look { base: vec![], text: 0xFFFFFFFF, logo: None };
        let rows = vec![("Postnummer".to_string(), "123456789".to_string()), ("Kundin".into(), "Erika Musterfrau".into()), ("Station".into(), "Packstation 101".into())];
        let cases: Vec<(&str, String)> = vec![
            ("pass", special_svg(&Special::Doc { kind: DocKind::Passport, photo: None }, &v, &lab, false, false)),
            ("pass umschlag", special_svg(&Special::Doc { kind: DocKind::Passport, photo: None }, &v, &lab, false, true)),
            ("dienstpass umschlag", special_svg(&Special::Doc { kind: DocKind::Passport, photo: None }, &vd, &lab, false, true)),
            ("pasaporte umschlag", special_svg(&Special::Doc { kind: DocKind::Passport, photo: None }, &vp, &lab, false, true)),
            ("pasaporte peru", special_svg(&Special::Doc { kind: DocKind::Passport, photo: None }, &vp, &lab, false, false)),
            ("ausweis vorn", special_svg(&Special::Doc { kind: DocKind::IdCard, photo: None }, &v, &lab, false, false)),
            ("ausweis hinten", special_svg(&Special::Doc { kind: DocKind::IdCard, photo: None }, &v, &lab, true, false)),
            ("ausweis diskret", special_svg(&Special::Doc { kind: DocKind::IdCard, photo: None }, &v, &lab, false, true)),
            ("dni peru", special_svg(&Special::Doc { kind: DocKind::IdCard, photo: None }, &vp, &lab, false, false)),
            ("carnet hinten", special_svg(&Special::Doc { kind: DocKind::Residence, photo: None }, &vp, &lab, true, false)),
            ("fuehrerschein", special_svg(&Special::Doc { kind: DocKind::Driving, photo: None }, &v, &lab, false, false)),
            ("wlan", special_svg(&Special::Wifi { look: Look { base: vec![0xFF0F5E63, 0xFF0A3F43], text: 0xFFFFFFFF, logo: None } }, &v, &lab, false, false)),
            ("wlan diskret", special_svg(&Special::Wifi { look: Look { base: vec![0xFF0F5E63, 0xFF0A3F43], text: 0xFFFFFFFF, logo: None } }, &v, &lab, false, true)),
            ("allzweck", special_svg(&Special::General { title: "Packstation".into(), rows: rows.clone(), code: Some(("code128".into(), "123456789".into())), look: Look { base: vec![0xFFFFD200, 0xFFF5B800], text: 0xFF3A2A00, logo: None }, cols: 0 }, &v, &lab, false, false)),
            ("yape", special_svg(&Special::Payment { look: look(), logo: None }, &v, &lab, false, false)),
        ];
        for (n, svg) in cases {
            let png = crate::card::svg_png(&svg, 900).expect(n);
            std::fs::write(format!("{dir}/{n}.png"), png).unwrap();
        }
    }

    /// Jedes Vielfliegerprogramm als Karte, zum Ansehen: CARDFOLD_FLIEGER_PNG=<Ordner>, Logos aus CARDFOLD_LOGOORDNER
    #[test]
    #[ignore]
    fn vielflieger_uebersicht() {
        let (Ok(dir), Ok(logos)) = (std::env::var("CARDFOLD_FLIEGER_PNG"), std::env::var("CARDFOLD_LOGOORDNER")) else { return };
        let da = |n: &[String]| n.iter().map(|n| format!("{logos}/{n}.svg")).find(|p| std::path::Path::new(p).exists());
        let art = std::env::var("CARDFOLD_FLIEGER_ART").unwrap_or("brand".into());
        for (id, name) in crate::vielflieger::auswahl() {
            let get = |k: &str| Some(match k { "Program" => id, "Card Number" | "Member Number" => "123456789012", "Cardholder" => "Erika Musterfrau", "Card Design" => art.as_str(),
                "Barcode Value" => "123456789012", "Barcode Format" => "code128", _ => return None }.to_string());
            let f = crate::vielflieger::karte(&get, name, &da);
            let svg = special_svg(&Special::Flyer { flyer: f }, &Values { get: &get }, &|k| k.to_string(), false, false);
            std::fs::write(format!("{dir}/{id}.png"), crate::card::svg_png(&svg, 420).expect(id)).unwrap();
        }
    }

    /// Alle eingebauten Vorlagen mit Musterdaten als PNG (Vorderseite, Rückseite bzw. Umschlag), zum Ansehen:
    /// CARDFOLD_LAENDER_PNG=<Ordner> cargo test -- --ignored laender_uebersicht
    #[test]
    #[ignore]
    fn laender_uebersicht() {
        let Ok(dir) = std::env::var("CARDFOLD_LAENDER_PNG") else { return };
        let m = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
        if let Some(l) = [m.join("data/logos"), m.join("../../data/logos")].into_iter().find(|p| p.is_dir()) { let _ = LOGO_DIR.set(l); }
        use crate::vorlagen::Optionen;
        for t in crate::vorlagen::alle() {
            let mut seiten = vec![("1 vorn", Optionen::default())];
            if t.hinten.is_some() { seiten.push(("2 hinten", Optionen { hinten: true, ..Default::default() })); }
            if t.kachel == "umschlag" { seiten.push(("3 umschlag", Optionen { diskret: true, ..Default::default() })); }
            for (n, o) in seiten {
                let png = crate::card::svg_png(&sample_svg(&t, o), 700).expect(&t.id);
                std::fs::write(format!("{dir}/{} {n}.png", t.id), png).unwrap();
            }
        }
    }
}

#[cfg(test)]
#[path = "doks_alt.rs"]
mod alt;

/// Entwürfe für Karten mit QR- oder Strichcode (Vorschaubilder zur Freigabe, nur von Hand).
#[cfg(test)]
#[path = "code_karten_entwurf.rs"]
mod code_karten_entwurf;

/// Die JSON-Vorlagen zeichnen dieselben Seiten wie der bisherige Code (Vorher/Nachher-Vergleich in Pixeln).
/// Mit CARDFOLD_DOKS_PNG=<Ordner> werden beide Fassungen zusätzlich als PNG abgelegt.
#[cfg(test)]
mod vorlagen_gleich {
    use super::*;

    fn muster(k: &str) -> Option<String> {
        Some(match k {
            "Issuing State" => "D", "Document Number" => "C4J9TK2R7", "Surname" => "Musterfrau", "Given Names" => "Erika",
            "Date of Birth" => "12.08.1984", "Sex" => "W", "Nationality" => "DEUTSCH", "Place of Birth" => "Berlin", "Issue Date" => "21.07.2017",
            "Expiry Date" => "20.07.2027", "Issuing Authority" => "Stadt Musterhausen", "CAN" => "123456", "Address" => "Musterstraße 12, 10115 Musterstadt",
            "Height" => "168 cm", "Eye Color" => "grün", "License Classes" => "AM, B, BE", "Issuing Region" => "", _ => return None,
        }.to_string())
    }

    /// Mittlere und größte Abweichung je Farbkanal (0–255).
    fn abweichung(a: &str, b: &str, w: u32) -> (f64, u8) {
        let (sw, sh) = { let t = svg_size_of(a); (t.0, t.1) };
        let h = (w as f64 * sh / sw).round() as u32;
        let pa = crate::card::rasterize(a, w, h).expect("vorher");
        let pb = crate::card::rasterize(b, w, h).expect("nachher");
        let (mut sum, mut max) = (0u64, 0u8);
        for (x, y) in pa.as_bytes().iter().zip(pb.as_bytes()) { let d = x.abs_diff(*y); sum += d as u64; max = max.max(d); }
        (sum as f64 / pa.as_bytes().len() as f64, max)
    }

    fn svg_size_of(svg: &str) -> (f64, f64) {
        let num = |k: &str| svg.split(&format!("{k}=\"")).nth(1).and_then(|r| r.split('"').next()).and_then(|x| x.parse::<f64>().ok()).unwrap_or(1.0);
        (num("width"), num("height"))
    }

    /// Länder, deren Führerschein eine eigene Vorlage hat (14.21) und deshalb anders aussieht als früher.
    const FUEHRERSCHEIN_NEU: &[&str] = &["USA", "CAN", "AUS", "MEX", "BRA", "ARG", "PER", "CHL", "COL", "GBR", "CHE"];
    /// Bewusst geänderte Seiten: der lange Staatsname des Vereinigten Königreichs lief in den Titel hinein.
    const BEWUSST_GEAENDERT: &[&str] = &["GBR ausweis vorn", "GBR ausweis diskret", "GBR aufenthaltstitel vorn",
        // Umschlagfarbe nach Fotos echter Pässe korrigiert (hellrot mit weißer Prägung)
        "NOR umschlag"];

    #[test]
    fn wie_vorher() {
        let dir = std::env::var("CARDFOLD_DOKS_PNG").ok();
        let peru = |k: &str| match k { "Issuing State" => Some("PER".to_string()), "Nationality" => Some("PERUANA".into()), "Surname" => Some("Pérez Muñoz".into()), _ => muster(k) };
        let spanien = |k: &str| match k { "Issuing State" => Some("ESP".to_string()), "Nationality" => Some("ESPAÑOLA".into()), "Issuing Region" => Some("Madrid".into()), _ => muster(k) };
        let fremd = |k: &str| match k { "Issuing State" => Some("Utopia".to_string()), "Nationality" => Some("UTO".into()), _ => muster(k) };
        let (vd, vp, ve, vu) = (Values { get: &muster }, Values { get: &peru }, Values { get: &spanien }, Values { get: &fremd });
        // (Name, Werte, Art, hinten, diskret)
        let mut faelle: Vec<(String, &Values, DocKind, bool, bool)> = [
            ("D reisepass", &vd, DocKind::Passport, false, false),
            ("D reisepass umschlag", &vd, DocKind::Passport, false, true),
            ("D personalausweis vorn", &vd, DocKind::IdCard, false, false),
            ("D personalausweis hinten", &vd, DocKind::IdCard, true, false),
            ("D personalausweis diskret", &vd, DocKind::IdCard, false, true),
            ("PER pasaporte", &vp, DocKind::Passport, false, false),
            ("PER pasaporte umschlag", &vp, DocKind::Passport, false, true),
            ("PER dni vorn", &vp, DocKind::IdCard, false, false),
            ("PER dni hinten", &vp, DocKind::IdCard, true, false),
            ("PER carne vorn", &vp, DocKind::Residence, false, false),
            ("PER carne hinten", &vp, DocKind::Residence, true, false),
            ("D fuehrerschein vorn", &vd, DocKind::Driving, false, false),
            ("D fuehrerschein hinten", &vd, DocKind::Driving, true, false),
            ("ESP fuehrerschein vorn", &ve, DocKind::Driving, false, false),
            ("D fuehrerschein diskret", &vd, DocKind::Driving, false, true),
            ("allgemein pass", &vu, DocKind::Passport, false, false),
            ("allgemein ausweis vorn", &vu, DocKind::IdCard, false, false),
            ("allgemein ausweis hinten", &vu, DocKind::IdCard, true, false),
            ("allgemein aufenthaltstitel vorn", &vu, DocKind::Residence, false, false),
            ("allgemein aufenthaltstitel hinten", &vu, DocKind::Residence, true, false),
            ("allgemein fuehrerschein vorn", &vu, DocKind::Driving, false, false),
            ("allgemein fuehrerschein hinten", &vu, DocKind::Driving, true, false),
        ].into_iter().map(|(n, v, k, b, m)| (n.to_string(), v, k, b, m)).collect();
        // Alle bisherigen Länder in allen Dokumentarten, Staatsangehörigkeit leer (Vorgabe des Landes)
        let werte: Vec<Box<dyn Fn(&str) -> Option<String>>> = alt::COUNTRIES.iter().map(|c| {
            let code = c.code.to_string();
            Box::new(move |k: &str| match k { "Issuing State" => Some(code.clone()), "Nationality" => None, "Issuing Region" => Some("Muster".into()), _ => muster(k) })
                as Box<dyn Fn(&str) -> Option<String>>
        }).collect();
        let values: Vec<Values> = werte.iter().map(|g| Values { get: g.as_ref() }).collect();
        for (c, v) in alt::COUNTRIES.iter().zip(&values) {
            let mut arten = vec![("reisepass", DocKind::Passport, false, false), ("umschlag", DocKind::Passport, false, true),
                                 ("ausweis vorn", DocKind::IdCard, false, false), ("ausweis hinten", DocKind::IdCard, true, false),
                                 ("ausweis diskret", DocKind::IdCard, false, true),
                                 ("aufenthaltstitel vorn", DocKind::Residence, false, false), ("aufenthaltstitel hinten", DocKind::Residence, true, false)];
            if !FUEHRERSCHEIN_NEU.contains(&c.code) {
                arten.extend([("fuehrerschein vorn", DocKind::Driving, false, false), ("fuehrerschein hinten", DocKind::Driving, true, false)]);
            }
            for (n, k, b, m) in arten { faelle.push((format!("{} {n}", c.code), v, k, b, m)); }
        }
        let mut fehler = vec![];
        for (n, v, kind, back, masked) in &faelle {
            if BEWUSST_GEAENDERT.contains(&n.as_str()) { continue; }
            let (kind, back, masked) = (*kind, *back, *masked);
            let code = code_of(&v.any(&["Issuing State", "Nationality"]));
            assert!(crate::vorlagen::passend(code, kind).is_some(), "{n}: keine Vorlage");
            let alt = match kind { DocKind::Passport => alt::passport_alt(v, None, masked || back), _ => alt::id_card_alt(kind, v, None, back, masked) };
            let neu = document(kind, v, None, back, masked);
            let (mittel, max) = abweichung(&alt, &neu, 900);
            if mittel > 0.0 { eprintln!("{n}: mittlere Abweichung {mittel:.4}, größte {max}"); }
            if mittel > 0.05 { fehler.push(format!("{n}: {mittel:.4} / {max}")); }
            if let Some(d) = &dir {
                std::fs::write(format!("{d}/{n} vorher.png"), crate::card::svg_png(&alt, 900).unwrap()).unwrap();
                std::fs::write(format!("{d}/{n} nachher.png"), crate::card::svg_png(&neu, 900).unwrap()).unwrap();
            }
        }
        eprintln!("{} Seiten verglichen", faelle.len());
        assert!(fehler.is_empty(), "Vorlagen weichen ab: {fehler:?}");
    }

    /// Die Länderliste kennt dieselben Kodes, Namen und Titel wie der bisherige Code.
    #[test]
    fn laender_wie_vorher() {
        for c in alt::COUNTRIES {
            let l = land(c.code).unwrap_or_else(|| panic!("{} fehlt", c.code));
            assert_eq!(l.staat, c.state, "{}", c.code);
            for k in [DocKind::Passport, DocKind::IdCard, DocKind::Residence, DocKind::Driving] {
                assert_eq!(title_of(k, Some(l)), alt::titles(k, c), "{} {k:?}", c.code);
            }
        }
        for (name, code) in [("Deutschland", "D"), ("deutsch", "D"), ("DE", "D"), ("Peruana", "PER"), ("United States", "USA"), ("Griechenland", "GRC"),
                             ("Tschechien", "CZE"), ("Costa Rica", "CRI"), ("República Dominicana", "DOM"), ("ISL", "ISL"), ("Utopia", "")] {
            assert_eq!(code_of(name), code, "{name}");
        }
    }

    /// 14.20: EU, EWR, Schweiz, Vereinigtes Königreich, Nordamerika, Australien, Neuseeland und Lateinamerika vollständig,
    /// je Land Reisepass, Ausweis und Aufenthaltstitel; Führerschein EU-Muster bzw. eigene Vorlage (14.21).
    #[test]
    fn laender_vollstaendig() {
        let eu = ["D", "AUT", "BEL", "BGR", "HRV", "CYP", "CZE", "DNK", "EST", "FIN", "FRA", "GRC", "HUN", "IRL", "ITA", "LVA", "LTU", "LUX", "MLT",
                  "NLD", "POL", "PRT", "ROU", "SVK", "SVN", "ESP", "SWE"];
        let ewr = ["ISL", "LIE", "NOR"];
        let weitere = ["CHE", "GBR", "USA", "CAN", "MEX", "AUS", "NZL"];
        let latam = ["ARG", "BOL", "BRA", "CHL", "COL", "ECU", "PRY", "PER", "URY", "VEN", "GTM", "HND", "SLV", "NIC", "CRI", "PAN", "CUB", "DOM", "HTI"];
        for code in eu.iter().chain(&ewr).chain(&weitere).chain(&latam) {
            assert!(land(code).is_some(), "{code} fehlt in laender.json");
            for k in [DocKind::Passport, DocKind::IdCard, DocKind::Residence] {
                let t = crate::vorlagen::passend(code, k).unwrap_or_else(|| panic!("{code} {k:?}"));
                assert_eq!(t.land, *code, "{code} {k:?}: keine eigene Vorlage");
            }
            let fs = crate::vorlagen::passend(code, DocKind::Driving).unwrap();
            if eu.contains(code) { assert_eq!(fs.id, "eu-fuehrerschein", "{code}"); }
            if FUEHRERSCHEIN_NEU.contains(code) {
                assert_eq!(fs.land, *code, "{code}: keine eigene Führerscheinvorlage");
                assert!(fs.vorn.kaesten.iter().any(|k| k.feld == "Issuing Region"), "{code}: Bundesstaat/Provinz fehlt");
            }
        }
        assert_eq!(laender().len(), eu.len() + ewr.len() + weitere.len() + latam.len());
    }

    /// Feldnummern im Bearbeiten kommen aus der Vorlage des Dokuments (14.13).
    #[test]
    fn feldnummern_aus_vorlage() {
        let werte = |land: &'static str| move |k: &str| (k == "Issuing State").then(|| land.to_string());
        let nr = |land: &'static str, k: DocKind| { let g = werte(land); field_numbers(k, &Values { get: &g }) };
        let pass = nr("D", DocKind::Passport);
        assert_eq!(pass.iter().map(|(f, n)| format!("{n} {f}")).collect::<Vec<_>>(),
                   ["1 Surname", "2 Given Names", "3 Date of Birth", "4 Place of Birth", "5 Issue Date", "6 Expiry Date", "7 Issuing Authority"]);
        let fs = nr("D", DocKind::Driving);
        let hat = |v: &[(String, String)], f: &str, n: &str| v.iter().any(|(a, b)| a == f && b == n);
        assert!(hat(&fs, "Date of Birth", "3") && hat(&fs, "Place of Birth", "3") && hat(&fs, "Issue Date", "4a") && hat(&fs, "Document Number", "5")
                && hat(&fs, "License Classes", "9"), "{fs:?}");
        let us = nr("USA", DocKind::Driving);
        assert!(hat(&us, "Document Number", "4d") && hat(&us, "Surname", "1") && hat(&us, "Eye Color", "18"), "{us:?}");
        assert!(nr("D", DocKind::IdCard).is_empty(), "der Personalausweis hat keine Feldnummern");
    }
}
