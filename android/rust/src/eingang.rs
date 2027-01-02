//! Eingang: neue Anmeldungen, die auf iPhone und iPad außerhalb der App vorgemerkt wurden (Safari-Erweiterung, AutoFill).
//!
//! Die Erweiterungen kennen den Tresor nicht. Sie verschlüsseln jede Anmeldung für den Schlüssel der App
//! (`ios/safari/Eingang.swift`) und legen sie in den gemeinsamen Ordner. Nach dem Entsperren fragt Cardfold einzeln, ob ein
//! neuer Eintrag entstehen oder ein vorhandener das neue Passwort bekommen soll. Ohne Antwort bleibt die Anmeldung vorgemerkt.

use crate::*;
use std::sync::Mutex;

/// `eintrag`: Kennung des Eintrags, der die Adresse `seite` bekommen soll (dann ohne Passwort); leer bei einer neuen Anmeldung.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Neu { pub id: String, pub seite: String, pub user: String, pub pass: String, pub eintrag: String, pub zeit: f64 }

/// Adresse für einen Eintrag, den es hier nicht gibt (gelöscht oder in einem anderen Tresor): so lange aufheben.
const AUFHEBEN: f64 = 30.0 * 86_400.0;

/// Was wäre mit einer vorgemerkten Anmeldung zu tun?
#[derive(Debug, PartialEq)]
pub enum Stand { Neu, /** steht genauso im Tresor */ Gleich, Aendern { uuid: String, titel: String }, /** steht dort ohne diese Adresse */ Adresse { uuid: String, titel: String }, /** Eintrag nicht in diesem Tresor */ Anderswo }

/// Bis zum nächsten Entsperren zurückgestellt
static SPAETER: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Außerhalb von iOS gibt es keinen Eingang; die Tests füllen ihn hier.
#[cfg(not(target_os = "ios"))]
pub(crate) static PROBE: Mutex<Vec<Neu>> = Mutex::new(Vec::new());

#[cfg(target_os = "ios")]
fn lesen() -> Vec<Neu> { aus_json(&ios::eingang_lesen()) }
#[cfg(target_os = "ios")]
fn weg(id: &str) { ios::eingang_weg(id) }
#[cfg(not(target_os = "ios"))]
fn lesen() -> Vec<Neu> { PROBE.lock().map(|p| p.clone()).unwrap_or_default() }
#[cfg(not(target_os = "ios"))]
fn weg(id: &str) { if let Ok(mut p) = PROBE.lock() { p.retain(|n| n.id != id); } }

/// Liste aus `cf_eingang_lesen`; Unvollständiges fällt weg.
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
fn aus_json(j: &str) -> Vec<Neu> {
    let liste: Vec<serde_json::Value> = serde_json::from_str(j).unwrap_or_default();
    liste.iter().filter_map(|v| {
        let g = |k: &str| v.get(k)?.as_str().map(String::from);
        let eintrag = g("eintrag").unwrap_or_default();
        Some(Neu { id: g("id")?, seite: g("seite").filter(|s| !s.is_empty())?, user: g("user")?, pass: g("pass").filter(|p| !p.is_empty() || !eintrag.is_empty())?, eintrag, zeit: v["zeit"].as_f64().unwrap_or(0.0) })
    }).collect()
}

fn adresse(n: &Neu) -> String { format!("https://{}", n.seite) }

fn einordnen(live: &[vault::Entry], n: &Neu) -> Stand {
    if !n.eintrag.is_empty() {
        return match live.iter().find(|e| e.uuid == n.eintrag) {
            Some(e) if adressen::treffer(live, e, &adresse(n)) > 0 => Stand::Gleich,
            Some(e) => Stand::Adresse { uuid: e.uuid.clone(), titel: verweise::feld(live, e, "Title") },
            None => Stand::Anderswo,
        };
    }
    match autofill::treffer(live, &adresse(n), &n.user) {
        None => match autofill::ohne_adresse(live, &n.user, &n.pass) {
            Some(e) => Stand::Adresse { uuid: e.uuid.clone(), titel: verweise::feld(live, e, "Title") },
            None => Stand::Neu,
        },
        Some(e) if verweise::feld(live, e, "Password") == n.pass => Stand::Gleich,
        Some(e) => Stand::Aendern { uuid: e.uuid.clone(), titel: verweise::feld(live, e, "Title") },
    }
}

/// Nach dem Entsperren: Zurückgestelltes wieder vorlegen.
pub fn nach_entsperren() {
    if let Ok(mut s) = SPAETER.lock() { s.clear(); }
    pruefen();
}

/// Nächste vorgemerkte Anmeldung vorlegen; ohne offenen Tresor oder während einer anderen Frage geschieht nichts.
pub fn pruefen() {
    let frei = with_st(|s| { let w = s.w(); s.vault.is_some() && s.confirm.is_none() && !w.get_confirm_open() && w.get_screen() == "list" }).unwrap_or(false);
    if !frei { return; }
    let liste = lesen();
    if liste.is_empty() { return; }
    let spaeter = SPAETER.lock().map(|s| s.clone()).unwrap_or_default();
    let Some((live, tresor)) = with_st(|s| s.vault.as_mut().map(|v| (v.entries().0, v.name()))).flatten() else { return };
    for n in liste {
        if spaeter.contains(&n.id) { continue; }
        let wer = if n.user.is_empty() { tr("andKtNoUser") } else { trf("andKtUserLabel", &[("user", &n.user)]) };
        let stand = einordnen(&live, &n);
        match &stand {
            // Erst vergessen, wenn die Anmeldung auch in der Datei steht: Das letzte Speichern kann gescheitert sein.
            Stand::Gleich => match with_st(|s| s.vault.as_mut().map(|v| v.sichern_oder_retten())).flatten() {
                Some(None) => weg(&n.id),
                Some(Some(meldung)) => { if let Ok(mut s) = SPAETER.lock() { s.push(n.id); } flash(meldung); }
                None => return,
            },
            Stand::Anderswo => if totp::now_secs() as f64 - n.zeit > AUFHEBEN { weg(&n.id) },
            Stand::Neu => {
                let text = trf("inboxNewText", &[("host", &n.seite), ("who", &wer), ("vault", &tresor)]);
                return edit::ask(tr("andKtSaveLoginQuestion"), text, tr("save"), false, edit::ConfirmAct::Eingang(n, stand));
            }
            Stand::Aendern { titel, .. } => {
                let text = trf("andKtUpdateQuestion", &[("title", titel), ("who", &wer)]);
                return edit::ask(tr("browserUpdateTitle"), text, tr("browserUpdateOk"), false, edit::ConfirmAct::Eingang(n, stand));
            }
            Stand::Adresse { titel, .. } => {
                let text = trf("andKtAddressQuestion", &[("title", titel), ("who", &wer), ("url", &n.seite)]);
                return edit::ask(tr("browserAddressTitle"), text, tr("browserAddressOk"), false, edit::ConfirmAct::Eingang(n, stand));
            }
        }
    }
}

/// „Speichern“, „Aktualisieren“ bzw. „Hinzufügen“
pub fn speichern(n: Neu, stand: Stand) {
    let (action, uuid) = match stand { Stand::Aendern { uuid, .. } => ("update", uuid), Stand::Adresse { uuid, .. } => ("address", uuid), _ => ("new", String::new()) };
    let j = serde_json::json!({"action": action, "uuid": uuid, "title": "", "user": n.user, "pass": n.pass, "url": adresse(&n)});
    let r = with_st(|s| s.vault.as_mut().map(|v| autofill::anwenden(v, &j))).flatten();
    match r {
        Some(Ok(titel)) => {
            weg(&n.id);
            edit::after_change(Ok(()), Some(trf(if action == "new" { "andKtSaved" } else { "andKtUpdated" }, &[("title", &titel)])));
        }
        Some(Err(e)) => {
            if let Ok(mut s) = SPAETER.lock() { s.push(n.id); }
            flash(trf("saveFailed", &[("error", &e)]));
        }
        None => {}
    }
    pruefen();
}

/// „Abbrechen“: verwerfen oder für später behalten?
pub fn abgelehnt(n: Neu) {
    // Nur eine Adresse: Es geht nichts verloren, auch mehrfach Vorgemerktes ist erledigt.
    if !n.eintrag.is_empty() {
        for x in lesen().iter().filter(|x| x.eintrag == n.eintrag && x.seite == n.seite) { weg(&x.id); }
        return pruefen();
    }
    edit::ask(tr("inboxDiscardTitle"), trf("inboxDiscardText", &[("host", &n.seite)]), tr("discard"), true, edit::ConfirmAct::EingangWeg(n));
}

pub fn verwerfen(n: &Neu) { weg(&n.id); pruefen(); }

pub fn behalten(n: Neu) {
    if let Ok(mut s) = SPAETER.lock() { s.push(n.id); }
    pruefen();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eintrag(url: &str, user: &str, pass: &str) -> vault::Entry {
        autofill::tests::eintrag(&format!("{url}|{user}"), &[("URL", url), ("UserName", user), ("Password", pass)])
    }

    #[test]
    fn liste_aus_json() {
        let l = aus_json(r#"[{"id":"1","seite":"example.org","user":"","pass":"x","zeit":1.5},{"id":"2","seite":"example.org","user":"a","pass":""},{"seite":"b"},{"id":"3","seite":"example.net","user":"a","pass":"","eintrag":"e1","zeit":2}]"#);
        assert_eq!(l, [Neu { id: "1".into(), seite: "example.org".into(), pass: "x".into(), zeit: 1.5, ..Default::default() },
                       Neu { id: "3".into(), seite: "example.net".into(), user: "a".into(), eintrag: "e1".into(), zeit: 2.0, ..Default::default() }]);
        assert!(aus_json("").is_empty() && aus_json("{}").is_empty());
    }

    #[test]
    fn neu_gleich_oder_aendern() {
        let live = [eintrag("https://www.example.org/login", "erika", "alt"), eintrag("https://shop.example.org", "erika", "laden"), eintrag("bank.example", "4711", "x"),
                    eintrag("bank.example", "4712", "y")];
        let n = |seite: &str, user: &str, pass: &str| Neu { id: "1".into(), seite: seite.into(), user: user.into(), pass: pass.into(), ..Default::default() };
        let aendern = |i: usize| Stand::Aendern { uuid: live[i].uuid.clone(), titel: live[i].title.clone() };
        assert_eq!(einordnen(&live, &n("example.org", "Erika", "alt")), Stand::Gleich);
        assert_eq!(einordnen(&live, &n("www.example.org", "erika", "neu")), aendern(0));
        // Der genaue Rechner geht vor, danach zählt die übergeordnete Adresse; eine fremde Endung nie.
        assert_eq!(einordnen(&live, &n("shop.example.org", "erika", "neu")), aendern(1));
        assert_eq!(einordnen(&live, &n("login.example.org", "erika", "neu")), aendern(0));
        assert_eq!(einordnen(&live, &n("badexample.org", "erika", "neu")), Stand::Neu);
        assert_eq!(einordnen(&live, &n("example.org", "max", "neu")), Stand::Neu);
        // Gleicher Benutzer und gleiches Passwort an einer unbekannten Adresse: dort ergänzen
        assert_eq!(einordnen(&live, &n("laden.example.net", "erika", "laden")), Stand::Adresse { uuid: live[1].uuid.clone(), titel: live[1].title.clone() });
        // Beim Ausfüllen gewählter Eintrag mit anderer Adresse
        let e = |seite: &str, uuid: &str| Neu { eintrag: uuid.into(), ..n(seite, "", "") };
        assert_eq!(einordnen(&live, &e("laden.example.net", &live[1].uuid)), Stand::Adresse { uuid: live[1].uuid.clone(), titel: live[1].title.clone() });
        assert_eq!((einordnen(&live, &e("www.example.org", &live[1].uuid)), einordnen(&live, &e("laden.example.net", "fremd"))), (Stand::Gleich, Stand::Anderswo));
        // Ohne Benutzername nur bei genau einem Treffer ändern
        assert_eq!(einordnen(&live, &n("shop.example.org", "", "neu")), aendern(1));
        assert_eq!(einordnen(&live, &n("bank.example", "", "neu")), Stand::Neu);
    }
}
