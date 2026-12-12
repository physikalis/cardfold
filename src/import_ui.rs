//! Importfenster „Passwörter aus Firefox importieren“ (nur PC).

use super::*;
use crate::import::{self, Match, Plan};

pub const IMPORT_FOLDER: &str = "Firefox-Import";

pub struct ImState {
    pub vi: usize,
    pub path: PathBuf,
    pub plan: Plan,
}

impl App {
    pub(crate) fn im_open(&mut self, vi: usize) {
        if vi >= self.vaults.len() { return; }
        self.im = None;
        let w = self.w();
        w.set_im_vault(ss(self.vaults[vi].v.name()));
        w.set_im_file(ss(""));
        w.set_im_error(ss(""));
        w.set_im_ready(false);
        w.set_im_rows(ModelRc::new(VecModel::from(vec![])));
        w.set_im_folder(true);
        w.set_im_wipe(true);
        w.set_im_open(true);
        self.im_vi = vi;
        self.im_choose();
    }

    pub(crate) fn im_choose(&mut self) {
        let Some(p) = rfd::FileDialog::new().set_title(self.t("importPick")).add_filter("CSV", &["csv"]).pick_file() else { return };
        let vi = self.im_vi;
        let w = self.w();
        w.set_im_file(ss(p.display().to_string()));
        let lower = p.display().to_string().to_lowercase();
        w.set_im_cloud(["onedrive", "schul-cloud", "dropbox", "google drive", "icloud"].iter().any(|c| lower.contains(c)));
        let text = match std::fs::read(&p) {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e) => { w.set_im_error(ss(e.to_string())); w.set_im_ready(false); return; }
        };
        let (logins, lines, skipped) = match import::read_logins(&text) {
            Ok(x) => x,
            Err(_) => { w.set_im_error(ss(self.t("importBadFile"))); w.set_im_ready(false); self.im = None; return; }
        };
        let o = &self.vaults[vi];
        let plan = import::plan(logins, lines, skipped, &o.live, |e| e.type_id != "login");
        self.im = Some(import_ui::ImState { vi, path: p, plan });
        w.set_im_error(ss(""));
        self.im_show();
    }

    fn im_show(&mut self) {
        let Some(st) = self.im.as_ref() else { return };
        let w = self.w();
        let pl = &st.plan;
        let rows: Vec<ImRow> = pl.rows.iter().filter_map(|r| {
            let Match::Differs { card, title, modified, .. } = &r.m else { return None };
            let fx = r.login.changed.map(|t| self.fmt_date(t)).unwrap_or_else(|| "–".into());
            Some(ImRow {
                site: ss(r.login.host.clone()),
                user: ss(r.login.user.clone()),
                when: ss(format!("Firefox {fx}\nCardfold {}", self.fmt_date(*modified))),
                card: ss(if *card { title.clone() } else { String::new() }),
                choice: if r.take_browser { 0 } else { 1 },
                open: r.undecided,
            })
        }).collect();
        w.set_im_lines(pl.lines as i32);
        w.set_im_new(pl.new_count() as i32);
        w.set_im_same(pl.same_count() as i32);
        w.set_im_differs(pl.differs_count() as i32);
        w.set_im_cards(pl.card_count() as i32);
        w.set_im_info(ss(self.im_info(pl)));
        w.set_im_rows(ModelRc::new(VecModel::from(rows)));
        w.set_im_ready(true);
        self.im_label();
    }

    fn im_info(&self, pl: &Plan) -> String {
        let mut parts = vec![];
        if pl.card_count() > 0 { parts.push(self.tf("importCardInfo", &[("n", &pl.card_count().to_string())])); }
        if pl.merged > 0 { parts.push(self.tf("importMerged", &[("n", &pl.merged.to_string())])); }
        if pl.skipped > 0 { parts.push(self.tf("importSkipped", &[("n", &pl.skipped.to_string())])); }
        parts.join(" ")
    }

    fn im_label(&mut self) {
        let Some(st) = self.im.as_ref() else { return };
        let n = st.plan.new_count() + st.plan.count(|r| matches!(r.m, Match::Differs { .. }) && r.take_browser);
        self.w().set_im_button(ss(self.tf("importRun", &[("n", &n.to_string())])));
    }

    pub(crate) fn im_choice(&mut self, i: i32, c: i32) {
        let Some(st) = self.im.as_mut() else { return };
        let Some(r) = st.plan.rows.iter_mut().filter(|r| matches!(r.m, Match::Differs { .. })).nth(i.max(0) as usize) else { return };
        r.take_browser = c == 0;
        r.undecided = false;
        let w = self.w();
        let m = w.get_im_rows();
        if let Some(mut row) = m.row_data(i as usize) { row.choice = c; row.open = false; m.set_row_data(i as usize, row); }
        self.im_label();
    }

    pub(crate) fn im_run(&mut self) {
        let Some(st) = self.im.take() else { return };
        let w = self.w();
        let vi = st.vi;
        let folder = if w.get_im_folder() { self.im_folder(vi) } else { String::new() };
        let o = &mut self.vaults[vi];
        let (ops, created, updated, kept) = import::build_ops(&st.plan, &mut o.v, &o.live, &folder);
        let r = self.vaults[vi].v.import_batch(&ops).map(|_| ());
        let ok = r.is_ok();
        w.set_im_open(false);
        self.after_change(vi, r);
        if !ok { return; }
        let mut msg = self.tf("importDone", &[("new", &created.to_string()), ("upd", &updated.to_string()), ("kept", &kept.to_string())]);
        if w.get_im_wipe() {
            match import::wipe_file(&st.path) {
                Ok(()) => { msg.push(' '); msg.push_str(&self.t("importWiped")); }
                Err(e) => { msg.push(' '); msg.push_str(&self.tf("importWipeFailed", &[("error", &e.to_string())])); }
            }
        }
        self.snack(msg, None);
    }

    /// Ordner „Firefox-Import“ auf oberster Ebene suchen oder anlegen.
    fn im_folder(&mut self, vi: usize) -> String {
        let v = &mut self.vaults[vi].v;
        if let Some(f) = v.folders().into_iter().find(|f| f.parent.is_empty() && f.name == IMPORT_FOLDER) { return f.uuid; }
        v.create_folder(IMPORT_FOLDER, "", "sym:public_outlined", None).unwrap_or_default()
    }

    pub(crate) fn im_cancel(&mut self) {
        self.im = None;
        self.w().set_im_open(false);
    }
}
