//! Fingerabdruck, Face ID und Touch ID: Jeder Tresor hat seinen eigenen Platz (Android `Bio.kt`, iPhone und iPad `ios.rs`).
//!
//! Ein Platz enthält das Hauptpasswort genau eines Tresors. Einrichten (auch abgebrochen), Ausschalten und Löschen
//! betreffen nur ihn. Erst wenn ein neuer Platz steht, verschwindet der alte desselben Tresors.

use crate::*;

/// Ohne Android und iOS (Tests): Plätze im Speicher und die nächste Antwort des Geräts.
#[cfg(test)]
pub(crate) static PROBE: std::sync::Mutex<std::collections::BTreeMap<String, String>> = std::sync::Mutex::new(std::collections::BTreeMap::new());
#[cfg(test)]
pub(crate) static BESTAETIGT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Tresor, um den es gerade geht: der geöffnete, sonst der auf dem Sperrbildschirm.
pub fn tresor() -> Option<PathBuf> {
    let (dir, offen) = with_st(|s| (s.data_dir.clone(), s.vault.as_ref().map(|v| v.path.clone())))?;
    offen.or_else(|| vault_path(&dir))
}

/// Gibt es auf diesem Gerät einen Sensor, und ist ein Finger bzw. Gesicht hinterlegt?
pub fn moeglich() -> bool {
    #[cfg(target_os = "ios")]
    return ios::bio_name().is_some();
    #[cfg(not(target_os = "ios"))]
    with_activity(|env, act| env.call_method(act, "bioAvailable", "()Z", &[])?.z()).unwrap_or(false)
}

/// Ist für diesen Tresor ein Platz eingerichtet?
pub fn da(tresor: &Path) -> bool {
    #[cfg(test)]
    if PROBE.lock().unwrap().contains_key(&merker::name(tresor)) { return true; }
    #[cfg(target_os = "ios")]
    return ios::bio_da(tresor);
    #[cfg(not(target_os = "ios"))]
    with_activity(|env, act| { let n = env.new_string(merker::name(tresor))?; env.call_method(act, "bioEnrolled", "(Ljava/lang/String;)Z", &[JValue::Object(&n)])?.z() }).unwrap_or(false)
}

pub fn ok() -> bool { tresor().is_some_and(|p| da(&p)) }

/// Platz dieses Tresors verwerfen.
pub fn weg(tresor: &Path) {
    #[cfg(test)]
    PROBE.lock().unwrap().remove(&merker::name(tresor));
    #[cfg(target_os = "ios")]
    ios::bio_weg(tresor);
    call_void_str("bioClear", &merker::name(tresor));
}

/// Hauptpasswort hinter dem Finger ablegen; die Antwort kommt über `ergebnis`.
pub fn merken(tresor: &Path, pw: &str) {
    #[cfg(test)]
    {
        let ok = BESTAETIGT.load(std::sync::atomic::Ordering::Relaxed);
        if ok { PROBE.lock().unwrap().insert(merker::name(tresor), pw.to_string()); }
        ergebnis(merker::name(tresor), ok, tr(if ok { "andKtBioSetupDone" } else { "andKtCancelled" }), None);
    }
    #[cfg(target_os = "ios")]
    ios::bio_merken(tresor, pw);
    with_activity(|env, act| {
        let (n, p) = (env.new_string(merker::name(tresor))?, env.new_string(pw)?);
        env.call_method(act, "bioEnroll", "(Ljava/lang/String;Ljava/lang/String;)V", &[JValue::Object(&n), JValue::Object(&p)])?;
        Ok(())
    });
}

/// Startfenster sichtbar: Sensor still lauschen lassen, sonst abschalten (nur mit eingerichtetem Platz).
pub fn lauschen(on: bool) {
    let Some(w) = with_st(|s| s.w()) else { return };
    let name = if on { tresor().filter(|p| da(p)).map(|p| merker::name(&p)).unwrap_or_default() } else { String::new() };
    let can = with_activity(|env, act| { let n = env.new_string(&name)?; env.call_method(act, "bioListen", "(Ljava/lang/String;)Z", &[JValue::Object(&n)])?.z() }).unwrap_or(false);
    // Gleich anzeigen, was die Activity zugesagt hat; nativeBioListening korrigiert, falls der Sensor doch nicht startet.
    w.set_bio_listening(can);
}

fn entsperren() {
    let Some(p) = tresor() else { return };
    #[cfg(target_os = "ios")]
    ios::bio_lesen(&p);
    call_void_str("bioUnlock", &merker::name(&p));
}

/// „Fingerabdruck einrichten“ für den geöffneten Tresor.
fn einrichten() {
    if let Some((p, pw)) = with_st(|s| s.vault.as_ref().map(|v| (v.path.clone(), s.password.clone()))).flatten() { merken(&p, &pw); }
}

fn ausschalten() {
    let Some((w, p)) = with_st(|s| s.vault.as_ref().map(|v| (s.w(), v.path.clone()))).flatten() else { return };
    weg(&p);
    apple_ablage();
    w.set_bio_enrolled(ok());
    flash(tr("andBioOff"));
}

/// Gespeichertes Passwort passt nicht mehr (auf einem anderen Gerät geändert): Platz verwerfen und sagen, wie es weitergeht.
pub fn veraltet(tresor: &Path) {
    let Some(w) = with_st(|s| s.w()) else { return };
    weg(tresor);
    w.set_busy(false);
    w.set_bio_enrolled(ok());
    w.set_bio_listening(false);
    w.set_status_ok(false);
    w.set_status(ss(tr("andBioStale")));
}

/// Antwort des Geräts zu `tresor`: entsperren, Einrichtung melden oder Fehler zeigen.
pub fn ergebnis(name: String, gut: bool, msg: String, pw: Option<String>) {
    let Some((w, offen)) = with_st(|s| (s.w(), s.vault.is_some())) else { return };
    w.set_bio_enrolled(ok());
    let p = tresor().filter(|p| merker::name(p) == name);
    match (gut, pw) {
        // Der Finger kam zu spät: Passwort wird schon geprüft, oder es ist inzwischen ein anderer Tresor gewählt.
        (true, Some(_)) if w.get_busy() || offen => {}
        (true, Some(pw)) => if let Some(p) = p { start_unlock(p, pw, false) },
        (true, None) => { if p.is_some() { apple_ablage(); } flash(msg); }
        _ if msg.is_empty() => {}
        _ if w.get_screen() == "unlock" => if p.is_some() { w.set_status_ok(false); w.set_status(ss(msg)); },
        _ => flash(msg),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_MainActivity_nativeBioResult<'l>(mut env: JNIEnv<'l>, _this: JObject<'l>, tresor: JString<'l>, ok: jboolean, msg: JString<'l>, pw: JString<'l>) {
    let (tresor, msg) = (jstr(&mut env, &tresor).unwrap_or_default(), jstr(&mut env, &msg).unwrap_or_default());
    let pw = jstr(&mut env, &pw);
    let _ = slint::invoke_from_event_loop(move || ergebnis(tresor, ok != 0, msg, pw));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_MainActivity_nativeBioListening<'l>(_env: JNIEnv<'l>, _this: JObject<'l>, on: jboolean) {
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(w) = with_st(|s| s.w()) { w.set_bio_listening(on != 0 && w.get_screen() == "unlock"); }
    });
}

pub fn connect(w: &AppWindow) {
    w.on_bio_unlock(entsperren);
    w.on_bio_enroll(einrichten);
    w.on_bio_off(ausschalten);
    w.on_bio_arm(lauschen);
}
