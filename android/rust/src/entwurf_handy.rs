//! Nicht Gespeichertes auf Handy und Tablet: Eingaben (Editor, Kartentyp, Gestaltung) beim Sperren und beim Verlassen der App
//! als Entwurf ablegen und nach dem Entsperren anbieten (Ablage: zwischenstand.rs); noch nicht Geschriebenes des Tresors sichern.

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
    /// Der Tresor ließ sich vor dem Sperren nicht speichern: Hinweis für das nächste Entsperren
    static MELDUNG: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Schlüssel eines offenen Kartentyps in `Entwurf::eintrag`; ohne Eintrag daneben war nur der Kartentyp offen.
const KARTENTYP: &str = "kartentyp";

pub fn aufraeumen(dir: &Path) { zwischenstand::aufraeumen(dir, now_ms()); }

/// Was gerade eingegeben, aber nicht gespeichert ist; `None` = nichts.
fn stand(s: &St) -> Option<Entwurf> {
    let w = s.w();
    let typ = typen::entwurf(&w);
    let Some(ed) = s.ed.as_ref() else {
        let (j, titel) = typ?;
        return Some(Entwurf { eintrag: serde_json::json!({KARTENTYP: j}), titel, ..Default::default() });
    };
    let titel = w.get_ed_entry_title().to_string();
    let design = gestalt::entwurf(s);
    if !ed.dirty && titel == ed.title && typ.is_none() && design.is_none() { return None; }
    let mut e = ed.work.clone();
    e.set(types::EXTRA_FIELDS_KEY, &edit::eigene_felder(ed));
    if design.is_some() { e.design = design; }
    let mut eintrag = zwischenstand::eintrag_json(&e);
    if let Some((j, _)) = typ { eintrag[KARTENTYP] = j; }
    Some(Entwurf { neu: ed.is_new, eintrag, basis: zwischenstand::eintrag_json(&ed.basis), titel, bank: ed.bank.clone(), bank_gewaehlt: ed.bank_manual,
                   anhaenge: ed.pending.clone(), entfernt: ed.removed.clone() })
}

/// Nicht gespeicherte Eingaben verschlüsselt ablegen; ein früherer Entwurf derselben Bearbeitung wird ersetzt.
fn ablegen(s: &mut St) -> Result<(), String> {
    let dir = s.data_dir.clone();
    aufraeumen(&dir);
    let neu = stand(s);
    let Some(v) = s.vault.as_mut() else { return Ok(()) };
    let p = neu.map(|n| zwischenstand::ablegen(&dir, v, &n, now_ms())).transpose()?;
    let alt = OFFEN.with(|o| std::mem::replace(&mut *o.borrow_mut(), p.clone()));
    if let Some(a) = alt.filter(|a| p.as_ref() != Some(a)) { let _ = std::fs::remove_file(a); }
    Ok(())
}

/// Vor dem Sperren: Eingaben ablegen; danach schließen sich Editor, Kartentyp und Gestaltung.
pub fn sichern(s: &mut St) {
    SPAETER.with(|x| x.borrow_mut().clear());
    if let Err(e) = ablegen(s) { log::error!("Entwurf: {e}"); GESCHEITERT.set(true); }
    OFFEN.with(|o| *o.borrow_mut() = None);
}

/// App verlassen, Tresor noch offen: Eingaben ablegen, falls das System die App beendet. Alles bleibt offen, und der Entwurf
/// verschwindet mit dem Speichern oder Verwerfen.
pub fn im_hintergrund(s: &mut St) {
    if let Err(e) = ablegen(s) { log::error!("Entwurf: {e}"); }
}

/// Vor dem Sperren: noch nicht Geschriebenes speichern; geht es nicht, kommt der Stand in die Sicherungen (wie am PC).
pub fn rest_speichern(s: &mut St) {
    if let Some(text) = s.vault.as_mut().and_then(|v| v.sichern_oder_retten()) { MELDUNG.with(|m| *m.borrow_mut() = Some(text)); }
}

/// Nach dem Entsperren: Ließ sich der Tresor vor dem Sperren nicht speichern? `true` = der Hinweis ist offen.
pub fn melden() -> bool {
    if !with_st(|s| s.confirm.is_none() && s.w().get_screen() == "list").unwrap_or(false) { return false; }
    let Some(text) = MELDUNG.with(|m| m.borrow_mut().take()) else { return false };
    edit::ask(tr("unsavedTitle"), text, String::new(), false, ConfirmAct::Hinweis);
    true
}

/// Nächsten Entwurf anbieten; ein offener Kartentyp öffnet sich wie am PC gleich wieder. `true` = eine Frage oder der Kartentyp ist offen.
pub fn anbieten() -> bool {
    if GESCHEITERT.replace(false) { flash(tr("andDraftFailed")); }
    let Some((titel, p, nur_typ)) = with_st(|s| {
        if s.confirm.is_some() || s.w().get_screen() != "list" { return None; }
        aufraeumen(&s.data_dir);
        let l = zwischenstand::liste(&s.data_dir, s.vault.as_ref()?, now_ms());
        l.into_iter().find(|(p, _)| !SPAETER.with(|x| x.borrow().contains(p))).map(|(p, e)| (e.titel, p, e.eintrag["uuid"].is_null()))
    }).flatten() else { return false };
    if nur_typ { fortsetzen(p); return true; }
    let titel = if titel.trim().is_empty() { tr("untitled") } else { titel };
    edit::ask(tr("andDraftTitle"), trf("andDraftText", &[("title", &titel)]), tr("andDraftContinue"), false, ConfirmAct::Entwurf(p));
    true
}

/// „Weiter bearbeiten“: Editor mit dem Stand vor dem Sperren öffnen.
pub fn fortsetzen(p: PathBuf) {
    let Some(e) = with_st(|s| zwischenstand::liste(&s.data_dir, s.vault.as_ref()?, now_ms()).into_iter().find(|(q, _)| *q == p).map(|x| x.1)).flatten()
        else { flash(tr("andDraftGone")); return };
    let typ = Some(e.eintrag[KARTENTYP].clone()).filter(|t| t.is_object());
    if let (Some(t), true) = (&typ, e.eintrag["uuid"].is_null()) {
        OFFEN.with(|o| *o.borrow_mut() = Some(p));
        typen::fortsetzen(t);
        return;
    }
    let Some((basis, work, neu)) = with_st(|s| {
        let v = s.vault.as_mut()?;
        // Wurde der Eintrag inzwischen gelöscht, entsteht er neu.
        let da = if e.neu { None } else { v.entries().0.into_iter().find(|x| Some(x.uuid.as_str()) == e.eintrag["uuid"].as_str()) };
        let neu = da.is_none();
        let jetzt = da.unwrap_or_else(|| v.new_entry(e.eintrag["typ"].as_str().unwrap_or("login")));
        let (basis, mut work) = (if neu { jetzt.clone() } else { e.basis(&jetzt) }, jetzt);
        zwischenstand::eintrag_setzen(&mut work, &e.eintrag);
        Some((basis, work, neu))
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
    if let Some(t) = typ { typen::fortsetzen(&t); }
}

pub fn abgelehnt(p: PathBuf) { edit::ask(tr("andDraftDiscardTitle"), tr("andDraftDiscardText"), tr("discard"), true, ConfirmAct::EntwurfWeg(p)); }

pub fn verwerfen(p: &Path) { let _ = std::fs::remove_file(p); nach_entsperren(); }

pub fn behalten(p: PathBuf) { SPAETER.with(|x| x.borrow_mut().push(p)); nach_entsperren(); }

/// Editor bzw. Kartentyp gespeichert oder verworfen.
pub fn erledigt() { if let Some(p) = OFFEN.with(|o| o.borrow_mut().take()) { let _ = std::fs::remove_file(p); } }
