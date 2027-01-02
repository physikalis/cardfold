//! Importfenster (nur PC): Passwörter aus Firefox, Chrome/Edge, Bitwarden, 1Password, KeePass und KeePassXC
//! (Format wird erkannt, siehe `import_formate`) und Karten aus eWallet (Textexport).
//! Welche Art gerade läuft, steht in der Oberfläche (`im-kind`: 0 = Passwörter, 1 = eWallet, 2 = WLAN).

use super::*;
use crate::ewallet::{self, EwPlan};
use crate::import::{self, Match, Plan};
use crate::import_formate::{self, Fehler, Quelle};
use crate::wlan::{self, WMatch, WPlan};

pub const EWALLET_FOLDER: &str = "eWallet-Import";
pub const WLAN_FOLDER: &str = "WLAN";

/// So lange bleibt eine Exportdatei für Firefox liegen, dann wird sie überschrieben und gelöscht.
pub const FX_EXPORT_LIFETIME: std::time::Duration = std::time::Duration::from_secs(10 * 60);

fn in_cloud(p: &Path) -> bool {
    let lower = p.display().to_string().to_lowercase();
    ["onedrive", "schul-cloud", "dropbox", "google drive", "icloud", "nextcloud", "megasync"].iter().any(|c| lower.contains(c))
}

pub enum ImPlan { Passwoerter(Plan, Quelle), Ewallet(EwPlan), Wlan(WPlan) }

pub struct ImState {
    pub vi: usize,
    pub path: PathBuf,
    pub plan: ImPlan,
    /// WLAN: Zielordner zur Auswahl (`None` = Ordner „WLAN“ anlegen/benutzen, `Some("")` = oberste Ebene).
    pub ziele: Vec<Option<String>>,
}

impl App {
    pub(crate) fn im_open(&mut self, vi: usize) { self.im_start(vi, 0); }
    pub(crate) fn ew_open(&mut self, vi: usize) { self.im_start(vi, 1); }

    /// WLAN-Zugänge aus den Windows-Profilen übernehmen (ohne Datei).
    pub(crate) fn wl_open(&mut self, vi: usize) {
        if vi >= self.vaults.len() { return; }
        self.im = None;
        self.ga = None;
        let w = self.w();
        w.set_im_kind(2);
        w.set_im_vault(ss(self.vaults[vi].v.name()));
        w.set_im_file(ss(""));
        w.set_im_error(ss(""));
        w.set_im_ready(false);
        w.set_im_cloud(false);
        w.set_im_rows(ModelRc::new(VecModel::from(vec![])));
        w.set_im_folder(true);
        w.set_im_wipe(false);
        w.set_im_open(true);
        self.im_vi = vi;
        match wlan::profiles() {
            Ok(list) => self.wl_plan(list, PathBuf::new()),
            Err(e) => { w.set_im_error(ss(self.tf("wlError", &[("error", &e)]))); }
        }
    }

    /// Kennwörter, die Windows dem Benutzer nicht zeigt, mit Admin-Rechten (UAC) nachlesen.
    pub(crate) fn wl_admin(&mut self) {
        match wlan::profiles_admin() {
            Ok(list) if !list.is_empty() => {
                // Bisherige Liste (ohne Admin) mit den Kennwörtern aus dem Export ergänzen.
                let mut all: Vec<wlan::Wlan> = match self.im.as_ref().map(|s| &s.plan) {
                    Some(ImPlan::Wlan(p)) => p.rows.iter().map(|r| r.w.clone()).collect(),
                    _ => vec![],
                };
                all.extend(list);
                self.wl_plan(wlan::dedupe(all), PathBuf::new());
            }
            Ok(_) => self.w().set_im_error(ss(self.t("wlAdminNone"))),
            Err(_) => self.w().set_im_error(ss(self.t("wlAdminCancelled"))),
        }
    }

    /// Im Bearbeiten: QR-Code aus einem Bild lesen. WLAN füllt SSID, Kennwort, Sicherheit und „versteckt“,
    /// beim Bezahldienst wird der Inhalt des Empfangs-QR übernommen (nie selbst erzeugt).
    pub(crate) fn ed_qr_bild(&mut self, key: &str) {
        let Some(p) = rfd::FileDialog::new().set_title(self.t("qrPickImage")).add_filter(self.t("wlImages"), &["png", "jpg", "jpeg", "webp", "bmp"]).pick_file() else { return };
        let codes = match wlan::decode_qr_file(&p) { Ok(c) => c, Err(e) => { self.snack(e, None); return; } };
        let (w, kein_qr) = (self.w(), self.t("qrNone"));
        let Some(ed) = self.ed.as_mut() else { return };
        let vorher = ed.work.values.clone();
        if key == "SSID" {
            let Some(w) = codes.iter().find_map(|c| wlan::parse_qr(c)) else { self.snack(self.t("wlNoQr"), None); return };
            wlan::fill(&mut ed.work, &w);
        } else if key == "Barcode Value" && ed.work.type_id == "frequent_flyer" {
            // Flying-Blue-Karte: alle Felder aus dem Code; sonst nur den Code übernehmen
            if !codes.iter().any(|c| crate::vielflieger::qr_fuellen(&mut ed.work, c)) {
                let Some(c) = codes.first() else { self.snack(kein_qr, None); return };
                ed.work.set("Barcode Value", c);
                ed.work.set("Barcode Format", "qr");
            }
            let titel = ed.work.title.clone();
            if w.get_ed_entry_title().trim().is_empty() && !titel.is_empty() { w.set_ed_entry_title(ss(&titel)); }
        } else {
            let Some(c) = codes.into_iter().next() else { self.snack(self.t("qrNone"), None); return };
            ed.work.set(key, &c);
        }
        // Marke „aus QR“ an allen Feldern, die der Code gefüllt hat
        let neu: Vec<String> = ed.work.values.iter().filter(|(k, v)| vorher.get(*k) != Some(*v)).map(|(k, _)| k.clone()).collect();
        ed.from_qr.extend(neu);
        ed.dirty = true;
        self.ed_rebuild(true);
        self.ed_preview();
        // Bildschirmfotos mit Zugangsdaten nicht liegen lassen: Erinnerung mit Knopf „In den Papierkorb“.
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        self.snack(self.tf("screenshotDelete", &[("file", &name)]), Some(SnackAct::TrashFile(vec![p.clone()])));
    }

    pub(crate) fn wl_plan(&mut self, list: Vec<wlan::Wlan>, path: PathBuf) {
        let vi = self.im_vi;
        let plan = wlan::plan(list, &self.vaults[vi].live);
        let w = self.w();
        w.set_im_nokey(plan.nokey_count() as i32);
        w.set_im_nokey_text(ss(self.tf("wlNoKey", &[("n", &plan.nokey_count().to_string())])));
        // Zielordner: „WLAN“ (vorgeschlagen), jeder vorhandene Ordner, oberste Ebene
        let mut ziele: Vec<Option<String>> = vec![None];
        let mut namen = vec![WLAN_FOLDER.to_string()];
        let mut fs = self.vaults[vi].v.folders();
        fs.retain(|f| !(f.parent.is_empty() && f.name == WLAN_FOLDER));
        let mut paare: Vec<(String, String)> = fs.iter().map(|f| (self.folder_path_pub(vi, &f.uuid), f.uuid.clone())).collect();
        paare.sort_by_key(|(p, _)| p.to_lowercase());
        for (p, u) in paare { namen.push(p); ziele.push(Some(u)); }
        namen.push(self.t("folderTop"));
        ziele.push(Some(String::new()));
        w.set_im_targets(smodel(namen));
        w.set_im_target(0);
        self.im = Some(ImState { vi, path, plan: ImPlan::Wlan(plan), ziele });
        w.set_im_error(ss(""));
        self.im_show();
    }

    fn im_start(&mut self, vi: usize, kind: i32) {
        if vi >= self.vaults.len() { return; }
        self.im = None;
        self.ga = None;
        let w = self.w();
        w.set_im_kind(kind);
        w.set_im_source(ss(""));
        w.set_im_title(ss(self.t("importAnyTitle")));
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
        if self.w().get_im_kind() == 3 { self.ga_choose(); return; }
        if self.w().get_im_kind() == 2 {
            let Some(p) = rfd::FileDialog::new().set_title(self.t("wlPickImage")).add_filter(self.t("wlImages"), &["png", "jpg", "jpeg", "webp", "bmp"]).pick_file() else { return };
            let w = self.w();
            w.set_im_file(ss(p.display().to_string()));
            match wlan::decode_qr_file(&p) {
                Ok(codes) => {
                    let list: Vec<wlan::Wlan> = codes.iter().filter_map(|c| wlan::parse_qr(c)).collect();
                    if list.is_empty() { w.set_im_error(ss(self.t("wlNoQr"))); w.set_im_ready(false); self.im = None; return; }
                    self.wl_plan(list, p);
                }
                Err(e) => { w.set_im_error(ss(e)); w.set_im_ready(false); self.im = None; }
            }
            return;
        }
        let ew = self.w().get_im_kind() == 1;
        let dlg = rfd::FileDialog::new().set_title(self.t(if ew { "ewPick" } else { "importPick" }));
        let dlg = if ew { dlg.add_filter("eWallet-Text", &["txt"]) } else { dlg.add_filter(self.t("importFormats"), &["csv", "json", "1pux", "data"]) };
        let Some(p) = dlg.pick_file() else { return };
        self.im_datei(p);
    }

    /// Gewählte Datei lesen und die Vorschau zeigen (auch für den Oberflächentest).
    pub(crate) fn im_datei(&mut self, p: PathBuf) {
        let ew = self.w().get_im_kind() == 1;
        let vi = self.im_vi;
        let w = self.w();
        w.set_im_file(ss(p.display().to_string()));
        w.set_im_cloud(in_cloud(&p));
        // Quelle der vorigen Datei vergessen (Titel und Ordner gelten erst nach dem Erkennen).
        w.set_im_source(ss(""));
        w.set_im_title(ss(self.t("importAnyTitle")));
        let bytes = match std::fs::read(&p) {
            Ok(b) => b,
            Err(e) => { w.set_im_error(ss(e.to_string())); w.set_im_ready(false); return; }
        };
        let o = &self.vaults[vi];
        let plan = if ew {
            match ewallet::parse(&String::from_utf8_lossy(&bytes)) {
                Ok(cards) => ImPlan::Ewallet(ewallet::plan(cards, &o.live)),
                Err(_) => { w.set_im_error(ss(self.t("ewBadFile"))); w.set_im_ready(false); self.im = None; return; }
            }
        } else {
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            match import_formate::lesen(&name, &bytes) {
                Ok(g) => {
                    let quelle = g.quelle;
                    w.set_im_source(ss(quelle.name()));
                    w.set_im_title(ss(self.tf("importFromTitle", &[("source", quelle.name())])));
                    w.set_im_folder_text(ss(self.tf("importFolderSrc", &[("folder", &quelle.ordner())])));
                    ImPlan::Passwoerter(import::plan_mit(g.logins, g.others, g.lines, g.skipped, &o.live, |e| e.type_id != "login"), quelle)
                }
                Err(f) => {
                    w.set_im_error(ss(self.t(if f == Fehler::Verschluesselt { "importEncrypted" } else { "importBadAny" })));
                    w.set_im_ready(false);
                    self.im = None;
                    return;
                }
            }
        };
        drop(bytes);
        self.im = Some(ImState { vi, path: p, plan, ziele: vec![] });
        w.set_im_error(ss(""));
        self.im_show();
    }

    fn im_show(&mut self) {
        let Some(st) = self.im.as_ref() else { return };
        let w = self.w();
        let (rows, lines, new, same, differs, cards, info): (Vec<ImRow>, usize, usize, usize, usize, usize, String) = match &st.plan {
            ImPlan::Passwoerter(pl, quelle) => {
                let rows = pl.rows.iter().filter_map(|r| {
                    let Match::Differs { card, title, modified, .. } = &r.m else { return None };
                    let fx = r.login.changed.map(|t| self.fmt_date(t)).unwrap_or_else(|| "–".into());
                    Some(ImRow {
                        site: ss(if r.login.host.is_empty() { r.login.title.clone() } else { r.login.host.clone() }),
                        user: ss(r.login.user.clone()),
                        when: ss(format!("{} {fx}\n{} {}", quelle.name(), self.t("appTitle"), self.fmt_date(*modified))),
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
                        when: ss(format!("{} {}", self.t("appTitle"), self.fmt_date(*modified))),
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
            ImPlan::Wlan(pl) => {
                w.set_im_wl_rows(model(self.wl_rows(pl)));
                (vec![], pl.rows.len(), pl.new_count(), pl.same_count(), pl.differs_count(), 0, String::new())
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

    /// WLAN-Übernahme: alle gefundenen Netze zum An- und Abhaken.
    fn wl_rows(&self, pl: &WPlan) -> Vec<WlRow> {
        pl.rows.iter().map(|r| {
            let (status, enabled) = match &r.m {
                // Firmennetz: Anmeldedaten gibt Windows nicht heraus, der Benutzer trägt sie selbst ein.
                WMatch::New if crate::doks::wifi_enterprise(&r.w.security) => (self.t("wlStEnterprise"), true),
                WMatch::New => (self.t("importNew"), true),
                WMatch::Differs { .. } => (self.t("wlStDiffers"), true),
                WMatch::Same => (self.t("importSame"), false),
                WMatch::NoKey => (self.t("wlStNoKey"), false),
            };
            WlRow { ssid: ss(r.w.ssid.clone()), status: ss(status), checked: enabled && r.take, enabled }
        }).collect()
    }

    /// Ein Netz an- oder abhaken.
    pub(crate) fn im_wl_toggle(&mut self, i: i32, on: bool) {
        if self.ga.is_some() { self.ga_toggle(i, on); return; }
        let Some(ImState { plan: ImPlan::Wlan(p), .. }) = self.im.as_mut() else { return };
        let Some(r) = p.rows.get_mut(i.max(0) as usize) else { return };
        if !matches!(r.m, WMatch::New | WMatch::Differs { .. }) { return; }
        r.take = on;
        let m = self.w().get_im_wl_rows();
        if let Some(mut row) = m.row_data(i.max(0) as usize) { row.checked = on; m.set_row_data(i.max(0) as usize, row); }
        self.im_label();
    }

    /// Alle Netze an- oder abhaken (nur die, die sich übernehmen lassen).
    pub(crate) fn im_wl_all(&mut self, on: bool) {
        if self.ga.is_some() { self.ga_all(on); return; }
        let Some(ImState { plan: ImPlan::Wlan(p), .. }) = self.im.as_mut() else { return };
        for r in p.rows.iter_mut() { if matches!(r.m, WMatch::New | WMatch::Differs { .. }) { r.take = on; } }
        let rows = match self.im.as_ref() { Some(ImState { plan: ImPlan::Wlan(p), .. }) => self.wl_rows(p), _ => return };
        self.w().set_im_wl_rows(model(rows));
        self.im_label();
    }

    fn im_info(&self, pl: &Plan) -> String {
        let mut parts = vec![];
        if pl.card_count() > 0 { parts.push(self.tf("importCardInfo", &[("n", &pl.card_count().to_string())])); }
        if pl.merged > 0 { parts.push(self.tf("importMerged", &[("n", &pl.merged.to_string())])); }
        if pl.skipped > 0 { parts.push(self.tf("importSkipped", &[("n", &pl.skipped.to_string())])); }
        if pl.other_new() > 0 { parts.push(self.tf("importOthers", &[("n", &pl.other_new().to_string())])); }
        parts.join(" ")
    }

    fn im_label(&mut self) {
        let Some(st) = self.im.as_ref() else { return };
        let (n, key) = match &st.plan {
            ImPlan::Passwoerter(p, _) => (p.new_count() + p.count(|r| matches!(r.m, Match::Differs { .. }) && r.take_browser), "importRun"),
            ImPlan::Ewallet(p) => (p.new_count() + p.count(|r| matches!(r.m, Match::Differs { .. }) && r.take_ewallet), "ewRun"),
            ImPlan::Wlan(p) => (p.count(|r| matches!(r.m, WMatch::New | WMatch::Differs { .. }) && r.take), "wlRun"),
        };
        self.w().set_im_button(ss(self.tf(key, &[("n", &n.to_string())])));
    }

    pub(crate) fn im_choice(&mut self, i: i32, c: i32) {
        let Some(st) = self.im.as_mut() else { return };
        let i0 = i.max(0) as usize;
        match &mut st.plan {
            ImPlan::Passwoerter(p, _) => {
                let Some(r) = p.rows.iter_mut().filter(|r| matches!(r.m, Match::Differs { .. })).nth(i0) else { return };
                r.take_browser = c == 0;
                r.undecided = false;
            }
            ImPlan::Ewallet(p) => {
                let Some(r) = p.rows.iter_mut().filter(|r| matches!(r.m, Match::Differs { .. })).nth(i0) else { return };
                r.take_ewallet = c == 0;
            }
            ImPlan::Wlan(p) => {
                let Some(r) = p.rows.iter_mut().filter(|r| matches!(r.m, WMatch::Differs { .. })).nth(i0) else { return };
                r.take = c == 0;
            }
        }
        let w = self.w();
        let m = w.get_im_rows();
        if let Some(mut row) = m.row_data(i0) { row.choice = c; row.open = false; m.set_row_data(i0, row); }
        self.im_label();
    }

    pub(crate) fn im_run(&mut self) {
        if self.ga.is_some() { self.ga_run(); return; }
        let Some(st) = self.im.take() else { return };
        let w = self.w();
        let vi = st.vi;
        let use_folder = w.get_im_folder();
        let (r, msg) = match &st.plan {
            ImPlan::Passwoerter(plan, quelle) => {
                let browser = matches!(quelle, Quelle::Firefox | Quelle::Chrome | Quelle::Edge | Quelle::Csv);
                let parent = if use_folder { self.im_folder(vi, &quelle.ordner(), if browser { "sym:public_outlined" } else { "sym:vpn_key_outlined" }) } else { String::new() };
                let o = &mut self.vaults[vi];
                // Ordner bzw. Gruppen des anderen Programms als Unterordner des Importordners
                let mut made: HashMap<Vec<String>, String> = HashMap::new();
                let (ops, created, updated, kept) = import::build_ops_mit(plan, &mut o.v, &o.live, |v, pfad| {
                    if !use_folder || pfad.is_empty() { return parent.clone(); }
                    if let Some(f) = made.get(pfad) { return f.clone(); }
                    let mut cur = parent.clone();
                    for teil in pfad {
                        cur = v.folders().into_iter().find(|f| f.parent == cur && f.name == *teil).map(|f| f.uuid)
                            .unwrap_or_else(|| v.create_folder(teil, &cur, "", None).unwrap_or_default());
                    }
                    made.insert(pfad.to_vec(), cur.clone());
                    cur
                });
                let r = o.v.import_batch(&ops).map(|_| ());
                (r, self.tf("importDoneSrc", &[("new", &created.to_string()), ("upd", &updated.to_string()), ("kept", &kept.to_string()), ("source", quelle.name())]))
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
            ImPlan::Wlan(plan) => {
                let _ = use_folder;
                let ziel = st.ziele.get(w.get_im_target().max(0) as usize).cloned().unwrap_or(None);
                let folder = match ziel { None => self.im_folder(vi, WLAN_FOLDER, "sym:wifi"), Some(u) => u };
                let o = &mut self.vaults[vi];
                let (ops, created, updated, kept) = wlan::build_ops(plan, &mut o.v, &o.live, &folder);
                let r = o.v.import_batch(&ops).map(|_| ());
                (r, self.tf("wlDone", &[("new", &created.to_string()), ("upd", &updated.to_string()), ("kept", &kept.to_string())]))
            }
        };
        let ok = r.is_ok();
        w.set_im_open(false);
        self.after_change(vi, r);
        if !ok { return; }
        let mut msg = msg;
        if w.get_im_wipe() && !matches!(st.plan, ImPlan::Wlan(_)) {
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
        self.ga = None;
        self.w().set_im_open(false);
    }

    /// Alle Anmeldungen mit Website und Passwort als CSV für Firefox speichern (nur PC, nie in Cloud-Ordner).
    pub(crate) fn fx_export(&mut self, vi: usize) {
        if vi >= self.vaults.len() { return; }
        self.fx_wipe(false);
        let dlg = rfd::FileDialog::new().set_title(self.t("fxExportPick")).add_filter("CSV", &["csv"]).set_file_name("Cardfold für Firefox.csv");
        let picked = dlg.save_file();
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

/// Datei in den Papierkorb legen (wiederherstellbar, kein endgültiges Löschen).
pub fn in_papierkorb(p: &std::path::Path) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::{SHFileOperationW, SHFILEOPSTRUCTW, FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_SILENT, FOF_NOERRORUI};
        let mut w: Vec<u16> = p.as_os_str().encode_wide_vec();
        w.push(0);
        w.push(0);
        let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
        op.wFunc = FO_DELETE;
        op.pFrom = w.as_ptr();
        op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI) as u16;
        let r = unsafe { SHFileOperationW(&mut op) };
        r == 0 && op.fAnyOperationsAborted == 0 && !p.exists()
    }
    #[cfg(not(windows))]
    { let _ = p; false }
}

#[cfg(windows)]
trait WideVec { fn encode_wide_vec(&self) -> Vec<u16>; }
#[cfg(windows)]
impl WideVec for std::ffi::OsStr {
    fn encode_wide_vec(&self) -> Vec<u16> { use std::os::windows::ffi::OsStrExt; self.encode_wide().collect() }
}
