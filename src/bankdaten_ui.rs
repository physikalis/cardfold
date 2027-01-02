//! Bankdaten in der Oberfläche: Vorausfüllen im Editor, Auswahl von Bank, Produkt und
//! Nummern, der Hinweis „Aktualisierte Daten verfügbar“ und das Importieren der Pakete
//! (Bankdaten, Designs, Logos). Cardfold ruft nichts selbst aus dem Internet ab: Die Pakete
//! werden im Browser geholt und als Datei importiert.

use super::*;
use crate::bankdaten::{self, Abweichung, Auswahl, Bankdaten, Eingabe, Produkt};
use crate::datenpaket::{self, Art};
use crate::vorbelegung::{self, Herkunft};

/// Was der Editor sich zur Bank eines Eintrags merkt.
#[derive(Default)]
pub struct BankStand {
    pub herkunft: Herkunft,
    /// Angabe des Benutzers zur Bank: `None` = aus der Nummer, `Some(None)` = keine oder unbekannte.
    pub wahl: Option<Option<String>>,
    /// Vom Benutzer aus einer Liste gewählte Werte: Feld → Bank, zu der er gehört.
    aus_liste: HashMap<String, Option<String>>,
    auswahl: Vec<Auswahl>,
    produkte: Vec<Produkt>,
    hinweise: Vec<String>,
    unsicher: HashSet<String>,
    erkannt: bool,
    titel_auto: String,
    /// Einmalig: Schreibmarke in die Kartennummer setzen.
    pub fokus: bool,
}

/// Wofür der Auswahldialog gerade offen ist.
pub enum WahlAkt {
    /// je Zeile: `None` = Überschrift, `Some(None)` = ohne Bank
    Bank(Vec<Option<Option<String>>>),
    Feld(String, Vec<String>),
}

/// Zusatzangaben einer Editorzeile.
#[derive(Default)]
pub struct Zusatz {
    pub note: String,
    pub warn: bool,
    pub choose: String,
    /// 0 = kein Knopf, 1 = Bankliste, 2 = Produktliste
    pub list: i32,
}

/// Land aus der Spracheinstellung des Systems („de-de“ → „DE“).
fn land_des_systems() -> Option<String> {
    let s = settings::system_lang();
    let code = s.split(['-', '_', '.']).nth(1)?.to_uppercase();
    (bankdaten::landesname(&code) != code).then_some(code)
}

/// Beim Start: die Liste und, wenn sie nachgeladen wurde, der eingebaute Stand zum Vergleich.
pub fn starten() -> (Bankdaten, Option<Bankdaten>) {
    let daten = bankdaten::laden(Some(&datenort::config_dir()));
    let bisher = Some(Bankdaten::eingebaut()).filter(|b| b.stand != daten.stand);
    (daten, bisher)
}

impl BankStand {
    /// Marke am Feld im Editor: „Bankliste“, „erkannt“ oder „automatisch“ (leer = von Hand).
    pub fn marke(&self, e: &Entry, key: &str) -> &'static str {
        if e.get(key).is_none_or(|v| v.trim().is_empty()) { return ""; }
        if self.aus_liste.contains_key(key) { return "badgeBankList"; }
        if !self.herkunft.ist_eigen(e, key) { return ""; }
        if key == "Issuer" && self.erkannt { "badgeDetected" } else { "badgeAuto" }
    }
}

impl App {
    pub(crate) fn land(&self) -> Option<String> { self.st.land.clone().or_else(land_des_systems) }

    // ---- Editor ------------------------------------------------------------------------------

    /// Stand beim Öffnen des Editors.
    pub(crate) fn bm_neu(&self, work: &Entry, t: &CardType, is_new: bool) -> BankStand {
        let mut b = BankStand::default();
        if is_new {
            b.herkunft = Herkunft::neu(work, t);
            b.fokus = t.is_payment_card;
        } else if work.get("Issuer").is_some() {
            let feld = |k: &str| work.get(k).map(String::from);
            b.wahl = Some(self.daten.bank_des_eintrags(&feld, self.land().as_deref()).map(|x| x.id.clone()));
        }
        b
    }

    /// Nach jeder Änderung an Nummer, Bank oder Produkt. `schreiben` = Felder füllen
    /// (beim bloßen Öffnen nicht). Ergibt die geänderten Felder und ob die Bank wechselte.
    pub(crate) fn ed_vorbelegen(&mut self, schreiben: bool, gerade: Option<&str>) -> (HashSet<String>, bool) {
        let mut geaendert = HashSet::new();
        if self.ed.is_none() { return (geaendert, false); }
        let t = self.ed_type();
        if !t.is_payment_card { return (geaendert, false); }
        let land = self.land();
        let titel = self.w().get_ed_entry_title().to_string();
        let ed = self.ed.as_mut().unwrap();
        let gelernt = self.vaults[ed.vi].v.learned_bins();
        let nummer = templates::digits(ed.work.get("Card Number").unwrap_or(""));
        let (daten, tpl) = (&self.daten, &self.tpl);
        let berechnen = |ed: &Ed| {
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
            self.w().set_ed_entry_title(ss(neu));
        }
        (geaendert, gewechselt)
    }

    /// Von Hand bearbeitetes Feld: ab jetzt gehört es dem Benutzer.
    pub(crate) fn ed_von_hand(&mut self, key: &str, text: &str) {
        let land = self.land();
        let Some(ed) = self.ed.as_mut() else { return };
        ed.from_qr.remove(key); ed.from_mrz.remove(key);
        ed.bm.herkunft.von_hand(key);
        ed.bm.aus_liste.remove(key);
        ed.bm.unsicher.remove(key);
        if key == "Issuer" {
            ed.bm.wahl = (!text.trim().is_empty()).then(|| self.daten.bank_aus_name(text, land.as_deref()).map(|b| b.id.clone()));
            ed.bank_manual = matches!(ed.bm.wahl, Some(Some(_)));
        }
    }

    /// Hinweise, Warnungen und Knöpfe zu einer Zeile des Editors.
    pub(crate) fn ed_zusatz(&self, key: &str) -> Zusatz {
        let mut z = Zusatz::default();
        let Some(ed) = self.ed.as_ref() else { return z };
        if !self.ed_type().is_payment_card { return z; }
        let wert = ed.work.get(key).unwrap_or("");
        match key {
            "Issuer" => {
                z.list = 1;
                z.note = ed.bm.hinweise.join("\n");
            }
            "Product" => z.list = if ed.bm.produkte.is_empty() { 0 } else { 2 },
            "Network" => {
                if let Some(n) = self.daten.netz_konflikt(wert, ed.work.get("Card Number").unwrap_or("")) {
                    z.note = self.tf("networkConflict", &[("network", &self.network_label(&n))]);
                    z.warn = true;
                }
            }
            _ => {}
        }
        if let Some(a) = ed.bm.auswahl.iter().find(|a| a.schluessel == key) {
            let n = a.optionen.len().to_string();
            // Offen ist die Wahl, solange keine der Nummern dieser Bank im Feld steht.
            let offen = a.noetig && !a.optionen.iter().any(|o| o.0 == wert);
            z.choose = self.tf(if key == "URL" { "chooseAddress" } else if offen { "chooseOpen" } else { "chooseMore" }, &[("n", &n)]);
            z.warn |= offen;
        }
        if ed.bm.unsicher.contains(key) {
            z.note = self.t("pleaseCheck");
            z.warn = true;
        }
        z
    }

    /// Unter dem Bankfeld: „an der Nummer erkannt“.
    pub(crate) fn ed_erkannt(&self) -> String {
        match self.ed.as_ref() { Some(ed) if ed.bm.erkannt => self.t("bankFromNumber"), _ => String::new() }
    }

    // ---- Auswahldialog -----------------------------------------------------------------------

    /// Länder der Banken in den geöffneten Tresoren (häufigste zuerst), danach das eigene Land.
    fn bevorzugte_laender(&self) -> Vec<String> {
        let land = self.land();
        let mut n: HashMap<String, usize> = HashMap::new();
        for o in &self.vaults {
            for e in o.live.iter().filter(|e| !e.in_trash && e.get("Issuer").is_some()) {
                let feld = |k: &str| e.get(k).map(String::from);
                if let Some(b) = self.daten.bank_des_eintrags(&feld, land.as_deref()) { *n.entry(b.land.clone()).or_default() += 1; }
            }
        }
        let mut v: Vec<(String, usize)> = n.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let mut codes: Vec<String> = v.into_iter().map(|x| x.0).collect();
        if let Some(l) = land && !codes.contains(&l) { codes.push(l); }
        codes
    }

    fn bankzeilen(&self, suche: &str) -> (Vec<Wahl>, Vec<Option<Option<String>>>) {
        let gesucht = bankdaten::vereinfacht(suche);
        let aktuell = self.ed.as_ref().and_then(|e| e.bank.clone());
        let mut zeilen = vec![];
        let mut ids = vec![];
        if gesucht.is_empty() {
            zeilen.push(Wahl { titel: ss(self.t("noBank")), unter: ss(""), kopf: ss(""), an: aktuell.is_none() });
            ids.push(Some(None));
        }
        let vorne = self.bevorzugte_laender();
        let vorne: Vec<&str> = vorne.iter().map(String::as_str).collect();
        for (_, land, banken) in self.daten.banken_nach_laendern(&vorne) {
            let passend: Vec<_> = banken.into_iter().filter(|b| gesucht.is_empty()
                || [b.name(), b.kurz(), b.id.as_str()].into_iter().chain(b.gueltig("alias").map(|a| a.wert.as_str())).chain(b.gueltig("frueher").map(|a| a.wert.as_str()))
                    .any(|x| bankdaten::vereinfacht(x).contains(&gesucht))
                || bankdaten::vereinfacht(&i18n::name(b.name(), self.lang)).contains(&gesucht)).collect();
            if passend.is_empty() { continue; }
            zeilen.push(Wahl { titel: ss(""), unter: ss(""), kopf: ss(land), an: false });
            ids.push(None);
            for b in passend {
                zeilen.push(Wahl { titel: ss(i18n::name(b.name(), self.lang)), unter: ss(""), kopf: ss(""), an: Some(&b.id) == aktuell.as_ref() });
                ids.push(Some(Some(b.id.clone())));
            }
        }
        (zeilen, ids)
    }

    fn wahl_oeffnen(&mut self, titel: String, zeilen: Vec<Wahl>, suche: bool, akt: WahlAkt) {
        let w = self.w();
        w.set_wahl_titel(ss(titel));
        w.set_wahl_text(ss(""));
        w.set_wahl_suche(suche);
        w.set_wahl_zeilen(model(zeilen));
        w.set_wahl_open(true);
        self.wahl = Some(akt);
    }

    /// Knopf an einer Editorzeile.
    pub(crate) fn ed_waehlen(&mut self, i: usize) {
        let Some(f) = self.ed_field_def(i) else { return };
        if f.key == "Barcode Value" && crate::codekarte::ist_codekarte(&self.ed_type().id) { self.ed_code_bild(); return; }
        if f.key == "SSID" || f.key == "Receive QR" || (f.key == "Barcode Value" && self.ed_type().id == "frequent_flyer") { self.ed_qr_bild(&f.key); return; }
        if f.key == crate::totp::KEY_OTP { self.ed_totp_qr(); return; }
        if f.key == "Provider" { self.pv_open(); return; }
        if f.key == "Issuer" {
            let (zeilen, ids) = self.bankzeilen("");
            self.wahl_oeffnen(self.t("chooseBank"), zeilen, true, WahlAkt::Bank(ids));
            return;
        }
        let Some(ed) = self.ed.as_ref() else { return };
        let wert = ed.work.get(&f.key).unwrap_or("").to_string();
        let zeile = |titel: &str, unter: &str, v: &str| Wahl { titel: ss(titel), unter: ss(unter), kopf: ss(""), an: v == wert };
        let mut zeilen = vec![];
        let mut werte = vec![];
        if f.key == "Issuing State" && doks::is_special(&self.ed_type().id) {
            for (code, state) in doks::template_countries() {
                zeilen.push(zeile(state, code, code));
                werte.push(code.to_string());
            }
            zeilen.push(zeile(&self.t("templateGeneral"), "", "XXX"));
            werte.push("XXX".to_string());
        } else if f.key == "Product" && (f.options.is_empty() || !ed.bm.produkte.is_empty()) {
            // Produkte der erkannten Bank gehen vor; Einträge aus dem Kartentyp nur ohne Bankdaten.
            for p in &ed.bm.produkte {
                zeilen.push(zeile(&p.bezeichnung, "", &p.bezeichnung));
                werte.push(p.bezeichnung.clone());
            }
        } else if f.kind == "select_free" && !f.options.is_empty() {
            // Auswahlliste mit Freitext: Einträge des Kartentyps, eigener Text bleibt möglich.
            // Hausfarbe: gespeichert wird die Bezeichnung („Braun“), damit das Feld lesbar bleibt.
            for o in &f.options {
                let l = self.option_label(&f, o);
                let wert = if f.key == "Brand Color" { l.clone() } else { o.clone() };
                zeilen.push(zeile(&l, "", &wert));
                werte.push(wert);
            }
        } else if let Some(a) = ed.bm.auswahl.iter().find(|a| a.schluessel == f.key) {
            for (v, anmerkung, unsicher) in &a.optionen {
                let unter = if *unsicher { format!("{anmerkung} · {}", self.t("pleaseCheck")) } else { anmerkung.clone() };
                zeilen.push(zeile(v, unter.trim_start_matches(" · "), v));
                werte.push(v.clone());
            }
            // Der allgemeine Notruf bleibt wählbar, wo er gilt.
            let vorgabe = f.default_value.clone().filter(|d| d.contains("116 116") && !werte.contains(d));
            let bank = ed.bank.as_deref().and_then(|b| self.daten.bank(b));
            if let Some(d) = vorgabe.filter(|_| vorbelegung::notruf_116_gilt(bank)) {
                zeilen.push(zeile(&d, &self.t("generalBlockNumber"), &d));
                werte.push(d);
            }
        }
        if werte.is_empty() { return; }
        let titel = if f.key == "Product" { self.t("chooseProduct") } else { self.field_label(&f) };
        self.wahl_oeffnen(titel, zeilen, false, WahlAkt::Feld(f.key, werte));
    }

    pub(crate) fn wahl_gesucht(&mut self, text: &str) {
        if !matches!(self.wahl, Some(WahlAkt::Bank(_))) { return; }
        let (zeilen, ids) = self.bankzeilen(text);
        self.w().set_wahl_zeilen(model(zeilen));
        self.wahl = Some(WahlAkt::Bank(ids));
    }

    /// Eingabetaste im Suchfeld: der erste Treffer.
    pub(crate) fn wahl_bestaetigt(&mut self) {
        let Some(WahlAkt::Bank(ids)) = &self.wahl else { return };
        if let Some(i) = ids.iter().position(|z| matches!(z, Some(Some(_)))) { self.wahl_gewaehlt(i); }
    }

    pub(crate) fn wahl_gewaehlt(&mut self, i: usize) {
        if let Some(WahlAkt::Bank(ids)) = &self.wahl && ids.get(i).is_none_or(Option::is_none) { return; }
        self.w().set_wahl_open(false);
        let Some(akt) = self.wahl.take() else { return };
        if self.ed.is_none() { return; }
        match akt {
            WahlAkt::Bank(ids) => {
                let Some(Some(id)) = ids.get(i).cloned() else { return };
                let kurz = id.as_deref().and_then(|b| self.daten.bank(b)).map(|b| b.kurz().to_string()).unwrap_or_default();
                let ed = self.ed.as_mut().unwrap();
                ed.bm.herkunft.schreiben(&mut ed.work, "Issuer", &kurz);
                ed.bm.wahl = Some(id.clone());
                ed.bank_manual = id.is_some();
                ed.dirty = true;
            }
            WahlAkt::Feld(key, werte) => {
                let Some(wert) = werte.get(i) else { return };
                let ed = self.ed.as_mut().unwrap();
                ed.work.set(&key, wert);
                ed.bm.herkunft.von_hand(&key);
                // Kunden- und Mitgliedskarten haben keine Bankliste (keine Marke „Bankliste“ an der Hausfarbe).
                if !crate::codekarte::ist_codekarte(&ed.work.type_id) { ed.bm.aus_liste.insert(key.clone(), ed.bank.clone()); }
                ed.bm.unsicher.remove(&key);
                ed.dirty = true;
            }
        }
        self.ed_vorbelegen(true, None);
        self.ed_rebuild(true);
        self.ed_templates();
    }

    // ---- „Aktualisierte Daten verfügbar“ -----------------------------------------------------

    /// Veraltete Angaben eines Eintrags, ohne den abgelehnten Hinweis.
    pub(crate) fn abweichungen(&self, e: &Entry, t: &CardType) -> Vec<Abweichung> {
        if e.in_trash || !(t.is_payment_card || t.id == "bank_account" || t.id == "payment_service") { return vec![]; }
        let feld = |k: &str| e.get(k).map(String::from);
        let v = self.daten.vergleichen(&feld, self.daten_bisher.as_ref(), self.land().as_deref());
        if e.get(F_BANKDATEN) == Some(bankdaten::merkmal(&v).as_str()) { return vec![]; }
        v
    }

    pub(crate) fn neu_zeigen(&mut self) {
        let Some((vi, e)) = self.selected_entry() else { return };
        let t = self.vaults[vi].type_of(&e.type_id);
        let zeilen: Vec<Aenderung> = self.abweichungen(&e, &t).into_iter().map(|a| Aenderung {
            feld: ss(t.field(a.schluessel).map(|f| self.field_label(f)).unwrap_or_else(|| a.schluessel.to_string())),
            vorher: ss(a.vorher), nachher: ss(a.nachher), pruefen: a.unsicher, quelle: ss(a.quelle),
        }).collect();
        if zeilen.is_empty() { return; }
        let w = self.w();
        w.set_neu_zeilen(model(zeilen));
        w.set_neu_open(true);
    }

    /// 0 = „Nicht mehr anzeigen“, 1 = „Übernehmen“, 2 = „Beide behalten“ (neue Angabe übernehmen, die
    /// alte mit Datum in die Notizen schreiben, damit sie nicht verloren geht).
    pub(crate) fn neu_ergebnis(&mut self, modus: i32) {
        self.w().set_neu_open(false);
        let Some((vi, mut e)) = self.selected_entry() else { return };
        let t = self.vaults[vi].type_of(&e.type_id);
        let v = self.abweichungen(&e, &t);
        if v.is_empty() { return; }
        if modus != 0 {
            if modus == 2 {
                let heute = chrono::Local::now().format("%d.%m.%Y").to_string();
                let mut notiz = e.get("Notes").unwrap_or("").trim_end().to_string();
                for a in &v {
                    let feld = t.field(a.schluessel).map(|f| self.field_label(f)).unwrap_or_else(|| a.schluessel.to_string());
                    if !notiz.is_empty() { notiz.push('\n'); }
                    notiz.push_str(&self.tf("bankDataKeptOld", &[("date", &heute), ("field", &feld), ("old", &a.vorher), ("new", &a.nachher)]));
                }
                e.set("Notes", &notiz);
            }
            for a in &v { e.set(a.schluessel, &a.nachher); }
            e.set(F_BANKDATEN, "");
        } else {
            e.set(F_BANKDATEN, &bankdaten::merkmal(&v));
        }
        e.modified = chrono::Utc::now().naive_utc();
        let r = self.vaults[vi].v.upsert(&e);
        self.after_change(vi, r);
    }

    // ---- Einstellungen -----------------------------------------------------------------------

    /// (Kürzel, Name) aller Länder der Liste, nach Namen sortiert.
    fn laender(&self) -> Vec<(String, String)> {
        self.daten.banken_nach_laendern(&[]).into_iter().map(|(c, n, _)| (c.into(), n.into())).collect()
    }

    pub(crate) fn refresh_bankdaten_settings(&mut self) {
        let w = self.w();
        let laender = self.laender();
        let auto = land_des_systems().map(|c| bankdaten::landesname(&c).to_string()).unwrap_or_else(|| "–".into());
        let mut items = vec![self.tf("countryAuto", &[("country", &auto)])];
        items.extend(laender.iter().map(|l| l.1.clone()));
        w.set_st_land_items(smodel(items));
        w.set_st_land(self.st.land.as_ref().and_then(|c| laender.iter().position(|l| &l.0 == c)).map_or(0, |i| i as i32 + 1));
        let stand = i18n::datum_aus_iso(&self.daten.stand, self.lang);
        let mut text = self.tf("bankDataState", &[("date", &stand)]);
        // Designs und Logos stehen nur da, wenn sie importiert wurden.
        for art in [Art::Designs, Art::Logos, Art::Eigene, Art::Vorlagen] {
            if let Some(s) = datenpaket::stand_der_datei(art, &datenort::config_dir()) {
                let tag = i18n::datum_aus_iso(&s, self.lang);
                text = format!("{text}\n{}{}{}", self.t(art.name_schluessel()), self.t("colon"), self.tf("bankDataState", &[("date", &tag)]));
            }
        }
        w.set_st_bankdaten(ss(text));
        w.set_st_eigene(datenpaket::eigene_da(&datenort::config_dir()));
        w.set_st_logos(datenpaket::logos_da(&datenort::config_dir()));
        w.set_st_bankdaten_bereit(true);
    }

    pub(crate) fn land_gewaehlt(&mut self, i: usize) {
        self.st.land = i.checked_sub(1).and_then(|k| self.laender().get(k).map(|l| l.0.clone()));
    }

    /// „Im Browser holen“: öffnet die Adressen der Pakete im Browser. Cardfold lädt nichts selbst.
    pub(crate) fn daten_holen(&mut self) {
        let offen: Vec<&str> = Art::ALLE.iter().filter_map(|a| a.adresse()).collect();
        if offen.is_empty() { self.snack(self.t("dataNoLink"), None); return; }
        for adresse in offen { crate::share::open_external(adresse); }
        self.snack(self.t("dataDownloadHint"), None);
    }

    /// „Datei importieren …“: heruntergeladene Pakete wählen, prüfen und übernehmen.
    pub(crate) fn daten_importieren(&mut self) {
        let Some(dateien) = rfd::FileDialog::new().set_title(self.t("dataPickTitle")).add_filter(self.t("dataFilter"), &["paket", "svg", "svgz", "md", "csv"]).pick_files() else { return };
        self.daten_uebernehmen(dateien, Self::rueckfrage);
    }

    /// Gewählte Pakete prüfen und übernehmen; `frage` entscheidet über Pakete ohne Unterschrift.
    pub(crate) fn daten_uebernehmen(&mut self, dateien: Vec<PathBuf>, frage: impl Fn(&Self, &datenpaket::Paket) -> bool) {
        let ordner = datenort::config_dir();
        let mut meldungen = vec![];
        // Wappen gehören in den Wappen-Import, auch wenn sie hier gewählt wurden.
        let (wappen, dateien): (Vec<_>, Vec<_>) = dateien.into_iter().partition(|p| {
            use std::io::Read;
            let mut anfang = vec![];
            let _ = std::fs::File::open(p).map(|f| f.take(65536).read_to_end(&mut anfang));
            crate::wappen::erkannt(&p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), &anfang)
        });
        for p in dateien {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let eingebaut = Bankdaten::eingebaut().stand;
            let jetzt = chrono::Local::now().format("%Y-%m-%dT%H:%M").to_string();
            // Übergroße Dateien gar nicht erst einlesen.
            let gelesen = match std::fs::metadata(&p) {
                Ok(m) if m.len() > datenpaket::ABSOLUT_HOECHSTENS as u64 => Err(datenpaket::Fehler::ZuGross),
                _ => std::fs::read(&p).map_err(|e| datenpaket::Fehler::Speichern(e.to_string())),
            };
            let r = gelesen
                .and_then(|b| datenpaket::datei_zu_paket(&name, &b, &jetzt))
                .and_then(|b| datenpaket::importieren(&b, &ordner, &eingebaut, |p| frage(self, p)));
            match r {
                Ok(paket) => meldungen.push(self.paket_angewendet(&paket, &ordner)),
                Err(datenpaket::Fehler::Abgelehnt) => {}
                Err(e) => meldungen.push(format!("{name}: {e}")),
            }
        }
        self.refresh_bankdaten_settings();
        if !meldungen.is_empty() || wappen.is_empty() { self.snack(meldungen.join("\n"), None); }
        if !wappen.is_empty() { self.wappen_uebernehmen(wappen); }
    }

    /// „Eigene Bankdaten löschen“: nach Rückfrage alle selbst importierten Bankdateien entfernen.
    pub(crate) fn eigene_bankdaten_loeschen(&mut self) {
        let ja = rfd::MessageDialog::new().set_title(self.t("dataOwnDelete")).set_description(self.t("dataOwnDeleteAsk"))
            .set_level(rfd::MessageLevel::Warning).set_buttons(rfd::MessageButtons::YesNo).show() == rfd::MessageDialogResult::Yes;
        if !ja { return; }
        let ordner = datenort::config_dir();
        let text = match datenpaket::eigene_loeschen(&ordner) {
            Ok(()) => { self.daten = bankdaten::laden(Some(&ordner)); self.refresh_detail(); self.t("dataOwnDeleted") }
            Err(e) => e.to_string(),
        };
        self.refresh_bankdaten_settings();
        self.snack(text, None);
    }

    /// Welche Designs und Logos die Karten und Ordner der offenen Tresore brauchen (None = keine).
    pub(crate) fn bedarfsliste(&mut self) -> Option<String> {
        let mut designs = std::collections::BTreeSet::new();
        let logos = crate::logolager::mitschreiben(|| for vi in 0..self.vaults.len() {
            let karten: Vec<Entry> = self.vaults[vi].live.iter().filter(|e| !e.in_trash).cloned().collect();
            for e in &karten {
                let t = self.vaults[vi].type_of(&e.type_id);
                if !t.show_as_card && e.design.is_none() { continue; }
                let d = self.design_for(e, &t);
                for back in [false, true] { self.special_svg(vi, e, &t, back, true, &[]); }
                self.logo_image(e, &t);
                designs.insert(d.id);
            }
            for f in self.vaults[vi].v.folders() {
                if let Some(b) = f.icon.strip_prefix("bank:") { self.logo_file(&[crate::entwurf::bank_logo_name(b)]); }
            }
        });
        crate::logolager::bedarfsliste(&designs, &logos)
    }

    /// „Bedarfsliste speichern …“
    pub(crate) fn bedarfsliste_speichern(&mut self) {
        let Some(text) = self.bedarfsliste() else { self.snack(self.t("logoListEmpty"), None); return };
        let Some(p) = rfd::FileDialog::new().set_title(self.t("logoListSave")).set_file_name(crate::logolager::BEDARF_DATEI).add_filter("TXT", &["txt"]).save_file() else { return };
        let meldung = match std::fs::write(&p, text) {
            Ok(()) => self.tf("tplSaved", &[("path", &p.display().to_string())]),
            Err(e) => self.tf("saveFailed", &[("error", &e.to_string())]),
        };
        self.snack(meldung, None);
    }

    /// „Importierte Logos löschen“: nach Rückfrage.
    pub(crate) fn logos_loeschen_fragen(&mut self) {
        let ja = rfd::MessageDialog::new().set_title(self.t("logosDelete")).set_description(self.t("logosDeleteAsk"))
            .set_level(rfd::MessageLevel::Warning).set_buttons(rfd::MessageButtons::YesNo).show() == rfd::MessageDialogResult::Yes;
        if ja { self.logos_loeschen(); }
    }

    pub(crate) fn logos_loeschen(&mut self) {
        let (ordner, ziel) = (datenort::config_dir(), self.eigener_logoordner());
        let text = match datenpaket::logos_loeschen(&ordner, ziel.as_deref().unwrap_or(&ordner)) {
            Ok(()) => { self.logos_anmelden(); self.t("logosDeleted") }
            Err(e) => e.to_string(),
        };
        self.refresh_bankdaten_settings();
        self.snack(text, None);
    }

    /// Nur der selbst ausgepackte Ordner; ein Entwicklerordner mit eigenen Logos bleibt unberührt.
    fn eigener_logoordner(&self) -> Option<PathBuf> { self.logo_dir.clone().filter(|d| d.starts_with(datenort::cache_dir())) }

    fn logos_anmelden(&mut self) {
        if let Some(dir) = self.eigener_logoordner() { let _ = datenpaket::logos_bereitstellen(crate::embedded_logos::LOGOS, &datenort::config_dir(), &dir); }
        self.cache.clear();
        self.refresh_all();
    }

    /// Rückfrage vor einem Paket ohne Unterschrift.
    fn rueckfrage(&self, p: &datenpaket::Paket) -> bool {
        let tag = i18n::datum_aus_iso(&p.stand, self.lang);
        let quelle = if p.quelle.is_empty() { self.t("dataSourceUnknown") } else { p.quelle.clone() };
        let text = self.tf("dataConfirmText", &[("what", &self.t(p.art.name_schluessel())), ("date", &tag),
            ("count", &p.dateien.len().to_string()), ("source", &quelle)]);
        rfd::MessageDialog::new().set_title(self.t("dataConfirmTitle")).set_description(text)
            .set_level(rfd::MessageLevel::Warning).set_buttons(rfd::MessageButtons::YesNo).show() == rfd::MessageDialogResult::Yes
    }

    /// Ein geprüftes, abgelegtes Paket in Betrieb nehmen; gibt die Meldung dazu zurück.
    fn paket_angewendet(&mut self, paket: &datenpaket::Paket, ordner: &Path) -> String {
        let art = self.t(paket.art.name_schluessel());
        let tag = i18n::datum_aus_iso(&paket.stand, self.lang);
        match paket.art {
            Art::Bankdaten | Art::Eigene => {
                // Liste samt eigenen Ergänzungen neu aufbauen; bei neuer Liste dient die alte zum Vergleich.
                let neu = bankdaten::laden(Some(ordner));
                if paket.art == Art::Bankdaten { self.daten_bisher = Some(std::mem::replace(&mut self.daten, neu)); } else { self.daten = neu; }
                self.refresh_detail();
            }
            Art::Designs => {
                self.tpl = Templates::load_mit(&datenpaket::designs(crate::embedded_logos::DESIGNS, ordner));
                self.refresh_all();
            }
            Art::Vorlagen => {
                crate::vorlagen::neu_laden();
                self.refresh_all();
            }
            Art::Logos => self.logos_anmelden(),
        }
        self.tf("dataImported", &[("what", &art), ("date", &tag)])
    }
}
