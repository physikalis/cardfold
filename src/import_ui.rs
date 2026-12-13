//! Importfenster (nur PC): Passwörter aus Firefox (CSV) und Karten aus eWallet (Textexport).
//! Welche Art gerade läuft, steht in der Oberfläche (`im-kind`: 0 = Firefox, 1 = eWallet).

use super::*;
use crate::ewallet::{self, EwPlan};
use crate::import::{self, Match, Plan};

pub const IMPORT_FOLDER: &str = "Firefox-Import";
pub const EWALLET_FOLDER: &str = "eWallet-Import";

/// So lange bleibt eine Exportdatei für Firefox liegen, dann wird sie überschrieben und gelöscht.
pub const FX_EXPORT_LIFETIME: std::time::Duration = std::time::Duration::from_secs(10 * 60);

fn in_cloud(p: &Path) -> bool {
    let lower = p.display().to_string().to_lowercase();
    ["onedrive", "schul-cloud", "dropbox", "google drive", "icloud", "nextcloud", "megasync"].iter().any(|c| lower.contains(c))
}

pub enum ImPlan { Firefox(Plan), Ewallet(EwPlan) }

pub struct ImState {
    pub vi: usize,
    pub path: PathBuf,
    pub plan: ImPlan,
}

impl App {
    pub(crate) fn im_open(&mut self, vi: usize) { self.im_start(vi, 0); }
    pub(crate) fn ew_open(&mut self, vi: usize) { self.im_start(vi, 1); }

    fn im_start(&mut self, vi: usize, kind: i32) {
        if vi >= self.vaults.len() { return; }
        self.im = None;
        let w = self.w();
        w.set_im_kind(kind);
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
        let ew = self.w().get_im_kind() == 1;
        let dlg = rfd::FileDialog::new().set_title(self.t(if ew { "ewPick" } else { "importPick" }));
        let dlg = if ew { dlg.add_filter("eWallet-Text", &["txt"]) } else { dlg.add_filter("CSV", &["csv"]) };
        let Some(p) = dlg.pick_file() else { return };
        let vi = self.im_vi;
        let w = self.w();
        w.set_im_file(ss(p.display().to_string()));
        w.set_im_cloud(in_cloud(&p));
        let text = match std::fs::read(&p) {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e) => { w.set_im_error(ss(e.to_string())); w.set_im_ready(false); return; }
        };
        let o = &self.vaults[vi];
        let plan = if ew {
            match ewallet::parse(&text) {
                Ok(cards) => ImPlan::Ewallet(ewallet::plan(cards, &o.live)),
                Err(_) => { w.set_im_error(ss(self.t("ewBadFile"))); w.set_im_ready(false); self.im = None; return; }
            }
        } else {
            match import::read_logins(&text) {
                Ok((logins, lines, skipped)) => ImPlan::Firefox(import::plan(logins, lines, skipped, &o.live, |e| e.type_id != "login")),
                Err(_) => { w.set_im_error(ss(self.t("importBadFile"))); w.set_im_ready(false); self.im = None; return; }
            }
        };
        self.im = Some(ImState { vi, path: p, plan });
        w.set_im_error(ss(""));
        self.im_show();
    }

    fn im_show(&mut self) {
        let Some(st) = self.im.as_ref() else { return };
        let w = self.w();
        let (rows, lines, new, same, differs, cards, info): (Vec<ImRow>, usize, usize, usize, usize, usize, String) = match &st.plan {
            ImPlan::Firefox(pl) => {
                let rows = pl.rows.iter().filter_map(|r| {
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
                (rows, pl.lines, pl.new_count(), pl.same_count(), pl.differs_count(), pl.card_count(), self.im_info(pl))
            }
            ImPlan::Ewallet(pl) => {
                let rows = pl.rows.iter().filter_map(|r| {
                    let Match::Differs { modified, .. } = &r.m else { return None };
                    Some(ImRow {
                        site: ss(r.mapped.title.clone()),
                        user: ss(r.mapped.category.clone()),
                        when: ss(format!("Cardfold {}", self.fmt_date(*modified))),
                        card: ss(""),
                        choice: if r.take_ewallet { 0 } else { 1 },
                        open: false,
                    })
                }).collect();
                let mut parts = vec![];
                if pl.loose > 0 { parts.push(self.tf("ewLoose", &[("n", &pl.loose.to_string())])); }
                if pl.merged > 0 { parts.push(self.tf("ewMerged", &[("n", &pl.merged.to_string())])); }
                parts.push(self.t("ewNoPictures"));
                (rows, pl.cards, pl.new_count(), pl.same_count(), pl.differs_count(), 0, parts.join(" "))
            }
        };
        w.set_im_lines(lines as i32);
        w.set_im_new(new as i32);
        w.set_im_same(same as i32);
        w.set_im_differs(differs as i32);
        w.set_im_cards(cards as i32);
        w.set_im_info(ss(info));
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
        let (n, key) = match &st.plan {
            ImPlan::Firefox(p) => (p.new_count() + p.count(|r| matches!(r.m, Match::Differs { .. }) && r.take_browser), "importRun"),
            ImPlan::Ewallet(p) => (p.new_count() + p.count(|r| matches!(r.m, Match::Differs { .. }) && r.take_ewallet), "ewRun"),
        };
        self.w().set_im_button(ss(self.tf(key, &[("n", &n.to_string())])));
    }

    pub(crate) fn im_choice(&mut self, i: i32, c: i32) {
        let Some(st) = self.im.as_mut() else { return };
        let i0 = i.max(0) as usize;
        match &mut st.plan {
            ImPlan::Firefox(p) => {
                let Some(r) = p.rows.iter_mut().filter(|r| matches!(r.m, Match::Differs { .. })).nth(i0) else { return };
                r.take_browser = c == 0;
                r.undecided = false;
            }
            ImPlan::Ewallet(p) => {
                let Some(r) = p.rows.iter_mut().filter(|r| matches!(r.m, Match::Differs { .. })).nth(i0) else { return };
                r.take_ewallet = c == 0;
            }
        }
        let w = self.w();
        let m = w.get_im_rows();
        if let Some(mut row) = m.row_data(i0) { row.choice = c; row.open = false; m.set_row_data(i0, row); }
        self.im_label();
    }

    pub(crate) fn im_run(&mut self) {
        let Some(st) = self.im.take() else { return };
        let w = self.w();
        let vi = st.vi;
        let use_folder = w.get_im_folder();
        let (r, msg) = match &st.plan {
            ImPlan::Firefox(plan) => {
                let folder = if use_folder { self.im_folder(vi, IMPORT_FOLDER, "sym:public_outlined") } else { String::new() };
                let o = &mut self.vaults[vi];
                let (ops, created, updated, kept) = import::build_ops(plan, &mut o.v, &o.live, &folder);
                let r = o.v.import_batch(&ops).map(|_| ());
                (r, self.tf("importDone", &[("new", &created.to_string()), ("upd", &updated.to_string()), ("kept", &kept.to_string())]))
            }
            ImPlan::Ewallet(plan) => {
                let parent = if use_folder { self.im_folder(vi, EWALLET_FOLDER, "sym:account_balance_wallet_outlined") } else { String::new() };
                let o = &mut self.vaults[vi];
                let mut made: HashMap<String, String> = HashMap::new();
                let (ops, created, updated, kept) = ewallet::build_ops(plan, &mut o.v, &o.live, |v, cat| {
                    if cat.trim().is_empty() { return parent.clone(); }
                    if let Some(f) = made.get(cat) { return f.clone(); }
                    let f = v.folders().into_iter().find(|f| f.parent == parent && f.name == cat).map(|f| f.uuid)
                        .unwrap_or_else(|| v.create_folder(cat, &parent, "", None).unwrap_or_default());
                    made.insert(cat.to_string(), f.clone());
                    f
                });
                let r = o.v.import_batch(&ops).map(|_| ());
                (r, self.tf("ewDone", &[("new", &created.to_string()), ("upd", &updated.to_string()), ("kept", &kept.to_string())]))
            }
        };
        let ok = r.is_ok();
        w.set_im_open(false);
        self.after_change(vi, r);
        if !ok { return; }
        let mut msg = msg;
        if w.get_im_wipe() {
            match import::wipe_file(&st.path) {
                Ok(()) => { msg.push(' '); msg.push_str(&self.t("importWiped")); }
                Err(e) => { msg.push(' '); msg.push_str(&self.tf("importWipeFailed", &[("error", &e.to_string())])); }
            }
        }
        self.snack(msg, None);
    }

    /// Importordner auf oberster Ebene suchen oder anlegen.
    fn im_folder(&mut self, vi: usize, name: &str, icon: &str) -> String {
        let v = &mut self.vaults[vi].v;
        if let Some(f) = v.folders().into_iter().find(|f| f.parent.is_empty() && f.name == name) { return f.uuid; }
        v.create_folder(name, "", icon, None).unwrap_or_default()
    }

    pub(crate) fn im_cancel(&mut self) {
        self.im = None;
        self.w().set_im_open(false);
    }

    /// Alle Anmeldungen mit Website und Passwort als CSV für Firefox speichern (nur PC, nie in Cloud-Ordner).
    pub(crate) fn fx_export(&mut self, vi: usize) {
        if vi >= self.vaults.len() { return; }
        self.fx_wipe(false);
        eprintln!("Firefox-Export: Dialog");
        let dlg = rfd::FileDialog::new().set_title(self.t("fxExportPick")).add_filter("CSV", &["csv"]).set_file_name("Cardfold für Firefox.csv");
        let picked = dlg.save_file();
        eprintln!("Firefox-Export: gewählt {picked:?}");
        let Some(p) = picked else { return };
        if in_cloud(&p) { self.snack(self.t("fxExportCloud"), None); return; }
        let (csv, n) = import::firefox_csv(&self.vaults[vi].live);
        if let Err(e) = std::fs::write(&p, csv.as_bytes()) { self.snack(self.tf("fxExportFailed", &[("error", &e.to_string())]), None); return; }
        self.fx_export = Some((p.clone(), Instant::now()));
        let mins = (FX_EXPORT_LIFETIME.as_secs() / 60).to_string();
        let text = self.tf("fxExportText", &[("n", &n.to_string()), ("file", &p.display().to_string()), ("min", &mins)]);
        self.ask(self.t("fxExportTitle"), text, self.t("fxExportWipeNow"), false, ConfirmAct::WipeExport);
    }

    /// Exportdatei überschreiben und löschen (falls noch vorhanden).
    pub(crate) fn fx_wipe(&mut self, tell: bool) {
        let Some((p, _)) = self.fx_export.take() else { return };
        if !p.exists() { return; }
        let r = import::wipe_file(&p);
        if tell {
            let msg = match r { Ok(()) => self.t("fxExportWiped"), Err(e) => self.tf("importWipeFailed", &[("error", &e.to_string())]) };
            self.snack(msg, None);
        }
    }
}
