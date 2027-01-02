//! Bankdaten im Editor auf dem Handy: Vorausfüllen aus Kartennummer, Bank und Produkt, Marken
//! („automatisch“, „erkannt“, „Bankliste“), Hinweise und Auswahllisten – dieselbe Logik wie
//! src/bankdaten_ui.rs der PC-Fassung, hier auf den Handy-Zustand `St` bezogen.

use crate::*;
use crate::bankdaten::{self, Auswahl, Bankdaten, Eingabe, Produkt};
use crate::vorbelegung::{self, Herkunft};
use crate::types::{CardType, FieldDef};
use crate::vault::Entry;

/// Was der Editor sich zur Bank eines Eintrags merkt.
#[derive(Default)]
pub struct BankStand {
    pub herkunft: Herkunft,
    /// Angabe des Benutzers zur Bank: `None` = aus der Nummer, `Some(None)` = keine oder unbekannte.
    pub wahl: Option<Option<String>>,
    /// Vom Benutzer aus einer Liste gewählte Werte: Feld → Bank, zu der er gehört.
    pub aus_liste: HashMap<String, Option<String>>,
    pub auswahl: Vec<Auswahl>,
    pub produkte: Vec<Produkt>,
    pub hinweise: Vec<String>,
    pub unsicher: HashSet<String>,
    pub erkannt: bool,
    pub titel_auto: String,
}

impl BankStand {
    /// Marke am Feld: „Bankliste“, „erkannt“ oder „automatisch“ (leer = von Hand).
    pub fn marke(&self, e: &Entry, key: &str) -> &'static str {
        if e.get(key).is_none_or(|v| v.trim().is_empty()) { return ""; }
        if self.aus_liste.contains_key(key) { return "badgeBankList"; }
        if !self.herkunft.ist_eigen(e, key) { return ""; }
        if key == "Issuer" && self.erkannt { "badgeDetected" } else { "badgeAuto" }
    }
}

/// Zusatzangaben einer Editorzeile.
#[derive(Default)]
pub struct Zusatz {
    pub note: String,
    pub warn: bool,
    pub choose: String,
    /// 0 = kein Knopf, 1 = Bankliste, 2 = Auswahlliste
    pub list: i32,
}

fn tr(k: &str) -> String { i18n::tr(k, crate::sprache::aktuell()) }
fn trf(k: &str, a: &[(&str, &str)]) -> String { i18n::trf(k, crate::sprache::aktuell(), a) }

/// Bankliste und Kartendaten (eingebaut bzw. nachgeladen), beim ersten Gebrauch geladen.
pub fn daten(s: &mut St) -> Rc<Bankdaten> {
    if s.daten.is_none() {
        let d = bankdaten::laden(Some(&datenort::config_dir()));
        // Nach dem Nachladen dient der eingebaute Stand zum Vergleich (wie am PC in `starten`)
        s.daten_bisher = Some(Bankdaten::eingebaut()).filter(|b| b.stand != d.stand).map(Rc::new);
        s.daten = Some(Rc::new(d));
    }
    s.daten.clone().expect("Liste geladen")
}

/// Veraltete Angaben eines Eintrags, ohne den abgelehnten Hinweis (wie `abweichungen` am PC).
pub fn abweichungen(s: &mut St, e: &Entry, t: &CardType) -> Vec<bankdaten::Abweichung> {
    if e.in_trash || !(t.is_payment_card || t.id == "bank_account" || t.id == "payment_service") { return vec![]; }
    let liste = daten(s);
    let land = land(s);
    let feld = |k: &str| e.get(k).map(String::from);
    let v = liste.vergleichen(&feld, s.daten_bisher.as_deref(), land.as_deref());
    if e.get(types::F_BANKDATEN) == Some(bankdaten::merkmal(&v).as_str()) { return vec![]; }
    v
}

/// „Ansehen“: die veralteten Angaben des geöffneten Eintrags im Dialog zeigen.
pub fn neu_zeigen() {
    let Some(zeilen) = with_st(|s| {
        let uuid = s.detail.as_ref()?.uuid.clone();
        let e = s.vault.as_mut()?.entries().0.into_iter().find(|e| e.uuid == uuid)?;
        let t = typ(s.vault.as_ref()?, &e.type_id);
        let z: Vec<Aenderung> = abweichungen(s, &e, &t).into_iter().map(|a| Aenderung {
            feld: ss(t.field(a.schluessel).map(field_label).unwrap_or_else(|| a.schluessel.to_string())),
            vorher: ss(a.vorher), nachher: ss(a.nachher), pruefen: a.unsicher, quelle: ss(a.quelle),
        }).collect();
        (!z.is_empty()).then_some(z)
    }).flatten() else { return };
    with_st(|s| {
        let w = s.w();
        w.set_neu_zeilen(Rc::new(VecModel::from(zeilen)).into());
        w.set_neu_open(true);
    });
}

/// 0 = „Nicht mehr anzeigen“, 1 = „Übernehmen“, 2 = „Beide behalten“ (neue Angabe übernehmen, die
/// alte mit Datum in die Notizen schreiben, damit sie nicht verloren geht).
pub fn neu_ergebnis(modus: i32) {
    let r = with_st(|s| {
        s.w().set_neu_open(false);
        let uuid = s.detail.as_ref()?.uuid.clone();
        let mut e = s.vault.as_mut()?.entries().0.into_iter().find(|e| e.uuid == uuid)?;
        let t = typ(s.vault.as_ref()?, &e.type_id);
        let v = abweichungen(s, &e, &t);
        if v.is_empty() { return None; }
        if modus != 0 {
            if modus == 2 {
                let heute = chrono::Local::now().format("%d.%m.%Y").to_string();
                let mut notiz = e.get("Notes").unwrap_or("").trim_end().to_string();
                for a in &v {
                    let feld = t.field(a.schluessel).map(field_label).unwrap_or_else(|| a.schluessel.to_string());
                    if !notiz.is_empty() { notiz.push('\n'); }
                    notiz.push_str(&trf("bankDataKeptOld", &[("date", &heute), ("field", &feld), ("old", &a.vorher), ("new", &a.nachher)]));
                }
                e.set("Notes", &notiz);
            }
            for a in &v { e.set(a.schluessel, &a.nachher); }
            e.set(types::F_BANKDATEN, "");
        } else {
            e.set(types::F_BANKDATEN, &bankdaten::merkmal(&v));
        }
        e.modified = chrono::Utc::now().naive_utc();
        Some(s.vault.as_mut()?.upsert(&e))
    }).flatten();
    if let Some(r) = r { edit::after_change(r, None); }
}

/// Land des Geräts (Kürzel wie „DE“), für Herausgeber mit mehreren Märkten.
pub fn land(s: &St) -> Option<String> {
    s.land.clone().filter(|c| bankdaten::landesname(c) != c.as_str())
}

/// Stand beim Öffnen des Editors.
pub fn bm_neu(daten: &Bankdaten, land: Option<&str>, work: &Entry, t: &CardType, is_new: bool) -> BankStand {
    let mut b = BankStand::default();
    if is_new {
        b.herkunft = Herkunft::neu(work, t);
    } else if work.get("Issuer").is_some() {
        let feld = |k: &str| work.get(k).map(String::from);
        b.wahl = Some(daten.bank_des_eintrags(&feld, land).map(|x| x.id.clone()));
    }
    b
}

/// Nach jeder Änderung an Nummer, Bank oder Produkt. `schreiben` = Felder füllen (beim bloßen
/// Öffnen nicht). Ergibt die geänderten Felder und ob die Bank wechselte.
pub fn vorbelegen(s: &mut St, schreiben: bool, gerade: Option<&str>) -> (HashSet<String>, bool) {
    let mut geaendert = HashSet::new();
    let Some(t) = s.ed.as_ref().map(|_| edit::ed_type(s)) else { return (geaendert, false) };
    if !t.is_payment_card { return (geaendert, false); }
    let daten = daten(s);
    let land = land(s);
    let titel = s.w().get_ed_entry_title().to_string();
    let gelernt = s.vault.as_ref().map(|v| v.learned_bins()).unwrap_or_default();
    let tpl = s.tpl.clone();
    let ed = s.ed.as_mut().unwrap();
    let nummer = templates::digits(ed.work.get("Card Number").unwrap_or(""));
    let berechnen = |ed: &edit::Ed| {
        let (gewaehlt, ohne) = match &ed.bm.wahl { Some(Some(id)) => (Some(id.clone()), false), Some(None) => (None, true), None => (None, false) };
        // Rückfall: Nummernanfänge der Kartendesigns, falls die Liste den Anfang nicht kennt.
        let gewaehlt = gewaehlt.or_else(|| {
            if ohne || daten.aus_nummer(&nummer, &gelernt).is_some_and(|t| t.bank.is_some()) { return None; }
            tpl.lookup_bin(&nummer, &gelernt).map(|m| m.bank_id).filter(|id| daten.bank(id).is_some())
        });
        let produkt = ed.work.get("Product").filter(|_| !ed.bm.herkunft.ist_eigen(&ed.work, "Product")).map(String::from);
        daten.vorbelegen(&Eingabe { nummer: &nummer, bank: gewaehlt.as_deref(), ohne_bank: ohne, produkt: produkt.as_deref(),
            land: land.as_deref(), gelernt: Some(&gelernt) })
    };
    let mut v = berechnen(ed);
    let bank = v.bank.map(|b| b.id.clone());
    let gewechselt = bank != ed.bank;
    // Aus der Liste der bisherigen Bank Gewähltes gilt für die neue nicht mehr.
    if gewechselt && ed.bm.aus_liste.values().any(|b| *b != bank) {
        let alte: Vec<String> = ed.bm.aus_liste.iter().filter(|(_, b)| **b != bank).map(|(k, _)| k.clone()).collect();
        for k in alte {
            ed.bm.aus_liste.remove(&k);
            let wert = ed.work.get(&k).unwrap_or("").to_string();
            ed.bm.herkunft.schreiben(&mut ed.work, &k, &wert);
        }
        v = berechnen(ed);
    }
    if schreiben {
        geaendert = vorbelegung::anwenden(&mut ed.work, &t, &mut ed.bm.herkunft, &v, gerade).into_iter().map(String::from).collect();
        ed.bm.unsicher = vorbelegung::unsichere(&ed.work, &ed.bm.herkunft, &v);
    }
    ed.bm.erkannt = ed.bm.wahl.is_none() && v.bank.is_some() && !nummer.is_empty();
    ed.bm.hinweise = v.hinweise;
    ed.bm.auswahl = v.auswahl;
    ed.bm.produkte = v.produkte;
    ed.bank = bank;
    // Kartenname nur bei neuen Einträgen und nur, solange er nicht selbst getippt wurde.
    if schreiben && ed.is_new && (titel.is_empty() || titel == ed.bm.titel_auto) {
        let neu = ed.work.get("Issuer").map(|b| vorbelegung::kartenname(b, ed.work.get("Product").unwrap_or(""))).unwrap_or_default();
        ed.bm.titel_auto = neu.clone();
        s.w().set_ed_entry_title(ss(neu));
    }
    (geaendert, gewechselt)
}

/// Von Hand bearbeitetes Feld: ab jetzt gehört es dem Benutzer.
pub fn von_hand(s: &mut St, key: &str, text: &str) {
    let daten = daten(s);
    let land = land(s);
    let Some(ed) = s.ed.as_mut() else { return };
    ed.from_qr.remove(key);
    ed.from_mrz.remove(key);
    ed.from_chip.remove(key);
    ed.bm.herkunft.von_hand(key);
    ed.bm.aus_liste.remove(key);
    ed.bm.unsicher.remove(key);
    if key == "Issuer" {
        ed.bm.wahl = (!text.trim().is_empty()).then(|| daten.bank_aus_name(text, land.as_deref()).map(|b| b.id.clone()));
        ed.bank_manual = matches!(ed.bm.wahl, Some(Some(_)));
    }
}

/// Hinweise, Warnungen und Knöpfe zu einer Zeile des Editors.
pub fn zusatz(s: &mut St, t: &CardType, key: &str) -> Zusatz {
    let mut z = Zusatz::default();
    if !t.is_payment_card || s.ed.is_none() { return z; }
    let daten = daten(s);
    let ed = s.ed.as_ref().unwrap();
    let wert = ed.work.get(key).unwrap_or("");
    match key {
        "Issuer" => { z.list = 1; z.note = ed.bm.hinweise.join("\n"); }
        "Product" => z.list = if ed.bm.produkte.is_empty() { 0 } else { 2 },
        "Network" => {
            if let Some(n) = daten.netz_konflikt(wert, ed.work.get("Card Number").unwrap_or("")) {
                z.note = trf("networkConflict", &[("network", &edit::network_label(&n))]);
                z.warn = true;
            }
        }
        _ => {}
    }
    if let Some(a) = ed.bm.auswahl.iter().find(|a| a.schluessel == key) {
        let n = a.optionen.len().to_string();
        // Offen ist die Wahl, solange keine der Nummern dieser Bank im Feld steht.
        let offen = a.noetig && !a.optionen.iter().any(|o| o.0 == wert);
        z.choose = trf(if key == "URL" { "chooseAddress" } else if offen { "chooseOpen" } else { "chooseMore" }, &[("n", &n)]);
        z.warn |= offen;
    }
    if ed.bm.unsicher.contains(key) {
        z.note = tr("pleaseCheck");
        z.warn = true;
    }
    z
}

/// Unter dem Bankfeld: „an der Nummer erkannt“.
pub fn erkannt(s: &St) -> String {
    match s.ed.as_ref() { Some(ed) if ed.bm.erkannt => tr("bankFromNumber"), _ => String::new() }
}

/// Länder der Banken im Tresor (häufigste zuerst), danach das eigene Land.
fn bevorzugte_laender(s: &mut St, daten: &Bankdaten) -> Vec<String> {
    let land = land(s);
    let mut n: HashMap<String, usize> = HashMap::new();
    if let Some(v) = s.vault.as_mut() {
        for e in v.entries().0.iter().filter(|e| e.get("Issuer").is_some()) {
            let feld = |k: &str| e.get(k).map(String::from);
            if let Some(b) = daten.bank_des_eintrags(&feld, land.as_deref()) { *n.entry(b.land.clone()).or_default() += 1; }
        }
    }
    let mut v: Vec<(String, usize)> = n.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut codes: Vec<String> = v.into_iter().map(|x| x.0).collect();
    if let Some(l) = land && !codes.contains(&l) { codes.push(l); }
    codes
}

/// Bankliste für den Auswahldialog: Zeilen und Kennungen (`None` = Länderüberschrift, „“ = keine Bank).
pub fn bankzeilen(s: &mut St) -> Vec<(PickRow, Option<String>)> {
    let daten = daten(s);
    let aktuell = s.ed.as_ref().and_then(|e| e.bank.clone());
    let mut out = vec![(PickRow { title: ss(tr("noBank")), sub: ss(""), head: ss(""), on: aktuell.is_none() }, Some(String::new()))];
    let vorne = bevorzugte_laender(s, &daten);
    let vorne: Vec<&str> = vorne.iter().map(String::as_str).collect();
    for (_, land, banken) in daten.banken_nach_laendern(&vorne) {
        out.push((PickRow { title: ss(""), sub: ss(""), head: ss(land), on: false }, None));
        for b in banken {
            let sub = if b.kurz() != b.name() { b.kurz().to_string() } else { String::new() };
            out.push((PickRow { title: ss(crate::i18n::name(b.name(), crate::sprache::aktuell())), sub: ss(sub), head: ss(""), on: Some(&b.id) == aktuell.as_ref() }, Some(b.id.clone())));
        }
    }
    out
}

/// Auswahlliste zu einer Editorzeile (Land/Vorlage, Auswahl mit Freitext, Produkt, Nummern der Bank).
/// Ergibt Titel und Zeilen mit dem Wert, den die Zeile einträgt.
pub fn feldliste(s: &mut St, t: &CardType, f: &FieldDef) -> Option<(String, Vec<(PickRow, Option<String>)>)> {
    let daten = daten(s);
    let ed = s.ed.as_ref()?;
    let wert = ed.work.get(&f.key).unwrap_or("").to_string();
    let zeile = |titel: &str, unter: &str, v: &str| (PickRow { title: ss(titel), sub: ss(unter), head: ss(""), on: v == wert }, Some(v.to_string()));
    let mut out = vec![];
    if f.key == "Issuing State" && doks::is_special(&t.id) {
        for (code, state) in doks::template_countries() { out.push(zeile(state, code, code)); }
        out.push(zeile(&tr("templateGeneral"), "", "XXX"));
    } else if f.key == "Product" && (f.options.is_empty() || !ed.bm.produkte.is_empty()) {
        // Produkte der erkannten Bank gehen vor; Einträge aus dem Kartentyp nur ohne Bankdaten (wie am PC).
        for p in &ed.bm.produkte { out.push(zeile(&p.bezeichnung, "", &p.bezeichnung)); }
    } else if f.kind == "select_free" && !f.options.is_empty() {
        // Auswahlliste mit Freitext: Einträge des Kartentyps, eigener Text bleibt möglich.
        // Hausfarbe: gespeichert wird die Bezeichnung („Braun“), damit das Feld lesbar bleibt (wie am PC).
        for o in &f.options {
            let l = crate::option_label(f, o);
            let wert = if f.key == "Brand Color" { l.clone() } else { o.clone() };
            out.push(zeile(&l, "", &wert));
        }
    } else if let Some(a) = ed.bm.auswahl.iter().find(|a| a.schluessel == f.key) {
        let mut werte = vec![];
        for (v, anmerkung, unsicher) in &a.optionen {
            let unter = if *unsicher { format!("{anmerkung} · {}", tr("pleaseCheck")) } else { anmerkung.clone() };
            out.push(zeile(v, unter.trim_start_matches(" · "), v));
            werte.push(v.clone());
        }
        // Der allgemeine Notruf bleibt wählbar, wo er gilt.
        let vorgabe = f.default_value.clone().filter(|d| d.contains("116 116") && !werte.contains(d));
        let bank = ed.bank.as_deref().and_then(|b| daten.bank(b));
        if let Some(d) = vorgabe.filter(|_| vorbelegung::notruf_116_gilt(bank)) { out.push(zeile(&d, &tr("generalBlockNumber"), &d)); }
    }
    if out.is_empty() { return None; }
    let titel = if f.key == "Product" { tr("chooseProduct") } else if f.key == "Issuing State" { tr("countryTemplate") } else { field_label(f) };
    Some((titel, out))
}

/// Bank aus der Liste gewählt („“ = keine bzw. unbekannte Bank).
pub fn bank_gewaehlt(s: &mut St, id: &str) {
    let daten = daten(s);
    let Some(ed) = s.ed.as_mut() else { return };
    let id = (!id.is_empty()).then(|| id.to_string());
    let kurz = id.as_deref().and_then(|b| daten.bank(b)).map(|b| b.kurz().to_string()).unwrap_or_default();
    ed.bm.herkunft.schreiben(&mut ed.work, "Issuer", &kurz);
    ed.bm.wahl = Some(id.clone());
    ed.bank_manual = id.is_some();
    ed.dirty = true;
}

/// Wert aus einer Auswahlliste übernommen; `bankliste` = aus den Daten der Bank (Marke „Bankliste“).
pub fn wert_gewaehlt(s: &mut St, key: &str, wert: &str, bankliste: bool) {
    let Some(ed) = s.ed.as_mut() else { return };
    ed.work.set(key, wert);
    ed.bm.herkunft.von_hand(key);
    if bankliste { ed.bm.aus_liste.insert(key.to_string(), ed.bank.clone()); }
    ed.bm.unsicher.remove(key);
    ed.from_qr.remove(key);
    ed.from_mrz.remove(key);
    ed.from_chip.remove(key);
    ed.dirty = true;
}
