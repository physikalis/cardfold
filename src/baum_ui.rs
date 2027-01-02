//! Seitenleiste mit Kategorien (Regeln und KeePass-Tags) und Ordnerbaum, diskrete Kachelansicht,
//! Rückweg in die diskrete Ansicht (← Ordner, Esc, nach Leerlauf) und „Karte vergrößern“.

use super::*;
use crate::vault::Folder;
use serde_json::{json, Value};

/// Bereichskennung eines Ordners in `Target::Section`: „F:<uuid>“ („F:“ allein = oberste Ebene).
pub const FOLDER_SEC: &str = "F:";
const KEY_CATS: &str = "cardfold.categories";
pub const KEY_ARCHIVE: &str = "cardfold.archiveFolders";

/// Kategorie der Seitenleiste: Filter über eine Regel (`auto`) und/oder einen KeePass-Tag.
#[derive(Clone, Debug, PartialEq)]
pub struct Cat { pub id: String, pub name: String, pub icon: String, pub auto: String, pub tag: String, pub hidden: bool }

impl Cat {
    fn to_json(&self) -> Value { json!({ "id": self.id, "name": self.name, "icon": self.icon, "auto": self.auto, "tag": self.tag, "hidden": self.hidden }) }
    fn from_json(v: &Value) -> Option<Cat> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let id = s("id");
        if id.is_empty() { return None; }
        Some(Cat { id, name: s("name"), icon: s("icon"), auto: s("auto"), tag: s("tag"), hidden: v.get("hidden").and_then(Value::as_bool).unwrap_or(false) })
    }
}

/// Vorgegebene Kategorien in der abgesprochenen Reihenfolge.
pub fn default_cats() -> Vec<Cat> {
    let c = |id: &str, icon: &str, auto: &str, tag: &str| Cat { id: id.into(), name: String::new(), icon: icon.into(), auto: auto.into(), tag: tag.into(), hidden: false };
    vec![
        c(ALL, "apps", "all", ""),
        c(FAVS, "star", "favs", ""),
        c(CARDS, "credit_card", "bank", "Bankkarte"),
        c("_pay", "smartphone_outlined", "type:payment_service", ""),
        c("_ids", "badge_outlined", "ids", ""),
        c("_logins", "key", "type:login", ""),
        c("_wifi", "wifi", "type:wifi", ""),
        c("_flyer", "flight", "type:frequent_flyer", ""),
        c(EXPIRING, "schedule", "expiring", ""),
    ]
}

/// Warnstufe: 0 nichts, 1 läuft bald ab (gelb), 2 abgelaufen (rot).
fn level(s: Option<(bool, i64)>) -> i32 { match s { Some((true, _)) => 2, Some(_) => 1, None => 0 } }

struct TreeCtx<'a> {
    vi: usize,
    path: PathBuf,
    folders: &'a [Folder],
    children: &'a HashMap<String, Vec<usize>>,
    worst: &'a HashMap<String, i32>,
    closed: &'a HashSet<String>,
    force_open: &'a HashSet<String>,
    big_folder: Option<String>,
    archive: &'a HashSet<String>,
}

impl App {
    // ---- Kategorien ----------------------------------------------------------------------------

    pub(crate) fn categories(&self, vi: usize) -> Vec<Cat> {
        let mut out: Vec<Cat> = match self.vaults[vi].v.meta_text(KEY_CATS).and_then(|s| serde_json::from_str::<Value>(&s).ok()) {
            Some(Value::Array(a)) => a.iter().filter_map(Cat::from_json).collect(),
            _ => vec![],
        };
        if out.is_empty() { out = default_cats(); }
        out
    }

    pub(crate) fn save_categories(&mut self, vi: usize, cats: &[Cat]) {
        let s = Value::Array(cats.iter().map(Cat::to_json).collect()).to_string();
        self.vaults[vi].v.set_meta_text(KEY_CATS, Some(s));
        let r = self.vaults[vi].v.save();
        self.after_change(vi, r);
    }

    pub(crate) fn cat_name(&self, c: &Cat) -> String {
        if !c.name.trim().is_empty() { return c.name.clone(); }
        self.t(match c.id.as_str() {
            ALL => "sectionAll", FAVS => "sectionFavorites", CARDS => "catBank", "_pay" => "catPay", "_ids" => "catIds",
            "_logins" => "catLogins", "_wifi" => "catWifi", "_flyer" => "catFlyer", EXPIRING => "sectionExpiring", _ => "untitled",
        })
    }

    /// Regel einer Kategorie in Worten („automatisch“, „Tag „Bankkarte““ …).
    pub(crate) fn cat_rule(&self, c: &Cat) -> String {
        let auto = match c.auto.as_str() {
            "" => String::new(),
            "expiring" => self.t("catRuleExpiring"),
            a => match a.strip_prefix("type:") {
                Some(id) if !self.vaults.is_empty() => self.tf("catRuleType", &[("type", &self.type_name(&self.vaults[0].type_of(id)))]),
                _ => self.t("catRuleAuto"),
            },
        };
        let tag = (!c.tag.is_empty()).then(|| self.tf("catRuleTag", &[("tag", &crate::i18n::tag_zeigen(&c.tag, self.lang))]));
        match (auto.is_empty(), tag) { (true, Some(t)) => t, (false, Some(t)) => format!("{auto} · {t}"), (_, None) => auto }
    }

    pub(crate) fn cat_matches(&self, vi: usize, c: &Cat, e: &Entry, arch: &HashSet<String>) -> bool {
        let o = &self.vaults[vi];
        let auto = match c.auto.as_str() {
            "" => false,
            "all" => true,
            "favs" => e.favorite,
            "bank" => o.type_of(&e.type_id).is_payment_card,
            "ids" => matches!(e.type_id.as_str(), "identity_card" | "passport" | "visa"),
            "expiring" => self.expiry_status(vi, e, arch).is_some(),
            a => a.strip_prefix("type:").is_some_and(|t| t == e.type_id),
        };
        auto || (!c.tag.is_empty() && e.tags.iter().any(|t| t.eq_ignore_ascii_case(&c.tag)))
    }

    /// Kartentyp für „Neuer Eintrag“ im aktuellen Bereich; im Ordner der häufigste Typ dort.
    pub(crate) fn default_type_for(&self, vi: usize, sid: &str) -> String {
        let o = &self.vaults[vi];
        let pick = if let Some(fu) = sid.strip_prefix(FOLDER_SEC) {
            let mut n: HashMap<&str, usize> = HashMap::new();
            for e in o.live.iter().filter(|e| e.folder == fu) { *n.entry(e.type_id.as_str()).or_default() += 1; }
            n.into_iter().max_by_key(|(_, k)| *k).map(|(t, _)| t.to_string())
        } else {
            let cats = self.categories(vi);
            cats.iter().find(|c| c.id == sid).and_then(|c| match c.auto.as_str() {
                "ids" => Some("identity_card".to_string()),
                a => a.strip_prefix("type:").map(String::from),
            })
        };
        let id = pick.unwrap_or_else(|| "credit_card".into());
        if o.types.iter().any(|t| t.id == id) { id } else { o.types[0].id.clone() }
    }

    /// Ordner, die als Archiv gelten: per Schalter markiert oder namens „Archiv“, jeweils samt Unterordnern.
    pub(crate) fn archive_folders(&self, vi: usize) -> HashSet<String> {
        let folders = self.vaults[vi].v.folders();
        let marked: HashSet<String> = self.vaults[vi].v.meta_text(KEY_ARCHIVE)
            .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok()).unwrap_or_default().into_iter().collect();
        let is_arch = |n: &str| matches!(n.trim().to_lowercase().as_str(), "archiv" | "archive" | "archivo" | "archivio" | "arquivados" | "arquivo" | "archief" | "archiwum" | "アーカイブ" | "아카이브" | "alte karten" | "old cards");
        let mut out: HashSet<String> = folders.iter().filter(|f| is_arch(&f.name) || marked.contains(&f.uuid)).map(|f| f.uuid.clone()).collect();
        loop {
            let before = out.len();
            for f in &folders { if out.contains(&f.parent) { out.insert(f.uuid.clone()); } }
            if out.len() == before { break; }
        }
        out
    }

    /// Zielordner für „Ins Archiv verschieben“: oberster Archivordner, sonst neuer Ordner „Archiv“.
    pub(crate) fn archive_target(&mut self, vi: usize) -> Option<String> {
        let arch = self.archive_folders(vi);
        let folders = self.vaults[vi].v.folders();
        if let Some(f) = folders.iter().find(|f| arch.contains(&f.uuid) && !arch.contains(&f.parent)) { return Some(f.uuid.clone()); }
        let name = self.t("archive");
        let u = self.vaults[vi].v.create_folder(&name, "", "sym:inventory_2_outlined", None).ok()?;
        self.set_folder_archive(vi, &u, true);
        Some(u)
    }

    pub(crate) fn folder_marked_archive(&self, vi: usize, uuid: &str) -> bool {
        self.vaults[vi].v.meta_text(KEY_ARCHIVE).and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok()).unwrap_or_default().iter().any(|u| u == uuid)
    }

    pub(crate) fn set_folder_archive(&mut self, vi: usize, uuid: &str, on: bool) {
        let mut list: Vec<String> = self.vaults[vi].v.meta_text(KEY_ARCHIVE).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        list.retain(|u| u != uuid);
        if on { list.push(uuid.to_string()); }
        self.vaults[vi].v.set_meta_text(KEY_ARCHIVE, if list.is_empty() { None } else { Some(json!(list).to_string()) });
    }

    // ---- Seitenleiste -------------------------------------------------------------------------

    fn nav_blank(&self) -> NavItem {
        NavItem { kind: ss(""), vault: 0, id: ss(""), label: ss(""), icon: ss(""), count: ss(""), dirty: false, selected: false, closable: false,
            depth: 0, expanded: false, kids: false, warn: 0, img: Image::default(), logo: Image::default() }
    }

    pub(crate) fn rebuild_nav(&mut self) {
        if self.vaults.is_empty() { return; }
        let target = self.effective_target();
        let searching = !self.query.trim().is_empty();
        let blank = self.nav_blank();
        let mut items: Vec<NavItem> = vec![];
        let mut acts: Vec<NavAct> = vec![];
        let sel = self.selected_entry();
        for vi in 0..self.vaults.len() {
            let path = self.vaults[vi].v.path.clone();
            if self.vaults.len() > 1 {
                items.push(NavItem { kind: ss("vault"), vault: vi as i32, label: ss(self.vaults[vi].v.name()), dirty: self.vaults[vi].v.dirty, closable: true, ..blank.clone() });
                acts.push(NavAct::None);
            }
            items.push(NavItem { kind: ss("head-cat"), vault: vi as i32, label: ss(self.t("categories").to_uppercase()), ..blank.clone() });
            acts.push(NavAct::Cats(vi));
            let arch = self.archive_folders(vi);
            let worst_all = self.vaults[vi].live.iter().map(|e| level(self.expiry_status(vi, e, &arch))).max().unwrap_or(0);
            for c in self.categories(vi).into_iter().filter(|c| !c.hidden) {
                let t = Target::Section(path.clone(), c.id.clone());
                let warn = if c.auto == "expiring" { worst_all } else { 0 };
                items.push(NavItem { kind: ss("cat"), vault: vi as i32, id: ss(&c.id), label: ss(self.cat_name(&c)), icon: ss(icons::icon(&c.icon)),
                    selected: !searching && target == t && sel.is_none(), warn, ..blank.clone() });
                acts.push(NavAct::Go(t));
            }
            items.push(NavItem { kind: ss("divider"), vault: vi as i32, ..blank.clone() });
            acts.push(NavAct::None);
            items.push(NavItem { kind: ss("head-folder"), vault: vi as i32, label: ss(self.t("folders").to_uppercase()), ..blank.clone() });
            acts.push(NavAct::NewFolder(vi));

            let folders = self.vaults[vi].v.folders();
            let mut children: HashMap<String, Vec<usize>> = HashMap::new();
            for (i, f) in folders.iter().enumerate() { children.entry(f.parent.clone()).or_default().push(i); }
            let mut own: HashMap<String, i32> = HashMap::new();
            for e in &self.vaults[vi].live {
                let l = level(self.expiry_status(vi, e, &arch));
                let x = own.entry(e.folder.clone()).or_default();
                *x = (*x).max(l);
            }
            // schlimmstes Zeichen je Ordner samt Unterordnern (Archiv meldet nichts nach oben)
            let mut worst: HashMap<String, i32> = HashMap::new();
            fn fill(u: &str, folders: &[Folder], children: &HashMap<String, Vec<usize>>, own: &HashMap<String, i32>, arch: &HashSet<String>, silent: bool, out: &mut HashMap<String, i32>) -> i32 {
                let mut w = own.get(u).copied().unwrap_or(0);
                if let Some(k) = children.get(u) {
                    for &i in k {
                        let c = fill(&folders[i].uuid, folders, children, own, arch, silent, out);
                        if !(silent && arch.contains(&folders[i].uuid)) { w = w.max(c); }
                    }
                }
                out.insert(u.to_string(), w);
                w
            }
            fill("", &folders, &children, &own, &arch, self.st.archive_silent, &mut worst);
            // In der großen Ansicht klappt der Ordner der offenen Karte samt Eltern auf.
            let big_folder = sel.as_ref().filter(|(svi, _)| *svi == vi).map(|(_, e)| e.folder.clone());
            let mut force_open = HashSet::new();
            if let Some(f) = &big_folder {
                let mut cur = f.clone();
                while !cur.is_empty() {
                    force_open.insert(cur.clone());
                    cur = folders.iter().find(|x| x.uuid == cur).map(|x| x.parent.clone()).unwrap_or_default();
                }
            }
            if let Target::Section(p, sid) = &target {
                if *p == path { if let Some(u) = sid.strip_prefix(FOLDER_SEC) { if !u.is_empty() { force_open.insert(u.to_string()); } } }
            }
            let closed: HashSet<String> = self.st.folders_closed.iter().cloned().collect();
            let c = TreeCtx { vi, path: path.clone(), folders: &folders, children: &children, worst: &worst, closed: &closed, force_open: &force_open, big_folder, archive: &arch };
            self.emit_tree(&c, "", 0, &target, searching, &mut items, &mut acts);
            if c.big_folder.as_deref() == Some("") { self.emit_entries(&c, "", 0, &mut items, &mut acts); }
        }
        self.rebuild_nav_sub(&items, &acts, &target, searching);
        self.nav_acts = acts;
        self.w().set_nav(model(items));
    }

    /// Baumliste (252 px) neben der schmalen Symbolleiste: im Ordner dessen oberster Ordner mit Unterordnern und den
    /// Einträgen des offenen Ordners, in einer Kategorie oder Suche deren Einträge.
    fn rebuild_nav_sub(&mut self, items: &[NavItem], acts: &[NavAct], target: &Target, searching: bool) {
        let blank = self.nav_blank();
        let mut sub: Vec<NavItem> = vec![];
        let mut sub_acts: Vec<NavAct> = vec![];
        let mut head = blank.clone();
        let sel = self.selected_entry();
        let folder_of = |vi: usize, u: &str| -> Option<String> {
            // oberster Ordner über `u` („“ = oberste Ebene)
            let folders = self.vaults[vi].v.folders();
            let mut cur = u.to_string();
            loop {
                let Some(f) = folders.iter().find(|f| f.uuid == cur) else { return Some(cur) };
                if f.parent.is_empty() { return Some(f.uuid.clone()); }
                cur = f.parent.clone();
            }
        };
        let in_folder = match target {
            Target::Section(p, sid) if !searching => self.vault_index(p).and_then(|vi| sid.strip_prefix(FOLDER_SEC).map(|u| (vi, u.to_string()))),
            _ => None,
        };
        if let Some((vi, u)) = in_folder {
            // Offene Karte: deren Ordner zählt (Ordner klappt auf), sonst der gewählte Ordner.
            let base = match &sel { Some((svi, e)) if *svi == vi => e.folder.clone(), _ => u };
            let top = folder_of(vi, &base).unwrap_or_default();
            let mut cur: Option<String> = None;
            let mut cur_vi = -1;
            for (i, n) in items.iter().enumerate() {
                if n.kind == "folder" && n.depth == 0 { cur = Some(n.id.to_string()); cur_vi = n.vault; }
                else if n.kind == "entry" && n.depth == 0 { cur = Some(String::new()); cur_vi = n.vault; }
                else if n.kind != "folder" && n.kind != "entry" { cur = None; }
                if cur_vi != vi as i32 || cur.as_deref() != Some(top.as_str()) { continue; }
                if n.kind == "folder" && n.depth == 0 {
                    head = NavItem { kind: ss("head"), label: ss(n.label.to_uppercase()), ..n.clone() };
                    continue;
                }
                let depth = if top.is_empty() { n.depth } else { n.depth - 1 };
                sub.push(NavItem { depth, ..n.clone() });
                sub_acts.push(acts[i].clone());
            }
            if top.is_empty() { head = NavItem { kind: ss("head"), label: ss(self.t("folderTop").to_uppercase()), icon: ss(icons::icon("folder_outlined")), ..blank.clone() }; }
        } else if matches!(target, Target::Section(..)) {
            let (list, title, _, _) = self.current_items();
            let icon = match target {
                Target::Section(p, sid) if !searching => self.vault_index(p)
                    .and_then(|vi| self.categories(vi).into_iter().find(|c| c.id == *sid)).map(|c| icons::icon(&c.icon).to_string()).unwrap_or_default(),
                _ => icons::icon("search").to_string(),
            };
            head = NavItem { kind: ss("head"), label: ss(title.to_uppercase()), icon: ss(icon), ..blank.clone() };
            let thumbs = list.len() <= 80;
            let mut rows: Vec<(usize, Entry)> = list.iter().filter_map(|(vi, u)| self.entry_at(*vi, u).cloned().map(|e| (*vi, e))).collect();
            rows.sort_by(|a, b| b.1.favorite.cmp(&a.1.favorite).then_with(|| a.1.title.to_lowercase().cmp(&b.1.title.to_lowercase())));
            for (vi, e) in rows {
                let t = self.vaults[vi].type_of(&e.type_id);
                let img = if thumbs && t.show_as_card { self.card_image(vi, &e, false, false, 26.0) } else { Image::default() };
                let arch = self.archive_folders(vi);
                let title = if e.title.is_empty() { self.t("untitled") } else { e.title.clone() };
                sub.push(NavItem { kind: ss("entry"), vault: vi as i32, id: ss(&e.uuid), label: ss(title), icon: ss(type_icon(&t.icon)), img,
                    warn: level(self.expiry_status(vi, &e, &arch)), selected: self.is_selected(vi, &e.uuid), ..blank.clone() });
                sub_acts.push(NavAct::Entry(vi, e.uuid.clone()));
            }
        }
        self.nav_sub_acts = sub_acts;
        let w = self.w();
        w.set_nav_sub_head(head);
        w.set_nav_sub(model(sub));
    }

    pub(crate) fn nav_sub_clicked(&mut self, i: usize) {
        if let Some(a) = self.nav_sub_acts.get(i).cloned() { self.nav_run(a); }
    }

    /// Pfeil in der Baumliste: wie im Baum auf- oder zuklappen.
    pub(crate) fn nav_sub_toggle(&mut self, i: usize) {
        let Some(NavAct::Folder(_, u)) = self.nav_sub_acts.get(i).cloned() else { return };
        if let Some(k) = self.st.folders_closed.iter().position(|x| *x == u) { self.st.folders_closed.remove(k); } else { self.st.folders_closed.push(u); }
        self.st.save();
        self.rebuild_nav();
    }

    fn emit_tree(&mut self, c: &TreeCtx, parent: &str, depth: i32, target: &Target, searching: bool, items: &mut Vec<NavItem>, acts: &mut Vec<NavAct>) {
        let blank = self.nav_blank();
        let Some(kids) = c.children.get(parent).cloned() else { return };
        for i in kids {
            let f = &c.folders[i];
            let has_kids = c.children.get(&f.uuid).is_some_and(|k| !k.is_empty());
            let open = c.force_open.contains(&f.uuid) || !c.closed.contains(&f.uuid);
            let (img, logo, glyph) = self.folder_visual(f);
            let t = Target::Section(c.path.clone(), format!("{FOLDER_SEC}{}", f.uuid));
            let in_big = c.big_folder.as_deref() == Some(f.uuid.as_str());
            let warn = if self.st.archive_silent && c.archive.contains(&f.uuid) { 0 } else { c.worst.get(&f.uuid).copied().unwrap_or(0) };
            items.push(NavItem { kind: ss("folder"), vault: c.vi as i32, id: ss(&f.uuid), label: ss(&f.name), icon: ss(glyph), img, logo,
                depth, expanded: open && (has_kids || in_big), kids: has_kids || in_big, warn,
                selected: !searching && *target == t && self.selected.is_none(), ..blank.clone() });
            acts.push(NavAct::Folder(c.vi, f.uuid.clone()));
            if open {
                self.emit_tree(c, &f.uuid, depth + 1, target, searching, items, acts);
                if in_big { self.emit_entries(c, &f.uuid, depth + 1, items, acts); }
            }
        }
    }

    /// Einträge des Ordners der offenen Karte, mit Mini-Karte (große Ansicht).
    fn emit_entries(&mut self, c: &TreeCtx, folder: &str, depth: i32, items: &mut Vec<NavItem>, acts: &mut Vec<NavAct>) {
        let blank = self.nav_blank();
        let mut list: Vec<Entry> = self.vaults[c.vi].live.iter().filter(|e| e.folder == folder).cloned().collect();
        list.sort_by(|a, b| b.favorite.cmp(&a.favorite).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())));
        for e in list {
            let t = self.vaults[c.vi].type_of(&e.type_id);
            let img = if t.show_as_card { self.card_image(c.vi, &e, false, false, 26.0) } else { Image::default() };
            let title = if e.title.is_empty() { self.t("untitled") } else { e.title.clone() };
            items.push(NavItem { kind: ss("entry"), vault: c.vi as i32, id: ss(&e.uuid), label: ss(title), icon: ss(type_icon(&t.icon)), img, depth,
                warn: level(self.expiry_status(c.vi, &e, c.archive)), selected: self.is_selected(c.vi, &e.uuid), ..blank.clone() });
            acts.push(NavAct::Entry(c.vi, e.uuid.clone()));
        }
    }

    pub(crate) fn nav_clicked(&mut self, i: usize) {
        if let Some(a) = self.nav_acts.get(i).cloned() { self.nav_run(a); }
    }

    fn nav_run(&mut self, a: NavAct) {
        match Some(a) {
            Some(NavAct::Go(t)) => self.go(t),
            Some(NavAct::Folder(vi, u)) => {
                self.st.folders_closed.retain(|x| *x != u);
                self.st.save();
                let p = self.vaults[vi].v.path.clone();
                self.go(Target::Section(p, format!("{FOLDER_SEC}{u}")));
            }
            Some(NavAct::Entry(vi, u)) => self.tile_clicked(&format!("{vi}::{u}")),
            Some(NavAct::Cats(vi)) => self.cats_open(vi),
            Some(NavAct::NewFolder(vi)) => self.fo_new(vi),
            _ => {}
        }
    }

    /// Pfeil an einer Ordnerzeile: auf- oder zuklappen, ohne den Ordner zu öffnen.
    pub(crate) fn nav_toggle(&mut self, i: usize) {
        let Some(NavAct::Folder(_, u)) = self.nav_acts.get(i).cloned() else { return };
        if let Some(k) = self.st.folders_closed.iter().position(|x| *x == u) { self.st.folders_closed.remove(k); } else { self.st.folders_closed.push(u); }
        self.st.save();
        self.rebuild_nav();
    }

    /// Fußleiste der Seitenleiste.
    pub(crate) fn nav_foot(&mut self, what: &str) {
        let vi = match &self.target { Target::Section(p, _) | Target::Trash(p) | Target::Sync(p) => self.vault_index(p).unwrap_or(0), _ => 0 };
        if self.vaults.is_empty() { return; }
        let p = self.vaults[vi].v.path.clone();
        match what {
            "trash" => self.go(Target::Trash(p)),
            "sync" => self.go(Target::Sync(p)),
            "types" => self.go(Target::Types),
            "templates" => self.go(Target::Templates),
            "settings" => self.go(Target::Settings),
            "help" => self.go(Target::Help),
            "safety" => self.go(Target::Sicherheit),
            "another" => {
                let w = self.w();
                w.set_start_as_route(true);
                w.set_start_mode(ss("list"));
                w.set_locked_note(false);
                self.refresh_recent();
                w.set_page(ss("start"));
            }
            _ => {}
        }
    }

    // ---- Inhalt: diskrete Ansicht --------------------------------------------------------------

    /// Einträge der aktuellen Ansicht (Kategorie, Ordner oder Suche): (Einträge, Titel, neu möglich, Leertext).
    pub(crate) fn current_items(&self) -> (Vec<(usize, String)>, String, bool, String) {
        let q = self.query.trim().to_lowercase();
        if !q.is_empty() {
            let mut v = vec![];
            for (vi, o) in self.vaults.iter().enumerate() {
                for e in &o.live { if self.matches(o, e, &q) { v.push((vi, e.uuid.clone())); } }
            }
            return (v, self.t("searchResults"), false, self.tf("noSearchResults", &[("query", self.query.trim())]));
        }
        let Target::Section(p, sid) = &self.target else { return (vec![], String::new(), false, String::new()) };
        let Some(vi) = self.vault_index(p) else { return (vec![], String::new(), false, String::new()) };
        let o = &self.vaults[vi];
        if let Some(fu) = sid.strip_prefix(FOLDER_SEC) {
            let v = o.live.iter().filter(|e| e.folder == fu).map(|e| (vi, e.uuid.clone())).collect();
            let name = o.v.folders().into_iter().find(|f| f.uuid == fu).map(|f| f.name).unwrap_or_else(|| self.t("folderTop"));
            return (v, name, true, self.t("folderNoEntries"));
        }
        let cats = self.categories(vi);
        let c = cats.iter().find(|c| &c.id == sid).cloned().unwrap_or_else(|| cats[0].clone());
        let arch = self.archive_folders(vi);
        let v = o.live.iter().filter(|e| self.cat_matches(vi, &c, e, &arch)).map(|e| (vi, e.uuid.clone())).collect();
        (v, self.cat_name(&c), true, self.t("noEntries"))
    }

    /// Kopf der diskreten Ansicht: Symbol, Titel, Pfad, Unterordner.
    pub(crate) fn refresh_head(&mut self, n: usize) {
        let w = self.w();
        let mut subs: Vec<Tile> = vec![];
        let (mut icon, mut logo, mut img, mut sub, mut fkey) = (String::new(), Image::default(), Image::default(), String::new(), String::new());
        let mut wlan_vi: i32 = -1;
        let entries_word = |a: &App, n: usize| if n == 1 { a.t("oneEntry") } else { a.tf("nEntries", &[("n", &n.to_string())]) };
        match (self.query.trim().is_empty(), self.target.clone()) {
            (false, _) => { icon = icons::icon("search").into(); sub = entries_word(self, n); }
            (true, Target::Section(p, sid)) => {
                let Some(vi) = self.vault_index(&p) else { return };
                if let Some(fu) = sid.strip_prefix(FOLDER_SEC) {
                    let folders = self.vaults[vi].v.folders();
                    if let Some(f) = folders.iter().find(|f| f.uuid == fu).cloned() {
                        let (a, b, c) = self.folder_visual(&f);
                        img = a; logo = b; icon = c;
                        if logo.size().width == 0 && icon.is_empty() && img.size().width == 0 { icon = icons::icon("folder_outlined").into(); }
                        // Pfad der Elternordner „Bank › BCP“
                        let mut chain = vec![f.name.clone()];
                        let mut cur = f.parent.clone();
                        while let Some(pf) = folders.iter().find(|x| x.uuid == cur) { chain.insert(0, pf.name.clone()); cur = pf.parent.clone(); }
                        let arch = self.archive_folders(vi).contains(&f.uuid);
                        sub = format!("{} · {}{}", chain.join(" › "), entries_word(self, n), if arch { format!(" · {}", self.t("archive")) } else { String::new() });
                        fkey = format!("F{vi}::{}", f.uuid);
                        if f.parent.is_empty() && f.name == crate::import_ui::WLAN_FOLDER { wlan_vi = vi as i32; }
                    } else {
                        icon = icons::icon("folder_outlined").into();
                        sub = entries_word(self, n);
                    }
                    for f in folders.iter().filter(|x| x.parent == fu) {
                        let (a, b, c) = self.folder_visual(f);
                        subs.push(Tile { key: ss(format!("{vi}::{}", f.uuid)), title: ss(&f.name), sub: ss(""), img: a, back: Image::default(), show_back: false,
                            portrait: false, portrait_back: false, frames: model(vec![]), icon: ss(c), favorite: false, warn: ss(""), warn_error: false, selected: false,
                            logo: b, depth: 0, folder: true, expanded: false, count: ss("") });
                    }
                } else {
                    let cats = self.categories(vi);
                    if let Some(c) = cats.iter().find(|c| c.id == sid) { icon = icons::icon(&c.icon).into(); }
                    // WLAN-Kategorie: Übernahme aus Windows direkt im Kopf anbieten
                    if cfg!(windows) && sid == "_wifi" { wlan_vi = vi as i32; }
                    sub = entries_word(self, n);
                }
            }
            _ => {}
        }
        w.set_fh_icon(ss(icon));
        w.set_fh_logo(logo);
        w.set_fh_img(img);
        w.set_fh_sub(ss(sub));
        w.set_fh_key(ss(fkey));
        w.set_fh_wlan(wlan_vi);
        w.set_subfolders(model(subs));
        w.set_mask_zero(self.st.mask_zero);
    }

    /// Unterordner-Chip oder Ordnerkopf: diesen Ordner öffnen.
    pub(crate) fn open_subfolder(&mut self, key: &str) {
        let (vi, u) = parse_key(key);
        if vi >= self.vaults.len() { return; }
        let p = self.vaults[vi].v.path.clone();
        self.go(Target::Section(p, format!("{FOLDER_SEC}{u}")));
    }

    pub(crate) fn fo_new(&mut self, vi: usize) {
        if vi < self.vaults.len() { self.fo_open_pub(vi, None); }
    }

    /// Kacheln der diskreten Ansicht: verdeckte Karten, in Kategorien und Suche mit Ordnerpfad.
    pub(crate) fn build_tiles(&mut self) -> (Vec<Tile>, Vec<Tile>) {
        let items = self.items.clone();
        let in_folder = self.query.trim().is_empty() && matches!(&self.target, Target::Section(_, s) if s.starts_with(FOLDER_SEC));
        let mut tiles = vec![];
        for (vi, uuid) in items {
            let Some(e) = self.entry_at(vi, &uuid).cloned() else { continue };
            let t = self.vaults[vi].type_of(&e.type_id);
            let title = if e.title.is_empty() { self.t("untitled") } else { e.title.clone() };
            let sub = if in_folder { String::new() } else if e.folder.is_empty() { String::new() } else { self.folder_path_pub(vi, &e.folder).replace(" / ", " › ") };
            let arch = self.archive_folders(vi);
            let (warn, err) = self.entry_badge(vi, &e, &arch);
            let mut tile = Tile { key: ss(format!("{vi}::{uuid}")), title: ss(title), sub: ss(sub), img: Image::default(), back: Image::default(), show_back: false,
                portrait: false, portrait_back: false, frames: model(vec![]), icon: ss(type_icon(&t.icon)), favorite: e.favorite, warn: ss(warn), warn_error: err,
                selected: false, logo: Image::default(), depth: 0, folder: false, expanded: false, count: ss("") };
            if t.show_as_card {
                let d = self.design_for(&e, &t);
                tile.portrait = crate::hochkant_bild(&e, &t, &d, false);
                tile.img = self.card_image(vi, &e, false, false, self.tile_w);
            } else {
                tile.logo = self.logo_image(&e, &t);
                let hint = ["UserName", "SSID", "Provider", "Product", "Issuer", "URL"].iter().find_map(|k| e.get(k).map(|_| crate::verweise::feld(&self.vaults[vi].live, &e, k))).map(|v| {
                    // Benutzernamen und Adressen nur angedeutet
                    let n = v.chars().count();
                    if n <= 3 { "•••".to_string() } else { format!("{}{}", v.chars().take(2).collect::<String>(), "•".repeat((n - 2).min(10))) }
                }).unwrap_or_else(|| self.type_name(&t));
                tile.count = ss(hint);
            }
            tiles.push(tile);
        }
        (tiles, vec![])
    }

    // ---- Rückweg und Leerlauf ------------------------------------------------------------------

    /// Nach Leerlauf von der großen Kartenansicht zurück in die diskrete Ansicht.
    pub(crate) fn discreet_tick(&mut self) {
        if self.selected.is_none() || self.st.discreet_secs == 0 { return; }
        if idle_secs() >= self.st.discreet_secs {
            self.w().set_zoom_open(false);
            self.d_close();
        }
    }

    // ---- Vergrößern ----------------------------------------------------------------------------

    pub(crate) fn zoom_open(&mut self) {
        let Some((vi, e)) = self.selected_entry() else { return };
        let t = self.vaults[vi].type_of(&e.type_id);
        if !t.show_as_card { return; }
        let w = self.w();
        let front = self.card_image(vi, &e, false, true, 1100.0);
        let back = self.card_image(vi, &e, true, true, 1100.0);
        let portrait = |b: bool| crate::hochkant_bild(&e, &t, &self.design_for(&e, &t), b);
        w.set_zoom_front(front);
        w.set_zoom_back(back);
        w.set_zoom_portrait(portrait(false));
        w.set_zoom_portrait_back(portrait(true));
        let title = if e.title.is_empty() { self.t("untitled") } else { e.title.clone() };
        w.set_zoom_title(ss(title));
        let folder = if e.folder.is_empty() { String::new() } else { format!(" · {}", self.folder_path_pub(vi, &e.folder).replace(" / ", " › ")) };
        w.set_zoom_sub(ss(format!("{}{folder}", self.type_name(&t))));
        let n = self.items.len();
        w.set_zoom_can_step(n > 1);
        w.set_zoom_open(true);
    }

    /// Pfeiltasten in der Vergrößerung: vorige/nächste Karte der aktuellen Ansicht.
    pub(crate) fn zoom_step(&mut self, d: i32) {
        let Some((p, u)) = self.selected.clone() else { return };
        let cards: Vec<(usize, String)> = self.items.iter().filter(|(vi, uu)| {
            self.entry_at(*vi, uu).is_some_and(|e| self.vaults[*vi].type_of(&e.type_id).show_as_card)
        }).cloned().collect();
        if cards.len() < 2 { return; }
        let cur = cards.iter().position(|(vi, uu)| self.vaults[*vi].v.path == p && *uu == u).unwrap_or(0) as i32;
        let n = cards.len() as i32;
        let (vi, nu) = cards[(((cur + d) % n + n) % n) as usize].clone();
        self.selected = Some((self.vaults[vi].v.path.clone(), nu));
        self.detail_back = false;
        self.revealed.clear();
        self.rebuild_nav();
        self.refresh_detail();
        self.zoom_open();
    }
}

/// Diskrete Kachel: Inhaber und Daten verdecken; mit `zero` Ziffern als 0 („0000 0000 0000 4821“).
pub fn mask_face(f: &mut card::Face, zero: bool) {
    let dots = |s: &str| s.chars().map(|c| if c.is_alphanumeric() { '•' } else { c }).collect::<String>();
    if let Some(h) = f.holder.as_mut() { *h = dots(h); }
    let date = |s: &str| s.chars().map(|c| if c.is_ascii_digit() { if zero { '0' } else { '•' } } else { c }).collect::<String>();
    if let Some(x) = f.expiry.as_mut() { *x = date(x); }
    if let Some(x) = f.valid_from.as_mut() { *x = date(x); }
    if let Some(x) = f.iban.as_mut() { let keep: String = x.chars().rev().filter(|c| c.is_ascii_alphanumeric()).take(4).collect::<Vec<_>>().into_iter().rev().collect(); *x = format!("{} {keep}", if zero { "0000 0000 0000" } else { "•••• •••• ••••" }); }
    if zero {
        if let Some(n) = f.number.as_mut() {
            let digits: Vec<char> = n.chars().filter(|c| c.is_ascii_digit()).collect();
            if digits.len() >= 5 {
                let k = digits.len() - 4;
                let z: String = digits.iter().enumerate().map(|(i, c)| if i < k { '0' } else { *c }).collect();
                *n = z;
                f.masked = false;
                f.cvv = f.cvv.as_ref().map(|c| "0".repeat(c.trim().chars().count().max(3)));
            }
        }
    }
}

/// Symbole zur Wahl für eigene Kategorien.
pub const CAT_ICONS: &[&str] = &[
    "label_outline", "star", "credit_card", "smartphone_outlined", "badge_outlined", "key", "wifi", "schedule", "account_balance_outlined",
    "card_membership", "health_and_safety_outlined", "flight", "home_outlined", "work_outline", "school_outlined", "shopping_bag_outlined",
    "receipt_outlined", "family_restroom_outlined", "directions_car_outlined", "loyalty_outlined", "computer_outlined", "mail_outline",
];

impl App {
    // ---- Dialog „Kategorien festlegen“ ---------------------------------------------------------

    pub(crate) fn cats_open(&mut self, vi: usize) {
        self.cats_vi = vi;
        let w = self.w();
        w.set_cat_icons(smodel(CAT_ICONS.iter().map(|g| icons::icon(g).to_string()).collect()));
        w.set_cats_edit(-1);
        self.cats_refresh();
        w.set_cats_open(true);
    }

    fn cats_refresh(&mut self) {
        let vi = self.cats_vi;
        if vi >= self.vaults.len() { return; }
        let rows: Vec<CatRow> = self.categories(vi).iter().map(|c| CatRow {
            name: ss(self.cat_name(c)), rule: ss(self.cat_rule(c)), icon: ss(icons::icon(&c.icon)), hidden: c.hidden, custom: c.auto.is_empty() || c.id.starts_with('c'),
        }).collect();
        self.w().set_cats(model(rows));
    }

    /// Aktionen: „up“, „down“, „hide“, „edit“ (Formular füllen), „new“, „delete“.
    pub(crate) fn cats_act(&mut self, what: &str, i: i32) {
        let vi = self.cats_vi;
        if vi >= self.vaults.len() { return; }
        let mut cats = self.categories(vi);
        let n = cats.len() as i32;
        let w = self.w();
        match what {
            "up" if i > 0 && i < n => cats.swap(i as usize, i as usize - 1),
            "down" if i >= 0 && i + 1 < n => cats.swap(i as usize, i as usize + 1),
            "hide" if i >= 0 && i < n => { let c = &mut cats[i as usize]; c.hidden = !c.hidden; }
            "edit" if i >= 0 && i < n => {
                let c = &cats[i as usize];
                w.set_cat_name(ss(self.cat_name(c)));
                w.set_cat_tag(ss(crate::i18n::tag_zeigen(&c.tag, self.lang)));
                w.set_cat_icon(CAT_ICONS.iter().position(|g| *g == c.icon).unwrap_or(0) as i32);
                w.set_cat_builtin(!c.auto.is_empty());
                w.set_cats_edit(i);
                return;
            }
            "new" => {
                w.set_cat_name(ss(""));
                w.set_cat_tag(ss(""));
                w.set_cat_icon(0);
                w.set_cat_builtin(false);
                w.set_cats_edit(n);
                return;
            }
            "delete" if i >= 0 && i < n && cats[i as usize].auto.is_empty() => { cats.remove(i as usize); w.set_cats_edit(-1); }
            _ => return,
        }
        self.save_categories(vi, &cats);
        self.cats_refresh();
    }

    /// Kategorie am Griff von Zeile `from` nach Zeile `to` gezogen.
    pub(crate) fn cats_move(&mut self, from: i32, to: i32) {
        let vi = self.cats_vi;
        if vi >= self.vaults.len() { return; }
        let mut cats = self.categories(vi);
        let n = cats.len() as i32;
        if from < 0 || from >= n || from == to { return; }
        let c = cats.remove(from as usize);
        cats.insert(to.clamp(0, n - 1) as usize, c);
        self.save_categories(vi, &cats);
        self.cats_refresh();
    }

    pub(crate) fn cats_save_edit(&mut self) {
        let vi = self.cats_vi;
        if vi >= self.vaults.len() { return; }
        let w = self.w();
        let i = w.get_cats_edit();
        let name = w.get_cat_name().trim().to_string();
        let tag = crate::i18n::tag_speichern(w.get_cat_tag().trim(), self.lang);
        let icon = CAT_ICONS.get(w.get_cat_icon().max(0) as usize).copied().unwrap_or("label_outline").to_string();
        let mut cats = self.categories(vi);
        if i >= 0 && (i as usize) < cats.len() {
            let c = &mut cats[i as usize];
            // eingebaute Namen bleiben übersetzbar, solange sie nicht geändert werden
            if name != self.cat_name(&c.clone()) { c.name = name; }
            c.tag = tag;
            c.icon = icon;
        } else {
            if name.is_empty() && tag.is_empty() { w.set_cats_edit(-1); return; }
            let id = format!("c{}", now_ms());
            let name = if name.is_empty() { tag.clone() } else { name };
            let tag = if tag.is_empty() { name.clone() } else { tag };
            cats.insert(cats.len().saturating_sub(1), Cat { id, name, icon, auto: String::new(), tag, hidden: false });
        }
        w.set_cats_edit(-1);
        self.save_categories(vi, &cats);
        self.cats_refresh();
    }
}
