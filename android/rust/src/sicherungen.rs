//! Bildschirm „Automatische Sicherungen“: frühere Stände eines Tresors (auch eines entfernten) ansehen, als neuen Tresor
//! öffnen oder als Kopie speichern. Die Sicherungen selbst legt vault.rs vor jedem Speichern an.

use crate::*;

const SCHLUESSELDATEIEN: &str = "schluesseldateien";

thread_local! { static ORDNER: RefCell<Option<PathBuf>> = const { RefCell::new(None) }; }

fn alle(dir: &Path) -> PathBuf { vault::backup_dir_for(&dir.join("x.kdbx"), None).parent().map(Path::to_path_buf).unwrap_or_default() }

/// Sicherungen im Ordner, neueste zuerst, mit dem Zeitpunkt aus dem Dateinamen.
pub fn liste(ordner: &Path) -> Vec<(PathBuf, chrono::NaiveDateTime)> {
    let zeit = |p: &Path| chrono::NaiveDateTime::parse_from_str(p.file_stem()?.to_str()?.get(..19)?, "%Y-%m-%d_%H-%M-%S").ok();
    let mut l: Vec<_> = std::fs::read_dir(ordner).into_iter().flatten().flatten().map(|d| d.path())
        .filter(|p| p.extension().is_some_and(|x| x == "kdbx")).filter_map(|p| Some((p.clone(), zeit(&p)?))).collect();
    l.sort_by(|a, b| (b.1, &b.0).cmp(&(a.1, &a.0)));
    l
}

/// Ordner mit Sicherungen, zu denen es keinen Tresor mehr gibt.
pub fn entfernte(dir: &Path) -> Vec<PathBuf> {
    let da: HashSet<PathBuf> = vault_files(dir).iter().map(|p| vault::backup_dir_for(p, None)).collect();
    let mut l: Vec<PathBuf> = std::fs::read_dir(alle(dir)).into_iter().flatten().flatten().map(|d| d.path()).filter(|p| p.is_dir() && !da.contains(p) && !liste(p).is_empty()).collect();
    l.sort();
    l
}

fn ordnername(o: &Path) -> String { o.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() }

/// Tresor entfernt: Seine Sicherungen bekommen einen eigenen Namen, damit ein neuer gleichnamiger Tresor sie nicht erbt.
pub fn abtrennen(tresor: &Path) -> Option<PathBuf> {
    let alt = vault::backup_dir_for(tresor, None);
    if liste(&alt).is_empty() { return None; }
    let heute = chrono::Local::now().format("%Y-%m-%d");
    let neu = (1..1000).map(|n| alt.with_file_name(if n == 1 { format!("{} ({heute})", ordnername(&alt)) } else { format!("{} ({heute}, {n})", ordnername(&alt)) })).find(|p| !p.exists())?;
    Some(if std::fs::rename(&alt, &neu).is_ok() { neu } else { alt })
}

pub fn loeschen(ordner: &Path) {
    let ok = std::fs::remove_dir_all(ordner).is_ok();
    flash(tr(if ok { "andBackupsDeleted" } else { "andRemoveFailed" }));
    if let Some(w) = with_st(|s| s.w()) { tresore::zeigen(&w); if w.get_screen() == "sicherungen" { schliessen(); } }
}

// ---- Bildschirm ----------------------------------------------------------------------------------

fn zeigen(o: PathBuf, tresor_da: bool) {
    let Some(w) = with_st(|s| s.w()) else { return };
    let zeilen: Vec<SharedString> = liste(&o).iter().map(|(_, t)| ss(t.format(&crate::mit_uhrzeit("%H:%M:%S")).to_string())).collect();
    w.set_sich_titel(ss(ordnername(&o)));
    w.set_sich_zeilen(Rc::new(VecModel::from(zeilen)).into());
    w.set_sich_entfernt(!tresor_da);
    w.set_screen(ss("sicherungen"));
    ORDNER.with(|x| *x.borrow_mut() = Some(o));
}

fn daten() -> PathBuf { with_st(|s| s.data_dir.clone()).unwrap_or_default() }

fn von_tresor(i: i32) { if let Some(p) = vault_files(&daten()).get(i.max(0) as usize) { zeigen(vault::backup_dir_for(p, None), true); } }

fn von_entferntem(i: i32) { if let Some(o) = entfernte(&daten()).get(i.max(0) as usize) { zeigen(o.clone(), false); } }

pub fn schliessen() {
    ORDNER.with(|x| *x.borrow_mut() = None);
    with_st(|s| s.w().set_screen(ss("vaults")));
}

fn gewaehlt(i: i32) -> Option<(PathBuf, PathBuf, chrono::NaiveDateTime)> {
    let o = ORDNER.with(|x| x.borrow().clone())?;
    let (p, t) = liste(&o).into_iter().nth(i.max(0) as usize)?;
    Some((o, p, t))
}

/// Sicherung als weiteren Tresor ablegen; der bisherige bleibt, wie er ist.
fn oeffnen(i: i32) {
    let Some((o, p, t)) = gewaehlt(i) else { return };
    match als_tresor(&daten(), &o, &p, t) {
        Ok(neu) => tresore::hinzugefuegt(&neu, trf("andBackupOpened", &[("name", &stem(&neu))])),
        Err(e) => flash(trf("andKtError", &[("error", &e.to_string())])),
    }
}

fn als_tresor(dir: &Path, ordner: &Path, sicherung: &Path, t: chrono::NaiveDateTime) -> std::io::Result<PathBuf> {
    let tresor = ordnername(ordner);
    let name = tresor.split(" (20").next().unwrap_or(&tresor);
    let neu = tresore::eindeutig(dir, &format!("{name} {}", t.format("%Y-%m-%d")));
    tresore::neu(&neu);
    std::fs::copy(sicherung, &neu)?;
    // Der Stand von damals kann dieselbe Schlüsseldatei verlangen.
    let s = dir.join(SCHLUESSELDATEIEN);
    let _ = std::fs::copy(s.join(format!("{tresor}.kdbx")), s.join(merker::name(&neu)));
    merker::aendern(dir, &neu, |m| m.kopie = true);
    Ok(neu)
}

/// Erstes Entsperren eines Tresors aus einer Sicherung: vom Abgleich lösen, sonst holte er sich gleich den neuen Stand.
pub fn kopie_loesen(dir: &Path, v: &mut vault::Vault) {
    if !merker::von(dir, &v.path).kopie { return; }
    for k in [vault::KEY_SYNC_LOCAL, vault::KEY_SYNC_GROUP, vault::KEY_SYNC_DEVICES] { v.set_meta_text(k, None); }
    match v.rename(&stem(&v.path.clone())) {
        Ok(()) => merker::aendern(dir, &v.path, |m| m.kopie = false),
        Err(e) => log::error!("Sicherung: {e}"),
    }
}

fn kopie_speichern(i: i32) {
    let Some((o, p, t)) = gewaehlt(i) else { return };
    let name = format!("{}.kdbx", trf("andCopyFileName", &[("name", &ordnername(&o)), ("date", &t.format("%Y-%m-%d").to_string())]));
    tresore::kopie_von(p, &name);
}

fn stem(p: &Path) -> String { p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default() }

/// Rückfrage: Sicherungen eines entfernten Tresors löschen? „Abbrechen“ behält sie.
pub fn fragen(o: PathBuf) { edit::ask(tr("andBackupsDeleteTitle"), trf("andBackupsDeleteText", &[("name", &ordnername(&o))]), tr("delete"), true, edit::ConfirmAct::SicherungenWeg(o)); }

pub fn verbinden(w: &AppWindow) {
    w.on_sich_tresor(von_tresor);
    w.on_sich_alte(von_entferntem);
    w.on_sich_close(schliessen);
    w.on_sich_oeffnen(oeffnen);
    w.on_sich_kopie(kopie_speichern);
    w.on_sich_loeschen(|| { if let Some(o) = ORDNER.with(|x| x.borrow().clone()) { fragen(o); } });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sicherung_wird_eigener_tresor_ohne_abgleich() {
        let d = std::env::temp_dir().join(format!("cardfold-sicherungen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("Probe.kdbx");
        let mut v = vault::Vault::create(&p, "Testpasswort 1", "Probe").unwrap();
        v.sync_setup("Gerät", "1234").unwrap();
        let mut e = v.new_entry("login");
        e.title = "neu".into();
        v.upsert(&e).unwrap();
        let o = vault::backup_dir_for(&p, None);
        let l = liste(&o);
        assert!(!l.is_empty() && l.windows(2).all(|x| x[0].1 >= x[1].1));
        let vorher = std::fs::read(&p).unwrap();
        // Neuester Stand vor dem Eintrag: mit Abgleich, ohne Eintrag
        let neu = als_tresor(&d, &o, &l[0].0, l[0].1).unwrap();
        assert_ne!(neu, p);
        let mut k = vault::Vault::open(&neu, "Testpasswort 1").unwrap();
        assert!(k.sync_group().is_some() && k.entries().0.is_empty());
        kopie_loesen(&d, &mut k);
        assert!(k.sync_group().is_none() && k.sync_members().is_empty() && !merker::von(&d, &neu).kopie);
        assert_eq!(std::fs::read(&p).unwrap(), vorher, "ursprünglicher Tresor verändert");
        // Entfernter Tresor: Sicherungen bleiben auffindbar und gehen nicht auf einen neuen gleichen Namens über.
        std::fs::remove_file(&p).unwrap();
        let getrennt = abtrennen(&p).unwrap();
        assert!(entfernte(&d).contains(&getrennt) && liste(&o).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }
}
