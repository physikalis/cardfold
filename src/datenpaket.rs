//! Datenpakete zum Nachladen ohne Programm-Update: Bankdaten, Kartendesigns, Logos.
//!
//! Cardfold holt nichts selbst aus dem Internet. Die Pakete werden im Browser heruntergeladen oder
//! mit dem Sammelwerkzeug selbst erstellt und als Datei importiert. Ein Paket ist eine Textdatei:
//!
//! ```text
//! cardfold-bankdaten 1
//! stand: 2026-12-28T10:00
//! quelle: https://github.com/physikalis/cardfold-bankdaten
//! === de.md
//! …Inhalt der Datei…
//!
//! === signatur
//! untrusted comment: …
//! ```
//!
//! Die Unterschrift (minisign) ist **optional** und nur ein Siegel; es gibt keinen Einzelnen, ohne
//! den nichts geht. Wer ein Paket unterschreibt, dessen öffentlicher Schlüssel in
//! `VERTRAUTE_SCHLUESSEL` steht (es dürfen mehrere sein), dessen Pakete nimmt Cardfold ohne
//! Rückfrage an. Pakete ohne Unterschrift nimmt es nach einer ausdrücklichen Rückfrage an.
//! Eine Unterschrift, die zu keinem der Schlüssel passt, wird immer abgelehnt: Dann wurde der
//! Inhalt verändert oder das Paket stammt nicht von den Eingetragenen.
//!
//! Signiert ist alles bis vor den Zeilenumbruch, der „=== signatur“ vorangeht.

use std::path::Path;

use crate::logolager::Lager;

/// Öffentliche minisign-Schlüssel der Betreuer (Zeile 2 der jeweiligen `.pub`-Datei). Jeder passende
/// genügt; so kann die Betreuung wechseln, ohne dass etwas an einer Person hängt. Leer erlaubt.
pub const VERTRAUTE_SCHLUESSEL: &[&str] = &[
    // GitHub-Arbeitsablauf „Pakete bauen“ im Repository physikalis/cardfold-bankdaten (Schlüssel dort als Geheimnis)
    "RWTV9qc81xaM5chtzKtCaPV0nmtNbXI2APPEeGkRt87SyXv1X5A2050S",
];

/// Die drei Arten von Paketen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Art { Bankdaten, Designs, Logos, Eigene, Vorlagen }

impl Art {
    pub const ALLE: [Art; 5] = [Art::Bankdaten, Art::Designs, Art::Logos, Art::Eigene, Art::Vorlagen];

    fn kopf(self) -> &'static str {
        match self {
            Art::Bankdaten => "cardfold-bankdaten 1",
            Art::Designs => "cardfold-designs 1",
            Art::Logos => "cardfold-logos 1",
            Art::Eigene => "cardfold-eigene 1",
            Art::Vorlagen => "cardfold-vorlagen 1",
        }
    }

    /// Dateiname im Datenordner und beim Herunterladen.
    pub fn datei(self) -> &'static str {
        match self {
            Art::Bankdaten => "bankdaten.paket",
            Art::Designs => "designs.paket",
            Art::Logos => "logos.paket",
            Art::Eigene => "eigene.paket",
            Art::Vorlagen => "vorlagen.paket",
        }
    }

    /// Schlüssel der Übersetzung für den Namen der Art.
    pub fn name_schluessel(self) -> &'static str {
        match self {
            Art::Bankdaten => "dataKindBank",
            Art::Designs => "dataKindDesigns",
            Art::Logos => "dataKindLogos",
            Art::Eigene => "dataKindOwn",
            Art::Vorlagen => "dataKindTemplates",
        }
    }

    /// Obergrenze gegen unsinnig große Dateien, für alle Arten gleich: Rund 1700 Kartendesigns samt Logos sind entpackt
    /// schon über 50 MB groß.
    fn hoechstens(self) -> usize { crate::wappen::MAX_BYTES as usize }

    /// Adresse zum Herunterladen im Browser: die Datei im neuesten „Release“ des Repositorys (wird
    /// als Datei geladen; ein Link auf die Rohdatei würde nur als Text angezeigt). Logos von Marken
    /// gehören nicht in ein öffentliches Repository; wo Designs und Logos liegen, entscheidet der
    /// Betreiber (noch offen).
    pub fn adresse(self) -> Option<&'static str> {
        match self {
            Art::Bankdaten => Some("https://github.com/physikalis/cardfold-bankdaten/releases/latest/download/bankdaten.paket"),
            Art::Designs => Some("https://github.com/physikalis/cardfold-bankdaten/releases/latest/download/designs.paket"),
            Art::Vorlagen => Some("https://github.com/physikalis/cardfold-bankdaten/releases/latest/download/vorlagen.paket"),
            Art::Logos | Art::Eigene => None,
        }
    }

    fn von_kopf(zeile: &str) -> Option<Art> { Art::ALLE.into_iter().find(|a| a.kopf() == zeile) }

    /// Erlaubte Namen der Teile. Sie werden später als Dateinamen benutzt, deshalb streng.
    fn name_ok(self, name: &str) -> bool {
        match self {
            Art::Bankdaten => !name.is_empty() && name.len() <= 100,
            Art::Designs => name.starts_with("banks_") && name.ends_with(".json") && einfacher_name(name),
            Art::Logos => name.ends_with(".svg") && einfacher_name(name),
            Art::Eigene => eigene_name_ok(name),
            Art::Vorlagen => name.ends_with(".json") && einfacher_name(name),
        }
    }
}

/// Eigene Bankdateien: `bins.csv` oder eine Länderdatei im Format von `data/banken/` (`de.md`, auch mit
/// Zusatz wie `de-meine.md`; die ersten zwei Buchstaben sind das Länderkürzel).
fn eigene_name_ok(name: &str) -> bool {
    if name == "bins.csv" { return true; }
    let Some(stamm) = name.strip_suffix(".md") else { return false };
    let mut z = stamm.chars();
    let (a, b, c) = (z.next(), z.next(), z.next());
    einfacher_name(name)
        && a.is_some_and(|x| x.is_ascii_lowercase()) && b.is_some_and(|x| x.is_ascii_lowercase())
        && (c.is_none() || (c == Some('-') && z.next().is_some()))
}

/// Ein einfacher Dateiname: keine Pfade, keine Sonderzeichen, keine Windows-Gerätenamen.
fn einfacher_name(name: &str) -> bool {
    const RESERVIERT: &[&str] = &["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9"];
    let stamm = name.split('.').next().unwrap_or("").to_uppercase();
    !name.is_empty() && name.chars().count() <= 100
        && !name.starts_with(['.', ' ']) && !name.ends_with([' ', '.'])
        && !name.contains("..")
        && !name.chars().any(|c| c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        && !RESERVIERT.contains(&stamm.as_str())
}

/// Wie weit dem Paket zu trauen ist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vertrauen {
    /// Unterschrift passt zu einem der vertrauten Schlüssel.
    Signiert,
    /// Ohne Unterschrift: nur nach Rückfrage.
    Unsigniert,
}

/// Ein geprüftes Paket: Art, Stand, angegebene Quelle (ungeprüft, nur zur Anzeige) und die
/// enthaltenen Dateien (Name, Text).
#[derive(Debug)]
pub struct Paket { pub art: Art, pub stand: String, pub quelle: String, pub vertrauen: Vertrauen, pub dateien: Vec<(String, String)> }

#[derive(Debug, PartialEq)]
pub enum Fehler { Signatur, Format, ZuGross, Veraltet, Abgelehnt, Speichern(String) }

impl std::fmt::Display for Fehler {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Fehler::Signatur => write!(f, "{}", crate::i18n::t("errPkgSignature")),
            Fehler::Format => write!(f, "{}", crate::i18n::t("errPkgFormat")),
            Fehler::ZuGross => write!(f, "{}", crate::i18n::t("wappenErrTooLarge").trim_end_matches('.')),
            Fehler::Veraltet => write!(f, "{}", crate::i18n::t("errPkgOutdated")),
            Fehler::Abgelehnt => write!(f, "{}", crate::i18n::t("errPkgDeclined")),
            Fehler::Speichern(e) => write!(f, "{}", crate::i18n::tf("saveFailed", &[("error", &e.to_string())])),
        }
    }
}

const MARKE: &[u8] = b"\n=== signatur\n";
/// Obergrenze für jede Datei, bevor überhaupt etwas geprüft wird.
pub const ABSOLUT_HOECHSTENS: usize = crate::wappen::MAX_BYTES as usize + 4096;

/// Inhalt und Signatur trennen. Gilt die letzte Marke; was davor steht, kann sie nicht vortäuschen,
/// weil die Signatur den ganzen Inhalt abdeckt.
fn trennen(inhalt: &[u8]) -> Option<(&[u8], &str)> {
    let pos = inhalt.windows(MARKE.len()).rposition(|w| w == MARKE)?;
    let signatur = std::str::from_utf8(&inhalt[pos + MARKE.len()..]).ok()?;
    Some((&inhalt[..pos], signatur))
}

fn signatur_pruefen(inhalt: &[u8], signatur: &str, schluessel: &str) -> Result<(), Fehler> {
    let key = minisign_verify::PublicKey::from_base64(schluessel).map_err(|_| Fehler::Signatur)?;
    let sig = minisign_verify::Signature::decode(signatur).map_err(|_| Fehler::Signatur)?;
    key.verify(inhalt, &sig, false).map_err(|_| Fehler::Signatur)
}

/// Aufbau des Inhalts (ohne Signatur) lesen und streng prüfen.
fn aufbau(inhalt: &[u8]) -> Result<Paket, Fehler> {
    let text = std::str::from_utf8(inhalt).map_err(|_| Fehler::Format)?;
    let mut zeilen = text.lines();
    let art = zeilen.next().and_then(Art::von_kopf).ok_or(Fehler::Format)?;
    if inhalt.len() > art.hoechstens() { return Err(Fehler::ZuGross); }
    let stand = zeilen.next().and_then(|z| z.strip_prefix("stand: ")).map(str::trim).ok_or(Fehler::Format)?;
    if stand.is_empty() || stand.len() > 32 || !stand.chars().all(|c| c.is_ascii_digit() || matches!(c, '-' | ':' | 'T')) {
        return Err(Fehler::Format);
    }
    let mut dateien: Vec<(String, String)> = vec![];
    let mut quelle = String::new();
    for z in zeilen {
        if dateien.is_empty() && let Some(q) = z.strip_prefix("quelle: ") {
            let q = q.trim();
            if q.chars().count() > 200 || q.chars().any(char::is_control) { return Err(Fehler::Format); }
            quelle = q.to_string();
        } else if let Some(name) = z.strip_prefix("=== ") {
            let name = name.trim();
            if !art.name_ok(name) || dateien.iter().any(|(n, _)| n == name) { return Err(Fehler::Format); }
            dateien.push((name.to_string(), String::new()));
        } else if let Some((_, t)) = dateien.last_mut() {
            t.push_str(z);
            t.push('\n');
        }
    }
    if dateien.is_empty() { return Err(Fehler::Format); }
    if matches!(art, Art::Designs | Art::Vorlagen) && dateien.iter().any(|(_, t)| serde_json::from_str::<serde_json::Value>(t).is_err()) {
        return Err(Fehler::Format);
    }
    Ok(Paket { art, stand: stand.to_string(), quelle, vertrauen: Vertrauen::Unsigniert, dateien })
}

/// Aufbau prüfen und, falls unterschrieben, die Unterschrift gegen die vertrauten Schlüssel.
pub fn pruefen(inhalt: &[u8], schluessel: &[&str]) -> Result<Paket, Fehler> {
    if inhalt.len() > ABSOLUT_HOECHSTENS { return Err(Fehler::ZuGross); }
    let Some((roh, signatur)) = trennen(inhalt) else { return aufbau(inhalt) };
    if !schluessel.iter().any(|k| signatur_pruefen(roh, signatur, k).is_ok()) { return Err(Fehler::Signatur); }
    let mut p = aufbau(roh)?;
    p.vertrauen = Vertrauen::Signiert;
    Ok(p)
}

fn schreiben(ziel: &Path, inhalt: &[u8]) -> Result<(), Fehler> {
    let neu = ziel.with_extension("neu");
    std::fs::write(&neu, inhalt).and_then(|()| std::fs::rename(&neu, ziel)).map_err(|e| Fehler::Speichern(e.to_string()))
}

/// Das gespeicherte Paket dieser Art (wird bei jedem Start erneut geprüft; eine Unterschrift muss
/// weiter stimmen, ein unsigniertes wurde beim Import bestätigt).
pub fn gespeichert_mit(schluessel: &[&str], art: Art, ordner: &Path) -> Option<Paket> {
    let datei = ordner.join(art.datei());
    if std::fs::metadata(&datei).ok()?.len() as usize > art.hoechstens() + 4096 { return None; }
    if art == Art::Logos && let Some(l) = Lager::oeffnen(&datei) {
        return Some(Paket { art, stand: l.stand.clone(), quelle: l.quelle.clone(), vertrauen: Vertrauen::Unsigniert, dateien: l.alle().ok()? });
    }
    let roh = std::fs::read(datei).ok()?;
    let p = pruefen(&crate::wappen::entpackt(&roh, art.hoechstens() + 4096).ok()?, schluessel).ok()?;
    (p.art == art).then_some(p)
}

pub fn gespeichert(art: Art, ordner: &Path) -> Option<Paket> { gespeichert_mit(VERTRAUTE_SCHLUESSEL, art, ordner) }

/// Gibt es importierte eigene Bankdaten?
pub fn eigene_da(ordner: &Path) -> bool { ordner.join(Art::Eigene.datei()).exists() }

/// Alle importierten eigenen Bankdaten löschen; Bankliste, Designs und Logos bleiben.
pub fn eigene_loeschen(ordner: &Path) -> Result<(), Fehler> {
    match std::fs::remove_file(ordner.join(Art::Eigene.datei())) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Fehler::Speichern(e.to_string())),
        _ => Ok(()),
    }
}

/// Gibt es importierte Logos?
pub fn logos_da(ordner: &Path) -> bool { ordner.join(Art::Logos.datei()).exists() }

/// Importierte Logos löschen, auch die daraus schon ausgepackten in `ziel`; eingebaute Logos bleiben.
/// Danach gehört der Ordner neu angemeldet (`logos_bereitstellen`).
pub fn logos_loeschen(ordner: &Path, ziel: &Path) -> Result<(), Fehler> {
    let paket = ordner.join(Art::Logos.datei());
    let namen: Vec<String> = Lager::oeffnen(&paket).map(|l| l.namen().map(String::from).collect()).unwrap_or_default();
    match std::fs::remove_file(&paket) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(Fehler::Speichern(e.to_string())),
        _ => {}
    }
    for n in namen { let _ = std::fs::remove_file(ziel.join(n)); }
    Ok(())
}

/// Stand aus dem Kopf der gespeicherten Datei, nur zur Anzeige (ungeprüft).
pub fn stand_der_datei(art: Art, ordner: &Path) -> Option<String> {
    use std::io::Read;
    let mut kopf = [0u8; 256];
    let mut n = std::fs::File::open(ordner.join(art.datei())).ok()?.read(&mut kopf).ok()?;
    if kopf.starts_with(&[0x1f, 0x8b]) {
        let datei = std::fs::File::open(ordner.join(art.datei())).ok()?;
        n = flate2::read::GzDecoder::new(datei).read(&mut kopf).ok()?;
    }
    let text = String::from_utf8_lossy(&kopf[..n]);
    let mut z = text.lines();
    let erste = z.next()?;
    (erste == art.kopf() || (art == Art::Logos && erste == crate::logolager::KOPF)).then_some(())?;
    z.next()?.strip_prefix("stand: ").map(|s| s.trim().to_string())
}

/// Eine Paketdatei importieren: Aufbau und Unterschrift prüfen, nicht älter als der vorhandene Stand,
/// bei fehlender Unterschrift `bestaetigen` fragen, dann im Datenordner ablegen. `eingebaut` ist der
/// Stand der mit dem Programm gelieferten Bankdaten. Eigene Bankdaten haben keinen Mindeststand; sie
/// werden mit schon vorhandenen eigenen Dateien zusammengeführt (gleicher Name ersetzt).
pub fn importieren_mit(schluessel: &[&str], inhalt: &[u8], ordner: &Path, eingebaut: &str, bestaetigen: impl FnOnce(&Paket) -> bool) -> Result<Paket, Fehler> {
    let paket = pruefen(inhalt, schluessel)?;
    if paket.art == Art::Logos && !paket.dateien.iter().all(|(_, t)| bild_sicher(t)) { return Err(Fehler::Format); }
    if paket.art == Art::Logos { logos_umstellen(schluessel, ordner); }
    let lager = (paket.art == Art::Logos).then(|| Lager::oeffnen(&ordner.join(Art::Logos.datei()))).flatten();
    let bisher = if paket.art == Art::Logos { None } else { gespeichert_mit(schluessel, paket.art, ordner) };
    if paket.art != Art::Eigene {
        let mut grenze = bisher.as_ref().map(|p| p.stand.clone()).or_else(|| lager.as_ref().map(|l| l.stand.clone())).unwrap_or_default();
        if paket.art == Art::Bankdaten && eingebaut > grenze.as_str() { grenze = eingebaut.to_string(); }
        if paket.stand < grenze { return Err(Fehler::Veraltet); }
    }
    if paket.vertrauen == Vertrauen::Unsigniert && !bestaetigen(&paket) { return Err(Fehler::Abgelehnt); }
    std::fs::create_dir_all(ordner).map_err(|e| Fehler::Speichern(e.to_string()))?;
    // Eigene Bankdateien und Logos ergänzen den Bestand (z. B. Land für Land). Große Pakete liegen komprimiert.
    let ablage = match paket.art {
        Art::Eigene => zusammenfuehren(bisher, &paket),
        Art::Logos => crate::logolager::packen(lager.as_ref(), &paket.stand, &paket.quelle, &paket.dateien, Art::Logos.hoechstens())
            .map_err(|e| Fehler::Speichern(e.to_string()))?.ok_or(Fehler::ZuGross)?,
        Art::Designs | Art::Vorlagen => komprimiert(inhalt).map_err(|e| Fehler::Speichern(e.to_string()))?,
        Art::Bankdaten => inhalt.to_vec(),
    };
    // Größer würde die Datei beim nächsten Start nicht mehr gelesen.
    if ablage.len() > paket.art.hoechstens() + 4096 { return Err(Fehler::ZuGross); }
    schreiben(&ordner.join(paket.art.datei()), &ablage)?;
    Ok(paket)
}

fn komprimiert(inhalt: &[u8]) -> std::io::Result<Vec<u8>> {
    use std::io::Write;
    let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::default());
    z.write_all(inhalt)?;
    z.finish()
}

/// Neue Dateien über die schon gespeicherten legen; gleicher Name ersetzt.
fn zusammenfuehren(bisher: Option<Paket>, neu: &Paket) -> Vec<u8> {
    let mut dateien: Vec<&(String, String)> = bisher.as_ref().map(|p| p.dateien.iter().collect()).unwrap_or_default();
    dateien.retain(|(n, _)| !neu.dateien.iter().any(|(m, _)| m == n));
    dateien.extend(neu.dateien.iter());
    dateien.sort();
    let mut out = format!("{}\nstand: {}\nquelle: {}\n", neu.art.kopf(), neu.stand, neu.quelle);
    for (name, text) in dateien {
        out.push_str(&format!("=== {name}\n{text}"));
        if !text.ends_with('\n') { out.push('\n'); }
    }
    out.into_bytes()
}

/// Eingebettete Rasterbilder sind die einzigen Verweise neben „#…“, die ein Logo haben darf.
const RASTER: [&str; 5] = ["data:image/png;base64,", "data:image/jpeg;base64,", "data:image/jpg;base64,", "data:image/gif;base64,", "data:image/webp;base64,"];

fn verweis_sicher(v: &str) -> bool {
    let v = v.trim();
    v.starts_with('#') || RASTER.iter().any(|p| v.get(..p.len()).is_some_and(|a| a.eq_ignore_ascii_case(p)))
}

/// Jedes `url(…)` zeigt in das Bild selbst.
fn urls_sicher(s: &str) -> bool {
    s.to_ascii_lowercase().split("url(").skip(1).all(|rest| verweis_sicher(rest.trim_start().trim_start_matches(['"', '\'']).trim_start()))
}

/// Stilangaben: kein Nachladen und keine Maskierungen, mit denen sich `url` oder `@import` verstecken ließen.
fn css_sicher(s: &str) -> bool { !s.contains('\\') && !s.to_ascii_lowercase().contains("@import") && urls_sicher(s) }

/// Ein Logo ist fremder Inhalt. Angenommen wird nur ein reines Bild: keine Skripte, keine Verweise
/// nach außen (`href`, `url()`), keine DTD und damit keine eigenen XML-Entitäten.
fn bild_sicher(svg: &str) -> bool {
    use resvg::usvg::roxmltree;
    const XLINK: &str = "http://www.w3.org/1999/xlink";
    const XML: &str = "http://www.w3.org/XML/1998/namespace";
    // Ohne DTD-Erlaubnis (Voreinstellung) scheitert jede Datei mit `<!DOCTYPE>`.
    let Ok(doc) = roxmltree::Document::parse(svg) else { return false };
    doc.descendants().all(|n| {
        if n.is_pi() { return false; }
        if !n.is_element() { return true; }
        let element = n.tag_name().name().to_ascii_lowercase();
        if element.starts_with("animate") || matches!(element.as_str(), "script" | "foreignobject" | "iframe" | "audio" | "video" | "object" | "embed" | "set" | "handler" | "listener") { return false; }
        if element == "style" && !css_sicher(&n.descendants().filter(|c| c.is_text()).filter_map(|c| c.text()).collect::<String>()) { return false; }
        n.attributes().all(|a| {
            let name = a.name().to_ascii_lowercase();
            if name.starts_with("on") { return false; }
            match a.namespace() {
                // Angaben der Zeichenprogramme wirken beim Darstellen nicht.
                Some(ns) if ns != XLINK && ns != XML => true,
                _ if name == "base" => false,
                _ if name == "href" => verweis_sicher(a.value()),
                _ if name == "style" => css_sicher(a.value()),
                _ => urls_sicher(a.value()) && !(a.value().contains('\\') && a.value().contains('(')),
            }
        })
    })
}

/// Sammeldatei der Logo-Werkstatt (ein SVG, je Logo eine Ebene `<g class="logo">` mit einem
/// `<svg viewBox>`; der Ebenenname ist der Logoname) als Logo-Paket.
fn logobogen_zu_paket(name: &str, inhalt: &[u8], jetzt: &str) -> Result<Vec<u8>, Fehler> {
    use resvg::usvg::roxmltree;
    let inhalt = crate::wappen::entpackt(inhalt, Art::Logos.hoechstens()).map_err(|zu_gross| if zu_gross { Fehler::ZuGross } else { Fehler::Format })?;
    let text = std::str::from_utf8(&inhalt).map_err(|_| Fehler::Format)?;
    let doc = roxmltree::Document::parse(text).map_err(|_| Fehler::Format)?;
    let quelle: String = name.chars().filter(|c| !c.is_control()).take(200).collect();
    let mut out = format!("{}\nstand: {}\nquelle: {}\n", Art::Logos.kopf(), jetzt, quelle);
    let mut namen = std::collections::HashSet::new();
    for ebene in doc.descendants().filter(|n| n.has_tag_name("g") && n.attribute("class") == Some("logo")) {
        let Some(logo) = ebene.attribute(("http://www.inkscape.org/namespaces/inkscape", "label")) else { continue };
        let datei = format!("{}.svg", logo.trim());
        let Some(svg) = ebene.children().find(|c| c.has_tag_name("svg")) else { continue };
        let Some((bild, _, _)) = crate::wappen::eigenstaendig(text, svg) else { continue };
        if !Art::Logos.name_ok(&datei) || !bild_sicher(&bild) || !namen.insert(datei.clone()) { continue; }
        // „=== “ am Zeilenanfang trennt die Teile des Pakets und darf im Bild nicht vorkommen.
        out.push_str(&format!("=== {datei}\n{}\n", bild.replace("\n=== ", "\n==&#61; ")));
    }
    if namen.is_empty() { return Err(Fehler::Format); }
    Ok(out.into_bytes())
}

/// Aus einer gewählten Datei den Inhalt eines Pakets machen: Pakete bleiben, wie sie sind; die
/// Sammel-SVG der Logo-Werkstatt wird zum Logo-Paket, eine einzelne `.md`-Länderdatei oder
/// `bins.csv` zu eigenen Bankdaten.
pub fn datei_zu_paket(name: &str, inhalt: &[u8], jetzt: &str) -> Result<Vec<u8>, Fehler> {
    if inhalt.starts_with(b"cardfold-") { return Ok(inhalt.to_vec()); }
    let name = name.to_lowercase();
    if name.ends_with(".svg") || name.ends_with(".svgz") { return logobogen_zu_paket(&name, inhalt, jetzt); }
    if inhalt.len() > Art::Eigene.hoechstens() { return Err(Fehler::ZuGross); }
    if !Art::Eigene.name_ok(&name) { return Err(Fehler::Format); }
    let text = std::str::from_utf8(inhalt).map_err(|_| Fehler::Format)?;
    if text.lines().any(|z| z.starts_with("=== ")) { return Err(Fehler::Format); }
    let mut out = format!("{}\nstand: {}\nquelle: {}\n=== {}\n{}", Art::Eigene.kopf(), jetzt, name, name, text);
    if !text.ends_with('\n') { out.push('\n'); }
    Ok(out.into_bytes())
}

pub fn importieren(inhalt: &[u8], ordner: &Path, eingebaut: &str, bestaetigen: impl FnOnce(&Paket) -> bool) -> Result<Paket, Fehler> {
    importieren_mit(VERTRAUTE_SCHLUESSEL, inhalt, ordner, eingebaut, bestaetigen)
}

/// Die nachgeladenen Designdateien (`banks_*.json`) als Text, nach Namen sortiert.
pub fn designs_mit(schluessel: &[&str], ordner: &Path) -> Vec<String> {
    let Some(mut p) = gespeichert_mit(schluessel, Art::Designs, ordner) else { return vec![] };
    p.dateien.sort();
    p.dateien.into_iter().map(|(_, t)| t).collect()
}

/// Zusätzliche Bankdateien: zuerst die fest eingebauten privaten (`eingebaut` aus der erzeugten logos.rs, im
/// öffentlichen Bau leer), dann die importierten, die bei gleicher Bank vorgehen.
pub fn designs(eingebaut: &str, ordner: &Path) -> Vec<String> {
    let mut v: Vec<String> = eingebaut.replace("\r\n", "\n").split("\n=== ").skip(1).filter_map(|t| t.split_once('\n')).map(|(_, j)| j.to_string()).collect();
    v.extend(designs_mit(VERTRAUTE_SCHLUESSEL, ordner));
    v
}

/// Ein Logo-Paket früherer Fassungen (unkomprimierte Textdatei) ins neue Format bringen.
fn logos_umstellen(schluessel: &[&str], ordner: &Path) {
    let datei = ordner.join(Art::Logos.datei());
    if Lager::oeffnen(&datei).is_some() { return; }
    let Some(p) = gespeichert_mit(schluessel, Art::Logos, ordner) else { return };
    if let Ok(Some(b)) = crate::logolager::packen(None, &p.stand, &p.quelle, &p.dateien, Art::Logos.hoechstens()) { let _ = schreiben(&datei, &b); }
}

/// Logoordner anmelden, beim Start und nach einem Import: Die Logos bleiben gepackt, `logolager::logo_datei` holt
/// sie bei Bedarf. Gibt die Zahl der aufgeräumten Dateien zurück.
pub fn logos_bereitstellen_mit(schluessel: &[&str], eingebaut: crate::logolager::Eingebaut, ordner: &Path, ziel: &Path) -> std::io::Result<usize> {
    logos_umstellen(schluessel, ordner);
    crate::logolager::anmelden(eingebaut, &ordner.join(Art::Logos.datei()), ziel)
}

pub fn logos_bereitstellen(eingebaut: crate::logolager::Eingebaut, ordner: &Path, ziel: &Path) -> std::io::Result<usize> {
    logos_bereitstellen_mit(VERTRAUTE_SCHLUESSEL, eingebaut, ordner, ziel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn ordner(name: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("cardfold-datenpaket-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    /// Werkzeug: aus einem eigenen Logoordner ein Logo-Paket für die anderen Geräte machen und zur Probe importieren.
    /// `CARDFOLD_LOGOORDNER=… CARDFOLD_PAKET=….paket cargo test logopaket_aus_ordner -- --ignored --nocapture`
    #[test]
    #[ignore = "braucht einen Logoordner"]
    fn logopaket_aus_ordner() {
        let von = std::path::PathBuf::from(std::env::var_os("CARDFOLD_LOGOORDNER").expect("CARDFOLD_LOGOORDNER"));
        let nach = std::path::PathBuf::from(std::env::var_os("CARDFOLD_PAKET").expect("CARDFOLD_PAKET"));
        let mut namen: Vec<String> = std::fs::read_dir(&von).unwrap().filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| n.ends_with(".svg") && !n.starts_with("wappen ") && !n.contains(" alt vom ")).collect();
        namen.sort();
        let stand = chrono::Local::now().format("%Y-%m-%dT%H:%M");
        let mut out = format!("{}\nstand: {stand}\nquelle: eigener Logoordner\n", Art::Logos.kopf());
        let (mut drin, mut weg) = (vec![], vec![]);
        for n in namen {
            let text = std::fs::read_to_string(von.join(&n)).unwrap_or_default().trim_start_matches('\u{feff}').replace("\r\n", "\n");
            if !Art::Logos.name_ok(&n) || !bild_sicher(&text) || text.contains("\n=== ") { weg.push(n); continue; }
            out.push_str(&format!("=== {n}\n{}\n", text.trim_end_matches('\n')));
            drin.push(n);
        }
        // Ein abgelehntes Logo fehlte sonst still auf iPad und iPhone (meist eine DTD: aus der Datei nehmen)
        assert!(weg.is_empty(), "abgelehnt: {weg:?}");
        let dir = ordner("logoordner");
        let p = importieren(out.as_bytes(), &dir, "", |_| true).unwrap();
        assert_eq!(p.dateien.len(), drin.len());
        let ziel = dir.join("logos");
        logos_bereitstellen(&[], &dir, &ziel).unwrap();
        println!("gepackt {} Bytes", std::fs::metadata(dir.join("logos.paket")).unwrap().len());
        for n in &drin {
            let t = std::fs::read_to_string(crate::logolager::logo_datei(&ziel, n.trim_end_matches(".svg")).unwrap()).unwrap();
            assert!(resvg::usvg::Tree::from_str(&t, &Default::default()).is_ok(), "{n}");
        }
        std::fs::write(&nach, &out).unwrap();
        println!("{} Logos, {} Bytes; abgelehnt {}: {weg:?}", drin.len(), out.len(), weg.len());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Schlüsselpaar nur für die Tests, nirgends sonst gültig.
    fn schluessel() -> minisign::KeyPair { minisign::KeyPair::generate_unencrypted_keypair().unwrap() }

    /// Wie `paket_bauen.py`: Inhalt, Zeilenumbruch, Marke, Signatur.
    fn signiert(kp: &minisign::KeyPair, roh: &str) -> Vec<u8> {
        let sig = minisign::sign(Some(&kp.pk), &kp.sk, Cursor::new(roh.as_bytes()), Some("test"), Some("test")).unwrap().to_string();
        let mut out = roh.as_bytes().to_vec();
        out.extend_from_slice(MARKE);
        out.extend_from_slice(sig.as_bytes());
        out
    }

    const BANKEN: &str = "cardfold-bankdaten 1\nstand: 2026-12-20T10:00\n=== de.md\n# Probeland\n=== bins.csv\n400005;visa;credit;;x\n";
    const DESIGNS: &str = "cardfold-designs 1\nstand: 2026-12-20T10:00\n=== banks_neu.json\n{\"country\":\"DE\",\"banks\":[]}\n";
    const EIGENE: &str = "cardfold-eigene 1\nstand: 2026-12-27T08:00\nquelle: de-meine.md\n=== de-meine.md\n## meine-bank\n| Feld | Wert | Status | Geprüft | Quelle | Anmerkung |\n|---|---|---|---|---|---|\n| name | Meine Bank | belegt | 27.12.2026 | https://example.org |  |\n";
    const LOGOS: &str = "cardfold-logos 1\nstand: 2026-12-20T10:00\n=== muster.svg\n<svg xmlns=\"http://www.w3.org/2000/svg\"/>\n";

    #[test]
    fn trennen_und_signatur() {
        // Beispiel aus der Dokumentation von minisign-verify (signierter Inhalt: „test“)
        let schluessel = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
        let signatur = "untrusted comment: signature from minisign secret key
RUQf6LRCGA9i559r3g7V1qNyJDApGip8MfqcadIgT9CuhV3EMhHoN1mGTkUidF/z7SrlQgXdy8ofjb7bNJJylDOocrCo8KLzZwo=
trusted comment: timestamp:1556193335\tfile:test
y/rUw2y8/hOUYjZU71eHp/Wo1KZ40fGy2VJEDl34XMJM+TX48Ss/17u3IvIfbVR1FkZZSNCisQbuQY+bHwhEBg==";
        let datei = format!("test\n=== signatur\n{signatur}");
        let (roh, sig) = trennen(datei.as_bytes()).unwrap();
        assert_eq!(roh, b"test");
        assert_eq!(signatur_pruefen(roh, sig, schluessel), Ok(()));
        assert_eq!(signatur_pruefen(b"Test", sig, schluessel), Err(Fehler::Signatur));
        assert!(trennen(b"ohne Signatur").is_none());
    }

    #[test]
    fn aufbau_aller_arten() {
        for (text, art, n) in [(BANKEN, Art::Bankdaten, 2), (DESIGNS, Art::Designs, 1), (LOGOS, Art::Logos, 1)] {
            let p = aufbau(text.as_bytes()).unwrap();
            assert_eq!((p.art, p.stand.as_str(), p.dateien.len()), (art, "2026-12-20T10:00", n));
        }
        assert_eq!(aufbau(b"etwas anderes").err(), Some(Fehler::Format));
        assert_eq!(aufbau(b"cardfold-logos 1\nstand: x y\n=== a.svg\n<svg/>\n").err(), Some(Fehler::Format), "Stand mit Leerzeichen");
        assert_eq!(aufbau(b"cardfold-logos 1\nstand: 2026-12-20\n").err(), Some(Fehler::Format), "ohne Dateien");
        let doppelt = LOGOS.to_string() + "=== muster.svg\n<svg/>\n";
        assert_eq!(aufbau(doppelt.as_bytes()).err(), Some(Fehler::Format), "Name doppelt");
        let kaputt = DESIGNS.replace("{\"country\":\"DE\",\"banks\":[]}", "{kaputt");
        assert_eq!(aufbau(kaputt.as_bytes()).err(), Some(Fehler::Format), "Designs müssen JSON sein");
    }

    #[test]
    fn gefaehrliche_namen_werden_abgelehnt() {
        for name in ["../x.svg", "..\\x.svg", "a/b.svg", "C:x.svg", ".versteckt.svg", "con.svg", "NUL.svg", "a..b.svg", "a|b.svg", "x.png", ".svg."] {
            let text = format!("cardfold-logos 1\nstand: 2026-12-20\n=== {name}\n<svg/>\n");
            assert_eq!(aufbau(text.as_bytes()).err(), Some(Fehler::Format), "{name}");
        }
        for name in ["adac gold.svg", "wappen pe.svg", "bank-x_1.svg", "Äpfel.svg"] {
            let text = format!("cardfold-logos 1\nstand: 2026-12-20\n=== {name}\n<svg/>\n");
            assert!(aufbau(text.as_bytes()).is_ok(), "{name}");
        }
        let design = "cardfold-designs 1\nstand: 2026-12-20\n=== base_patterns.json\n{}\n";
        assert_eq!(aufbau(design.as_bytes()).err(), Some(Fehler::Format), "Grundmuster nur mit Programm-Update");
    }

    #[test]
    fn import_mit_echter_signatur() {
        let kp = schluessel();
        let pk = kp.pk.to_base64();
        let keys = [pk.as_str()];
        let dir = ordner("import");
        let datei = signiert(&kp, BANKEN);
        let nie = |_: &Paket| -> bool { panic!("signierte Pakete brauchen keine Rückfrage") };

        let p = importieren_mit(&keys, &datei, &dir, "", nie).unwrap();
        assert_eq!((p.art, p.stand.as_str(), p.vertrauen), (Art::Bankdaten, "2026-12-20T10:00", Vertrauen::Signiert));
        assert_eq!(gespeichert_mit(&keys, Art::Bankdaten, &dir).unwrap().stand, "2026-12-20T10:00");
        assert_eq!(stand_der_datei(Art::Bankdaten, &dir).as_deref(), Some("2026-12-20T10:00"));

        // verändert; Unterschrift eines Fremden; ohne vertraute Schlüssel
        let mut gefaelscht = datei.clone();
        let i = gefaelscht.windows(9).position(|w| w == b"400005;vi").unwrap();
        gefaelscht[i] = b'5';
        assert_eq!(importieren_mit(&keys, &gefaelscht, &dir, "", nie).err(), Some(Fehler::Signatur));
        let fremd = schluessel().pk.to_base64();
        assert_eq!(importieren_mit(&[fremd.as_str()], &datei, &dir, "", nie).err(), Some(Fehler::Signatur));
        assert_eq!(importieren_mit(&[], &datei, &dir, "", nie).err(), Some(Fehler::Signatur));

        // mehrere Betreuer: es genügt ein passender Schlüssel
        let neuer = signiert(&kp, &BANKEN.replace("2026-12-20", "2026-12-25"));
        assert_eq!(importieren_mit(&[fremd.as_str(), pk.as_str()], &neuer, &dir, "", nie).unwrap().stand, "2026-12-25T10:00");

        // älter als gespeichert oder als der eingebaute Stand
        let aelter = signiert(&kp, &BANKEN.replace("2026-12-20", "2026-12-01"));
        assert_eq!(importieren_mit(&keys, &aelter, &dir, "", nie).err(), Some(Fehler::Veraltet));
        assert_eq!(importieren_mit(&keys, &datei, &ordner("leer"), "2026-12-21", nie).err(), Some(Fehler::Veraltet));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unsigniert_nur_nach_rueckfrage() {
        let dir = ordner("unsigniert");
        let mut gefragt = 0;
        let abgelehnt = importieren_mit(&[], LOGOS.as_bytes(), &dir, "", |p| {
            gefragt += 1;
            assert_eq!((p.vertrauen, p.art), (Vertrauen::Unsigniert, Art::Logos));
            false
        });
        assert_eq!((abgelehnt.err(), gefragt), (Some(Fehler::Abgelehnt), 1));
        assert!(!dir.join("logos.paket").exists(), "abgelehnt heißt: nichts gespeichert");

        let p = importieren_mit(&[], LOGOS.as_bytes(), &dir, "", |_| true).unwrap();
        assert_eq!(p.vertrauen, Vertrauen::Unsigniert);
        assert_eq!(gespeichert_mit(&[], Art::Logos, &dir).unwrap().dateien.len(), 1);

        // Aufbau und Stand werden auch ohne Unterschrift streng geprüft
        assert_eq!(importieren_mit(&[], b"irgendwas", &dir, "", |_| true).err(), Some(Fehler::Format));
        let aelter = LOGOS.replace("2026-12-20", "2026-12-01");
        assert_eq!(importieren_mit(&[], aelter.as_bytes(), &dir, "", |_| true).err(), Some(Fehler::Veraltet));

        // eine angehängte, aber ungültige Unterschrift gilt nicht als „ohne Unterschrift“
        let kaputt = format!("{LOGOS}\n=== signatur\nmüll");
        assert_eq!(importieren_mit(&[], kaputt.as_bytes(), &dir, "", |_| true).err(), Some(Fehler::Signatur));

        // angegebene Quelle wird gelesen
        let mit = LOGOS.replace("stand: 2026-12-20T10:00\n", "stand: 2026-12-20T10:00\nquelle: https://github.com/physikalis/cardfold-bankdaten\n");
        assert_eq!(aufbau(mit.as_bytes()).unwrap().quelle, "https://github.com/physikalis/cardfold-bankdaten");
        assert_eq!(aufbau(LOGOS.as_bytes()).unwrap().quelle, "");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn designs_und_logos_werden_angewendet() {
        let kp = schluessel();
        let pk = kp.pk.to_base64();
        let keys = [pk.as_str()];
        let dir = ordner("anwenden");
        importieren_mit(&keys, &signiert(&kp, DESIGNS), &dir, "", |_| false).unwrap();
        importieren_mit(&keys, &signiert(&kp, LOGOS), &dir, "", |_| false).unwrap();

        assert_eq!(designs_mit(&keys, &dir), vec!["{\"country\":\"DE\",\"banks\":[]}\n".to_string()]);
        assert!(std::fs::read(dir.join("designs.paket")).unwrap().starts_with(&[0x1f, 0x8b]), "Designs liegen komprimiert");
        assert_eq!([Art::Designs, Art::Logos].map(|a| stand_der_datei(a, &dir)), [Some("2026-12-20T10:00".to_string()), Some("2026-12-20T10:00".to_string())]);
        let ziel = ordner("logos");
        std::fs::write(ziel.join("muster.svg"), "alt").unwrap();
        assert_eq!(logos_bereitstellen_mit(&keys, &[], &dir, &ziel).unwrap(), 1, "das veraltete weicht");
        let bild = crate::logolager::logo_datei(&ziel, "muster").unwrap();
        assert_eq!(std::fs::read_to_string(bild).unwrap(), "<svg xmlns=\"http://www.w3.org/2000/svg\"/>\n");
        assert_eq!(logos_bereitstellen_mit(&keys, &[], &dir, &ziel).unwrap(), 0, "nichts Neues");
        // eine Datei der falschen Art unter dem Namen einer anderen wird nicht angenommen
        std::fs::copy(dir.join("logos.paket"), dir.join("designs.paket")).unwrap();
        assert!(designs_mit(&keys, &dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&ziel);
    }

    /// Das Textpaket früherer Fassungen wird beim Start umgestellt; kein Logo geht verloren.
    #[test]
    fn altes_logopaket_wird_umgestellt() {
        let dir = ordner("umstellen");
        let ziel = dir.join("logos");
        std::fs::write(dir.join("logos.paket"), LOGOS).unwrap();
        logos_bereitstellen_mit(&[], &[("zweites.svg", b"zwei")], &dir, &ziel).unwrap();
        assert!(std::fs::read(dir.join("logos.paket")).unwrap().starts_with(crate::logolager::KOPF.as_bytes()));
        assert_eq!(crate::logolager::logo_namen(&ziel), ["muster", "zweites"]);
        let bild = crate::logolager::logo_datei(&ziel, "muster").unwrap();
        assert!(std::fs::read_to_string(bild).unwrap().starts_with("<svg"));
        assert_eq!(stand_der_datei(Art::Logos, &dir).as_deref(), Some("2026-12-20T10:00"));
        // ein späterer Import ergänzt das umgestellte Paket
        importieren_mit(&[], LOGOS.replace("muster", "neu").as_bytes(), &dir, "", |_| true).unwrap();
        assert_eq!(gespeichert_mit(&[], Art::Logos, &dir).unwrap().dateien.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn eigene_bankdaten_ergaenzen_und_haben_keinen_mindeststand() {
        let dir = ordner("eigene");
        let ok = importieren_mit(&[], EIGENE.as_bytes(), &dir, "2099-01-01", |_| true).unwrap();
        assert_eq!((ok.art, ok.dateien.len()), (Art::Eigene, 1));
        // ein zweiter Import mit anderem Namen kommt dazu, älterer Stand stört nicht
        let zweite = datei_zu_paket("ES.md", b"## andere-bank\n", "2026-01-01T00:00").unwrap();
        importieren_mit(&[], &zweite, &dir, "2099-01-01", |_| true).unwrap();
        // gleicher Name ersetzt
        let ersatz = datei_zu_paket("de-meine.md", b"## meine-bank-neu\n", "2026-12-28T09:00").unwrap();
        importieren_mit(&[], &ersatz, &dir, "", |_| true).unwrap();
        assert!(eigene_da(&dir));
        let p = gespeichert_mit(&[], Art::Eigene, &dir).unwrap();
        let namen: Vec<&str> = p.dateien.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(namen, ["de-meine.md", "es.md"]);
        assert!(p.dateien[0].1.contains("meine-bank-neu") && !p.dateien[0].1.contains("Meine Bank"));
        eigene_loeschen(&dir).unwrap();
        assert!(!eigene_da(&dir) && gespeichert_mit(&[], Art::Eigene, &dir).is_none());
        eigene_loeschen(&dir).unwrap(); // schon weg: kein Fehler
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn einzelne_dateien_werden_verpackt() {
        let p = datei_zu_paket("PE.MD", "## x\n".as_bytes(), "2026-12-28T09:00").unwrap();
        let a = aufbau(&p).unwrap();
        assert_eq!((a.art, a.stand.as_str(), a.dateien[0].0.as_str(), a.quelle.as_str()), (Art::Eigene, "2026-12-28T09:00", "pe.md", "pe.md"));
        assert!(datei_zu_paket("bins.csv", b"400005;visa\n", "2026-12-28T09:00").is_ok());
        // ein vollständiges Paket bleibt unverändert
        assert_eq!(datei_zu_paket("egal.paket", BANKEN.as_bytes(), "x").unwrap(), BANKEN.as_bytes());
        for schlecht in ["x.md", "../de.md", "de/x.md", "d.md", "DE_x.md", "de-.md", "notizen.txt", "logo.svg", "con.md"] {
            assert_eq!(datei_zu_paket(schlecht, b"## x\n", "x").err(), Some(Fehler::Format), "{schlecht}");
        }
        assert_eq!(datei_zu_paket("de.md", "a\n=== bins.csv\nb".as_bytes(), "x").err(), Some(Fehler::Format), "eingeschleuster Abschnitt");
        assert_eq!(datei_zu_paket("de.md", &[0xff, 0xfe], "x").err(), Some(Fehler::Format), "kein UTF-8");
    }

    /// Die Obergrenze gilt für jede Paketart, und zu große Dateien heißen auch so (nicht „falsches Format“).
    #[test]
    fn grosse_pakete_jeder_art() {
        let design = |fuell: usize| format!("cardfold-designs 1\nstand: 2026-12-30\n=== banks_xx.json\n{{\"x\":\"{}\"}}\n", "a".repeat(fuell));
        assert_eq!(aufbau(design(30 << 20).as_bytes()).unwrap().dateien.len(), 1, "30 MB Designs");
        assert_eq!(aufbau(design(Art::Designs.hoechstens()).as_bytes()).err(), Some(Fehler::ZuGross));
        assert_eq!(datei_zu_paket("de.md", &vec![b' '; Art::Eigene.hoechstens() + 1], "x").err(), Some(Fehler::ZuGross));
        for art in Art::ALLE { assert_eq!(art.hoechstens() as u64, crate::wappen::MAX_BYTES); }
    }

    /// Ende zu Ende mit den echten, vom GitHub-Arbeitsablauf gebauten Paketen:
    /// `CARDFOLD_PAKETE=<Ordner mit bankdaten.paket, designs.paket, vorlagen.paket> cargo test --bin Cardfold echte_pakete -- --ignored`
    #[test]
    #[ignore]
    fn echte_pakete_ende_zu_ende() {
        let quelle = std::path::PathBuf::from(std::env::var("CARDFOLD_PAKETE").expect("CARDFOLD_PAKETE fehlt"));
        let dir = ordner("ende");
        let eingebaut = crate::bankdaten::Bankdaten::eingebaut();
        for art in [Art::Bankdaten, Art::Designs, Art::Vorlagen] {
            let bytes = std::fs::read(quelle.join(art.datei())).unwrap();
            let p = importieren(&bytes, &dir, &eingebaut.stand, |_| panic!("signierte Pakete brauchen keine Rückfrage")).unwrap();
            assert_eq!((p.art, p.vertrauen), (art, Vertrauen::Signiert));
            println!("{:?}: Stand {}, {} Dateien", art, p.stand, p.dateien.len());
        }
        // Bankdaten: so viele Banken wie eingebaut, Stand mindestens der eingebaute
        let daten = crate::bankdaten::laden(Some(&dir));
        assert!(daten.banken.len() >= eingebaut.banken.len() && daten.stand >= eingebaut.stand, "{} {}", daten.banken.len(), daten.stand);
        // Designs: gleiche Zahl Banken und Produkte wie eingebaut
        let tpl = crate::templates::Templates::load_mit(&designs("", &dir));
        let alt = crate::templates::Templates::load();
        assert_eq!(tpl.banks.len(), alt.banks.len());
        // Vorlagen: jede Datei muss sich als Ausweisvorlage lesen lassen
        let v = gespeichert(Art::Vorlagen, &dir).unwrap();
        assert!(v.dateien.len() >= 180);
        for (name, text) in &v.dateien {
            assert!(crate::vorlagen::Vorlage::lesen(text).is_some(), "{name} ist keine Ausweisvorlage");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn logo_sammeldatei_wird_zerlegt_und_ergaenzt() {
        let bogen = |ebenen: &str| format!(r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" viewBox="0 0 1000 1000">{ebenen}</svg>"##);
        let ebene = |name: &str, farbe: &str| format!(r##"<g class="logo" inkscape:groupmode="layer" inkscape:label="{name}" style="display:none"><desc>Quelle</desc><svg xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 40 10" x="0" y="375" width="1000" height="250"><defs><path id="L0-a" d="M0 0h10v10z"/></defs><use xlink:href="#L0-a" fill="{farbe}"/></svg></g>"##);
        let dir = ordner("logobogen");
        let aus = dir.join("aus");
        std::fs::create_dir_all(&aus).unwrap();
        let erst = datei_zu_paket("logos_alle.svg", bogen(&(ebene("muster bank", "#f00") + &ebene("../boese", "#f00"))).as_bytes(), "2026-12-28T10:00").unwrap();
        let p = importieren_mit(&[], &erst, &dir, "", |_| true).unwrap();
        assert_eq!((p.art, p.dateien.len()), (Art::Logos, 1), "ungültige Namen bleiben weg");
        assert!(p.dateien[0].1.contains(r#"width="40" height="10""#), "Größe des Ausschnitts: {}", p.dateien[0].1);
        assert!(resvg::usvg::Tree::from_str(&p.dateien[0].1, &resvg::usvg::Options::default()).unwrap().root().has_children(), "eigenständig darstellbar");
        let dann = datei_zu_paket("logos_alle.svg", bogen(&ebene("zweite", "#00f")).as_bytes(), "2026-12-28T11:00").unwrap();
        importieren_mit(&[], &dann, &dir, "", |_| true).unwrap();
        logos_bereitstellen_mit(&[], &[], &dir, &aus).unwrap();
        assert_eq!(crate::logolager::logo_namen(&aus), ["muster bank", "zweite"], "früher importierte bleiben");
        assert!(!aus.join("zweite.svg").exists(), "gepackt, bis es gebraucht wird");
        assert!(crate::logolager::logo_datei(&aus, "muster bank").is_some() && crate::logolager::logo_datei(&aus, "zweite").is_some());
        // Löschen: Paket und ausgepackte Logos weg, Fremdes bleibt; ein kleineres Paket lässt sich danach importieren
        std::fs::write(aus.join("fremd.svg"), "x").unwrap();
        let daten = dir.as_path();
        assert!(logos_da(daten));
        logos_loeschen(daten, &aus).unwrap();
        logos_bereitstellen(&[], daten, &aus).unwrap();
        assert!(!logos_da(daten) && crate::logolager::logo_namen(&aus) == ["fremd"]);
        logos_loeschen(daten, &aus).unwrap();
        assert_eq!(datei_zu_paket("x.svg", bogen("").as_bytes(), "2026-12-28T10:00").err(), Some(Fehler::Format), "ohne Logo-Ebenen");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn logos_mit_fremden_inhalten_werden_abgewiesen() {
        let svg = |inhalt: &str| format!(r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 10 10">{inhalt}</svg>"##);
        for gut in [
            r##"<defs><linearGradient id="a"/></defs><rect width="1" height="1" fill="url(#a)"/>"##, r##"<use xlink:href="#a"/>"##,
            r##"<image href="data:image/png;base64,AAAA"/>"##, r##"<style>.a{fill:url( '#a' )}</style>"##,
        ] { assert!(bild_sicher(&svg(gut)), "{gut}"); }
        let boese = [
            r##"<script>alert(1)</script>"##, r##"<rect onload="x()"/>"##, r##"<foreignObject/>"##, r##"<animate attributeName="href"/>"##,
            r##"<image href="https://example.org/a.png"/>"##, r##"<image xlink:href="file:///etc/passwd"/>"##, r##"<image href="bild.png"/>"##,
            r##"<image href="data:image/svg+xml;base64,AAAA"/>"##, r##"<use xlink:href="andere.svg#a"/>"##,
            r##"<rect fill="url(https://example.org/a#b)"/>"##, r##"<rect style="fill:url(//example.org/a)"/>"##,
            r##"<style>@import "a.css";</style>"##, r##"<style>rect{fill:url(a.svg)}</style>"##, r##"<style>rect{fill:u\72l(a)}</style>"##,
            r##"<g xml:base="https://example.org/"/>"##, r##"<?xml-stylesheet href="a.css"?>"##,
        ];
        for b in boese { assert!(!bild_sicher(&svg(b)), "{b}"); }
        assert!(!bild_sicher(r##"<!DOCTYPE svg [<!ENTITY a "b">]><svg xmlns="http://www.w3.org/2000/svg">&a;</svg>"##), "eigene XML-Entitäten");
        assert!(!bild_sicher(r##"<!DOCTYPE svg SYSTEM "http://example.org/x.dtd"><svg xmlns="http://www.w3.org/2000/svg"/>"##), "DTD");

        // Logo-Paket: ein unsicheres Bild lehnt das ganze Paket ab, nichts wird gespeichert.
        let dir = ordner("logos-boese");
        let paket = format!("cardfold-logos 1\nstand: 2026-12-28\n=== a.svg\n{}\n", svg("<script/>"));
        assert_eq!(importieren_mit(&[], paket.as_bytes(), &dir, "", |_| true).err(), Some(Fehler::Format));
        assert!(!dir.join("logos.paket").exists());

        // Sammeldatei: unsichere Ebenen bleiben weg.
        let ebene = |name: &str, inhalt: &str| format!(r##"<g class="logo" inkscape:label="{name}">{}</g>"##, svg(inhalt));
        let bogen = |ebenen: String| format!(r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape">{ebenen}</svg>"##);
        let gemischt = bogen(ebene("gut", "<rect width=\"1\" height=\"1\"/>") + &ebene("boese", "<script/>"));
        let p = aufbau(&datei_zu_paket("x.svg", gemischt.as_bytes(), "2026-12-28").unwrap()).unwrap();
        assert_eq!(p.dateien.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["gut.svg"]);
        assert_eq!(datei_zu_paket("x.svg", bogen(ebene("boese", "<script/>")).as_bytes(), "2026-12-28").err(), Some(Fehler::Format));
        let mit_dtd = format!(r##"<!DOCTYPE svg>{}"##, bogen(ebene("gut", "")));
        assert_eq!(datei_zu_paket("x.svg", mit_dtd.as_bytes(), "2026-12-28").err(), Some(Fehler::Format), "DTD");
        assert_eq!(datei_zu_paket("x.svg", &vec![b' '; Art::Logos.hoechstens() + 1], "2026-12-28").err(), Some(Fehler::ZuGross), "zu groß");

        // Gepackt (.svgz) gilt dasselbe; die Grenze zählt nach dem Entpacken.
        let packen = |b: &[u8]| {
            let mut g = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            std::io::Write::write_all(&mut g, b).unwrap();
            g.finish().unwrap()
        };
        let gepackt = packen(gemischt.as_bytes());
        let p = aufbau(&datei_zu_paket("x.svgz", &gepackt, "2026-12-28").unwrap()).unwrap();
        assert_eq!(p.dateien.len(), 1);
        assert_eq!(datei_zu_paket("x.svgz", &gepackt[..gepackt.len() / 2], "2026-12-28").err(), Some(Fehler::Format), "beschädigt");
        let bombe = packen(&vec![b' '; Art::Logos.hoechstens() + 1]);
        assert!(bombe.len() < 1024 * 1024);
        assert_eq!(datei_zu_paket("x.svgz", &bombe, "2026-12-28").err(), Some(Fehler::ZuGross), "entpackt zu groß");

        // Große Sammlungen (entpackt über 50 MB) werden angenommen und beim nächsten Start wieder gelesen.
        let gross = bogen(ebene("gross", &format!("<rect width=\"1\" height=\"1\"/><desc>{}</desc>", "x".repeat(60 << 20))));
        let paket = datei_zu_paket("x.svgz", &packen(gross.as_bytes()), "2026-12-29").unwrap();
        assert!(paket.len() > 60 << 20);
        importieren_mit(&[], &paket, &dir, "", |_| true).unwrap();
        assert_eq!(gespeichert_mit(&[], Art::Logos, &dir).unwrap().dateien[0].0, "gross.svg");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Mit der Logo-Werkstatt erzeugte Datei: `CARDFOLD_LOGOPAKET=<logos_alle.svgz>`.
    #[test]
    #[ignore]
    fn selbst_gesammeltes_logopaket() {
        let datei = std::env::var("CARDFOLD_LOGOPAKET").expect("CARDFOLD_LOGOPAKET fehlt");
        let roh = std::fs::read(&datei).unwrap();
        let bogen = String::from_utf8(crate::wappen::entpackt(&roh, ABSOLUT_HOECHSTENS).unwrap().into_owned()).unwrap();
        let ebenen = bogen.matches(r#"class="logo" inkscape:groupmode"#).count();
        let bytes = datei_zu_paket("logos_alle.svgz", &roh, "2026-12-28T10:00").unwrap();
        let dir = ordner("logosammler");
        let mut gefragt = 0;
        let p = importieren(&bytes, &dir, "", |_| { gefragt += 1; true }).unwrap();
        assert_eq!((p.art, p.vertrauen, gefragt), (Art::Logos, Vertrauen::Unsigniert, 1));
        let aus = dir.join("logos-aus");
        std::fs::create_dir_all(&aus).unwrap();
        logos_bereitstellen(&[], &dir, &aus).unwrap();
        let n = p.dateien.iter().filter(|(n, _)| crate::logolager::logo_datei(&aus, n.trim_end_matches(".svg")).is_some()).count();
        println!("{} Dateien im Paket, {n} ausgepackt", p.dateien.len());
        let opt = resvg::usvg::Options::default();
        let leer: Vec<&str> = p.dateien.iter().filter(|(_, t)| !resvg::usvg::Tree::from_str(t, &opt).is_ok_and(|b| b.root().has_children())).map(|(n, _)| n.as_str()).collect();
        assert!(leer.is_empty(), "nicht darstellbar: {leer:?}");
        assert!(p.dateien.len() > 90 && n == p.dateien.len() && n == ebenen, "{n} von {} ({ebenen} Ebenen)", p.dateien.len());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Werkzeug: Dateien nacheinander so importieren, wie es die Einstellungen tun, und jedes Logo und Design danach prüfen.
    /// `CARDFOLD_DATEIEN=<Datei|Datei|…> CARDFOLD_ABLAGE=<leerer Ordner>`; das Ergebnis gehört in den Datenordner eines anderen Cardfold.
    #[test]
    #[ignore = "braucht eigene Pakete"]
    fn pakete_ablegen() {
        let ziel = std::path::PathBuf::from(std::env::var_os("CARDFOLD_ABLAGE").expect("CARDFOLD_ABLAGE"));
        assert!(std::fs::read_dir(&ziel).unwrap().next().is_none(), "der Ordner muss leer sein");
        let jetzt = chrono::Local::now().format("%Y-%m-%dT%H:%M").to_string();
        for datei in std::env::var("CARDFOLD_DATEIEN").expect("CARDFOLD_DATEIEN").split('|').map(Path::new) {
            let name = datei.file_name().unwrap().to_str().unwrap();
            let p = importieren(&datei_zu_paket(name, &std::fs::read(datei).unwrap(), &jetzt).unwrap(), &ziel, "", |_| true).unwrap();
            println!("{name}: {:?}, Stand {}, {} Dateien", p.art, p.stand, p.dateien.len());
        }
        let (aus, opt) = (ordner("ablegen"), resvg::usvg::Options::default());
        let logos = logos_bereitstellen(&[], &ziel, &aus).unwrap();
        let namen = crate::logolager::logo_namen(&aus);
        let leer: Vec<&String> = namen.iter().filter(|n| !crate::logolager::logo_datei(&aus, n).and_then(|d| std::fs::read_to_string(d).ok())
            .is_some_and(|t| resvg::usvg::Tree::from_str(&t, &opt).is_ok_and(|b| b.root().has_children()))).collect();
        println!("{} Logos ({logos} bereitgestellt), nicht darstellbar: {leer:?}", namen.len());
        let vorher = crate::templates::Templates::load().banks.len();
        println!("Banken mit Design: {vorher} eingebaut, {} mit den Paketen", crate::templates::Templates::load_mit(&designs("", &ziel)).banks.len());
        let _ = std::fs::remove_dir_all(&aus);
        assert!(leer.is_empty());
    }

    #[test]
    fn vorlagen_paket_wird_gelesen() {
        let text = "cardfold-vorlagen 1\nstand: 2026-12-28T09:00\n=== de-reisepass.json\n{\"id\":\"de-reisepass\"}\n";
        let p = aufbau(text.as_bytes()).unwrap();
        assert_eq!((p.art, p.dateien.len()), (Art::Vorlagen, 1));
        assert_eq!(aufbau(text.replace("{\"id\":\"de-reisepass\"}", "{kaputt").as_bytes()).err(), Some(Fehler::Format));
        assert_eq!(aufbau(text.replace("de-reisepass.json", "../x.json").as_bytes()).err(), Some(Fehler::Format));
        assert_eq!(aufbau(text.replace("de-reisepass.json", "x.svg").as_bytes()).err(), Some(Fehler::Format));
    }

    #[test]
    fn vertraute_schluessel_sind_gueltig() {
        for k in VERTRAUTE_SCHLUESSEL {
            assert!(minisign_verify::PublicKey::from_base64(k).is_ok(), "{k}");
        }
    }

    /// Prüft ein echtes, vom Arbeitsablauf (oder von Hand) unterschriebenes Paket:
    /// `CARDFOLD_PAKET=<Datei> cargo test --bin Cardfold echtes_paket -- --ignored`
    #[test]
    #[ignore]
    fn echtes_paket_wird_angenommen() {
        let pfad = std::env::var("CARDFOLD_PAKET").expect("CARDFOLD_PAKET fehlt");
        let p = pruefen(&std::fs::read(pfad).unwrap(), VERTRAUTE_SCHLUESSEL).unwrap();
        assert_eq!(p.vertrauen, Vertrauen::Signiert);
        assert!(!p.dateien.is_empty());
        println!("{:?} {} {} Dateien", p.art, p.stand, p.dateien.len());
    }

    #[test]
    fn jede_art_hat_einen_namen_und_eine_datei() {
        let mut dateien = std::collections::HashSet::new();
        for a in Art::ALLE {
            assert!(dateien.insert(a.datei()));
            assert!(a.datei().ends_with(".paket"));
            assert!(a.adresse().is_none_or(|u| u.starts_with("https://")));
            assert!(crate::i18n::has(a.name_schluessel()), "{}", a.name_schluessel());
        }
    }
}
