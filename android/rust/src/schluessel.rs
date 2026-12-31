//! Schlüsseldatei und Notfallblatt auf Handy und Tablet (wie `keyfile_*` und `st_emergency` in src/main.rs am PC).
//!
//! Der PC merkt sich den Pfad der Schlüsseldatei. Auf Handy und Tablet gibt es keinen dauerhaften Pfad, deshalb liegt
//! eine Kopie im geschützten Speicher der App (`schluesseldateien/<Tresordatei>`). Alle Wege zum Tresor – Entsperren,
//! Ausfüllen, Abgleich – gehen über `oeffnen`, damit keiner die Schlüsseldatei vergisst.

use crate::anhang::{self, Wofuer};
use crate::edit::{self, ConfirmAct};
use crate::vault::{Vault, VaultError};
use crate::{flash, notfall, orte, sprache, tr, trf, with_st, AppWindow};
use std::path::{Path, PathBuf};

fn datei(tresor: &Path) -> Option<PathBuf> { Some(tresor.parent()?.join("schluesseldateien").join(tresor.file_name()?)) }

/// Ist für den Tresor eine Schlüsseldatei hinterlegt?
pub fn hinterlegt(tresor: &Path) -> bool { datei(tresor).is_some_and(|p| p.exists()) }

/// Tresor mit Hauptpasswort und, falls hinterlegt, Schlüsseldatei öffnen.
pub fn oeffnen(tresor: &Path, pw: &str) -> Result<Vault, VaultError> {
    let k = match datei(tresor).filter(|p| p.exists()) {
        Some(p) => Some(std::fs::read(&p).map_err(|e| VaultError::Other(trf("keyfileMissing", &[("path", &p.display().to_string()), ("error", &e.to_string())])))?),
        None => None,
    };
    let mit = k.is_some();
    match Vault::open_with(tresor, pw, k) {
        // Auf einem anderen Gerät abgeschafft: Der Tresor kommt über den Speicherort schon ohne Schlüsseldatei zurück.
        Err(VaultError::WrongPassword) if mit => Vault::open_with(tresor, pw, None).inspect(|_| vergessen(tresor)),
        r => r,
    }
}

fn hinterlegen(tresor: &Path, inhalt: &[u8]) -> std::io::Result<()> {
    let p = datei(tresor).ok_or(std::io::ErrorKind::NotFound)?;
    std::fs::create_dir_all(p.parent().unwrap())?;
    let neu = p.with_extension("neu");
    std::fs::write(&neu, inhalt)?;
    std::fs::rename(&neu, &p)
}

/// Hinterlegte Schlüsseldatei löschen (Tresor entfernt oder Schlüsseldatei abgeschafft).
pub fn vergessen(tresor: &Path) { if let Some(p) = datei(tresor) { let _ = std::fs::remove_file(p); } }

/// Stand auf Sperrbildschirm und in den Einstellungen zeigen.
pub fn zeigen(w: &AppWindow) {
    let (dir, an) = with_st(|s| (s.data_dir.clone(), s.vault.as_ref().is_some_and(|v| v.has_keyfile()))).unwrap_or_default();
    w.set_unlock_keyfile(crate::vault_path(&dir).is_some_and(|p| hinterlegt(&p)));
    w.set_st_keyfile_on(an);
}

// ---- Entsperren ----------------------------------------------------------------------------------

/// Gewählte Schlüsseldatei zum Tresor des Sperrbildschirms legen.
pub fn zum_entsperren(inhalt: Vec<u8>) {
    let Some((dir, w)) = with_st(|s| (s.data_dir.clone(), s.w())) else { return };
    let Some(p) = crate::vault_path(&dir) else { return };
    if let Err(e) = hinterlegen(&p, &inhalt) { flash(trf("saveFailed", &[("error", &e.to_string())])); }
    zeigen(&w);
}

fn abwaehlen() {
    let Some((dir, w)) = with_st(|s| (s.data_dir.clone(), s.w())) else { return };
    if let Some(p) = crate::vault_path(&dir) { vergessen(&p); }
    zeigen(&w);
}

// ---- Einstellungen -------------------------------------------------------------------------------

/// Tresor mit neuer Schlüsseldatei (`None` = ohne) sichern. Die Kopie liegt schon bereit, bevor der Tresor sie verlangt;
/// erst nach gelungenem Speichern verschwindet eine alte.
fn setzen(inhalt: Option<Vec<u8>>) {
    let Some(pfad) = with_st(|s| s.vault.as_ref().map(|v| v.path.clone())).flatten() else { return };
    let alt = datei(&pfad).and_then(|p| std::fs::read(p).ok());
    if let Some(b) = &inhalt {
        if let Err(e) = hinterlegen(&pfad, b) { flash(trf("saveFailed", &[("error", &e.to_string())])); return; }
    }
    let an = inhalt.is_some();
    let r = with_st(|s| s.vault.as_mut().map(|v| v.set_keyfile(inhalt))).flatten().unwrap_or(Ok(()));
    match (&r, alt) {
        (Ok(()), _) => if !an { vergessen(&pfad); },
        (Err(_), Some(a)) => { let _ = hinterlegen(&pfad, &a); }
        (Err(_), None) => vergessen(&pfad),
    }
    edit::after_change(r, Some(tr(if an { "keyfileSet" } else { "keyfileRemoved" })));
    if let Some(w) = with_st(|s| s.w()) { zeigen(&w); }
}

/// „Neue Schlüsseldatei anlegen“: Zuerst muss die Datei außerhalb gesichert sein, erst dann verlangt der Tresor sie.
fn anlegen() {
    let Some(name) = with_st(|s| s.vault.as_ref().map(|v| v.name())).flatten() else { return };
    match crate::keyfile::new_keyfile() {
        Ok(b) => anhang::ausgeben_dann(&format!("{}.keyx", dateiname(&name)), b, |b| setzen(Some(b))),
        Err(e) => flash(trf("saveFailed", &[("error", &e)])),
    }
}

/// Vorhandene Datei für den geöffneten Tresor verwenden.
pub fn verwenden(inhalt: Vec<u8>) { setzen(Some(inhalt)); }

pub fn gewaehlt(was: &str) {
    match was {
        "new" => anlegen(),
        "use" => anhang::waehlen(Wofuer::Schluesseldatei),
        "remove" => edit::ask(tr("keyfile"), tr("keyfileAct_remove"), tr("remove"), true, ConfirmAct::SchluesselWeg),
        _ => {}
    }
}

pub fn entfernen_bestaetigt() { setzen(None); }

fn menue() {
    let an = with_st(|s| s.vault.as_ref().is_some_and(|v| v.has_keyfile())).unwrap_or(false);
    let mut v = vec!["new", "use"];
    if an { v.push("remove"); }
    edit::schluessel_menue(tr("keyfile"), v.into_iter().map(|a| (tr(&format!("keyfileAct_{a}")), a.to_string())).collect());
}

// ---- Notfallblatt --------------------------------------------------------------------------------

fn dateiname(n: &str) -> String { n.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect() }

/// Notfallblatt als HTML-Datei ausgeben (zum Drucken im Browser öffnen).
fn notfallblatt() {
    let Some((name, html)) = with_st(|s| {
        let dir = s.data_dir.clone();
        let v = s.vault.as_mut()?;
        let live = v.entries().0;
        let datei = v.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        // Auf dem Gerät hilft kein Pfad weiter: genannt werden die App und, wenn gewählt, der Speicherort außerhalb.
        let hier = trf("andSheetHere", &[("name", &datei)]);
        let ort = orte::von(&dir, &v.path).map(|o| o.anzeige).filter(|a| !a.is_empty());
        let wo = match ort { Some(o) => format!("{hier}; {o}"), None => hier };
        Some((trf("andSheetFile", &[("name", &dateiname(&v.name()))]), notfall::sheet_html(v, &live, sprache::aktuell(), &wo, &tr("andSheetBackups"), None)))
    }).flatten() else { return };
    crate::drucken(&name, html);
}

pub fn connect(w: &AppWindow) {
    w.on_st_keyfile(menue);
    w.on_st_emergency(notfallblatt);
    w.on_unlock_keyfile_choose(|| anhang::waehlen(Wofuer::Entsperren));
    w.on_unlock_keyfile_remove(abwaehlen);
}
