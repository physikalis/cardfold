//! Klick auf die Karte in allen eingebauten Kartendesigns: Jedes gedruckte Datenfeld muss sich kopieren lassen,
//! und es muss freie Fläche zum Umdrehen bleiben. Nur offizielle Testkartennummern und erfundene Namen.

use crate::card;
use crate::design::{CardDesign, TextStyleKind};
use crate::klickfeld::{finden, Feld};
use std::collections::BTreeSet;

const WERTE: [(&str, &str); 5] = [("Card Number", "4111111111111111"), ("Cardholder", "ERIKA MUSTERFRAU"), ("Expiry", "08/29"), ("CVV", "123"), ("IBAN", "DE89370400440532013000")];

fn w(k: &str) -> Option<String> { WERTE.iter().find(|(x, _)| *x == k).map(|(_, w)| w.to_string()) }

/// Fehler eines Designs und die Felder, die es anklickbar zeigt.
fn pruefen(name: &str, d: &CardDesign, stil: Option<TextStyleKind>, felder: &[Feld], face: &card::Face) -> (Vec<String>, BTreeSet<String>) {
    let (mut fehler, mut gefunden, mut ohne) = (vec![], BTreeSet::new(), vec![]);
    for back in [false, true] {
        let svg = card::design_to_svg(d, face, back, stil, &Default::default(), None);
        let alle = card::alle_texte(&svg);
        for (id, text, [l, o, r, u], k) in &alle {
            let Some((_, soll)) = id.strip_prefix("feld-").and_then(|x| x.split_once('-')) else { ohne.push(text.clone()); continue };
            let soll = soll.replace('_', " ");
            if w(&soll).is_none() { continue; }
            let ist = finden(card::am_punkt(alle.clone(), (l + r) / 2.0 / k.0, (o + u) / 2.0 / k.1), felder, true).map(|f| f.key.clone());
            if ist.as_deref() != Some(soll.as_str()) { fehler.push(format!("{name} (Rückseite: {back}): „{text}“ ergibt {ist:?} statt {soll}")); }
            gefunden.insert(soll);
        }
        let frei = (0..240).filter(|i| finden(card::am_punkt(alle.clone(), (i % 20) as f64 / 19.0, (i / 20) as f64 / 11.0), felder, true).is_none()).count();
        if frei < 72 { fehler.push(format!("{name} (Rückseite: {back}): nur {frei} von 240 Punkten drehen die Karte")); }
    }
    // Manche Karten zeigen ein Feld mit Absicht nicht (Girokarten, Metallkarten). Steht der Wert aber da, muss er anklickbar sein.
    let glatt = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_uppercase();
    for (k, wert) in WERTE {
        if !gefunden.contains(k) && ohne.iter().any(|t| glatt(t) == glatt(wert) || (k == "Card Number" && glatt(t) == "1111")) {
            fehler.push(format!("{name}: {k} steht da, lässt sich aber nicht anklicken"));
        }
    }
    (fehler, gefunden)
}

#[test]
fn jedes_design_kopiert_seine_felder() {
    let t = crate::templates::Templates::load();
    let mut designs: Vec<(String, CardDesign)> = t.base.iter().map(|d| (d.id.clone(), d.clone())).collect();
    for b in &t.banks { for p in &b.products { designs.push((format!("{} {}", b.name, p.product), p.design.clone())); } }
    assert!(designs.len() > 20, "nur {} Designs", designs.len());
    let felder: Vec<Feld> = WERTE.iter().map(|(k, w)| Feld { key: k.to_string(), label: k.to_string(), wert: w.to_string(), geheim: false }).collect();
    let face = card::Face { issuer: Some("Musterbank".into()), product: Some("Gold".into()), number: w("Card Number"), holder: w("Cardholder"), expiry: w("Expiry"),
        cvv: w("CVV"), iban: w("IBAN"), network: Some("visa".into()), ..Default::default() };
    let kerne = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 8);
    let teile: Vec<(Vec<String>, usize)> = std::thread::scope(|s| {
        let (designs, felder, face) = (&designs, &felder, &face);
        let faeden: Vec<_> = (0..kerne).map(|n| s.spawn(move || {
            let (mut fehler, mut vollstaendig) = (vec![], 0);
            for (name, d) in designs.iter().skip(n).step_by(kerne) {
                for stil in [None, Some(TextStyleKind::Embossed)] {
                    let (f, g) = pruefen(name, d, stil, felder, face);
                    fehler.extend(f);
                    if stil.is_none() && ["Card Number", "Expiry", "CVV"].iter().all(|k| g.contains(*k)) { vollstaendig += 1; }
                }
            }
            (fehler, vollstaendig)
        })).collect();
        faeden.into_iter().map(|f| f.join().unwrap()).collect()
    });
    let fehler: Vec<&String> = teile.iter().flat_map(|(f, _)| f).collect();
    assert!(fehler.is_empty(), "{} Fehler:\n{}", fehler.len(), fehler.iter().take(40).map(|f| f.as_str()).collect::<Vec<_>>().join("\n"));
    // Nummer, Ablauf und Prüfziffer fehlen nur auf einzelnen Karten
    let vollstaendig: usize = teile.iter().map(|(_, n)| n).sum();
    assert!(vollstaendig * 10 >= designs.len() * 9, "nur {vollstaendig} von {} Designs zeigen Nummer, Ablauf und Prüfziffer", designs.len());
}
