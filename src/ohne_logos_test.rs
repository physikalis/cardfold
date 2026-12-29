//! Auslieferung ohne den privaten Logo-Ordner: Jede Karte muss trotzdem vollständig aussehen.
use crate::{card, design};

fn alle() -> Vec<design::CardDesign> {
    let mut out = vec![];
    for e in std::fs::read_dir("data/designs").expect("data/designs").flatten() {
        if !e.file_name().to_string_lossy().starts_with("banks_") { continue; }
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(e.path()).unwrap()).unwrap();
        for p in v["banks"].as_array().unwrap().iter().flat_map(|b| b["products"].as_array().cloned().unwrap_or_default()) {
            out.push(design::CardDesign::from_json(&p["design"]).unwrap_or_else(|| panic!("ungültig: {}", p["design"]["id"])));
        }
    }
    assert!(out.len() > 900, "nur {} Vorlagen gefunden", out.len());
    out
}

#[test]
fn eingebaute_motive_sind_gueltig() {
    let mut dateien: Vec<String> = std::fs::read_dir("data/motive").unwrap().flatten()
        .filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".svg").map(String::from)).collect();
    let mut namen = card::motive::namen();
    dateien.sort();
    namen.sort();
    assert_eq!(dateien, namen, "data/motive.paket ist veraltet: python data/motive_packen.py");
    for n in &namen {
        let t = card::motive::svg(n).unwrap();
        assert_eq!(String::from_utf8_lossy(&t), std::fs::read_to_string(format!("data/motive/{n}.svg")).unwrap().replace("\r\n", "\n"), "{n}: Paket veraltet");
        let baum = resvg::usvg::Tree::from_data(&t, &resvg::usvg::Options::default()).unwrap_or_else(|e| panic!("{n}: {e}"));
        assert!(!baum.root().children().is_empty(), "{n}: leer");
    }
    assert!(card::motive::svg("gibt es nicht").is_none());
    assert!(card::motive::quelle(&namen[0]).unwrap().starts_with("data:image/svg+xml;base64,"));
}

#[test]
fn karten_ohne_logos_sind_vollstaendig() {
    let mut maengel = vec![];
    for d in alle() {
        let logos = card::logos_with(&d, Some("visa"), |_| None);
        assert!(logos.bank.is_none() && logos.network.is_none());
        let face = card::Face { issuer: Some("Musterbank".into()), network: Some("visa".into()), holder: Some("ERIKA MUSTERMANN".into()), ..Default::default() };
        let svg = card::design_to_svg(&d, &face, false, None, &logos, None);
        // kein Verweis auf eine Datei, die es in der Auslieferung nicht gibt
        if svg.contains("data/logos") || svg.contains("asset:") { maengel.push(format!("{}: Verweis auf fehlende Datei", d.id)); }
        let (w, h) = card::card_size_px(60.0, d.side_orientation(false));
        let Some(buf) = card::rasterize(&svg, w.round() as u32, h.round() as u32) else { maengel.push(format!("{}: nicht zeichenbar", d.id)); continue };
        // die Kartenmitte muss deckend sein (keine leere Fläche)
        let (bw, bh, b) = (buf.width() as usize, buf.height() as usize, buf.as_bytes());
        let leer = (bh / 4..bh * 3 / 4).flat_map(|y| (bw / 4..bw * 3 / 4).map(move |x| (y * bw + x) * 4 + 3)).filter(|i| b[*i] < 250).count();
        if leer > 0 { maengel.push(format!("{}: {leer} durchsichtige Bildpunkte", d.id)); }
    }
    assert!(maengel.is_empty(), "{}", maengel.join("\n"));
}

#[test]
fn bankname_steht_da_wenn_das_logo_fehlt() {
    let face = card::Face { issuer: Some("Musterbank".into()), network: Some("visa".into()), ..Default::default() };
    let (mut im_motiv, mut im_feld) = (0, 0);
    for d in alle().into_iter().filter(|d| d.layout == design::LayoutKind::Classic) {
        let front = d.place.as_ref().and_then(|p| p.get("front"));
        let hide = |k: &str| front.and_then(|f| f.get("hide")).and_then(|h| h.as_array()).is_some_and(|h| h.iter().any(|v| v.as_str() == Some(k)));
        let platz = hide("logo") && front.is_some_and(|f| f.get("issuer").is_some());
        let feld = !hide("logo") && d.bank_logo_ref.is_some();
        if !platz && !feld { continue; }
        let ohne = card::design_to_svg(&d, &face, false, None, &card::logos_with(&d, None, |_| None), None);
        assert_eq!(ohne.matches("Musterbank").count(), 1, "{}: Bankname fehlt oder steht doppelt", d.id);
        let voll = card::design_to_svg(&d, &face, false, None, &card::logos_with(&d, None, |n| Some(format!("{n}.svg"))), None);
        assert!(!voll.contains("Musterbank"), "{}: Bankname trotz Logo", d.id);
        if platz {
            // Nur das Banklogo importiert, das Motiv nicht: Logo statt Name, außer die Logodatei passt nicht zur Karte.
            let bank = card::bank_logo_name(&d);
            let nur_bank = card::design_to_svg(&d, &face, false, None, &card::logos_with(&d, None, |n| (Some(n) == bank.as_deref()).then(|| "banklogo.svg".to_string())), None);
            let passt = front.and_then(|f| f.get("issuerLogo")).and_then(|v| v.as_str()) != Some("none");
            assert_eq!((nur_bank.contains("banklogo.svg"), nur_bank.contains("Musterbank")), (passt, !passt), "{}: Logo statt Name", d.id);
        }
        if platz { im_motiv += 1 } else { im_feld += 1 }
    }
    assert!(im_motiv > 300 && im_feld > 400, "{im_motiv} im Motiv, {im_feld} im Logofeld");
}

#[test]
fn logoebene_nur_ueber_eingebautem_motiv() {
    let d = alle().into_iter().find(|d| d.motif.as_deref().and_then(|m| m.strip_prefix("asset:logos/")).is_some_and(|m| card::motive::svg(m.trim_end_matches(".svg")).is_some())).unwrap();
    let ebene = card::logos_with(&d, None, |n| n.ends_with(" logos").then(|| "ebene.svg".to_string()));
    assert_eq!(ebene.motif_logos.as_deref(), Some("ebene.svg"));
    assert!(!ebene.motif_ersatz);
    let voll = card::logos_with(&d, None, |n| Some(format!("{n}.svg")));
    assert!(voll.motif_logos.is_none() && !voll.motif.unwrap().starts_with("data:"));
}
