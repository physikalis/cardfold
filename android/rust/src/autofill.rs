//! Autofill-Dienst (Kotlin) → Rust: Kartendaten ausfüllen und neue Anmeldungen speichern.
//! Läuft im Prozess des Dienstes bzw. der kleinen Autofill-Activity, ohne Slint-Oberfläche.
//! Genutzt wird immer der Tresor „aktuell“ (wie findLogins).

use crate::*;

fn out(env: &JNIEnv, s: String) -> jstring {
    env.new_string(s).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

fn err(msg: impl std::fmt::Display) -> String { serde_json::json!({"error": msg.to_string()}).to_string() }

fn open(dir: &str, pw: &str) -> Result<vault::Vault, String> {
    let path = vault_path(Path::new(dir)).ok_or_else(|| sprache::kt("andAfNoVault"))?;
    vault::Vault::open(&path, pw).map_err(|e| match e { vault::VaultError::WrongPassword => sprache::kt("andWrongPassword"), e => e.to_string() })
}

/// Kartendaten aller Karten mit Nummer: [{"title","number","holder","expiry","month","year","cvv","network"}].
/// `expiry` als MM/JJ, `month` zweistellig, `year` vierstellig.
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
    live.sort_by(|a, b| b.favorite.cmp(&a.favorite).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())));
    let mut list = vec![];
    for e in &live {
        let number = templates::digits(e.get("Card Number").unwrap_or(""));
        if number.len() < 12 { continue; }
        let expiry = e.get("Expiry").and_then(templates::normalize_expiry).unwrap_or_default();
        let (month, year) = match expiry.split_once('/') { Some((m, y)) => (m.to_string(), format!("20{y}")), None => (String::new(), String::new()) };
        list.push(serde_json::json!({
            "title": e.title, "number": number, "holder": e.get("Cardholder").unwrap_or(""), "expiry": expiry,
            "month": month, "year": year, "cvv": e.get("CVV").unwrap_or(""), "network": e.get("Network").unwrap_or(""),
        }));
    }
    serde_json::Value::Array(list).to_string()
}

/// Vor dem Speichern prüfen, ob es für die App/Webseite und den Benutzer schon eine Anmeldung gibt.
/// {"status":"new"} | {"status":"exists","uuid","title","same"} | {"error"}
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_Native_saveCheck<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>, pw: JString<'l>, url: JString<'l>, user: JString<'l>) -> jstring {
    let dir = jstr(&mut env, &dir).unwrap_or_default();
    let pw = jstr(&mut env, &pw).unwrap_or_default();
    let url = jstr(&mut env, &url).unwrap_or_default();
    let user = jstr(&mut env, &user).unwrap_or_default();
    sprache::kotlin_sprache(&mut env, Path::new(&dir));
    let r = save_check(&dir, &pw, &url, &user);
    out(&env, r)
}

fn same_target(e: &vault::Entry, url: &str) -> bool {
    let have = e.get("URL").unwrap_or("");
    if url.starts_with("androidapp://") { return have == url; }
    let h = import::host_of(url);
    !h.is_empty() && import::host_of(have) == h
}

fn save_check(dir: &str, pw: &str, url: &str, user: &str) -> String {
    let mut v = match open(dir, pw) { Ok(v) => v, Err(e) => return err(e) };
    let (live, _) = v.entries();
    let hit = live.iter().filter(|e| e.get("Password").is_some() && same_target(e, url))
        .find(|e| user.is_empty() || e.get("UserName").unwrap_or("").eq_ignore_ascii_case(user));
    match hit {
        Some(e) => serde_json::json!({"status": "exists", "uuid": e.uuid, "title": e.title, "user": e.get("UserName").unwrap_or(""), "same": false}).to_string(),
        None => serde_json::json!({"status": "new"}).to_string(),
    }
}

/// Anmeldung schreiben. `json`: {"action":"new"|"update","uuid","title","user","pass","url"}.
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
    let g = |k: &str| j.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let (action, uuid, title, user, pass, url) = (g("action"), g("uuid"), g("title"), g("user"), g("pass"), g("url"));
    if pass.is_empty() { return err(sprache::kt("andKtNoPassword")); }
    let mut v = match open(dir, pw) { Ok(v) => v, Err(e) => return err(e) };
    let mut e = if action == "update" {
        let (live, _) = v.entries();
        match live.into_iter().find(|e| e.uuid == uuid) { Some(e) => e, None => return err(sprache::kt("andAfEntryGone")) }
    } else {
        let mut e = v.new_entry("login");
        e.title = if title.trim().is_empty() { import::host_of(&url) } else { title.trim().to_string() };
        e.set("URL", &url);
        e
    };
    if !user.is_empty() { e.set("UserName", &user); }
    e.set("Password", &pass);
    if action == "update" && !title.trim().is_empty() { e.title = title.trim().to_string(); }
    e.modified = chrono::Utc::now().naive_utc();
    if let Err(x) = v.upsert(&e) { return err(x); }
    // Läuft die App selbst (gleicher Prozess), den geöffneten Tresor neu laden, damit ihr nächstes Speichern nichts überschreibt.
    let path = v.path.clone();
    let _ = slint::invoke_from_event_loop(move || reload_from_disk(path));
    serde_json::json!({"ok": true, "title": e.title}).to_string()
}
