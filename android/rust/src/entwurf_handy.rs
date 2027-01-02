//! Entwurf des Editors auf Handy und Tablet: beim Sperren ablegen, nach dem Entsperren anbieten (Ablage: zwischenstand.rs).

use crate::zwischenstand::{self, Entwurf};
use crate::*;
use crate::edit::ConfirmAct;
use std::cell::Cell;

thread_local! {
    /// Entwurf, aus dem der offene Editor stammt: Er verschwindet, sobald gespeichert oder verworfen wird.
    static OFFEN: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    /// Bis zum nächsten Entsperren zurückgestellt
    static SPAETER: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
    static GESCHEITERT: Cell<bool> = const { Cell::new(false) };
}

pub fn aufraeumen(dir: &Path) { zwischenstand::aufraeumen(dir, now_ms()); }

/// Vor dem Sperren: Hat der Editor Ungespeichertes, verschlüsselt ablegen.
pub fn sichern(s: &mut St) {
    SPAETER.with(|x| x.borrow_mut().clear());
    let alt = OFFEN.with(|o| o.borrow_mut().take());
    let w = s.w();
    let dir = s.data_dir.clone();
    aufraeumen(&dir);
    let (Some(ed), Some(v)) = (s.ed.as_ref(), s.vault.as_mut()) else { return };
    let titel = w.get_ed_entry_title().to_string();
    if !ed.dirty && titel == ed.title { return; }
    let mut e = ed.work.clone();
    e.set(types::EXTRA_FIELDS_KEY, &edit::eigene_felder(ed));
    let neu = Entwurf { neu: ed.is_new, eintrag: zwischenstand::eintrag_json(&e), basis: zwischenstand::eintrag_json(&ed.basis), titel, bank: ed.bank.clone(), bank_gewaehlt: ed.bank_manual,
                        anhaenge: ed.pending.clone(), entfernt: ed.removed.clone() };
    match zwischenstand::ablegen(&dir, v, &neu, now_ms()) {
        Ok(p) => if let Some(a) = alt.filter(|a| *a != p) { let _ = std::fs::remove_file(a); },
        Err(e) => { log::error!("Entwurf: {e}"); GESCHEITERT.set(true); }
    }
}

/// Nächsten Entwurf anbieten; `true` = eine Frage ist offen.
pub fn anbieten() -> bool {
    if GESCHEITERT.replace(false) { flash(tr("andDraftFailed")); }
    let Some((titel, p)) = with_st(|s| {
        if s.confirm.is_some() || s.w().get_screen() != "list" { return None; }
        aufraeumen(&s.data_dir);
        let l = zwischenstand::liste(&s.data_dir, s.vault.as_ref()?, now_ms());
        l.into_iter().find(|(p, _)| !SPAETER.with(|x| x.borrow().contains(p))).map(|(p, e)| (e.titel, p))
    }).flatten() else { return false };
    let titel = if titel.trim().is_empty() { tr("untitled") } else { titel };
    edit::ask(tr("andDraftTitle"), trf("andDraftText", &[("title", &titel)]), tr("andDraftContinue"), false, ConfirmAct::Entwurf(p));
    true
}

/// „Weiter bearbeiten“: Editor mit dem Stand vor dem Sperren öffnen.
pub fn fortsetzen(p: PathBuf) {
    let Some((e, basis, work, neu)) = with_st(|s| {
        let v = s.vault.as_mut()?;
        let (_, e) = zwischenstand::liste(&s.data_dir, v, now_ms()).into_iter().find(|(q, _)| *q == p)?;
        // Wurde der Eintrag inzwischen gelöscht, entsteht er neu.
        let da = if e.neu { None } else { v.entries().0.into_iter().find(|x| Some(x.uuid.as_str()) == e.eintrag["uuid"].as_str()) };
        let neu = da.is_none();
        let jetzt = da.unwrap_or_else(|| v.new_entry(e.eintrag["typ"].as_str().unwrap_or("login")));
        let (basis, mut work) = (if neu { jetzt.clone() } else { e.basis(&jetzt) }, jetzt);
        zwischenstand::eintrag_setzen(&mut work, &e.eintrag);
        Some((e, basis, work, neu))
    }).flatten() else { flash(tr("andDraftGone")); return };
    OFFEN.with(|o| *o.borrow_mut() = Some(p));
    edit::open_editor(work, neu);
    with_st(|s| {
        s.w().set_ed_entry_title(ss(&e.titel));
        let Some(ed) = s.ed.as_mut() else { return };
        (ed.basis, ed.bank, ed.bank_manual) = (basis, e.bank, e.bank_gewaehlt);
        (ed.pending, ed.removed) = (e.anhaenge, e.entfernt);
        ed.dirty = true;
    });
    edit::ed_rebuild(true);
}

pub fn abgelehnt(p: PathBuf) { edit::ask(tr("andDraftDiscardTitle"), tr("andDraftDiscardText"), tr("discard"), true, ConfirmAct::EntwurfWeg(p)); }

pub fn verwerfen(p: &Path) { let _ = std::fs::remove_file(p); nach_entsperren(); }

pub fn behalten(p: PathBuf) { SPAETER.with(|x| x.borrow_mut().push(p)); nach_entsperren(); }

/// Editor gespeichert oder verworfen.
pub fn erledigt() { if let Some(p) = OFFEN.with(|o| o.borrow_mut().take()) { let _ = std::fs::remove_file(p); } }
