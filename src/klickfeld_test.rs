//! Klick auf die Karte in allen eingebauten Kartendesigns: Jedes gedruckte Datenfeld muss sich kopieren lassen,
//! und es muss freie Fläche zum Umdrehen bleiben. Nur offizielle Testkartennummern und erfundene Namen.

use crate::card;
use crate::design::{CardDesign, TextStyleKind};
use crate::klickfeld::{finden, Feld};
use std::collections::BTreeSet;

#[test]
fn jedes_design_kopiert_seine_felder() {
    let t = crate::templates::Templates::load();
    let mut designs: Vec<(String, CardDesign)> = t.base.iter().map(|d| (d.id.clone(), d.clone())).collect();
    for b in &t.banks { for p in &b.products { designs.push((format!("{} {}", b.name, p.product), p.design.clone())); } }
    assert!(designs.len() > 20, "nur {} Designs", designs.len());
    let werte = [("Card Number", "4111111111111111"), ("Cardholder", "ERIKA MUSTERFRAU"), ("Expiry", "08/29"), ("CVV", "123"), ("IBAN", "DE89370400440532013000")];
    let felder: Vec<Feld> = werte.iter().map(|(k, w)| Feld { key: k.to_string(), label: k.to_string(), wert: w.to_string(), geheim: false }).collect();
    let w = |k: &str| werte.iter().find(|(x, _)| *x == k).map(|(_, w)| w.to_string());
    let face = card::Face { issuer: Some("Musterbank".into()), product: Some("Gold".into()), number: w("Card Number"), holder: w("Cardholder"), expiry: w("Expiry"),
        cvv: w("CVV"), iban: w("IBAN"), network: Some("visa".into()), ..Default::default() };
    let mut fehler = vec![];
    for (name, d) in &designs {
        for stil in [None, Some(TextStyleKind::Embossed)] {
            let mut gefunden = BTreeSet::new();
            for back in [false, true] {
                let svg = card::design_to_svg(d, &face, back, stil, &Default::default(), None);
                for (id, text, [l, o, r, u], k) in card::alle_texte(&svg) {
                    let Some((_, soll)) = id.strip_prefix("feld-").and_then(|x| x.split_once('-')) else { continue };
                    let soll = soll.replace('_', " ");
                    if w(&soll).is_none() { continue; }
                    let ist = finden(card::texte_bei(&svg, (l + r) / 2.0 / k.0, (o + u) / 2.0 / k.1), &felder, true).map(|f| f.key.clone());
                    if ist.as_deref() != Some(soll.as_str()) { fehler.push(format!("{name} (Rückseite: {back}): „{text}“ ergibt {ist:?} statt {soll}")); }
                    gefunden.insert(soll);
                }
                let frei = (0..240).filter(|i| finden(card::texte_bei(&svg, (i % 20) as f64 / 19.0, (i / 20) as f64 / 11.0), &felder, true).is_none()).count();
                if frei < 72 { fehler.push(format!("{name} (Rückseite: {back}): nur {frei} von 240 Punkten drehen die Karte")); }
            }
            for k in ["Card Number", "Expiry", "CVV"] { if !gefunden.contains(k) { fehler.push(format!("{name}: {k} steht auf keiner Seite anklickbar")); } }
        }
    }
    assert!(fehler.is_empty(), "{} Fehler:\n{}", fehler.len(), fehler.iter().take(40).cloned().collect::<Vec<_>>().join("\n"));
}
