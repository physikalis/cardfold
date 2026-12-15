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

#[derive(Clone, Copy)]
struct Country {
    /// Ländercode in der MRZ.
    code: &'static str,
    /// Kopfzeile (Staat).
    state: &'static str,
    /// Farben der Datenseite (hell), Druckfarbe, Umschlag.
    bg: [u32; 3],
    ink: u32,
    cover: u32,
    cover_ink: u32,
    lang: Lang,
}

#[derive(Clone, Copy, PartialEq)]
enum Lang { De, Es, En, Fr, It, Pt, Nl, Intl }

const COUNTRIES: &[Country] = &[
    Country { code: "D", state: "BUNDESREPUBLIK DEUTSCHLAND", bg: [0xe9e4ee, 0xdfe9ea, 0xf1e1e8], ink: 0x2b2238, cover: 0x7a1424, cover_ink: 0xf0d58a, lang: Lang::De },
    Country { code: "PER", state: "REPÚBLICA DEL PERÚ", bg: [0xf3e6e2, 0xe9eef2, 0xf6ecdd], ink: 0x3a1c1c, cover: 0x6e1023, cover_ink: 0xe8c66d, lang: Lang::Es },
    Country { code: "USA", state: "UNITED STATES OF AMERICA", bg: [0xe3ebf5, 0xeef2f8, 0xe9e2ee], ink: 0x1d2a44, cover: 0x1c2a4a, cover_ink: 0xe2c77a, lang: Lang::En },
    Country { code: "AUT", state: "REPUBLIK ÖSTERREICH", bg: [0xf2e4e4, 0xece9ef, 0xf4ecec], ink: 0x3a2228, cover: 0x7b1a26, cover_ink: 0xf0d58a, lang: Lang::De },
    Country { code: "CHE", state: "SCHWEIZERISCHE EIDGENOSSENSCHAFT", bg: [0xf5e3e3, 0xeeeeee, 0xf6e9e9], ink: 0x3a1e1e, cover: 0xb3141d, cover_ink: 0xffffff, lang: Lang::De },
    Country { code: "ESP", state: "REINO DE ESPAÑA", bg: [0xf5e8e0, 0xeef0e6, 0xf6eedc], ink: 0x3a2618, cover: 0x7a1426, cover_ink: 0xf0d58a, lang: Lang::Es },
    Country { code: "MEX", state: "ESTADOS UNIDOS MEXICANOS", bg: [0xe4efe8, 0xf1efe6, 0xf2e6e6], ink: 0x1f3326, cover: 0x2a4a2f, cover_ink: 0xe2c77a, lang: Lang::Es },
    Country { code: "CAN", state: "CANADA", bg: [0xf3e5e5, 0xeef0f3, 0xf3ecec], ink: 0x3a2020, cover: 0x1b2a4a, cover_ink: 0xe2c77a, lang: Lang::En },
    Country { code: "AUS", state: "AUSTRALIA", bg: [0xe5edf4, 0xeef2ea, 0xf4ece3], ink: 0x1c2b3c, cover: 0x1d2d50, cover_ink: 0xe2c77a, lang: Lang::En },
    Country { code: "NZL", state: "NEW ZEALAND", bg: [0xe4ecef, 0xeef0ea, 0xeae6ef], ink: 0x1a2630, cover: 0x1b1b1d, cover_ink: 0xd9d9d9, lang: Lang::En },
    Country { code: "GBR", state: "UNITED KINGDOM OF GREAT BRITAIN AND NORTHERN IRELAND", bg: [0xe6e8f2, 0xf0ece8, 0xece4ee], ink: 0x1f2340, cover: 0x1b2340, cover_ink: 0xe2c77a, lang: Lang::En },
    Country { code: "IRL", state: "ÉIRE · IRELAND", bg: [0xe4efe6, 0xeef0ea, 0xf0ece4], ink: 0x1d3324, cover: 0x7a1424, cover_ink: 0xf0d58a, lang: Lang::En },
    Country { code: "FRA", state: "RÉPUBLIQUE FRANÇAISE", bg: [0xe6e6f3, 0xf1ecea, 0xf3e6e9], ink: 0x22264a, cover: 0x7a1424, cover_ink: 0xf0d58a, lang: Lang::Fr },
    Country { code: "BEL", state: "ROYAUME DE BELGIQUE · KONINKRIJK BELGIË", bg: [0xf2ece0, 0xeeeaf0, 0xf2e6e6], ink: 0x332a1e, cover: 0x7a1424, cover_ink: 0xf0d58a, lang: Lang::Fr },
    Country { code: "LUX", state: "GRAND-DUCHÉ DE LUXEMBOURG", bg: [0xe4eaf3, 0xf0ecef, 0xf3e6e6], ink: 0x1f2a40, cover: 0x7a1424, cover_ink: 0xf0d58a, lang: Lang::Fr },
    Country { code: "ITA", state: "REPUBBLICA ITALIANA", bg: [0xe6f0e6, 0xf1efea, 0xf3e6e6], ink: 0x223322, cover: 0x7a1424, cover_ink: 0xf0d58a, lang: Lang::It },
    Country { code: "NLD", state: "KONINKRIJK DER NEDERLANDEN", bg: [0xf3e9df, 0xe9edf3, 0xf0e6ec], ink: 0x3a2a1e, cover: 0x7a1424, cover_ink: 0xf0d58a, lang: Lang::Nl },
    Country { code: "PRT", state: "REPÚBLICA PORTUGUESA", bg: [0xe6efe6, 0xf3ece2, 0xf1e6e6], ink: 0x203322, cover: 0x7a1424, cover_ink: 0xf0d58a, lang: Lang::Pt },
    Country { code: "BRA", state: "REPÚBLICA FEDERATIVA DO BRASIL", bg: [0xe3eef0, 0xeff0e3, 0xe9e6f0], ink: 0x1b2f3a, cover: 0x14284b, cover_ink: 0xe2c77a, lang: Lang::Pt },
    Country { code: "POL", state: "RZECZPOSPOLITA POLSKA", bg: [0xf3e6e6, 0xeeeef2, 0xf2ecec], ink: 0x3a1e22, cover: 0x7a1424, cover_ink: 0xf0d58a, lang: Lang::Intl },
    Country { code: "SWE", state: "SVERIGE · SWEDEN", bg: [0xe4ebf4, 0xf3f0e0, 0xece6ef], ink: 0x1c2a40, cover: 0x7a1424, cover_ink: 0xf0d58a, lang: Lang::Intl },
    Country { code: "NOR", state: "NORGE · NORWAY", bg: [0xf2e6e6, 0xe9edf3, 0xeee9f0], ink: 0x3a1e22, cover: 0x8c1d25, cover_ink: 0xffffff, lang: Lang::Intl },
    Country { code: "DNK", state: "DANMARK · DENMARK", bg: [0xf3e6e6, 0xeef0f2, 0xf0ecec], ink: 0x3a1e22, cover: 0x7a1424, cover_ink: 0xf0d58a, lang: Lang::Intl },
    Country { code: "FIN", state: "SUOMI · FINLAND", bg: [0xe4ebf4, 0xeef2f4, 0xeae6ef], ink: 0x1c2a40, cover: 0x7a1424, cover_ink: 0xf0d58a, lang: Lang::Intl },
    Country { code: "ARG", state: "REPÚBLICA ARGENTINA", bg: [0xe3edf5, 0xf3f0e3, 0xebe6f0], ink: 0x1b2d42, cover: 0x1d2a4f, cover_ink: 0xe2c77a, lang: Lang::Es },
    Country { code: "CHL", state: "REPÚBLICA DE CHILE", bg: [0xe6e8f3, 0xf2eaea, 0xeeecef], ink: 0x1f2340, cover: 0x1d2d50, cover_ink: 0xe2c77a, lang: Lang::Es },
    Country { code: "COL", state: "REPÚBLICA DE COLOMBIA", bg: [0xf4efdc, 0xe6ebf3, 0xf3e6e6], ink: 0x3a301a, cover: 0x6e1023, cover_ink: 0xe8c66d, lang: Lang::Es },
    Country { code: "ECU", state: "REPÚBLICA DEL ECUADOR", bg: [0xf4efdc, 0xe6ebf3, 0xf3e6e6], ink: 0x3a301a, cover: 0x6e1023, cover_ink: 0xe8c66d, lang: Lang::Es },
    Country { code: "BOL", state: "ESTADO PLURINACIONAL DE BOLIVIA", bg: [0xf3e6e2, 0xf3f0dc, 0xe6efe6], ink: 0x3a2018, cover: 0x6e1023, cover_ink: 0xe8c66d, lang: Lang::Es },
    Country { code: "URY", state: "REPÚBLICA ORIENTAL DEL URUGUAY", bg: [0xe3edf5, 0xf3f0e3, 0xebe6f0], ink: 0x1b2d42, cover: 0x1d2a4f, cover_ink: 0xe2c77a, lang: Lang::Es },
];

/// Länder mit eigener Vorlage: (Kode, Staatsbezeichnung) für die Auswahl „Land/Vorlage“.
pub fn template_countries() -> Vec<(&'static str, &'static str)> { COUNTRIES.iter().map(|c| (c.code, c.state)).collect() }

fn country(code: &str) -> Country {
    let c = mrz::translit(code);
    let c = match c.as_str() {
        "DE" | "DEU" | "DEUTSCHLAND" | "GERMANY" | "DEUTSCH" | "GERMAN" => "D",
        "PE" | "PERU" | "PERUANA" | "PERUANO" | "PERUVIAN" => "PER",
        "US" | "UNITED<STATES" | "AMERICAN" => "USA",
        "AT" | "OESTERREICH" | "AUSTRIA" => "AUT",
        "CH" | "SCHWEIZ" => "CHE",
        "ES" | "ESPANA" | "SPAIN" => "ESP",
        "MX" | "MEXICO" => "MEX",
        "CA" | "KANADA" => "CAN",
        "AU" | "AUSTRALIEN" => "AUS",
        "NZ" | "NEUSEELAND" | "NEW<ZEALAND" => "NZL",
        "GB" | "UK" | "GROSSBRITANNIEN" | "UNITED<KINGDOM" | "BRITISH<CITIZEN" => "GBR",
        "IE" | "IRLAND" | "IRELAND" => "IRL",
        "FR" | "FRANKREICH" | "FRANCE" | "FRANCIA" => "FRA",
        "BE" | "BELGIEN" | "BELGIUM" | "BELGIQUE" => "BEL",
        "LU" | "LUXEMBURG" | "LUXEMBOURG" => "LUX",
        "IT" | "ITALIEN" | "ITALY" | "ITALIA" => "ITA",
        "NL" | "NIEDERLANDE" | "NETHERLANDS" | "NEDERLAND" => "NLD",
        "PT" | "PORTUGAL" => "PRT",
        "BR" | "BRASILIEN" | "BRAZIL" | "BRASIL" => "BRA",
        "PL" | "POLEN" | "POLAND" | "POLSKA" => "POL",
        "SE" | "SCHWEDEN" | "SWEDEN" | "SVERIGE" => "SWE",
        "NO" | "NORWEGEN" | "NORWAY" | "NORGE" => "NOR",
        "DK" | "DAENEMARK" | "DENMARK" | "DANMARK" => "DNK",
        "FI" | "FINNLAND" | "FINLAND" | "SUOMI" => "FIN",
        "AR" | "ARGENTINIEN" | "ARGENTINA" => "ARG",
        "CL" | "CHILE" => "CHL",
        "CO" | "KOLUMBIEN" | "COLOMBIA" => "COL",
        "EC" | "ECUADOR" => "ECU",
        "BO" | "BOLIVIEN" | "BOLIVIA" => "BOL",
        "UY" | "URUGUAY" => "URY",
        x => x,
    };
    COUNTRIES.iter().find(|k| k.code == c).copied().unwrap_or(Country {
        code: "", state: "", bg: [0xe6ebf0, 0xeeeef2, 0xebe6ee], ink: 0x1e2a3a, cover: 0x1f2f4f, cover_ink: 0xe2c77a, lang: Lang::Intl,
    })
}


fn titles(k: DocKind, c: &Country) -> &'static str {
    match (k, c.lang, c.code) {
        (DocKind::Passport, Lang::De, _) => "REISEPASS · PASSPORT · PASSEPORT",
        (DocKind::Passport, Lang::Es, _) => "PASAPORTE · PASSPORT",
        (DocKind::Passport, Lang::Fr, _) => "PASSEPORT · PASSPORT",
        (DocKind::Passport, Lang::It, _) => "PASSAPORTO · PASSPORT",
        (DocKind::Passport, Lang::Pt, _) => "PASSAPORTE · PASSPORT",
        (DocKind::Passport, Lang::Nl, _) => "PASPOORT · PASSPORT",
        (DocKind::Passport, _, _) => "PASSPORT · PASSEPORT",
        (DocKind::IdCard, Lang::Fr, _) => "CARTE NATIONALE D'IDENTITÉ",
        (DocKind::IdCard, Lang::It, _) => "CARTA D'IDENTITÀ",
        (DocKind::IdCard, Lang::Pt, "BRA") => "CARTEIRA DE IDENTIDADE",
        (DocKind::IdCard, Lang::Pt, _) => "CARTÃO DE CIDADÃO",
        (DocKind::IdCard, Lang::Nl, _) => "IDENTITEITSKAART",
        (DocKind::Residence, Lang::Fr, _) => "TITRE DE SÉJOUR",
        (DocKind::Residence, Lang::It, _) => "PERMESSO DI SOGGIORNO",
        (DocKind::Residence, Lang::Pt, _) => "AUTORIZAÇÃO DE RESIDÊNCIA",
        (DocKind::Residence, Lang::Nl, _) => "VERBLIJFSDOCUMENT",
        (DocKind::Driving, Lang::Fr, _) => "PERMIS DE CONDUIRE",
        (DocKind::Driving, Lang::It, _) => "PATENTE DI GUIDA",
        (DocKind::Driving, Lang::Pt, "BRA") => "CARTEIRA NACIONAL DE HABILITAÇÃO",
        (DocKind::Driving, Lang::Pt, _) => "CARTA DE CONDUÇÃO",
        (DocKind::Driving, Lang::Nl, _) => "RIJBEWIJS",
        (DocKind::IdCard, Lang::De, _) => "PERSONALAUSWEIS",
        (DocKind::IdCard, Lang::Es, "PER") => "DOCUMENTO NACIONAL DE IDENTIDAD",
        (DocKind::IdCard, Lang::Es, _) => "DOCUMENTO DE IDENTIDAD",
        (DocKind::IdCard, Lang::En, "USA") => "PASSPORT CARD",
        (DocKind::IdCard, _, _) => "IDENTITY CARD · CARTE D'IDENTITÉ",
        (DocKind::Residence, Lang::De, _) => "AUFENTHALTSTITEL",
        (DocKind::Residence, Lang::Es, "PER") => "CARNÉ DE EXTRANJERÍA",
        (DocKind::Residence, Lang::Es, _) => "PERMISO DE RESIDENCIA",
        (DocKind::Residence, _, _) => "RESIDENCE PERMIT",
        (DocKind::Driving, Lang::De, _) => "FÜHRERSCHEIN",
        (DocKind::Driving, Lang::Es, _) => "LICENCIA DE CONDUCIR",
        (DocKind::Driving, _, _) => "DRIVING LICENCE",
    }
}

/// Feldbeschriftung auf dem Dokument (Landessprache / Englisch).
fn lbl(c: &Country, k: &str) -> &'static str {
    match c.lang {
        Lang::De => match k {
            "type" => "Typ/Type", "code" => "Kode/Code", "no" => "Pass-Nr./Passport No.", "surname" => "Name/Surname",
            "given" => "Vornamen/Given names", "birth" => "Geburtstag/Date of birth", "sex" => "Geschlecht/Sex",
            "nat" => "Staatsangehörigkeit/Nationality", "place" => "Geburtsort/Place of birth", "issue" => "Ausstellungsdatum/Date of issue",
            "expiry" => "Gültig bis/Date of expiry", "auth" => "Behörde/Authority", "sign" => "Unterschrift/Signature",
            "address" => "Anschrift/Address", "height" => "Größe/Height", "eyes" => "Augenfarbe/Colour of eyes", "issued" => "Ausgestellt am/Date of issue",
            _ => "",
        },
        Lang::Es => match k {
            "type" => "Tipo/Type", "code" => "Código/Code", "no" => "N.º/Passport No.", "surname" => "Apellidos/Surname",
            "given" => "Nombres/Given names", "birth" => "Fecha de nacimiento/Date of birth", "sex" => "Sexo/Sex",
            "nat" => "Nacionalidad/Nationality", "place" => "Lugar de nacimiento/Place of birth", "issue" => "Fecha de emisión/Date of issue",
            "expiry" => "Fecha de caducidad/Date of expiry", "auth" => "Autoridad/Authority", "sign" => "Firma/Signature",
            "address" => "Domicilio/Address", "height" => "Estatura/Height", "eyes" => "Color de ojos/Eyes", "issued" => "Emisión/Issued",
            _ => "",
        },
        Lang::Fr => match k {
            "type" => "Type/Type", "code" => "Code du pays/Code", "no" => "Passeport n°/Passport No.", "surname" => "Nom/Surname",
            "given" => "Prénoms/Given names", "birth" => "Date de naissance/Date of birth", "sex" => "Sexe/Sex",
            "nat" => "Nationalité/Nationality", "place" => "Lieu de naissance/Place of birth", "issue" => "Date de délivrance/Date of issue",
            "expiry" => "Date d'expiration/Date of expiry", "auth" => "Autorité/Authority", "sign" => "Signature du titulaire/Signature",
            "address" => "Adresse/Address", "height" => "Taille/Height", "eyes" => "Couleur des yeux/Eyes", "issued" => "Délivré le/Issued",
            _ => "",
        },
        Lang::It => match k {
            "type" => "Tipo/Type", "code" => "Codice/Code", "no" => "Passaporto N./Passport No.", "surname" => "Cognome/Surname",
            "given" => "Nome/Given names", "birth" => "Data di nascita/Date of birth", "sex" => "Sesso/Sex",
            "nat" => "Cittadinanza/Nationality", "place" => "Luogo di nascita/Place of birth", "issue" => "Data di rilascio/Date of issue",
            "expiry" => "Data di scadenza/Date of expiry", "auth" => "Autorità/Authority", "sign" => "Firma del titolare/Signature",
            "address" => "Indirizzo/Address", "height" => "Statura/Height", "eyes" => "Colore degli occhi/Eyes", "issued" => "Rilasciato/Issued",
            _ => "",
        },
        Lang::Pt => match k {
            "type" => "Tipo/Type", "code" => "Código/Code", "no" => "Passaporte n.º/Passport No.",
            "surname" => if c.code == "BRA" { "Sobrenome/Surname" } else { "Apelido(s)/Surname" },
            "given" => "Nome(s)/Given names", "birth" => "Data de nascimento/Date of birth", "sex" => "Sexo/Sex",
            "nat" => "Nacionalidade/Nationality", "place" => "Local de nascimento/Place of birth", "issue" => "Data de emissão/Date of issue",
            "expiry" => "Válido até/Date of expiry", "auth" => "Autoridade/Authority", "sign" => "Assinatura/Signature",
            "address" => if c.code == "BRA" { "Endereço/Address" } else { "Morada/Address" }, "height" => "Altura/Height", "eyes" => "Cor dos olhos/Eyes", "issued" => "Emissão/Issued",
            _ => "",
        },
        Lang::Nl => match k {
            "type" => "Soort/Type", "code" => "Code/Code", "no" => "Paspoortnummer/Passport No.", "surname" => "Naam/Surname",
            "given" => "Voornamen/Given names", "birth" => "Geboortedatum/Date of birth", "sex" => "Geslacht/Sex",
            "nat" => "Nationaliteit/Nationality", "place" => "Geboorteplaats/Place of birth", "issue" => "Datum van afgifte/Date of issue",
            "expiry" => "Geldig tot/Date of expiry", "auth" => "Instantie/Authority", "sign" => "Handtekening/Signature",
            "address" => "Adres/Address", "height" => "Lengte/Height", "eyes" => "Kleur ogen/Eyes", "issued" => "Afgegeven/Issued",
            _ => "",
        },
        _ => match k {
            "type" => "Type", "code" => "Code", "no" => "Passport No.", "surname" => "Surname", "given" => "Given names",
            "birth" => "Date of birth", "sex" => "Sex", "nat" => "Nationality", "place" => "Place of birth", "issue" => "Date of issue",
            "expiry" => "Date of expiry", "auth" => "Authority", "sign" => "Signature", "address" => "Address", "height" => "Height",
            "eyes" => "Eyes", "issued" => "Issued",
            _ => "",
        },
    }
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
    let c = country(&v.any(&["Issuing State", "Nationality"]));
    match crate::vorlagen::passend(c.code, kind) {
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
    let c = country(&state);
    let state_code = if c.code.is_empty() { mrz::translit(&state) } else { c.code.to_string() };
    let nat = { let n = v.s("Nationality"); let k = country(&n); if !k.code.is_empty() { k.code.to_string() } else if n.chars().count() <= 3 { n } else { state_code.clone() } };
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

fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
pub(crate) fn hex(c: u32) -> String { format!("#{:06x}", c & 0xFFFFFF) }

pub(crate) struct Doc { w: f64, h: f64, defs: String, pub(crate) body: String, n: u32, pub(crate) pad_x: f64 }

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
    /// Beschriftung klein, Wert darunter fett.
    fn field(&mut self, x: f64, y: f64, label: &str, value: &str, size: f64, ink: &str) {
        self.text(x, y, size * 0.52, 500, ink, label, "opacity=\"0.72\"");
        self.text(x, y + size * 1.05, size, 700, ink, value, "");
    }
}

fn dots(v: &str, masked: bool) -> String { if masked && !v.is_empty() { "••••••".into() } else { v.to_string() } }

/// Anzeige eines Datums auf dem Dokument (TT.MM.JJJJ wie eingegeben).
fn date(v: &str) -> String { v.to_string() }

fn sex_label(v: &str, c: &Country) -> String {
    match (v.trim().to_uppercase().as_str(), c.lang) {
        ("W" | "F", Lang::De) => "W/F".into(),
        ("W" | "F", _) => "F".into(),
        ("M", _) => "M".into(),
        ("X" | "D", _) => "X".into(),
        _ => String::new(),
    }
}

fn nat_label(v: &Values, c: &Country) -> String {
    let n = v.s("Nationality");
    if !n.is_empty() { return n.to_uppercase(); }
    match c.code { "D" => "DEUTSCH".into(), "PER" => "PERUANA".into(), "USA" => "USA".into(), x => x.into() }
}

// ---- Reisepass ----------------------------------------------------------------------------------

const PASS_W: f64 = 125.0;
const PASS_H: f64 = 88.0;
/// Seitlicher Rand der Passseite im Kartenformat (125 × 88 mm in 139,6 × 88 mm).
const PASS_PAD: f64 = (PASS_H * 1.5858 - PASS_W) / 2.0;

/// Datenseite des Reisepasses; `cover` zeigt stattdessen den Umschlag (diskrete Ansicht).
fn passport_alt(v: &Values, photo: Option<&str>, cover: bool) -> String {
    let c = country(&v.any(&["Issuing State", "Nationality"]));
    let mut d = Doc::new(PASS_W, PASS_H);
    if cover {
        let state = if c.state.is_empty() { v.s("Issuing State").to_uppercase() } else { c.state.to_string() };
        let title = titles(DocKind::Passport, &c).split(" · ").next().unwrap_or("PASSPORT");
        cover_page(&mut d, c.cover, c.cover_ink, &state, title);
        d.pad_x = PASS_PAD;
        return d.finish();
    }
    let bg = d.gradient(&c.bg, 135.0);
    d.rect(0.0, 0.0, PASS_W, PASS_H, &bg, "");
    d.guilloche(c.ink, 92.0, 40.0);
    let ink = hex(c.ink);
    let state = if c.state.is_empty() { v.s("Issuing State").to_uppercase() } else { c.state.to_string() };
    d.text(6.0, 6.0, 1.9, 700, &ink, &state, "letter-spacing=\"0.2\"");
    d.text(PASS_W - 6.0, 6.0, 1.9, 700, &ink, titles(DocKind::Passport, &c), "text-anchor=\"end\" letter-spacing=\"0.2\"");
    d.photo(6.0, 10.5, 29.0, 37.0, photo);
    d.text(6.0, 52.0, 1.25, 500, &ink, lbl(&c, "sign"), "opacity=\"0.72\"");
    let (sn, gn) = v.names();
    let sz = 2.5;
    let mtype = { let t = v.s("MRZ Type"); if t.is_empty() { "P".to_string() } else { t } };
    let code = if c.code.is_empty() { v.s("Issuing State").to_uppercase() } else { c.code.to_string() };
    d.field(40.0, 11.5, lbl(&c, "type"), &mtype, sz, &ink);
    d.field(64.0, 11.5, lbl(&c, "code"), &code, sz, &ink);
    d.field(90.0, 11.5, lbl(&c, "no"), &v.s("Document Number").to_uppercase(), sz, &ink);
    d.field(40.0, 19.5, &format!("1. {}", lbl(&c, "surname")), &sn.to_uppercase(), 3.0, &ink);
    d.field(40.0, 27.5, &format!("2. {}", lbl(&c, "given")), &gn.to_uppercase(), sz, &ink);
    d.field(40.0, 35.5, &format!("3. {}", lbl(&c, "birth")), &date(&v.s("Date of Birth")), sz, &ink);
    d.field(64.0, 35.5, lbl(&c, "sex"), &sex_label(&v.s("Sex"), &c), sz, &ink);
    d.field(90.0, 35.5, lbl(&c, "nat"), &nat_label(v, &c), sz, &ink);
    d.field(40.0, 43.5, &format!("4. {}", lbl(&c, "place")), &v.s("Place of Birth").to_uppercase(), sz, &ink);
    d.field(40.0, 51.5, &format!("5. {}", lbl(&c, "issue")), &date(&v.s("Issue Date")), sz, &ink);
    d.field(64.0, 51.5, &format!("6. {}", lbl(&c, "expiry")), &date(&v.s("Expiry Date")), sz, &ink);
    d.field(90.0, 51.5, &format!("7. {}", lbl(&c, "auth")), &v.s("Issuing Authority").to_uppercase(), sz, &ink);
    d.rect(0.0, 66.0, PASS_W, PASS_H - 66.0, "#ffffff", "opacity=\"0.82\"");
    let lines = mrz_lines(DocKind::Passport, v);
    for (i, l) in lines.iter().enumerate() { d.mono(6.0, 75.5 + i as f64 * 7.5, 4.0, PASS_W - 12.0, "#1a1a1a", l); }
    d.pad_x = PASS_PAD;
    d.finish()
}

/// Passumschlag (diskrete Kachel): Staat oben, Kreis, Titel, Biometrie-Zeichen; Maße für die Seite d.w × d.h.
pub(crate) fn cover_page(d: &mut Doc, cover: u32, cover_ink: u32, state: &str, title: &str) {
    let (w, h) = (d.w, d.h);
    let bg = d.gradient(&[cover, darker(cover, 0.75)], 120.0);
    d.rect(0.0, 0.0, w, h, &bg, "");
    let ink = hex(cover_ink);
    let s = h / PASS_H;
    let fs = |x: f64| format!("{:.2}", x * s);
    d.text(w / 2.0, 16.0 * s, 4.2 * s, 700, &ink, state, &format!("text-anchor=\"middle\" letter-spacing=\"{}\"", fs(0.4)));
    let _ = write!(d.body, "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{}\" fill=\"none\" stroke=\"{ink}\" stroke-width=\"{}\"/><circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{}\" fill=\"none\" stroke=\"{ink}\" stroke-width=\"{}\"/>",
        w / 2.0, 43.0 * s, fs(13.0), fs(0.8), w / 2.0, 43.0 * s, fs(10.5), fs(0.35));
    d.text(w / 2.0, 70.0 * s, 5.2 * s, 700, &ink, title, &format!("text-anchor=\"middle\" letter-spacing=\"{}\"", fs(0.8)));
    // Biometrie-Zeichen (Chip im Pass)
    let _ = write!(d.body, "<g fill=\"none\" stroke=\"{ink}\" stroke-width=\"0.6\" transform=\"translate({:.1} {:.1}) scale({:.3})\"><rect x=\"-4\" y=\"0\" width=\"8\" height=\"5\" rx=\"0.4\"/><circle cx=\"0\" cy=\"2.5\" r=\"1.6\"/><line x1=\"-4\" y1=\"2.5\" x2=\"-1.6\" y2=\"2.5\"/><line x1=\"1.6\" y1=\"2.5\" x2=\"4\" y2=\"2.5\"/></g>", w / 2.0, 75.0 * s, s);
}

fn darker(c: u32, f: f64) -> u32 {
    let ch = |s: u32| (((c >> s) & 0xFF) as f64 * f).round() as u32;
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

// ---- Vorlagen (JSON) -------------------------------------------------------------------------------

/// Datenseite bzw. Karte nach der passenden Vorlage (Land + Dokumentart), sonst wie bisher gezeichnet.
fn document(kind: DocKind, v: &Values, photo: Option<&str>, back: bool, masked: bool) -> String {
    let c = country(&v.any(&["Issuing State", "Nationality"]));
    if let Some(t) = crate::vorlagen::passend(c.code, kind) {
        return template_svg(&t, v, photo, crate::vorlagen::Optionen { hinten: back, diskret: masked, ..Default::default() });
    }
    match kind {
        DocKind::Passport => passport_alt(v, photo, masked || back),
        _ => id_card_alt(kind, v, photo, back, masked),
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
    let c = country(&v.any(&["Issuing State", "Nationality"]));
    match key {
        "Surname" => v.names().0,
        "Given Names" => v.names().1,
        "State" => if c.state.is_empty() { v.s("Issuing State").to_uppercase() } else { c.state.to_string() },
        "Title" => titles(kind, &c).to_string(),
        "Code" => if c.code.is_empty() { v.s("Issuing State").to_uppercase() } else { c.code.to_string() },
        "Badge" => if c.code.is_empty() { mrz::translit(&v.s("Issuing State")) } else { c.code.to_string() },
        "Sex" => match v.s("Sex").to_uppercase().as_str() { "W" | "F" => "F", "M" => "M", "X" | "D" => "X", _ => "" }.to_string(),
        "Nationality" => nat_label(v, &c),
        "Date and Place of Birth" => format!("{} {}", v.s("Date of Birth"), v.s("Place of Birth").to_uppercase()).trim().to_string(),
        "Photo" | "MRZ" | "Signature" | "Text" => String::new(),
        k => v.s(k),
    }
}

/// Musterdaten (ERIKA MUSTERFRAU, erfundene Nummern) passend zum Land einer Vorlage.
fn sample(land: &str, k: &str) -> Option<String> {
    let peru = land == "PER";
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

// ---- Ausweiskarten (Personalausweis, Aufenthaltstitel, Führerschein) -----------------------------

fn id_card_alt(kind: DocKind, v: &Values, photo: Option<&str>, back: bool, masked: bool) -> String {
    let c = country(&v.any(&["Issuing State", "Nationality"]));
    let mut d = Doc::new(CARD_W, CARD_H);
    let (bg_cols, ink_c) = match kind {
        DocKind::Driving => ([0xf6d9e3, 0xf3e6ee, 0xf8dfe8], 0x3a1d2a),
        DocKind::Residence => ([0xe7edf5, 0xdfe6f0, 0xecf0f6], 0x1d2a44),
        _ => (c.bg, c.ink),
    };
    let bg = d.gradient(&bg_cols, 135.0);
    d.rect(0.0, 0.0, CARD_W, CARD_H, &bg, "");
    d.guilloche(ink_c, if back { 30.0 } else { 62.0 }, 24.0);
    let ink = hex(ink_c);
    let (sn, gn) = v.names();
    let m = |s: String| dots(&s, masked);
    if kind == DocKind::Driving {
        if !back {
            let _ = write!(d.body, "<rect x=\"3\" y=\"2.6\" width=\"7\" height=\"6\" rx=\"0.6\" fill=\"#1f3c88\"/><text x=\"6.5\" y=\"7.4\" font-family=\"Manrope\" font-size=\"2.4\" font-weight=\"700\" fill=\"#f5d548\" text-anchor=\"middle\">{}</text>",
                esc(&if c.code.is_empty() { mrz::translit(&v.s("Issuing State")) } else { c.code.to_string() }));
            d.text(13.0, 7.0, 3.2, 700, &ink, titles(kind, &c), "letter-spacing=\"0.3\"");
            let region = v.s("Issuing Region");
            if !region.is_empty() { d.text(CARD_W - 4.0, 7.0, 2.3, 700, &ink, &region.to_uppercase(), "text-anchor=\"end\" letter-spacing=\"0.2\""); }
            d.photo(3.5, 12.0, 21.0, 27.0, if masked { None } else { photo });
            let rows = [("1.", m(sn.to_uppercase())), ("2.", m(gn.to_uppercase())), ("3.", m(format!("{} {}", v.s("Date of Birth"), v.s("Place of Birth").to_uppercase()).trim().to_string())),
                        ("4a.", m(v.s("Issue Date"))), ("4b.", v.s("Expiry Date")), ("4c.", v.s("Issuing Authority").to_uppercase()), ("5.", m(v.s("Document Number").to_uppercase())),
                        ("9.", v.s("License Classes").to_uppercase())];
            for (i, (n, val)) in rows.iter().enumerate() {
                let y = 15.0 + i as f64 * 4.4;
                d.text(28.0, y, 2.0, 500, &ink, n, "opacity=\"0.75\"");
                d.text(33.0, y, 2.5, 700, &ink, val, "");
            }
        } else {
            d.text(4.0, 7.0, 2.2, 700, &ink, "9.", "");
            let classes = v.s("License Classes");
            for (i, k) in classes.split([',', ' ', ';']).filter(|s| !s.is_empty()).take(14).enumerate() {
                let (x, y) = (4.0 + (i % 7) as f64 * 11.0, 13.0 + (i / 7) as f64 * 8.0);
                d.rect(x, y - 4.2, 9.5, 6.0, "#ffffff", "opacity=\"0.6\" rx=\"0.6\"");
                d.text(x + 4.75, y, 2.8, 700, &ink, &k.to_uppercase(), "text-anchor=\"middle\"");
            }
        }
        return d.finish();
    }
    let state = if c.state.is_empty() { v.s("Issuing State").to_uppercase() } else { c.state.to_string() };
    if !back {
        d.text(4.0, 4.6, 1.7, 700, &ink, &state, "letter-spacing=\"0.15\"");
        d.text(CARD_W - 4.0, 4.6, 1.7, 700, &ink, titles(kind, &c), "text-anchor=\"end\" letter-spacing=\"0.15\"");
        d.text(CARD_W - 4.0, 8.0, 2.4, 700, &ink, &m(v.s("Document Number").to_uppercase()), "text-anchor=\"end\"");
        d.photo(4.0, 9.5, 21.0, 27.0, if masked { None } else { photo });
        let sz = 2.3;
        d.field(29.0, 12.0, lbl(&c, "surname"), &m(sn.to_uppercase()), 2.8, &ink);
        d.field(29.0, 19.0, lbl(&c, "given"), &m(gn.to_uppercase()), sz, &ink);
        d.field(29.0, 25.5, lbl(&c, "birth"), &m(v.s("Date of Birth")), sz, &ink);
        d.field(56.0, 25.5, lbl(&c, "nat"), &nat_label(v, &c), sz, &ink);
        d.field(29.0, 32.0, lbl(&c, "place"), &m(v.s("Place of Birth").to_uppercase()), sz, &ink);
        d.field(56.0, 32.0, lbl(&c, "expiry"), &v.s("Expiry Date"), sz, &ink);
        d.text(4.0, 49.0, 1.25, 500, &ink, lbl(&c, "sign"), "opacity=\"0.72\"");
        let can = v.s("CAN");
        if !can.is_empty() {
            d.text(CARD_W - 13.0, 50.0, 1.4, 500, &ink, "CAN", "text-anchor=\"end\" opacity=\"0.72\"");
            d.text(CARD_W - 4.0, 50.0, 2.4, 700, &ink, &m(can), "text-anchor=\"end\"");
        }
    } else {
        let addr = v.s("Address").to_uppercase();
        let mut parts = addr.splitn(2, ',');
        d.text(4.0, 4.6, 1.2, 500, &ink, lbl(&c, "address"), "opacity=\"0.72\"");
        d.text(4.0, 7.6, 2.2, 700, &ink, parts.next().unwrap_or("").trim(), "");
        d.text(4.0, 10.4, 2.2, 700, &ink, parts.next().unwrap_or("").trim(), "");
        d.field(50.0, 4.6, lbl(&c, "height"), &v.s("Height"), 2.2, &ink);
        d.field(4.0, 13.6, lbl(&c, "eyes"), &v.s("Eye Color").to_uppercase(), 2.2, &ink);
        d.field(50.0, 13.6, lbl(&c, "issued"), &v.s("Issue Date"), 2.2, &ink);
        d.field(4.0, 20.6, lbl(&c, "auth"), &v.s("Issuing Authority").to_uppercase(), 2.2, &ink);
        d.rect(0.0, 29.5, CARD_W, CARD_H - 29.5, "#ffffff", "opacity=\"0.82\"");
        for (i, l) in mrz_lines(kind, v).iter().enumerate() { d.mono(4.0, 37.0 + i as f64 * 6.4, 3.4, CARD_W - 8.0, "#1a1a1a", l); }
    }
    d.finish()
}

// ---- QR-Code ------------------------------------------------------------------------------------

/// QR-Code als SVG-Pfad in einem Quadrat (x, y, Kante), mit weißem Rand.
fn qr(d: &mut Doc, x: f64, y: f64, size: f64, data: &str) -> bool {
    let Ok(code) = qrcode::QrCode::with_error_correction_level(data.as_bytes(), qrcode::EcLevel::M) else { return false };
    let n = code.width();
    let colors = code.to_colors();
    let quiet = 2.0;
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

/// Inhalt des WLAN-QR-Codes (Format, das Android und iOS beim Scannen erkennen).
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
    let sec_l = if sec.is_empty() || sec == "none" { String::new() } else { sec.to_uppercase() };
    d.text(5.0, 47.0, 2.0, 600, &ink, &sec_l, "opacity=\"0.8\"");
    if !masked && !ssid.is_empty() {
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
    let strip = if !back && matches!(fmt, "code128" | "ean13") { code.and_then(|(_, v)| crate::strichcode::svg(5.0, CARD_H - 15.0, CARD_W - 10.0, 12.0, fmt, v)) } else { None };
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
    ("nequi", "Nequi", 0x210049, 0xff2d9b), ("daviplata", "DaviPlata", 0xe1251b, 0xffffff), ("codi", "CoDi / DiMo", 0x13322b, 0xffffff),
    ("zelle", "Zelle", 0x6d1ed4, 0xffffff), ("venmo", "Venmo", 0x008cff, 0xffffff), ("cashapp", "Cash App", 0x00d632, 0x111111),
    ("upi", "UPI", 0x097939, 0xffffff), ("alipay", "Alipay", 0x1677ff, 0xffffff), ("wechatpay", "WeChat Pay", 0x07c160, 0xffffff),
];

pub fn provider(id: &str) -> Option<&'static (&'static str, &'static str, u32, u32)> { PAYMENT_PROVIDERS.iter().find(|p| p.0 == id) }

/// Bezahldienst: Anbieter groß, darunter Inhaber und Kennung (Handy, E-Mail, Pix-Schlüssel …); Empfangs-QR rechts.
fn payment(v: &Values, labels: &dyn Fn(&str) -> String, look: &Look, masked: bool, back: bool) -> String {
    let mut d = Doc::new(CARD_W, CARD_H);
    let pid = v.s("Provider");
    let p = provider(&pid);
    let look2 = match p { Some(p) if look.base.is_empty() => Look { base: vec![p.2], text: p.3, logo: look.logo.clone() }, _ => Look { base: look.base.clone(), text: look.text, logo: look.logo.clone() } };
    base(&mut d, &look2);
    let ink = hex(look2.text);
    let name = p.map(|p| p.1.to_string()).unwrap_or_else(|| { let n = v.s("Provider Name"); if n.is_empty() { pid.clone() } else { n } });
    if back {
        d.text(5.0, 10.0, 2.4, 700, &ink, &labels("Notes"), "opacity=\"0.8\"");
        for (i, l) in v.s("Notes").lines().take(9).enumerate() { d.text(5.0, 15.0 + i as f64 * 4.0, 2.4, 500, &ink, l, ""); }
        return d.finish();
    }
    header(&mut d, &look2, &name, &ink);
    let qr_data = v.s("Receive QR");
    let has_qr = !masked && !qr_data.is_empty();
    let mut y = 24.0;
    for k in ["Phone", "Email", "Pix Key", "UserName", "Linked Account"] {
        let val = v.s(k);
        if val.is_empty() { continue; }
        d.text(5.0, y, 1.6, 500, &ink, &labels(k), "opacity=\"0.75\"");
        d.text(5.0, y + 3.6, 2.9, 700, &ink, &if masked && k != "Linked Account" { mask_tail(&val) } else { val }, "");
        y += 8.0;
        if y > 44.0 { break; }
    }
    let holder = v.s("Account Holder");
    d.text(5.0, CARD_H - 4.5, 2.6, 700, &ink, &holder.to_uppercase(), "letter-spacing=\"0.2\"");
    if has_qr { qr(&mut d, CARD_W - 31.0, 15.0, 27.0, &qr_data); }
    d.finish()
}

fn mask_tail(s: &str) -> String {
    let n = s.chars().count();
    if n <= 4 { return "••••".into(); }
    let keep: String = s.chars().skip(n - 3).collect();
    format!("•••• {keep}")
}

// ---- Einstieg ---------------------------------------------------------------------------------------

/// Was für eine Sonderkarte ein Kartentyp zeichnet.
pub enum Special<'a> {
    Doc { kind: DocKind, photo: Option<&'a str> },
    Wifi { look: Look },
    General { title: String, rows: Vec<(String, String)>, code: Option<(String, String)>, look: Look, cols: u8 },
    Payment { look: Look },
}

pub fn is_special(type_id: &str) -> bool { matches!(type_id, "passport" | "identity_card" | "wifi" | "general_card" | "payment_service") }

/// SVG einer Sonderkarte; `masked` = diskrete Kachel (Pass zeigt den Umschlag, Werte als Punkte, QR aus).
pub fn special_svg(s: &Special, v: &Values, labels: &dyn Fn(&str) -> String, back: bool, masked: bool) -> String {
    match s {
        Special::Doc { kind, photo } => document(*kind, v, *photo, back, masked),
        Special::Wifi { look } => wifi(v, look, labels, masked, back),
        Special::General { title, rows, code, look, cols } => {
            let rows: Vec<(String, String)> = if masked { rows.iter().map(|(l, v)| (l.clone(), if v.is_empty() { String::new() } else { "••••••".into() })).collect() } else { rows.clone() };
            general(title, &rows, if masked { None } else { code.as_ref() }, look, back, *cols)
        }
        Special::Payment { look } => payment(v, labels, look, masked, back),
    }
}

/// Seitenverhältnis wie eine Karte; die Passseite (125 mm breit) wird beim Zeichnen nur skaliert.
pub fn svg_size(type_doc_passport: bool) -> (f64, f64) { if type_doc_passport { (PASS_W + 2.0 * PASS_PAD, PASS_H) } else { (CARD_W, CARD_H) } }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wlan_qr_inhalt() {
        assert_eq!(wifi_qr("Muster;Netz", "ab:c", "wpa2", false), "WIFI:T:WPA;S:Muster\\;Netz;P:ab\\:c;;");
        assert_eq!(wifi_qr("Gast", "", "none", true), "WIFI:T:nopass;S:Gast;H:true;;");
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
        let v = Values { get: &pass };
        let vp = Values { get: &peru };
        let lab = |k: &str| k.to_string();
        let look = || Look { base: vec![], text: 0xFFFFFFFF, logo: None };
        let rows = vec![("Postnummer".to_string(), "123456789".to_string()), ("Kundin".into(), "Erika Musterfrau".into()), ("Station".into(), "Packstation 101".into())];
        let cases: Vec<(&str, String)> = vec![
            ("pass", special_svg(&Special::Doc { kind: DocKind::Passport, photo: None }, &v, &lab, false, false)),
            ("pass umschlag", special_svg(&Special::Doc { kind: DocKind::Passport, photo: None }, &v, &lab, false, true)),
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
            ("yape", special_svg(&Special::Payment { look: look() }, &v, &lab, false, false)),
        ];
        for (n, svg) in cases {
            let png = crate::card::svg_png(&svg, 900).expect(n);
            std::fs::write(format!("{dir}/{n}.png"), png).unwrap();
        }
    }
}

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

    #[test]
    fn wie_vorher() {
        let dir = std::env::var("CARDFOLD_DOKS_PNG").ok();
        let peru = |k: &str| match k { "Issuing State" => Some("PER".to_string()), "Nationality" => Some("PERUANA".into()), "Surname" => Some("Pérez Muñoz".into()), _ => muster(k) };
        let spanien = |k: &str| match k { "Issuing State" => Some("ESP".to_string()), "Nationality" => Some("ESPAÑOLA".into()), "Issuing Region" => Some("Madrid".into()), _ => muster(k) };
        let fremd = |k: &str| match k { "Issuing State" => Some("Utopia".to_string()), "Nationality" => Some("UTO".into()), _ => muster(k) };
        let (vd, vp, ve, vu) = (Values { get: &muster }, Values { get: &peru }, Values { get: &spanien }, Values { get: &fremd });
        // (Name, Werte, Art, hinten, diskret)
        let faelle: Vec<(&str, &Values, DocKind, bool, bool)> = vec![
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
        ];
        let mut fehler = vec![];
        for (n, v, kind, back, masked) in faelle {
            let c = country(&v.any(&["Issuing State", "Nationality"]));
            assert!(crate::vorlagen::passend(c.code, kind).is_some(), "{n}: keine Vorlage");
            let alt = match kind { DocKind::Passport => passport_alt(v, None, masked || back), _ => id_card_alt(kind, v, None, back, masked) };
            let neu = document(kind, v, None, back, masked);
            let (mittel, max) = abweichung(&alt, &neu, 900);
            eprintln!("{n}: mittlere Abweichung {mittel:.4}, größte {max}");
            if mittel > 0.05 { fehler.push(format!("{n}: {mittel:.4} / {max}")); }
            if let Some(d) = &dir {
                std::fs::write(format!("{d}/{n} vorher.png"), crate::card::svg_png(&alt, 900).unwrap()).unwrap();
                std::fs::write(format!("{d}/{n} nachher.png"), crate::card::svg_png(&neu, 900).unwrap()).unwrap();
            }
        }
        assert!(fehler.is_empty(), "Vorlagen weichen ab: {fehler:?}");
    }
}
