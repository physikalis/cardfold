//! Bildschirm „Tresore verwalten“: alle Tresore auf dem Gerät mit ihrem Speicherort; neuen anlegen,
//! eine Tresordatei aus einem beliebigen Ordner oder Cloud-Speicher öffnen, Speicherort wählen,
//! Kopie speichern, vom Gerät entfernen. Siehe `orte` für den Abgleich.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Mutex;

use jni::objects::{JObject, JString};
use jni::JNIEnv;
use slint::{Model, VecModel};

use super::{orte, ss, with_st, AppWindow, VaultRow};

/// Tresor, für den gerade die Dateiauswahl offen ist („ort“ bzw. „kopie“).
static ZIEL: Mutex<Option<PathBuf>> = Mutex::new(None);

fn stem(p: &Path) -> String { p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default() }

fn offen() -> Option<PathBuf> { with_st(|s| s.vault.as_ref().map(|v| v.path.clone())).flatten() }

fn dateien() -> (PathBuf, Vec<PathBuf>) {
    let dir = with_st(|s| s.data_dir.clone()).unwrap_or_default();
    let v = super::vault_files(&dir);
    (dir, v)
}

/// Liste neu aufbauen.
pub fn zeigen(w: &AppWindow) {
    let (dir, files) = dateien();
    let orte_ = orte::alle(&dir);
    let cur = super::vault_path(&dir);
    let auf = offen();
    let fuellen = super::merker::ausfuell_tresor(&dir);
    let rows: Vec<VaultRow> = files.iter().map(|p| {
        let name = p.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        let o = orte_.get(&name);
        VaultRow {
            name: ss(stem(p)),
            ort: ss(o.map(|o| o.anzeige.clone()).unwrap_or_else(|| super::tr("andOnlyOnDevice"))),
            stand: ss(match o {
                Some(o) if !o.fehler.is_empty() => o.fehler.clone(),
                Some(o) if !o.zeit.is_empty() => super::trf("andLastReconciled", &[("time", &o.zeit)]),
                _ => String::new(),
            }),
            warn: o.is_some_and(|o| !o.fehler.is_empty()),
            linked: o.is_some(),
            fill: fuellen.as_ref() == Some(p),
            current: cur.as_ref() == Some(p),
            open: auf.as_ref() == Some(p),
        }
    }).collect();
    w.set_vlt_rows(Rc::new(VecModel::from(rows)).into());
    let alte: Vec<_> = super::sicherungen::entfernte(&dir).iter().map(|o| ss(o.file_name().unwrap_or_default().to_string_lossy())).collect();
    w.set_sich_entfernte(Rc::new(VecModel::from(alte)).into());
    w.set_vlt_confirm(-1);
}

pub fn oeffnen_bildschirm() {
    let Some(w) = with_st(|s| s.w()) else { return };
    zeigen(&w);
    w.set_screen(ss("vaults"));
}

pub fn schliessen() {
    with_st(|s| { let w = s.w(); w.set_screen(ss(if s.vault.is_some() { "settings" } else { "unlock" })); });
}

fn pfad(i: i32) -> Option<PathBuf> { dateien().1.get(i.max(0) as usize).cloned() }

/// Tresor zum Entsperren auswählen (nur ohne geöffneten Tresor).
pub fn auswaehlen(i: i32) {
    if offen().is_some() { return; }
    super::pick_vault(i.max(0) as usize);
    with_st(|s| s.w().set_screen(ss("unlock")));
}

pub fn datei_oeffnen() { orte::waehlen("oeffnen", "", None); }

pub fn ort_waehlen(i: i32) {
    let Some(p) = pfad(i) else { return };
    let name = p.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    *ZIEL.lock().unwrap() = Some(p.clone());
    orte::waehlen("ort", &name, Some(&p));
}

pub fn kopie(i: i32) {
    let Some(p) = pfad(i) else { return };
    let name = format!("{}.kdbx", super::trf("andCopyFileName", &[("name", &stem(&p)), ("date", &chrono::Local::now().format("%Y-%m-%d").to_string())]));
    kopie_von(p, &name);
}

/// Datei (Tresor oder Sicherung) unter `name` an einen gewählten Ort kopieren.
pub fn kopie_von(p: PathBuf, name: &str) {
    *ZIEL.lock().unwrap() = Some(p.clone());
    orte::waehlen("kopie", name, Some(&p));
}

/// Diesen Tresor künftig zum automatischen Ausfüllen verwenden.
pub fn zum_ausfuellen(i: i32) {
    let Some(p) = pfad(i) else { return };
    super::merker::zum_ausfuellen(&dateien().0, &p);
    // iPhone und iPad füllen aus einer eigenen Ablage aus; die alte gilt, bis der neue Tresor offen ist.
    super::apple_ablage();
    if let Some(w) = with_st(|s| s.w()) { zeigen(&w); }
    let spaeter = cfg!(target_os = "ios") && offen().as_ref() != Some(&p);
    super::flash(super::trf(if spaeter { "andFillSetLater" } else { "andFillSet" }, &[("name", &stem(&p))]));
}

/// Rest eines früheren Tresors gleichen Namens entfernen, bevor unter diesem Namen ein neuer entsteht.
pub fn neu(p: &Path) {
    let Some(dir) = p.parent() else { return };
    super::merker::vergessen(dir, p);
    super::bio::weg(p);
    super::zwischenstand::vergessen(dir, p);
    super::schluessel::vergessen(p);
}

/// Neue Tresordatei liegt bereit: zum Entsperren auswählen; ein geöffneter Tresor bleibt offen.
pub fn hinzugefuegt(p: &Path, meldung: String) {
    let Some(w) = with_st(|s| s.w()) else { return };
    let auf = offen().is_some();
    if !auf { super::merker::auswaehlen(p); }
    super::refresh_vaults(&w);
    super::schluessel::zeigen(&w);
    w.set_bio_enrolled(super::bio::ok());
    zeigen(&w);
    w.set_screen(ss(if auf { "vaults" } else { "unlock" }));
    super::flash(meldung);
}

pub fn ist_tresor(p: &Path) -> bool {
    use std::io::Read;
    let mut b = [0u8; 4];
    std::fs::File::open(p).and_then(|mut f| f.read_exact(&mut b)).is_ok() && orte::ist_kdbx(&b)
}

/// Mit „Öffnen mit“ oder „Teilen“ übergebene Tresordatei (Kopie im Cache-Ordner): als weiteren Tresor aufnehmen.
pub fn uebergeben(quelle: PathBuf) {
    let name = super::daten::dateiname(&quelle);
    let inhalt = std::fs::read(&quelle);
    let _ = std::fs::remove_file(&quelle);
    let Ok(b) = inhalt else { super::flash(super::tr("andFileUnreadable")); return };
    let (dir, files) = dateien();
    if let Some(p) = files.iter().find(|p| std::fs::read(p).is_ok_and(|x| x == b)) {
        hinzugefuegt(p, super::trf("andVaultAlreadyHere", &[("name", &stem(p))]));
        return;
    }
    let p = eindeutig(&dir, &name);
    neu(&p);
    if std::fs::write(&p, &b).is_err() { let _ = std::fs::remove_file(&p); super::flash(super::tr("andDeviceSaveFailed")); return; }
    hinzugefuegt(&p, super::trf("andVaultAdded", &[("name", &stem(&p))]));
}

pub fn loesen(i: i32) {
    let Some(p) = pfad(i) else { return };
    let (dir, _) = dateien();
    orte::loesen(&dir, &p);
    if let Some(w) = with_st(|s| s.w()) { zeigen(&w); }
    super::flash(super::trf("andUnlinked", &[("name", &stem(&p))]));
}

/// Arbeitskopie vom Gerät löschen (zweistufig bestätigt in der Oberfläche). Nicht für den geöffneten Tresor.
pub fn entfernen(i: i32) {
    let Some(p) = pfad(i) else { return };
    if offen().as_ref() == Some(&p) { super::flash(super::tr("andLockFirst")); return; }
    let (dir, _) = dateien();
    let verknuepft = orte::von(&dir, &p).is_some();
    orte::loesen(&dir, &p);
    let ok = std::fs::remove_file(&p).is_ok();
    let mut sicherungen = None;
    if ok {
        super::apple_ablage_weg(&p);
        neu(&p);
        if super::widget::tresor_entfernt(&super::widget::ablage(&dir), &super::widget::tresor(&p)) { super::call_void("refreshWidgets"); }
        super::call_void("scheduleDue");
        sicherungen = super::sicherungen::abtrennen(&p);
    }
    let Some(w) = with_st(|s| s.w()) else { return };
    super::refresh_vaults(&w);
    w.set_bio_enrolled(super::bio::ok());
    zeigen(&w);
    super::flash(match (ok, verknuepft) {
        (false, _) => super::tr("andRemoveFailed"),
        (true, true) => super::trf("andRemovedLinked", &[("name", &stem(&p))]),
        (true, false) => super::trf("andRemovedLocal", &[("name", &stem(&p))]),
    });
    if let Some(o) = sicherungen { super::sicherungen::fragen(o); }
}

/// „Jetzt abgleichen“: Speicherort lesen bzw. beschreiben.
pub fn abgleichen(i: i32) {
    let Some(p) = pfad(i) else { return };
    let (dir, _) = dateien();
    with_st(|s| s.w().set_busy(true));
    std::thread::spawn(move || {
        let g = orte::holen(&dir, &p);
        let mut text = g.hinweis.clone();
        let mut fern = g.zusammenfuehren;
        if g.hochladen {
            match orte::hochladen(&dir, &p) { Ok(None) => text = super::tr("andWrittenToPlace"), Ok(f) => fern = f, Err(f) => text = f }
        } else if !g.ersetzt && fern.is_none() && text.is_empty() {
            text = super::tr("andAllUpToDate");
        }
        let _ = slint::invoke_from_event_loop(move || {
            let ist_offen = offen().as_ref() == Some(&p);
            if g.ersetzt && ist_offen { super::reload_from_disk(p.clone()); }
            match fern {
                Some(f) if ist_offen => orte::im_offenen_einarbeiten(p, f),
                Some(_) => super::flash(super::tr("andMergeLater")),
                None => super::flash(text),
            }
            if let Some(w) = with_st(|s| s.w()) { w.set_busy(false); zeigen(&w); }
        });
    });
}

pub(crate) fn eindeutig(dir: &Path, name: &str) -> PathBuf {
    let base: String = name.trim_end_matches(".kdbx").chars().map(|c| if "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let base = if base.trim().is_empty() { super::tr("vault") } else { base };
    (1..1000).map(|n| if n == 1 { dir.join(format!("{base}.kdbx")) } else { dir.join(format!("{base} {n}.kdbx")) })
        .find(|p| !p.exists()).unwrap_or_else(|| dir.join(format!("{base}.kdbx")))
}

/// Ergebnis der Android-Dateiauswahl (auf dem UI-Faden).
pub(crate) fn gewaehlt(modus: String, uri: Option<String>, anzeige: String) {
    if modus == "anhang" { super::anhang::ausgegeben(uri, anzeige); return; }
    let ziel = ZIEL.lock().unwrap().take();
    let Some(uri) = uri else { return };
    let (dir, _) = dateien();
    match modus.as_str() {
        "oeffnen" => {
            std::thread::spawn(move || {
                let r = orte::lesen(&uri);
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(b) = r else { super::flash(super::tr("andFileUnreadable")); return };
                    if !orte::ist_kdbx(&b) { super::flash(super::tr("andNotKdbx")); return; }
                    // Schon verknüpft? Dann nur auswählen.
                    if let Some(p) = orte::alle(&dir).into_iter().find(|(_, o)| o.uri == uri).map(|(n, _)| dir.join(n)).filter(|p| p.exists()) {
                        hinzugefuegt(&p, super::trf("andVaultAlreadyHere", &[("name", &stem(&p))]));
                        return;
                    }
                    let dateiname = anzeige.rsplit(" · ").next().map(String::from).unwrap_or_else(|| super::tr("vault"));
                    let p = eindeutig(&dir, &dateiname);
                    neu(&p);
                    if std::fs::write(&p, &b).is_err() { let _ = std::fs::remove_file(&p); super::flash(super::tr("andDeviceSaveFailed")); return; }
                    orte::verknuepfen(&dir, &p, &uri, &anzeige, &orte::hash(&b));
                    hinzugefuegt(&p, if offen().is_some() { super::trf("andVaultAdded", &[("name", &stem(&p))]) } else { super::trf("andOpenedFrom", &[("place", &anzeige)]) });
                });
            });
        }
        "ort" | "kopie" => {
            let Some(p) = ziel else { return };
            let kopie = modus == "kopie";
            std::thread::spawn(move || {
                let b = std::fs::read(&p).unwrap_or_default();
                let ok = !b.is_empty() && orte::schreiben_nach(&uri, &b);
                let _ = slint::invoke_from_event_loop(move || {
                    if !ok { super::flash(super::trf("andWriteToFailed", &[("place", &anzeige)])); return; }
                    if !kopie {
                        orte::verknuepfen(&dir, &p, &uri, &anzeige, &orte::hash(&b));
                        // Während des Schreibens gespeichert? Dann gleich nachreichen.
                        orte::nach_speichern(&p);
                    }
                    if let Some(w) = with_st(|s| s.w()) { zeigen(&w); }
                    super::flash(if kopie { super::trf("andCopySaved", &[("place", &anzeige)]) }
                                 else { super::trf("andNowSavedIn", &[("name", &stem(&p)), ("place", &anzeige)]) });
                });
            });
        }
        _ => {}
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_physikalis_cardfold_rs_MainActivity_nativeOrtGewaehlt<'l>(mut env: JNIEnv<'l>, _this: JObject<'l>, modus: JString<'l>, uri: JString<'l>, anzeige: JString<'l>) {
    let modus = super::jstr(&mut env, &modus).unwrap_or_default();
    let uri = if uri.is_null() { None } else { super::jstr(&mut env, &uri) };
    let anzeige = super::jstr(&mut env, &anzeige).unwrap_or_default();
    let _ = slint::invoke_from_event_loop(move || gewaehlt(modus, uri, anzeige));
}

pub fn verbinden(w: &AppWindow) {
    w.on_vlt_show(oeffnen_bildschirm);
    w.on_vlt_close(schliessen);
    w.on_vlt_new(super::open_new_vault);
    w.on_vlt_open_file(datei_oeffnen);
    w.on_vlt_select(auswaehlen);
    w.on_vlt_place(ort_waehlen);
    w.on_vlt_copy(kopie);
    w.on_vlt_unlink(loesen);
    w.on_vlt_remove(entfernen);
    w.on_vlt_sync(abgleichen);
    w.on_vlt_fill(zum_ausfuellen);
    let _ = w.get_vlt_rows().row_count();
}
