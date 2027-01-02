//! Sprache der Handy-App: gewählte Sprache (einstellungen.json, Feld „sprache“; fehlt es, gilt die
//! Systemsprache), nachgeladene Sprachdateien in `files/sprachen`, Übersetzungen für Kotlin.
//!
//! Unbekannte Systemsprachen fallen wie am PC auf Englisch zurück. Der Sprachindex gilt für die ganze
//! App (Slint über `L.lang`, Rust über [`aktuell`], Kleingedrucktes der Karten über `card::SPRACHE`).

use crate::{i18n, ss, with_st, AppWindow, L};
use jni::objects::{JByteArray, JClass, JObject, JString};
use jni::sys::{jboolean, jstring};
use jni::JNIEnv;
use slint::{ComponentHandle, VecModel};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

static SPRACHE: AtomicUsize = AtomicUsize::new(0);

/// Sprachindex der Oberfläche (Reihenfolge wie `i18n::LANGS`, danach die nachgeladenen).
pub fn aktuell() -> usize { SPRACHE.load(Ordering::Relaxed) }

/// Sprachindex für Rust und das Kleingedruckte der Karten setzen (Slint: [`anwenden`]).
pub fn setzen(i: usize) {
    SPRACHE.store(i, Ordering::Relaxed);
    crate::card::SPRACHE.store(i, Ordering::Relaxed);
}

/// Ordner der nachgeladenen Sprachdateien im App-Speicher.
pub fn ordner(dir: &Path) -> PathBuf { dir.join(i18n::ORDNER) }

/// Sprachindex aus der Einstellung (Kürzel, `None` = wie das System) und der Systemsprache; unbekannt → Englisch.
pub fn index_fuer(gewaehlt: Option<&str>, system: &str) -> usize {
    gewaehlt.and_then(i18n::index).or_else(|| i18n::index(system)).unwrap_or(i18n::ERSATZ)
}

/// Gewähltes Sprachkürzel aus einstellungen.json (`None` = wie das System).
pub fn gewaehlt(dir: &Path) -> Option<String> {
    let t = std::fs::read_to_string(dir.join("einstellungen.json")).ok()?;
    let j: serde_json::Value = serde_json::from_str(&t).ok()?;
    j.get("sprache").and_then(|x| x.as_str()).map(str::trim).filter(|s| !s.is_empty()).map(String::from)
}

/// Systemsprache als BCP-47-Kürzel („de-DE“, „es-PE“) über `java.util.Locale.getDefault()`.
pub fn system_jni(env: &mut JNIEnv) -> Option<String> {
    let r = (|| -> jni::errors::Result<String> {
        let loc = env.call_static_method("java/util/Locale", "getDefault", "()Ljava/util/Locale;", &[])?.l()?;
        let tag = env.call_method(&loc, "toLanguageTag", "()Ljava/lang/String;", &[])?.l()?;
        Ok(env.get_string(&JString::from(tag))?.into())
    })();
    if env.exception_check().unwrap_or(false) { let _ = env.exception_clear(); }
    r.ok().filter(|s| !s.is_empty())
}

/// Systemsprache für die App. Am PC (Oberflächentest) aus `CARDFOLD_LANG`, sonst Deutsch.
pub fn system() -> String {
    #[cfg(target_os = "android")]
    { crate::with_activity(|env, _| Ok(system_jni(env))).flatten().unwrap_or_else(|| "en".into()) }
    #[cfg(target_os = "ios")]
    { let s = crate::ios::sprache(); if s.is_empty() { "en".into() } else { s } }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    { std::env::var("CARDFOLD_LANG").unwrap_or_else(|_| "de".into()) }
}

/// Beim Start: nachgeladene Sprachen einlesen, dann den Sprachindex bestimmen und setzen.
pub fn start(dir: &Path, gewaehlt: Option<&str>) -> usize {
    for (name, r) in i18n::ordner_laden(&ordner(dir)) {
        if let Err(e) = r { log::warn!("Sprachdatei {name}: {}", e.text(1)); }
    }
    let i = index_fuer(gewaehlt, &system());
    setzen(i);
    i
}

/// Schriften von Android und iOS mit japanischen, koreanischen und chinesischen Zeichen, je Schreibweise in der
/// Reihenfolge der Wahl.
const SCHRIFTEN: [(&str, &[&str]); 3] = [
    ("ja", &["Noto Sans CJK JP", "Noto Sans JP", "SEC CJK JP", "Hiragino Sans", "Hiragino Kaku Gothic ProN"]),
    ("ko", &["Noto Sans CJK KR", "Noto Sans KR", "SEC CJK KR", "Apple SD Gothic Neo"]),
    ("zh", &["Noto Sans CJK SC", "Noto Sans SC", "SEC CJK SC", "PingFang SC", "Heiti SC"]),
];

/// Schrift für `sprache` unter den vorhandenen; sonst irgendeine mit CJK-Zeichen (Hersteller mit eigenen Schriften).
fn schrift_fuer(sprache: &str, da: &[String]) -> Option<String> {
    let liste = SCHRIFTEN.iter().find(|(s, _)| *s == sprache)?.1;
    liste.iter().find(|n| da.iter().any(|d| d == *n)).map(|n| n.to_string()).or_else(|| da.iter().find(|d| d.contains("CJK")).cloned())
}

/// Manrope enthält nur lateinische, griechische und kyrillische Zeichen. Für die übrigen fragt Slint das System ohne
/// Sprachangabe, und Android nennt dann keine Schrift mit Kana oder Hangul: Statt der Zeichen stünden Kästchen da.
/// Chinesische Zeichen sehen je Sprache anders aus und folgen deshalb der Sprache der App (`code`).
fn schriften(code: &str) {
    use slint::fontique_012::{fontique::{FallbackKey, Script}, shared_collection};
    let mut c = shared_collection();
    let da: Vec<String> = c.family_names().map(String::from).collect();
    let hani = if matches!(code, "ja" | "ko") { code } else { "zh" };
    for (schrift, sprache) in [(b"Hira", "ja"), (b"Kana", "ja"), (b"Hang", "ko"), (b"Hani", hani)] {
        // Nicht gefunden (PC): Das System wählt selbst.
        let Some(id) = schrift_fuer(sprache, &da).and_then(|n| c.family_id(&n)) else { continue };
        c.set_fallbacks(FallbackKey::new(Script::from_bytes(*schrift), None), std::iter::once(id));
    }
}

/// Sprache in der Oberfläche wirksam machen. `-1` dazwischen zwingt Slint, alle Texte neu auszuwerten
/// (nötig, wenn eine nachgeladene Datei die Texte der schon gewählten Sprache geändert hat).
pub fn anwenden(w: &AppWindow, i: usize) {
    setzen(i);
    schriften(&i18n::code(i));
    w.global::<L>().set_lang(-1);
    w.global::<L>().set_lang(i as i32);
}

/// Auswahlliste der Spracheinstellung: „Wie das System“, dann alle Sprachen in ihrer eigenen Schreibweise.
pub fn auswahl(w: &AppWindow, gewaehlt: Option<&str>) {
    let mut v = vec![ss(crate::tr("languageSystem"))];
    v.extend(i18n::namen().into_iter().map(ss));
    w.set_st_lang_items(Rc::new(VecModel::from(v)).into());
    w.set_stand(env!("CARDFOLD_STAND").into());
    w.set_st_lang(gewaehlt.and_then(i18n::index).map_or(0, |i| i as i32 + 1));
}

// ---- Übersetzungen für Kotlin (Toasts, Dialoge, Benachrichtigungen, Autofill) -----------------------

/// Zuletzt gesehener Inhalt von `files/sprachen` (Name, Größe, Änderungszeit); ändert er sich, wird neu geladen.
static GESEHEN: Mutex<Option<Vec<(String, u64, u128)>>> = Mutex::new(None);

fn ordner_stand(dir: &Path) -> Vec<(String, u64, u128)> {
    let mut v: Vec<_> = std::fs::read_dir(dir).map(|r| r.flatten().filter_map(|e| {
        let m = e.metadata().ok()?;
        let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        Some((e.file_name().to_string_lossy().into_owned(), m.len(), t))
    }).collect()).unwrap_or_default();
    v.sort();
    v
}

/// Sprache für Kotlin-Texte: nachgeladene Dateien (bei Änderung neu), Einstellung, sonst Systemsprache.
/// Liest einstellungen.json bei jedem Aufruf: der Autofill-Dienst läuft auch ohne die Slint-Oberfläche.
/// Merkt sich das Ergebnis für [`kt`] (Fehlermeldungen des Autofill-Dienstes).
pub fn kotlin_sprache(env: &mut JNIEnv, dir: &Path) -> usize {
    let sp = ordner(dir);
    let stand = ordner_stand(&sp);
    let mut g = GESEHEN.lock().unwrap_or_else(|e| e.into_inner());
    if g.as_ref() != Some(&stand) {
        let _ = i18n::ordner_laden(&sp);
        *g = Some(stand);
    }
    drop(g);
    let sys = system_jni(env).unwrap_or_else(|| "en".into());
    let i = index_fuer(gewaehlt(dir).as_deref(), &sys);
    KOTLIN.store(i, Ordering::Relaxed);
    i
}

/// Sprache des letzten Kotlin-Aufrufs (Autofill läuft ohne Slint; dort gilt nicht [`aktuell`]).
static KOTLIN: AtomicUsize = AtomicUsize::new(0);

/// Text für Antworten an Kotlin (nach [`kotlin_sprache`]).
pub fn kt(key: &str) -> String { i18n::tr(key, KOTLIN.load(Ordering::Relaxed)) }
pub fn ktf(key: &str, args: &[(&str, &str)]) -> String { i18n::trf(key, KOTLIN.load(Ordering::Relaxed), args) }

/// Übersetzt `key` mit Platzhaltern aus `args` (JSON-Objekt, Werte als Text oder Zahl; leer = keine).
pub fn kotlin_text(key: &str, args: &str, lang: usize) -> String {
    let werte: Vec<(String, String)> = serde_json::from_str::<serde_json::Value>(args).ok()
        .and_then(|v| v.as_object().cloned()).unwrap_or_default().into_iter()
        .map(|(k, v)| (k, match v { serde_json::Value::String(s) => s, x => x.to_string() })).collect();
    let refs: Vec<(&str, &str)> = werte.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    i18n::trf(key, lang, &refs)
}

/// `Native.tr(dir, key, args)`: Text in der Sprache der App (siehe [`kotlin_sprache`]).
#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_Native_tr<'l>(mut env: JNIEnv<'l>, _c: JClass<'l>, dir: JString<'l>, key: JString<'l>, args: JString<'l>) -> jstring {
    let dir = crate::jstr(&mut env, &dir).unwrap_or_default();
    let key = crate::jstr(&mut env, &key).unwrap_or_default();
    let args = crate::jstr(&mut env, &args).unwrap_or_default();
    let lang = kotlin_sprache(&mut env, Path::new(&dir));
    let out = kotlin_text(&key, &args, lang);
    env.new_string(out).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

// ---- Einstellung „Sprache“ ------------------------------------------------------------------------

/// Sprache gewählt (0 = wie das System, sonst Index + 1): speichern und sofort umschalten.
pub fn waehlen(k: usize) {
    let Some((w, code)) = with_st(|s| {
        s.cfg.sprache = k.checked_sub(1).filter(|i| *i < i18n::anzahl()).map(i18n::code);
        s.cfg.save(&s.data_dir);
        (s.w(), s.cfg.sprache.clone())
    }) else { return };
    umschalten(&w, index_fuer(code.as_deref(), &system()));
}

/// Neue Sprache überall wirksam machen: Slint-Texte, von Rust gefüllte Listen (auch die Sprachauswahl), offene Ansichten.
pub fn umschalten(w: &AppWindow, i: usize) {
    anwenden(w, i);
    crate::texte_neu(w);
}

/// „Sprachdatei laden …“: Android-Dateiauswahl; das Ergebnis kommt über `nativeLanguageFile` (auch für das ESTA-PDF).
pub fn laden_waehlen() {
    #[cfg(target_os = "ios")]
    crate::ios::sprachdatei();
    crate::call_void("pickLanguageFile");
}

/// „Vorlage zum Übersetzen speichern …“: Android-Dialog „Speichern unter“ mit dem Inhalt der Vorlage.
pub fn vorlage_speichern() { text_speichern("cardfold-vorlage.arb", &i18n::vorlage(), true); }

/// Gespeichert wird gerade die Übersetzungsvorlage (für die Meldung danach).
static VORLAGE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Einen Text über „Speichern unter“ ablegen; das Ergebnis meldet `vorlage_gespeichert`.
pub fn text_speichern(name: &str, text: &str, vorlage: bool) {
    VORLAGE.store(vorlage, std::sync::atomic::Ordering::Relaxed);
    #[cfg(target_os = "ios")]
    crate::ios::vorlage(name, text);
    crate::with_activity(|env, act| {
        let (n, t) = (env.new_string(name)?, env.new_string(text)?);
        env.call_method(act, "saveTemplate", "(Ljava/lang/String;Ljava/lang/String;)V", &[(&n).into(), (&t).into()])?;
        Ok(())
    });
}

/// Inhalt einer gewählten Sprachdatei prüfen, übernehmen und als Kopie in `files/sprachen` ablegen.
pub fn datei_geladen(bytes: Option<Vec<u8>>) {
    if crate::edit::esta_datei(&bytes) { return; }
    let Some(b) = bytes else { return };
    if b.is_empty() { crate::flash(crate::tr("andFileUnreadable")); return; }
    let Some((w, dir, code)) = with_st(|s| (s.w(), s.data_dir.clone(), s.cfg.sprache.clone())) else { return };
    let text = String::from_utf8_lossy(&b).into_owned();
    match i18n::laden_und_merken(&text, &ordner(&dir)) {
        Ok((idx, n)) => {
            // Texte der gewählten Sprache können sich geändert haben: alles neu auswerten.
            umschalten(&w, index_fuer(code.as_deref(), &system()));
            let name = i18n::namen().get(idx).cloned().unwrap_or_default();
            crate::flash(crate::trf("langLoaded", &[("name", &name), ("count", &n.to_string())]));
        }
        Err(e) => crate::flash(e.text(aktuell())),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_MainActivity_nativeLanguageFile<'l>(env: JNIEnv<'l>, _this: JObject<'l>, data: JByteArray<'l>) {
    // Größer als erlaubt: gar nicht erst lesen (die Prüfung meldet den Fehler).
    let bytes = if data.is_null() { None } else { Some(env.convert_byte_array(&data).unwrap_or_default()) };
    let _ = slint::invoke_from_event_loop(move || datei_geladen(bytes));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_MainActivity_nativeTemplateSaved<'l>(mut env: JNIEnv<'l>, _this: JObject<'l>, ok: jboolean, label: JString<'l>) {
    let label = crate::jstr(&mut env, &label).unwrap_or_default();
    let ok = ok != 0;
    let _ = slint::invoke_from_event_loop(move || vorlage_gespeichert(ok, label));
}

/// Ergebnis von `text_speichern` (auf dem UI-Faden).
pub fn vorlage_gespeichert(ok: bool, label: String) {
    // Abgebrochen: leerer Name, keine Meldung.
    if label.is_empty() && !ok { return; }
    crate::flash(match (VORLAGE.load(std::sync::atomic::Ordering::Relaxed), ok) {
        (true, true) => crate::trf("langTemplateSaved", &[("path", &label)]),
        (true, false) => crate::tr("andLangTemplateFailed"),
        (false, true) => crate::trf("tplSaved", &[("path", &label)]),
        (false, false) => crate::trf("saveFailed", &[("error", &label)]),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn systemsprache_und_rueckfall() {
        assert_eq!(index_fuer(None, "es-PE"), 2);
        assert_eq!(index_fuer(None, "en-US"), 1);
        // Thailändisch ist weder eingebaut noch in einem Test nachgeladen.
        assert_eq!(index_fuer(None, "th-TH"), 1);
        assert_eq!(index_fuer(Some("en"), "es-PE"), 1);
        assert_eq!(index_fuer(Some("xx"), "es"), 2);
    }

    #[test]
    fn schrift_je_sprache() {
        let da = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let android = da(&["Roboto", "Noto Serif CJK JP", "Noto Sans CJK SC", "Noto Sans CJK JP", "Noto Sans CJK KR"]);
        assert_eq!(schrift_fuer("ja", &android).as_deref(), Some("Noto Sans CJK JP"));
        assert_eq!(schrift_fuer("ko", &android).as_deref(), Some("Noto Sans CJK KR"));
        assert_eq!(schrift_fuer("zh", &da(&["SF Pro", "PingFang SC"])).as_deref(), Some("PingFang SC"));
        assert_eq!(schrift_fuer("ko", &da(&["Roboto", "Hersteller CJK"])).as_deref(), Some("Hersteller CJK"));
        assert_eq!(schrift_fuer("ja", &da(&["Roboto"])), None);
    }

    #[test]
    fn kotlin_platzhalter() {
        assert_eq!(kotlin_text("langLoaded", r#"{"name":"Deutsch","count":3}"#, 0), "Sprache „Deutsch“ geladen (3 Texte).");
        assert_eq!(kotlin_text("cancel", "", 1), "Cancel");
    }
}
