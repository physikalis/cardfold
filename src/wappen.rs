//! Eigene Wappen aus einer Sammel-SVG (eine Ebene je Land) übernehmen: die Ebenen der Wappen-Werkstatt
//! (`<g class="land" id="DEU">…<svg viewBox>`) und von Hand ergänzte Inkscape-Ebenen, deren Name der
//! Länderkode ist. Je Land entsteht „wappen <MRZ-Kode>.svg“ wie im Logo-Ordner: Schwarz deckt, Weiß ist
//! frei, damit die Einfärbung (Umschlag, Wasserzeichen) die Zeichnung behält.

use std::borrow::Cow;
use std::io::{Cursor, Read};
use std::path::Path;

use base64::Engine;
use resvg::usvg::{self, roxmltree};

use crate::i18n::Fehler;

/// Werkzeug, mit dem man sich die Sammeldatei selbst erzeugt.
pub const WERKSTATT: &str = "https://physikalis.github.io/wappen-werkstatt/";
/// Größte angenommene Datei.
pub const MAX_BYTES: u64 = 200 * 1024 * 1024;
const HOEHE: f64 = 2000.0;
const BREITE_MAX: f64 = 2400.0;

/// MRZ-Kode zur Ebenenkennung (ISO-3); Deutschland steht in der MRZ als „D“.
fn mrz_kode(id: &str) -> Option<&str> {
    if !(1..=3).contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_uppercase()) { return None; }
    Some(if id == "DEU" { "D" } else { id })
}

/// Gepackte SVG (gzip, „.svgz“) entpacken; alles andere bleibt, wie es ist. `Err(false)`, wenn die
/// Datei beschädigt ist, `Err(true)`, wenn sie entpackt größer als `hoechstens` ist. Auch für die Sammeldatei der Logos.
pub(crate) fn entpackt(datei: &[u8], hoechstens: usize) -> Result<Cow<'_, [u8]>, bool> {
    if !datei.starts_with(&[0x1f, 0x8b]) { return if datei.len() <= hoechstens { Ok(Cow::Borrowed(datei)) } else { Err(true) }; }
    let mut aus = Vec::new();
    // Nie mehr als erlaubt entpacken, auch wenn die Datei winzig ist.
    flate2::read::GzDecoder::new(datei).take(hoechstens as u64 + 1).read_to_end(&mut aus).map_err(|_| false)?;
    if aus.len() <= hoechstens { Ok(Cow::Owned(aus)) } else { Err(true) }
}

/// Länderkode eines einzelnen Wappens am Dateinamen: „USA_fertig.svg“ (Knopf „Speichern“ der Wappen-Werkstatt)
/// oder „wappen USA.svg“.
fn kode_aus_namen(name: &str) -> Option<&str> {
    let (stamm, endung) = name.rsplit_once('.')?;
    if !endung.eq_ignore_ascii_case("svg") && !endung.eq_ignore_ascii_case("svgz") { return None; }
    if let Some(k) = stamm.strip_prefix("wappen ") { return mrz_kode(k.trim()); }
    let (k, fassung) = stamm.split_once('_')?;
    // Hinter der Fassung darf noch stehen, was beim zweiten Speichern dazukommt („USA_fertig 2“, „USA_fertig (1)“).
    let fassung = fassung.split([' ', '(', '-']).next()?;
    if k.len() == 3 && ["auto", "pass", "fertig", "praegung", "schraffur", "kontur", "flaeche", "eigen", "farbig"].contains(&fassung) { mrz_kode(k) } else { None }
}

/// Gehört die Datei in den Wappen-Import? Für die Auswahl „Datei importieren …“, die auch Logos annimmt.
pub fn erkannt(name: &str, datei: &[u8]) -> bool {
    let n = name.to_lowercase();
    if !n.ends_with(".svg") && !n.ends_with(".svgz") { return false; }
    if kode_aus_namen(name).is_some() { return true; }
    // Die erste Länderebene steht gleich am Anfang; große Dateien nicht ganz entpacken.
    let mut anfang = Vec::new();
    let _ = if datei.starts_with(&[0x1f, 0x8b]) { flate2::read::GzDecoder::new(datei).take(65536).read_to_end(&mut anfang) } else { datei.take(65536).read_to_end(&mut anfang) };
    String::from_utf8_lossy(&anfang).contains("class=\"land\"")
}

/// Liest eine Datei und legt ihre Wappen in `ziel` ab. Eine Sammeldatei (eine Ebene je Land) ersetzt frühere
/// Importe, ein einzelnes Wappen kommt dazu. Liefert die Anzahl.
pub fn importieren(name: &str, datei: &[u8], ziel: &Path) -> Result<usize, Fehler> {
    if datei.len() as u64 > MAX_BYTES { return Err(Fehler::neu("wappenErrTooLarge", "")); }
    let unlesbar = |e: String| Fehler::neu("wappenErrRead", e);
    let datei = entpackt(datei, MAX_BYTES as usize).map_err(|zu_gross| if zu_gross { Fehler::neu("wappenErrTooLarge", "") } else { unlesbar("gzip".into()) })?;
    let text = std::str::from_utf8(&datei).map_err(|e| unlesbar(e.to_string()))?;
    let doc = roxmltree::Document::parse(text).map_err(|e| unlesbar(e.to_string()))?;
    let ebenen: Vec<_> = doc.root_element().descendants().filter(ist_ebene).filter_map(|n| Some((kode(&n)?, n))).collect();
    if ebenen.is_empty() {
        let einzeln = kode_aus_namen(name).and_then(|k| { let (q, vw, vh) = eigenstaendig(text, doc.root_element())?; Some((k, als_bild(&lesen(&q)?, 0.0, 0.0, vw, vh)?)) });
        let Some((code, bild)) = einzeln else { return Err(Fehler::neu("wappenErrNoLayers", "")) };
        std::fs::create_dir_all(ziel).and_then(|_| std::fs::write(ziel.join(format!("wappen {code}.svg")), bild)).map_err(|e| unlesbar(e.to_string()))?;
        return Ok(1);
    }
    // Erst zeichnen, dann ersetzen: eine unpassende Datei lässt den bisherigen Import stehen.
    // Eine fehlerhafte Ebene hält die übrigen nicht auf.
    let bilder: Vec<_> = ebenen.into_iter().filter_map(|(code, g)| Some((code, zeichnen(text, &doc, g)?))).collect();
    if bilder.is_empty() { return Err(Fehler::neu("wappenErrNoLayers", "")); }
    std::fs::create_dir_all(ziel).map_err(|e| unlesbar(e.to_string()))?;
    entfernen(ziel);
    for (code, bild) in &bilder {
        std::fs::write(ziel.join(format!("wappen {code}.svg")), bild).map_err(|e| unlesbar(e.to_string()))?;
    }
    Ok(bilder.len())
}

const SVG_NS: &str = "http://www.w3.org/2000/svg";
const INKSCAPE_NS: &str = "http://www.inkscape.org/namespaces/inkscape";

fn ist_ebene(n: &roxmltree::Node) -> bool {
    n.has_tag_name((SVG_NS, "g")) && (n.attribute("class") == Some("land") || n.attribute((INKSCAPE_NS, "groupmode")) == Some("layer"))
}

/// Länderkode der Ebene: ihre Kennung, sonst ihr Name in Inkscape.
fn kode<'a>(n: &roxmltree::Node<'a, '_>) -> Option<&'a str> {
    n.attribute("id").and_then(mrz_kode).or_else(|| mrz_kode(n.attribute((INKSCAPE_NS, "label"))?.trim()))
}

/// Entfernt die übernommenen Wappen; die Dateien des Logo-Ordners bleiben.
pub fn entfernen(ziel: &Path) -> usize {
    let Ok(rd) = std::fs::read_dir(ziel) else { return 0 };
    rd.flatten().filter(|e| ist_wappen(&e.file_name().to_string_lossy()) && std::fs::remove_file(e.path()).is_ok()).count()
}

pub fn anzahl(ziel: &Path) -> usize {
    let Ok(rd) = std::fs::read_dir(ziel) else { return 0 };
    rd.flatten().filter(|e| ist_wappen(&e.file_name().to_string_lossy())).count()
}

/// Länderkodes der übernommenen Wappen, nach dem Alphabet.
pub fn kodes(ziel: &Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(ziel) else { return vec![] };
    let mut v: Vec<String> = rd.flatten().filter_map(|e| Some(e.file_name().to_string_lossy().strip_prefix("wappen ")?.strip_suffix(".svg")?.to_string())).collect();
    v.sort();
    v
}

fn ist_wappen(name: &str) -> bool { name.starts_with("wappen ") && name.ends_with(".svg") }

/// Ein inneres `<svg viewBox>` als eigenständiges Dokument in der Größe seines Ausschnitts, dazu
/// Breite und Höhe. Auch für die Sammeldatei der Logos (datenpaket.rs).
pub(crate) fn eigenstaendig(text: &str, svg: roxmltree::Node) -> Option<(String, f32, f32)> {
    let vb: Vec<f32> = svg.attribute("viewBox")?.split([' ', ',']).filter(|s| !s.is_empty()).filter_map(|s| s.parse().ok()).collect();
    let [_, _, vw, vh] = vb[..] else { return None };
    if !(vw > 0.0 && vh > 0.0) { return None; }
    let mut q = kopf(svg);
    q.push_str(&format!(" width=\"{vw}\" height=\"{vh}\""));
    for a in svg.attributes().filter(|a| a.namespace().is_none() && !matches!(a.name(), "x" | "y" | "width" | "height")) {
        q.push_str(&format!(" {}=\"{}\"", a.name(), maskiert(a.value())));
    }
    q.push('>');
    q.push_str(inneres(text, svg)?);
    q.push_str("</svg>");
    Some((q, vw, vh))
}

/// Anfang eines eigenständigen SVG-Dokuments mit den Namensräumen, die für `n` gelten.
fn kopf(n: roxmltree::Node) -> String {
    let mut s = String::from("<svg");
    for ns in n.namespaces() {
        match ns.name() {
            Some("xml") => {}
            Some(n) => s.push_str(&format!(" xmlns:{n}=\"{}\"", maskiert(ns.uri()))),
            None => s.push_str(&format!(" xmlns=\"{}\"", maskiert(ns.uri()))),
        }
    }
    s
}

fn maskiert(w: &str) -> String { w.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;") }

/// Quelltext zwischen erstem und letztem Kind.
fn inneres<'a>(text: &'a str, n: roxmltree::Node) -> Option<&'a str> {
    Some(&text[n.first_child()?.range().start..n.last_child()?.range().end])
}

fn lesen(quelle: &str) -> Option<usvg::Tree> {
    // Verweise auf fremde Dateien nie auflösen; eingebettete Bilder (data:) bleiben.
    let mut opt = usvg::Options::default();
    opt.image_href_resolver.resolve_string = Box::new(|_, _| None);
    usvg::Tree::from_str(quelle, &opt).ok()
}

/// Eine Ebene als Bild: ein einzelnes `<svg viewBox>` in seinem Ausschnitt, sonst alles Gezeichnete
/// in seinem umschließenden Rechteck.
fn zeichnen(text: &str, doc: &roxmltree::Document, ebene: roxmltree::Node) -> Option<String> {
    let teile: Vec<_> = ebene.children().filter(|c| c.is_element() && !matches!(c.tag_name().name(), "desc" | "title" | "metadata")).collect();
    let (baum, x, y, vw, vh) = match teile.as_slice() {
        [svg] if svg.tag_name().name() == "svg" && svg.attribute("viewBox").is_some() => {
            let (q, vw, vh) = eigenstaendig(text, *svg)?;
            (lesen(&q)?, 0.0, 0.0, vw, vh)
        }
        _ => {
            let mut q = kopf(doc.root_element());
            q.push_str(" width=\"1000\" height=\"1000\">");
            // Verläufe und Ausschnitte legt Inkscape oben in der Datei ab.
            for d in doc.root_element().children().filter(|c| c.has_tag_name((SVG_NS, "defs"))) { q.push_str(&text[d.range()]); }
            q.push_str(&format!("<g transform=\"{}\">", maskiert(ebene.attribute("transform").unwrap_or(""))));
            q.push_str(inneres(text, ebene)?);
            q.push_str("</g></svg>");
            let baum = lesen(&q)?;
            let r = baum.root().abs_stroke_bounding_box();
            (baum, r.x(), r.y(), r.width(), r.height())
        }
    };
    als_bild(&baum, x, y, vw, vh)
}

/// Ausschnitt als einfarbiges Bild: Schwarz deckt, Weiß ist frei.
fn als_bild(baum: &usvg::Tree, x: f32, y: f32, vw: f32, vh: f32) -> Option<String> {
    if !(vw > 0.0 && vh > 0.0) { return None; }
    let f = (HOEHE as f32 / vh).min(BREITE_MAX as f32 / vw);
    let (b, h) = (((vw * f).round() as u32).max(1), ((vh * f).round() as u32).max(1));
    let mut pm = resvg::tiny_skia::Pixmap::new(b, h)?;
    resvg::render(baum, resvg::tiny_skia::Transform::from_row(f, 0.0, 0.0, f, -x * f, -y * f), &mut pm.as_mut());

    // Deckung = Alpha mal Dunkelheit (die Pixel liegen mit Alpha vormultipliziert vor).
    let mut aus = image::GrayAlphaImage::new(b, h);
    for (ziel, p) in aus.pixels_mut().zip(pm.pixels()) {
        let hell = (p.red() as u32 * 299 + p.green() as u32 * 587 + p.blue() as u32 * 114) / 1000;
        *ziel = image::LumaA([0, (p.alpha() as u32).saturating_sub(hell) as u8]);
    }
    let mut png = Vec::new();
    aus.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    let daten = base64::engine::general_purpose::STANDARD.encode(&png);
    Some(format!("<svg xmlns=\"{SVG_NS}\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{b}\" height=\"{h}\" viewBox=\"0 0 {b} {h}\"><image width=\"{b}\" height=\"{h}\" xlink:href=\"data:image/png;base64,{daten}\"/></svg>"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ebenen_werden_einzelne_wappen() {
        let ziel = std::env::temp_dir().join(format!("cardfold-wappen-{}", std::process::id()));
        let q = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape"><g inkscape:groupmode="layer" id="layer7" inkscape:label="PER" style="display:none"><g transform="translate(100,100)"><rect width="10" height="20" fill="#000"/></g></g><g id="DEU" class="land" style="display:none"><desc>x</desc><svg viewBox="10 10 20 40" width="1000" height="1000" y="85"><rect x="10" y="10" width="20" height="40" fill="#000"/><rect x="10" y="10" width="20" height="20" fill="#fff"/></svg></g><g id="../X" class="land"><svg viewBox="0 0 1 1"><rect width="1" height="1"/></svg></g></svg>"##;
        assert_eq!(importieren("wappen_alle.svg", q.as_bytes(), &ziel).ok(), Some(2));
        assert!(std::fs::read_to_string(ziel.join("wappen PER.svg")).unwrap().contains("width=\"1000\" height=\"2000\""), "Inkscape-Ebene");
        let aus = std::fs::read_to_string(ziel.join("wappen D.svg")).unwrap();
        assert!(aus.contains("width=\"1000\" height=\"2000\""));
        let b64 = aus.split("base64,").nth(1).unwrap().split('"').next().unwrap();
        let bild = image::load_from_memory(&base64::engine::general_purpose::STANDARD.decode(b64).unwrap()).unwrap().to_luma_alpha8();
        assert_eq!(bild.get_pixel(500, 300).0[1], 0, "Weiß bleibt frei");
        assert_eq!(bild.get_pixel(500, 1500).0[1], 255, "Schwarz deckt");
        assert_eq!(kodes(&ziel), ["D", "PER"]);
        // Ein einzelnes Wappen kommt dazu, die übrigen bleiben.
        let einzeln = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><title>USA</title><rect width="10" height="10"/></svg>"##;
        assert_eq!(importieren("USA_fertig.svg", einzeln, &ziel).ok(), Some(1));
        assert!(importieren("zeichnung.svg", einzeln, &ziel).is_err());
        assert_eq!(kodes(&ziel), ["D", "PER", "USA"]);
        for (n, ja) in [("USA_fertig.svg", true), ("DEU_praegung 2.svg", true), ("wappen D.svg", true), ("IMG_0042.svg", false), ("bank_logo.svg", false), ("USA_fertig.png", false)] { assert_eq!(erkannt(n, b"<svg/>"), ja, "{n}"); }
        assert!(erkannt("beliebig.svg", q.as_bytes()));
        assert_eq!(anzahl(&ziel), 3);
        assert_eq!(entfernen(&ziel), 3);
        assert!(importieren("leer.svg", b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>", &ziel).is_err());
        let _ = std::fs::remove_dir_all(&ziel);
    }
}
