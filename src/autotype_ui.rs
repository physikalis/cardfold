//! Auto-Type in der App: Treffer zum Fenstertitel suchen, Auswahl anbieten, Tippfolge starten.

use super::*;
use crate::autotype as at;
use crate::tippfolge::{self, Act};

impl App {
    /// Strg+Alt+A wurde gedrückt; [hwnd] ist das Fenster, das vorn war.
    pub(crate) fn autotype_hotkey(&mut self, hwnd: isize) { self.autotype_suchen(hwnd, ""); }

    /// Auto-Type in [hwnd]. `seite`: Domain, die der Browser nennt; ihre Anmeldungen gehen denen zum Fenstertitel vor.
    pub(crate) fn autotype_suchen(&mut self, hwnd: isize, seite: &str) {
        let title = at::window_title(hwnd);
        if at::is_own_window(hwnd) { return; }
        if self.vaults.is_empty() {
            self.nach_vorn();
            self.snack(self.t("autotypeLocked"), None);
            return;
        }
        let mut found = self.autotype_matches(&title);
        let genau = |(vi, u, _): &(usize, String, Option<String>)| self.vaults[*vi].entry(u).map_or(0, |e| crate::adressen::treffer(&self.vaults[*vi].live, e, seite));
        if !seite.is_empty() {
            for (vi, o) in self.vaults.iter().enumerate() {
                for e in o.live.iter().filter(|e| e.get("Password").is_some() && crate::adressen::treffer(&o.live, e, seite) > 0) {
                    let (an, folge, _) = o.v.autotype(&e.uuid);
                    if an && !found.iter().any(|(v, u, _)| (*v, u) == (vi, &e.uuid)) { found.push((vi, e.uuid.clone(), folge)); }
                }
            }
            if let Some(best) = found.iter().map(genau).max().filter(|b| *b > 0) { found.retain(|f| genau(f) == best); }
        }
        if found.len() == 1 {
            let (vi, uuid, seq) = found[0].clone();
            self.autotype_run(vi, &uuid, hwnd, seq);
            return;
        }
        // mehrere oder keiner: Auswahl in Cardfold; ein Fenster ohne Titel heißt nach der Seite des Browsers
        let name = [title.trim(), seite.trim()].into_iter().find(|s| !s.is_empty()).map_or_else(|| self.t("untitled"), String::from);
        let (list, head) = if found.is_empty() {
            let all: Vec<(usize, String, Option<String>)> = self.vaults.iter().enumerate()
                .flat_map(|(vi, o)| o.live.iter().filter(|e| e.get("Password").is_some()).map(move |e| (vi, e.uuid.clone(), None))).collect();
            (all, self.tf("autotypeNone", &[("title", &name)]))
        } else { (found, self.tf("autotypePick", &[("title", &name)])) };
        if list.is_empty() { self.nach_vorn(); self.snack(self.tf("autotypeNone", &[("title", &name)]), None); return; }
        let mut names: Vec<String> = list.iter().map(|(vi, u, _)| {
            let e = self.vaults[*vi].entry(u).unwrap();
            let t = if e.title.is_empty() { self.t("untitled") } else { e.title.clone() };
            match e.get("UserName") { Some(_) => format!("{t} · {}", crate::verweise::feld(&self.vaults[*vi].live, e, "UserName")), None => t }
        }).collect();
        let mut order: Vec<usize> = (0..list.len()).collect();
        order.sort_by_key(|i| names[*i].to_lowercase());
        let list: Vec<_> = order.iter().map(|i| list[*i].clone()).collect();
        names = order.iter().map(|i| names[*i].clone()).collect();
        let w = self.w();
        w.set_pick_title(ss(head));
        w.set_pick_items(smodel(names));
        w.set_pick_selected(-1);
        w.set_pick_open(true);
        self.list = Some(ListAct::AutoType(hwnd, list));
        self.kurz_zeigen();
    }

    pub(crate) fn autotype_chosen(&mut self, hwnd: isize, list: Vec<(usize, String, Option<String>)>, i: usize) {
        let Some((vi, uuid, seq)) = list.get(i).cloned() else { return };
        self.autotype_run(vi, &uuid, hwnd, seq);
    }

    /// Passende Anmeldungen: zuerst KDBX-Fensterzuordnungen, sonst Titel oder Webadresse im Fenstertitel.
    fn autotype_matches(&self, title: &str) -> Vec<(usize, String, Option<String>)> {
        let tl = title.to_lowercase();
        let mut out = vec![];
        for (vi, o) in self.vaults.iter().enumerate() {
            for e in &o.live {
                if e.get("Password").is_none() { continue; }
                let (enabled, def, assoc) = o.v.autotype(&e.uuid);
                if !enabled { continue; }
                if let Some((_, s)) = assoc.iter().find(|(w, _)| !w.trim().is_empty() && tippfolge::wildcard(w.trim(), title)) {
                    out.push((vi, e.uuid.clone(), Some(s.clone()).filter(|s| !s.trim().is_empty()).or(def.clone())));
                    continue;
                }
                let t = e.title.trim().to_lowercase();
                let by_title = t.chars().count() >= 3 && tl.contains(&t);
                let by_url = crate::adressen::adressen(&o.live, e).iter().filter(|u| !u.starts_with("androidapp://")).any(|u| {
                    let host = u.trim().split("://").last().unwrap_or("").split(['/', ':', '?']).next().unwrap_or("").to_lowercase();
                    let labels: Vec<&str> = host.split('.').filter(|l| !l.is_empty() && *l != "www").collect();
                    let main = if labels.len() >= 2 { labels[labels.len() - 2] } else { labels.first().copied().unwrap_or("") };
                    main.chars().count() >= 3 && tl.contains(main)
                });
                if by_title || by_url { out.push((vi, e.uuid.clone(), def)); }
            }
        }
        out
    }

    fn autotype_acts(&self, vi: usize, uuid: &str, seq: Option<String>) -> Vec<Act> {
        let Some(e) = self.vaults[vi].entry(uuid).cloned() else { return vec![] };
        let alle = &self.vaults[vi].live;
        let seq = seq.unwrap_or_else(|| if e.get("UserName").is_some() { "{USERNAME}{TAB}{PASSWORD}{ENTER}".into() } else { "{PASSWORD}{ENTER}".into() });
        // Getippt werden die aufgelösten Werte (KeePass-Feldverweise wie {REF:P@I:…}, Platzhalter im Feld); {TOTP} = aktueller Code.
        tippfolge::parse(&seq, |k| if k == crate::totp::CODE_FIELD { crate::totp::from_values(&e.values).map(|t| t.code()).unwrap_or_default() }
            else if k.starts_with('{') { crate::verweise::aufloesen(alle, &e, k) } else {
                let typ = self.vaults[vi].type_of(&e.type_id);
                crate::klickfeld::reiner_wert(typ.field(k).map(|f| f.kind.as_str()).unwrap_or("text"), k, &crate::verweise::feld(alle, &e, k))
            })
    }

    /// Einmalcode, den Auto-Type nicht selbst tippt; er kommt nach dem Tippen in die Zwischenablage.
    fn autotype_rest(&self, vi: usize, uuid: &str, seq: &Option<String>) -> Option<crate::totp::Totp> {
        if tippt_code(seq.as_deref()) { return None; }
        crate::totp::from_values(&self.vaults[vi].entry(uuid)?.values)
    }

    fn autotype_run(&mut self, vi: usize, uuid: &str, hwnd: isize, seq: Option<String>) {
        let rest = self.autotype_rest(vi, uuid, &seq);
        let acts = self.autotype_acts(vi, uuid, seq);
        if acts.is_empty() { return; }
        std::thread::spawn(move || {
            let err = at::type_into(hwnd, &acts);
            if err.is_none() { code_bereitlegen(rest); }
            if let Some(e) = err {
                let _ = slint::invoke_from_event_loop(move || with_app(move |a| {
                    let k = if e == "focus" { "autotypeAborted" } else { "autotypeFailed" };
                    a.snack(a.t(k), None);
                }));
            }
        });
    }

    /// Knopf in der Detailansicht: Cardfold minimieren und in das dann vordere Fenster tippen.
    pub(crate) fn d_autotype(&mut self) {
        let Some((vi, e)) = self.selected_entry() else { return };
        let (_, def, _) = self.vaults[vi].v.autotype(&e.uuid);
        let rest = self.autotype_rest(vi, &e.uuid, &def);
        let acts = self.autotype_acts(vi, &e.uuid, def);
        if acts.is_empty() { return; }
        self.w().window().set_minimized(true);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(500));
            let h = at::foreground();
            let err = if h == 0 || at::is_own_window(h) { Some("focus".to_string()) } else { at::type_into(h, &acts) };
            if err.is_none() { code_bereitlegen(rest); }
            if err.is_some() {
                let _ = slint::invoke_from_event_loop(move || with_app(move |a| { a.snack(a.t("autotypeAborted"), None); }));
            }
        });
    }
}

/// Enthält die Tippfolge den Einmalcode schon selbst?
fn tippt_code(seq: Option<&str>) -> bool {
    let s = seq.unwrap_or("").to_uppercase();
    s.contains("{TOTP}") || s.contains("{TIMEOTP}")
}

/// Nach dem Tippen von Benutzername und Passwort: Einmalcode kopieren, damit Strg+V genügt. Läuft im Tipp-Thread.
fn code_bereitlegen(rest: Option<crate::totp::Totp>) {
    let Some(t) = rest else { return };
    // Kurz vor dem Wechsel den nächsten Code abwarten, sonst ist er beim Einfügen schon ungültig.
    if t.remaining() < 6 { std::thread::sleep(std::time::Duration::from_secs(t.remaining())); }
    let _ = slint::invoke_from_event_loop(move || with_app(move |a| { let l = a.t("field_totp"); a.copy_value(&l, t.code()); }));
}

#[cfg(test)]
mod tests {
    use super::tippt_code;

    #[test]
    fn einmalcode_nur_kopieren_wenn_nicht_getippt() {
        assert!(!tippt_code(None));
        assert!(!tippt_code(Some("{USERNAME}{TAB}{PASSWORD}{ENTER}")));
        assert!(tippt_code(Some("{USERNAME}{TAB}{PASSWORD}{TAB}{TOTP}{ENTER}")));
        assert!(tippt_code(Some("{Password}{Enter}{timeotp}{Enter}")));
    }
}
