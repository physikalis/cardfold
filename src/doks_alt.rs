//! Bisheriger Zeichencode der Ausweise (Stand vor dem Umzug der Länder in JSON-Vorlagen, 14.24).
//! Nur für den Pixelvergleich `wie_vorher`: Die JSON-Vorlagen müssen dieselben Bilder liefern.

use super::*;

#[derive(Clone, Copy)]
pub(super) struct Country {
    /// Ländercode in der MRZ.
    pub(super) code: &'static str,
    /// Kopfzeile (Staat).
    pub(super) state: &'static str,
    /// Farben der Datenseite (hell), Druckfarbe, Umschlag.
    bg: [u32; 3],
    ink: u32,
    cover: u32,
    cover_ink: u32,
    pub(super) lang: Lang,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Lang { De, Es, En, Fr, It, Pt, Nl, Intl }

pub(super) const COUNTRIES: &[Country] = &[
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


pub(super) fn country(code: &str) -> Country {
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


pub(super) fn titles(k: DocKind, c: &Country) -> &'static str {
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

/// Beschriftung klein, Wert darunter fett.
fn field(d: &mut Doc, x: f64, y: f64, label: &str, value: &str, size: f64, ink: &str) {
    d.text(x, y, size * 0.52, 500, ink, label, "opacity=\"0.72\"");
    d.text(x, y + size * 1.05, size, 700, ink, value, "");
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

/// Datenseite des Reisepasses; `cover` zeigt stattdessen den Umschlag (diskrete Ansicht).
pub(super) fn passport_alt(v: &Values, photo: Option<&str>, cover: bool) -> String {
    let c = country(&v.any(&["Issuing State", "Nationality"]));
    let mut d = Doc::new(PASS_W, PASS_H);
    if cover {
        let state = if c.state.is_empty() { v.s("Issuing State").to_uppercase() } else { c.state.to_string() };
        let title: Vec<String> = titles(DocKind::Passport, &c).split(" · ").map(String::from).collect();
        cover_page(&mut d, c.cover, c.cover_ink, c.code, &state, &title);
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
    field(&mut d, 40.0, 11.5, lbl(&c, "type"), &mtype, sz, &ink);
    field(&mut d, 64.0, 11.5, lbl(&c, "code"), &code, sz, &ink);
    field(&mut d, 90.0, 11.5, lbl(&c, "no"), &v.s("Document Number").to_uppercase(), sz, &ink);
    field(&mut d, 40.0, 19.5, &format!("1. {}", lbl(&c, "surname")), &sn.to_uppercase(), 3.0, &ink);
    field(&mut d, 40.0, 27.5, &format!("2. {}", lbl(&c, "given")), &gn.to_uppercase(), sz, &ink);
    field(&mut d, 40.0, 35.5, &format!("3. {}", lbl(&c, "birth")), &date(&v.s("Date of Birth")), sz, &ink);
    field(&mut d, 64.0, 35.5, lbl(&c, "sex"), &sex_label(&v.s("Sex"), &c), sz, &ink);
    field(&mut d, 90.0, 35.5, lbl(&c, "nat"), &nat_label(v, &c), sz, &ink);
    field(&mut d, 40.0, 43.5, &format!("4. {}", lbl(&c, "place")), &v.s("Place of Birth").to_uppercase(), sz, &ink);
    field(&mut d, 40.0, 51.5, &format!("5. {}", lbl(&c, "issue")), &date(&v.s("Issue Date")), sz, &ink);
    field(&mut d, 64.0, 51.5, &format!("6. {}", lbl(&c, "expiry")), &date(&v.s("Expiry Date")), sz, &ink);
    field(&mut d, 90.0, 51.5, &format!("7. {}", lbl(&c, "auth")), &v.s("Issuing Authority").to_uppercase(), sz, &ink);
    d.rect(0.0, 66.0, PASS_W, PASS_H - 66.0, "#ffffff", "opacity=\"0.82\"");
    let lines = mrz_lines(DocKind::Passport, v);
    for (i, l) in lines.iter().enumerate() { d.mono(6.0, 75.5 + i as f64 * 7.5, 4.0, PASS_W - 12.0, "#1a1a1a", l); }
    d.pad_x = PASS_PAD;
    d.finish()
}

pub(super) fn id_card_alt(kind: DocKind, v: &Values, photo: Option<&str>, back: bool, masked: bool) -> String {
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
        field(&mut d, 29.0, 12.0, lbl(&c, "surname"), &m(sn.to_uppercase()), 2.8, &ink);
        field(&mut d, 29.0, 19.0, lbl(&c, "given"), &m(gn.to_uppercase()), sz, &ink);
        field(&mut d, 29.0, 25.5, lbl(&c, "birth"), &m(v.s("Date of Birth")), sz, &ink);
        field(&mut d, 56.0, 25.5, lbl(&c, "nat"), &nat_label(v, &c), sz, &ink);
        field(&mut d, 29.0, 32.0, lbl(&c, "place"), &m(v.s("Place of Birth").to_uppercase()), sz, &ink);
        field(&mut d, 56.0, 32.0, lbl(&c, "expiry"), &v.s("Expiry Date"), sz, &ink);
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
        field(&mut d, 50.0, 4.6, lbl(&c, "height"), &v.s("Height"), 2.2, &ink);
        field(&mut d, 4.0, 13.6, lbl(&c, "eyes"), &v.s("Eye Color").to_uppercase(), 2.2, &ink);
        field(&mut d, 50.0, 13.6, lbl(&c, "issued"), &v.s("Issue Date"), 2.2, &ink);
        field(&mut d, 4.0, 20.6, lbl(&c, "auth"), &v.s("Issuing Authority").to_uppercase(), 2.2, &ink);
        d.rect(0.0, 29.5, CARD_W, CARD_H - 29.5, "#ffffff", "opacity=\"0.82\"");
        for (i, l) in mrz_lines(kind, v).iter().enumerate() { d.mono(4.0, 37.0 + i as f64 * 6.4, 3.4, CARD_W - 8.0, "#1a1a1a", l); }
    }
    d.finish()
}
