//! Cardfold-Tastatur auf Android (`Tastatur.kt`): alle Einträge mit den Feldern, die sie einsetzen kann.
//!
//! Gegenstück zur Tastatur auf iPhone und iPad, mit denselben Regeln für die Felder (schritt.rs). Dazu kommt der Weg ohne
//! geöffnete App: entsperren wie beim Ausfüllen, Eintrag wählen, Felder antippen.

use crate::*;
use serde_json::{Value, json};

/// So lange reichen die mitgegebenen Zwei-Faktor-Codes; spätestens dann vergisst die Tastatur den Eintrag.
const DAUER: u64 = 600;

/// Einsetzbare Angaben zur gezeigten Auswahl. Kotlin erhält nur die Titel und danach die Felder des gewählten Eintrags.
static AUSWAHL: std::sync::Mutex<Vec<Value>> = std::sync::Mutex::new(vec![]);

/// Nur Titel und Zusatz jedes Eintrags, für die Anzeige
fn namen(l: &Value) -> Value { l.as_array().into_iter().flatten().map(|x| json!({"titel": x["titel"], "zusatz": x["zusatz"]})).collect() }

/// Einsetzbare Angaben eines Eintrags in der Reihenfolge seines Kartentyps. `name` liefert den Feldnamen zum Textschlüssel.
fn zeilen(e: &vault::Entry, t: &types::CardType, name: &dyn Fn(&str) -> String) -> Vec<DRow> {
    let felder = sonder::all_fields(e, t);
    let mut rows = vec![];
    for g in types::group_order(&felder) {
        for f in felder.iter().filter(|f| f.group == g && !types::INTERNAL_KEYS.contains(&f.key.as_str()) && f.key != "Notes" && !totp::is_otp_key(&f.key)) {
            let Some(w) = e.get(&f.key).filter(|w| !w.trim().is_empty()) else { continue };
            // Auswahlwerte stehen als Kürzel im Tresor und gehören in kein Eingabefeld.
            if matches!(f.kind.as_str(), "select" | "boolean" | "multiline" | "link" | "url") || f.key == "URL" || f.key == "Linked Account" || (!f.protected && w.trim().starts_with("http")) { continue; }
            let label = f.label_key.as_deref().filter(|k| i18n::has(k)).map(name).or_else(|| f.custom_label.clone().filter(|c| !c.trim().is_empty())).unwrap_or_else(|| f.key.clone());
            let copy = crate::klickfeld::reiner_wert(&f.kind, &f.key, w);
            rows.push(DRow { label, copy, key: f.key.clone(), kind: "text".into(), secret: f.protected, ..Default::default() });
        }
    }
    if totp::from_values(&e.values).is_some() {
        let at = ["Password", "UserName"].iter().find_map(|k| rows.iter().position(|r| r.key == *k)).map_or(rows.len(), |i| i + 1);
        rows.insert(at, DRow { label: name("field_totp"), kind: "totp".into(), key: totp::KEY_OTP.into(), ..Default::default() });
    }
    rows
}

/// [{"titel","bis","felder":[{"name","wert"|"codes"}],"zusatz"}]: zur App passende zuerst, dann ähnlich benannte, dann nach Titel.
/// Archivierte nur, wenn es sonst nichts gibt: passende nur ohne aktuelle passende, übrige nur ohne aktuelle derselben Art.
fn liste(live: &[vault::Entry], archiv: &HashSet<String>, typ: &dyn Fn(&str) -> types::CardType, pkg: &str, jetzt: u64, name: &dyn Fn(&str) -> String) -> Value {
    let mut alle: Vec<(u8, String, Value, bool, bool)> = live.iter().filter_map(|roh| {
        let (e, _) = verweise::aufgeloest(live, roh);
        let rows = zeilen(&e, &typ(&e.type_id), name);
        let mut j = schritt::freigabe(&e.title, &rows, totp::from_values(&e.values).as_ref(), jetzt, jetzt + DAUER, true)?;
        let wer = ["UserName", "Member Number", "Customer Number", "Cardholder"].iter().find_map(|k| e.get(k).map(str::trim).filter(|w| !w.is_empty()));
        j["zusatz"] = json!(wer.unwrap_or(""));
        let adr = adressen::adressen(live, roh);
        let rang = if url_score(&adr, pkg, "") > 0 { 2 } else { u8::from(adr.iter().any(|u| app_aehnlich(pkg, u))) };
        let anmeldung = e.get("Password").is_some() || totp::from_values(&e.values).is_some();
        Some((rang, e.title.to_lowercase(), j, archiv.contains(&e.folder), anmeldung))
    }).collect();
    ablauf::archivierte_weg(&mut alle, |x| x.3, |aktuell, alt| if alt.0 > 1 { aktuell.0 > 1 } else { aktuell.4 == alt.4 });
    alle.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    alle.into_iter().map(|x| x.2).collect()
}

/// Titel für die Auswahl in `TastaturActivity`, oder {"error"}. Die Angaben dazu bleiben in [`AUSWAHL`]; siehe `keyboardPick`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_Native_keyboardEntries<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>, pw: JString<'l>, pkg: JString<'l>) -> jstring {
    let [dir, pw, pkg] = [&dir, &pw, &pkg].map(|s| jstr(&mut env, s).unwrap_or_default());
    sprache::kotlin_sprache(&mut env, Path::new(&dir));
    let r = autofill::open(&dir, &pw).map(|mut v| { let live = v.entries().0; liste(&live, &ablauf::archive_folders(&v, &v.folders()), &|id| typ(&v, id), &pkg, totp::now_secs(), &sprache::kt) });
    let r = r.map(|l| { let n = namen(&l); *AUSWAHL.lock().unwrap() = if let Value::Array(a) = l { a } else { vec![] }; n });
    autofill::out(&env, r.unwrap_or_else(|e| json!({"error": e})).to_string())
}

/// Angaben des gewählten Eintrags (leer bei −1 oder unbekannter Nummer); die Auswahl ist danach vergessen.
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_Native_keyboardPick<'l>(env: JNIEnv<'l>, _c: JClass<'l>, i: jint) -> jstring {
    let alle = std::mem::take(&mut *AUSWAHL.lock().unwrap());
    autofill::out(&env, usize::try_from(i).ok().and_then(|i| alle.get(i)).map(Value::to_string).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use autofill::tests::eintrag;

    #[test]
    fn passende_zuerst_und_nur_einsetzbares() {
        let typ = |id: &str| types::builtin_type(id).cloned().unwrap();
        let mut karte = eintrag("Karte", &[("Card Number", "4111 1111 1111 1111"), ("Expiry", "08/29"), ("CVV", "123"), ("PIN", "9876"), ("Cardholder", "ERIKA MUSTER"), ("Network", "visa"), ("Notes", "nur für mich")]);
        karte.type_id = "credit_card".into();
        let live = [karte, eintrag("Zugang", &[("URL", "androidapp://org.example"), ("UserName", "erika"), ("Password", " ge heim "), ("otp", "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP")]),
                    eintrag("Ähnlich", &[("URL", "https://www.beispielbank.de"), ("KP2A_URL", "androidapp://net.example.zweit"), ("Password", "x")]), eintrag("Leer", &[("URL", "https://example.net")])];
        let l = |pkg: &str| liste(&live, &HashSet::new(), &typ, pkg, 1000, &|k| k.to_string());
        let titel = |j: &Value| j.as_array().unwrap().iter().map(|x| x["titel"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(titel(&l("org.example")), ["Zugang", "Karte", "Ähnlich"]);
        assert_eq!(titel(&l("de.beispielbank.app"))[0], "Ähnlich");
        // Zusatzadresse: bestimmt die Reihenfolge, ist aber keine Taste.
        let z = l("net.example.zweit");
        assert_eq!((titel(&z)[0].as_str(), z[0]["felder"].as_array().unwrap().len()), ("Ähnlich", 1));
        let j = l("org.example");
        let felder = |i: usize| j[i]["felder"].as_array().unwrap().iter().map(|f| f["wert"].as_str().unwrap_or("Code").to_string()).collect::<Vec<_>>();
        assert_eq!(felder(0), ["erika", " ge heim ", "Code"]);
        let k = felder(1);
        for w in ["4111111111111111", "08/29", "123", "ERIKA MUSTER"] { assert!(k.contains(&w.to_string()), "{w} fehlt: {k:?}"); }
        for w in ["9876", "nur für mich", "visa"] { assert!(!k.contains(&w.to_string()), "{w} gehört nicht in die Tastatur"); }
        assert!(!j.to_string().contains("JBSWY3DPEHPK3PXP") && !j.to_string().contains("example.net"));
        assert_eq!(j[0]["zusatz"], "erika");
        // Zur Anzeige gehen nur Titel und Zusatz hinaus, nie Angaben der Einträge.
        let n = namen(&j);
        assert_eq!(n[0], json!({"titel": "Zugang", "zusatz": "erika"}));
        assert!(!n.to_string().contains("ge heim") && !n.to_string().contains("4111"));
    }

    #[test]
    fn archivierte_nur_ohne_aktuelle() {
        let typ = |id: &str| types::builtin_type(id).cloned().unwrap();
        let archiv: HashSet<String> = ["archiv".to_string()].into();
        let mut karte = eintrag("Alte Karte", &[("Card Number", "4111 1111 1111 1111")]);
        karte.type_id = "credit_card".into();
        let app = [("URL", "androidapp://org.example"), ("Password", "x")];
        let mut live = vec![karte, eintrag("Alt passend", &app), eintrag("Alt fremd", &[("Password", "x")]), eintrag("Neu fremd", &[("Password", "x")])];
        for e in &mut live[..3] { e.folder = "archiv".into(); }
        let titel = |live: &[vault::Entry]| liste(live, &archiv, &typ, "org.example", 1000, &|k| k.to_string()).as_array().unwrap().iter().map(|x| x["titel"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        // Zur App passt nur eine archivierte, und Karten gibt es nur im Archiv.
        assert_eq!(titel(&live), ["Alt passend", "Alte Karte", "Neu fremd"]);
        live.push(eintrag("Neu passend", &app));
        assert_eq!(titel(&live), ["Neu passend", "Alte Karte", "Neu fremd"]);
        live.truncate(3);
        assert_eq!(titel(&live), ["Alt passend", "Alt fremd", "Alte Karte"]);
    }
}
