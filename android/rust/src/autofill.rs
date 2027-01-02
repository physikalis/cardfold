//! Autofill-Dienst (Kotlin) → Rust: Kartendaten ausfüllen und neue Anmeldungen speichern.
//! Läuft im Prozess des Dienstes bzw. der kleinen Autofill-Activity, ohne Slint-Oberfläche.
//! Genutzt wird immer der Tresor zum Ausfüllen (`merker::ausfuell_tresor`), wie in findLogins.

use crate::*;

pub(crate) fn out(env: &JNIEnv, s: String) -> jstring {
    env.new_string(s).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

fn err(msg: impl std::fmt::Display) -> String { serde_json::json!({"error": msg.to_string()}).to_string() }

pub(crate) fn open(dir: &str, pw: &str) -> Result<vault::Vault, String> {
    let path = merker::ausfuell_tresor(Path::new(dir)).ok_or_else(|| sprache::kt("andAfNoVault"))?;
    schluessel::oeffnen(&path, pw).map_err(|e| match e { vault::VaultError::WrongPassword => sprache::kt("andWrongPassword"), e => e.to_string() })
}

/// Karten mit Nummer und Kunden-, Bonus- und Mitgliedskarten: [{"title","number","member","holder","expiry","month","year","cvv","network"}].
/// `expiry` als MM/JJ, `month` zweistellig, `year` vierstellig. Archivierte nur, wenn es von derselben Art sonst nichts gibt.
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_Native_findCards<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>, pw: JString<'l>) -> jstring {
    let dir = jstr(&mut env, &dir).unwrap_or_default();
    let pw = jstr(&mut env, &pw).unwrap_or_default();
    sprache::kotlin_sprache(&mut env, Path::new(&dir));
    let r = find_cards(&dir, &pw);
    out(&env, r)
}

fn find_cards(dir: &str, pw: &str) -> String {
    let mut v = match open(dir, pw) { Ok(v) => v, Err(e) => return err(e) };
    let (mut live, _) = v.entries();
    let archiv = ablauf::archive_folders(&v, &v.folders());
    live.sort_by(|a, b| b.favorite.cmp(&a.favorite).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())));
    karten(&live, &archiv).to_string()
}

fn karten(live: &[vault::Entry], archiv: &HashSet<String>) -> serde_json::Value {
    // Archiviert, Zahlungskarte, Angaben
    let mut list: Vec<(bool, bool, serde_json::Value)> = vec![];
    for e in live {
        let number = templates::digits(e.get("Card Number").unwrap_or(""));
        let number = if number.len() < 12 { String::new() } else { number };
        // Nummer einer Kunden-, Bonus- oder Mitgliedskarte ohne Gruppierung
        let member: String = e.get("Member Number").or_else(|| e.get("Customer Number")).unwrap_or("").split_whitespace().collect();
        if number.is_empty() && member.is_empty() { continue; }
        let expiry = e.get("Expiry").and_then(templates::normalize_expiry).unwrap_or_default();
        let (month, year) = match expiry.split_once('/') { Some((m, y)) => (m.to_string(), format!("20{y}")), None => (String::new(), String::new()) };
        list.push((archiv.contains(&e.folder), !number.is_empty(), serde_json::json!({
            "title": e.title, "number": number, "member": member, "holder": e.get("Cardholder").unwrap_or(""), "expiry": expiry,
            "month": month, "year": year, "cvv": crate::klickfeld::reiner_wert("", "CVV", e.get("CVV").unwrap_or("")), "network": e.get("Network").unwrap_or(""),
        })));
    }
    ablauf::archivierte_weg(&mut list, |x| x.0, |aktuell, alt| aktuell.1 == alt.1);
    list.into_iter().map(|x| x.2).collect()
}

/// Vor dem Speichern prüfen, ob es für die App/Webseite und den Benutzer schon eine Anmeldung gibt.
/// {"status":"new"} | {"status":"exists","uuid","title","user","same"} | {"status":"address","uuid","title"} | {"error"};
/// `same` = steht mit diesem Passwort schon im Tresor, „address“ = dort nur ohne diese Adresse.
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_Native_saveCheck<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>, pw: JString<'l>, url: JString<'l>, user: JString<'l>, pass: JString<'l>) -> jstring {
    let dir = jstr(&mut env, &dir).unwrap_or_default();
    let pw = jstr(&mut env, &pw).unwrap_or_default();
    let url = jstr(&mut env, &url).unwrap_or_default();
    let user = jstr(&mut env, &user).unwrap_or_default();
    let pass = jstr(&mut env, &pass).unwrap_or_default();
    sprache::kotlin_sprache(&mut env, Path::new(&dir));
    let r = save_check(&dir, &pw, &url, &user, &pass);
    out(&env, r)
}

/// Gehört der Eintrag mit einer seiner Adressen zur App bzw. Webseite? 3 = gleiche App oder genau dieser Rechner,
/// sonst wie `adressen::passt`.
fn same_target(live: &[vault::Entry], e: &vault::Entry, url: &str) -> u8 {
    adressen::adressen(live, e).iter().map(|u| match adressen::passt(u, url) {
        2 if adressen::rechner(u.trim().trim_matches('"')).0 == adressen::rechner(url).0 => 3,
        n => n,
    }).max().unwrap_or(0)
}

/// Vorhandene Anmeldung für Seite und Benutzer (KeePass-Feldverweise aufgelöst); der genaue Rechner geht vor.
/// Ohne Benutzername nur, wenn genau ein Eintrag in Frage kommt.
pub(crate) fn treffer<'a>(live: &'a [vault::Entry], url: &str, user: &str) -> Option<&'a vault::Entry> {
    for stufe in [3, 2, 1] {
        let alle: Vec<&vault::Entry> = live.iter().filter(|e| e.get("Password").is_some() && same_target(live, e, url) == stufe).collect();
        let hit = if user.is_empty() { if alle.len() == 1 { alle.first().copied() } else { None } }
                  else { alle.iter().copied().find(|e| verweise::feld(live, e, "UserName").eq_ignore_ascii_case(user)) };
        if hit.is_some() || (user.is_empty() && !alle.is_empty()) { return hit; }
    }
    None
}

/// Dieselbe Anmeldung liegt schon im Tresor, nur ohne diese Adresse: ergänzen statt doppelt anlegen (wie src/browser_eigen.rs).
/// Nur sinnvoll, wenn `treffer` nichts findet.
pub(crate) fn ohne_adresse<'a>(live: &'a [vault::Entry], user: &str, pass: &str) -> Option<&'a vault::Entry> {
    if user.is_empty() || pass.is_empty() { return None; }
    live.iter().find(|e| verweise::feld(live, e, "UserName").eq_ignore_ascii_case(user) && verweise::feld(live, e, "Password") == pass)
}

fn save_check(dir: &str, pw: &str, url: &str, user: &str, pass: &str) -> String {
    let mut v = match open(dir, pw) { Ok(v) => v, Err(e) => return err(e) };
    let (live, _) = v.entries();
    pruefen(&live, url, user, pass).to_string()
}

fn pruefen(live: &[vault::Entry], url: &str, user: &str, pass: &str) -> serde_json::Value {
    let f = |e: &vault::Entry, k: &str| verweise::feld(live, e, k);
    // Von Hand eingetippt, was schon im Tresor steht: nichts zu fragen.
    let schon_da = |e: &&vault::Entry| !pass.is_empty() && same_target(live, e, url) > 0 && f(e, "Password") == pass && (user.is_empty() || f(e, "UserName").eq_ignore_ascii_case(user));
    let same = live.iter().find(schon_da);
    match same.or_else(|| treffer(live, url, user)) {
        Some(e) => serde_json::json!({"status": "exists", "uuid": e.uuid, "title": f(e, "Title"), "user": f(e, "UserName"), "same": same.is_some()}),
        None => match ohne_adresse(live, user, pass) {
            Some(e) => serde_json::json!({"status": "address", "uuid": e.uuid, "title": f(e, "Title")}),
            None => serde_json::json!({"status": "new"}),
        },
    }
}

/// Anmeldung schreiben. `json`: {"action":"new"|"update"|"address","uuid","title","user","pass","url"}; `title` zählt nur bei „new“.
/// Antwort {"ok":true,"title"} oder {"error"}.
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_Native_saveCommit<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>, pw: JString<'l>, json: JString<'l>) -> jstring {
    let dir = jstr(&mut env, &dir).unwrap_or_default();
    let pw = jstr(&mut env, &pw).unwrap_or_default();
    let json = jstr(&mut env, &json).unwrap_or_default();
    sprache::kotlin_sprache(&mut env, Path::new(&dir));
    let r = save_commit(&dir, &pw, &json);
    out(&env, r)
}

fn save_commit(dir: &str, pw: &str, json: &str) -> String {
    let Ok(j) = serde_json::from_str::<serde_json::Value>(json) else { return err(sprache::kt("andAfInvalidData")) };
    if j["action"] != "address" && j.get("pass").and_then(|x| x.as_str()).unwrap_or("").is_empty() { return err(sprache::kt("andKtNoPassword")); }
    let mut v = match open(dir, pw) { Ok(v) => v, Err(e) => return err(e) };
    let titel = match anwenden(&mut v, &j) { Ok(t) => t, Err(e) => return err(e) };
    // Läuft die App selbst (gleicher Prozess), den geöffneten Tresor neu laden, damit ihr nächstes Speichern nichts überschreibt.
    let path = v.path.clone();
    let _ = slint::invoke_from_event_loop(move || reload_from_disk(path));
    serde_json::json!({"ok": true, "title": titel}).to_string()
}

/// Anmeldung in den geöffneten Tresor schreiben (`json` wie bei `saveCommit`); Ergebnis ist der Titel des Eintrags.
pub(crate) fn anwenden(v: &mut vault::Vault, j: &serde_json::Value) -> Result<String, String> {
    let g = |k: &str| j.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let (action, uuid, title, user, pass, url) = (g("action"), g("uuid"), g("title"), g("user"), g("pass"), g("url"));
    let (live, _) = if action == "new" { (vec![], vec![]) } else { v.entries() };
    let mut e = if action != "new" {
        match live.iter().find(|e| e.uuid == uuid) { Some(e) => e.clone(), None => return Err(sprache::kt("andAfEntryGone")) }
    } else {
        let mut e = v.new_entry("login");
        e.title = if title.trim().is_empty() { import::host_of(&url) } else { title.trim().to_string() };
        e.set("URL", &url);
        e
    };
    if action == "address" {
        let k = if e.get("URL").is_none() { "URL".to_string() } else { adressen::freies_feld(|k| e.get(k).is_some()) };
        e.set(&k, &url);
        e.modified = chrono::Utc::now().naive_utc();
        return v.upsert(&e).map(|_| e.title.clone()).map_err(|x| x.to_string());
    }
    // Steht im Feld nur ein KeePass-Feldverweis, bekommt wie bei KeePassXC das Original den neuen Wert.
    let mut geaendert = vec![e.clone()];
    if !user.is_empty() && verweise::feld(&live, &e, "UserName") != user { verweise::setzen(&live, &e, "UserName", &user, &mut geaendert); }
    verweise::setzen(&live, &e, "Password", &pass, &mut geaendert);
    let jetzt = chrono::Utc::now().naive_utc();
    for x in &mut geaendert { x.modified = jetzt; }
    if let Some(x) = geaendert.iter().find_map(|x| v.upsert(x).err()) { return Err(x.to_string()); }
    Ok(geaendert[0].title.clone())
}

/// Rechnernamen der Webadressen ohne „www.“ und Port, jeder einmal; Adressen von Android-Apps zählen nicht.
pub(crate) fn rechnernamen<'a>(urls: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut aus = vec![];
    for u in urls.map(|u| u.trim().trim_matches('"')).filter(|u| !u.starts_with("androidapp:")) {
        let h = adressen::rechner(u).0;
        if !h.is_empty() && !aus.contains(&h) { aus.push(h); }
    }
    aus
}

/// Registrierbare Domains dieser Rechner für die Erweiterungen auf iPhone und iPad, damit sie Seiten wie `adressen::passt`
/// zuordnen. „github.io“ oder „com.pe“ selbst sind keine: Darunter liegen fremde Seiten.
pub(crate) fn domains(hosts: &[String]) -> Vec<String> {
    let mut aus = vec![];
    for d in hosts.iter().map(|h| import::base_domain(h)) {
        if import::base_domain(&format!("x.{d}")) == d && !aus.contains(&d) { aus.push(d); }
    }
    aus
}

/// Anmeldungen für die AutoFill-Erweiterung auf iPhone und iPad (`ios/autofill/Kern.swift`): alle Einträge mit Passwort
/// oder Zwei-Faktor-Code. Die App legt die Liste nur verschlüsselt ab und nur, wenn AutoFill in iOS eingeschaltet ist.
/// Die Seite steht erst beim Ausfüllen fest. Archivierte behalten deshalb nur Rechner, für die es keine aktuelle Anmeldung
/// gibt; ohne einen solchen stehen sie nur dabei, wenn es gar keine aktuelle gibt.
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) fn apple_liste(live: &[vault::Entry], archiv: &HashSet<String>) -> serde_json::Value {
    let brauchbar = |e: &vault::Entry| !verweise::feld(live, e, "Password").is_empty() || totp::from_values(&e.values).is_some();
    let aktuelle: Vec<String> = live.iter().filter(|e| !archiv.contains(&e.folder) && brauchbar(e)).flat_map(|e| adressen::adressen(live, e)).collect();
    let nur_archivierte = !live.iter().any(|e| !archiv.contains(&e.folder) && brauchbar(e));
    live.iter().filter_map(|e| {
        let f = |k: &str| verweise::feld(live, e, k);
        let (pass, otp) = (f("Password"), totp::from_values(&e.values));
        if pass.is_empty() && otp.is_none() { return None; }
        let mut hosts = rechnernamen(adressen::adressen(live, e).iter().map(String::as_str));
        if archiv.contains(&e.folder) && !nur_archivierte {
            hosts.retain(|h| !aktuelle.iter().any(|a| adressen::passt(a, h) > 0));
            if hosts.is_empty() { return None; }
        }
        // Vielflieger- und Kundenkonten: Die Nummer der Karte ist dort oft der Benutzername.
        let user = ["UserName", "Member Number", "Customer Number"].iter().map(|k| f(k)).find(|w| !w.trim().is_empty()).unwrap_or_default();
        let otp = otp.map(|t| serde_json::json!({"geheim": totp::base32_encode(&t.secret), "schritt": t.period.max(1), "stellen": t.digits, "steam": t.steam,
            "art": match t.algo { totp::Algo::Sha1 => 1, totp::Algo::Sha256 => 256, totp::Algo::Sha512 => 512 }}));
        Some(serde_json::json!({"id": e.uuid, "titel": f("Title"), "host": hosts.first().map_or("", String::as_str), "hosts": hosts, "domains": domains(&hosts), "user": user, "pass": pass, "otp": otp}))
    }).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn eintrag(uuid: &str, werte: &[(&str, &str)]) -> vault::Entry {
        let jetzt = chrono::NaiveDateTime::default();
        vault::Entry { uuid: uuid.into(), type_id: "login".into(), title: uuid.into(), values: werte.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), design: None,
            attachments: vec![], tags: vec![], favorite: false, in_trash: false, created: jetzt, modified: jetzt, moved: None, folder: String::new(), protected: Default::default() }
    }

    #[test]
    fn speicherfrage_nur_bei_neuem() {
        let app = "androidapp://com.comdirect.phototan";
        let live = [eintrag("app", &[("URL", app), ("Password", "geheim")]), eintrag("web", &[("URL", "https://www.comdirect.de"), ("UserName", "12345678"), ("Password", "pin")])];
        let p = |url: &str, user: &str, pass: &str| { let j = pruefen(&live, url, user, pass); (j["status"].as_str().unwrap().to_string(), j["same"].as_bool().unwrap_or(false)) };
        assert_eq!(p(app, "", "geheim"), ("exists".into(), true));
        assert_eq!(p(app, "", "neu"), ("exists".into(), false));
        assert_eq!(p("https://kunde.comdirect.de", "12345678", "pin"), ("exists".into(), true));
        assert_eq!(p("https://www.comdirect.de", "12345678", "pin"), ("exists".into(), true));
        assert_eq!(p("https://www.comdirect.de", "999", "pin"), ("new".into(), false));
        // Dieselbe Anmeldung auf einer Seite oder in einer App, die der Eintrag noch nicht kennt
        assert_eq!(p("https://www.comdirect.com", "12345678", "pin"), ("address".into(), false));
        assert_eq!(p("androidapp://com.comdirect.app", "12345678", "pin"), ("address".into(), false));
        assert_eq!(p("https://www.comdirect.com", "12345678", "anders"), ("new".into(), false));
        assert_eq!(p("https://www.comdirect.com", "", "pin"), ("new".into(), false));
        // Ähnlicher Name: nur für die Reihenfolge
        assert!(crate::app_aehnlich("com.comdirect.phototan", "https://www.comdirect.de") && crate::app_aehnlich("de.ing.banking", "https://www.ing.de"));
        assert!(!crate::app_aehnlich("com.banking.app", "https://www.ing.de") && !crate::app_aehnlich("com.android.app", "") && !crate::app_aehnlich("com.comdirect.phototan", app));
    }

    #[test]
    fn zusatzadressen_zaehlen_mit() {
        let live = [eintrag("a", &[("URL", "https://www.example.de"), ("KP2A_URL", "https://konto.example.org"), ("KP2A_URL_1", "androidapp://de.example"), ("UserName", "erika"), ("Password", "p")]),
                    eintrag("b", &[("URL", "https://example.org"), ("UserName", "erika"), ("Password", "q")])];
        let t = |url: &str| treffer(&live, url, "erika").map(|e| e.uuid.as_str());
        assert_eq!((t("androidapp://de.example"), t("https://konto.example.org"), t("https://login.example.org"), t("androidapp://de.fremd")), (Some("a"), Some("a"), Some("b"), None));
        let adr = adressen::adressen(&live, &live[0]);
        assert_eq!([url_score(&adr, "de.example", ""), url_score(&adr, "org.browser", "konto.example.org"), url_score(&adr, "org.browser", "shop.example.org"), url_score(&adr, "de.fremd", ""), url_score(&adr, "", "")], [2, 2, 1, 0, 0]);
    }

    /// Die Regel in ios/widget/Gruppe.swift (gleicher Rechner oder gleiche Domain) trifft dieselben Seiten wie PC und Android.
    #[test]
    fn domains_wie_am_pc() {
        let hosts = ["login.example.org", "shop.example.org", "github.io", "eine.github.io", "com.pe", "bank.com.pe", "192.168.1.1", "nas", "example.co.uk"].map(String::from);
        assert_eq!(domains(&hosts), ["example.org", "eine.github.io", "bank.com.pe", "example.co.uk"]);
        for h in &hosts {
            let d = domains(std::slice::from_ref(h));
            for s in ["example.org", "login.example.org", "a.b.example.org", "badexample.org", "github.io", "eine.github.io", "x.eine.github.io", "andere.github.io", "zona.bank.com.pe", "fremd.com.pe",
                      "192.168.1.1", "192.168.1.2", "nas", "www2.example.co.uk", "anders.co.uk"] {
                let ios = h == s || d.iter().any(|d| s == d || s.ends_with(&format!(".{d}")));
                assert_eq!(ios, adressen::passt(h, s) > 0, "{h} / {s}");
            }
        }
    }

    #[test]
    fn liste_fuer_apple_autofill() {
        let e = eintrag;
        let live = [e("a", &[("URL", "https://www.example.org:8443/x"), ("KP2A_URL", "androidapp://org.example"), ("KP2A_URL_1", "https://example.org"), ("KP2A_URL_2", "konto.example.net"), ("UserName", "erika"), ("Password", "p1")]),
                    e("b", &[("Card Number", "4111111111111111"), ("PIN", "1234")]),
                    e("c", &[("URL", "androidapp://org.example"), ("Member Number", "M 1"), ("Password", "p2")]),
                    e("d", &[(totp::KEY_OTP, "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP&digits=8&algorithm=SHA256&period=60")])];
        let j = apple_liste(&live, &HashSet::new());
        let l = j.as_array().unwrap();
        assert_eq!(l.iter().map(|x| x["id"].as_str().unwrap()).collect::<Vec<_>>(), ["a", "c", "d"]);
        assert_eq!((l[0]["host"].as_str(), l[0]["pass"].as_str()), (Some("example.org"), Some("p1")));
        assert_eq!((&l[0]["hosts"], &l[0]["domains"]), (&serde_json::json!(["example.org", "konto.example.net"]), &serde_json::json!(["example.org", "example.net"])));
        assert_eq!((l[1]["host"].as_str(), l[1]["hosts"].as_array().unwrap().len(), l[1]["user"].as_str()), (Some(""), 0, Some("M 1")));
        assert_eq!(l[2]["otp"], serde_json::json!({"geheim": "JBSWY3DPEHPK3PXP", "schritt": 60, "stellen": 8, "steam": false, "art": 256}));
        assert!(!j.to_string().contains("1234\"") && !j.to_string().contains("4111111111111111"));
    }

    /// Archivierte nur, wenn es sonst nichts gibt.
    #[test]
    fn archivierte_fuer_apple_und_karten() {
        let archiv: HashSet<String> = ["archiv".to_string()].into();
        let alt = |mut e: vault::Entry| { e.folder = "archiv".into(); e };
        let titel = |j: &serde_json::Value, k: &str| j.as_array().unwrap().iter().map(|x| x[k].as_str().unwrap().to_string()).collect::<Vec<_>>();
        let neu = eintrag("neu", &[("URL", "https://www.example.org"), ("UserName", "erika"), ("Password", "p")]);
        let beide = alt(eintrag("beide", &[("URL", "https://login.example.org"), ("KP2A_URL", "https://frueher.example"), ("Password", "q")]));
        let gleich = alt(eintrag("gleich", &[("URL", "https://example.org"), ("Password", "q")]));
        let ohne = alt(eintrag("ohne", &[("Password", "q")]));
        let j = apple_liste(&[neu, beide.clone(), gleich.clone(), ohne.clone()], &archiv);
        assert_eq!(titel(&j, "id"), ["neu", "beide"]);
        assert_eq!(j[1]["hosts"], serde_json::json!(["frueher.example"]), "archivierte Anmeldung verdrängt die aktuelle");
        assert_eq!(titel(&apple_liste(&[beide, gleich, ohne], &archiv), "id"), ["beide", "gleich", "ohne"]);
        let karte = |n: &str, k: &str, w: &str| eintrag(n, &[(k, w)]);
        let (visa, alte) = (karte("Visa", "Card Number", "4111111111111111"), alt(karte("Alte Visa", "Card Number", "4242424242424242")));
        let bonus = alt(karte("Alter Bonus", "Customer Number", "123"));
        assert_eq!(titel(&karten(&[visa, alte.clone(), bonus.clone()], &archiv), "title"), ["Visa", "Alter Bonus"]);
        assert_eq!(titel(&karten(&[alte, bonus], &archiv), "title"), ["Alte Visa", "Alter Bonus"]);
    }
}
