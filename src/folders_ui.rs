//! Ordner in der Kartenliste (KDBX-Gruppen), Ordnerdialog, Verschieben und eingeklappte Leiste.

use super::*;
use crate::vault::Folder;

/// Symbole, die man einem Ordner geben kann.
pub const FOLDER_GLYPHS: &[&str] = &[
    "folder_outlined", "account_balance_outlined", "credit_card", "payments_outlined", "savings_outlined", "account_balance_wallet_outlined",
    "euro_outlined", "attach_money_outlined", "receipt_outlined", "favorite_outlined", "home_outlined", "family_restroom_outlined",
    "person_outline", "work_outline", "school_outlined", "health_and_safety_outlined", "local_hospital_outlined", "flight",
    "train_outlined", "directions_car_outlined", "directions_bus_outlined", "beach_access_outlined", "shopping_bag_outlined", "storefront_outlined",
    "local_grocery_store_outlined", "restaurant_outlined", "card_giftcard_outlined", "loyalty_outlined", "sports_esports_outlined", "pets_outlined",
    "public_outlined", "apartment_outlined", "wifi", "key", "lock_outline", "folder_special_outlined",
];

/// Offener Ordnerdialog.
pub struct FoEdit {
    pub vi: usize,
    /// None = neuer Ordner
    pub uuid: Option<String>,
    /// 0 Ordner, 1 Banklogo, 2 eigenes Bild, 3 Symbol
    pub mode: i32,
    pub bank: Option<String>,
    pub png: Option<Vec<u8>>,
    pub glyph: String,
    /// Kennungen zur Auswahl „Liegt in“ ("" = oberste Ebene)
    pub parents: Vec<String>,
}

const FOLDER_PREFIX: char = 'F';

impl App {
    // ---- Hilfen ------------------------------------------------------------------------------

    /// Pfade aller Ordner („Bankkarten / BCP“), Eltern vor Kindern.
    pub(crate) fn folder_paths(&self, vi: usize) -> Vec<(String, String)> {
        let fs = self.vaults[vi].v.folders();
        let mut path: HashMap<String, String> = HashMap::new();
        let mut out = vec![];
        for f in &fs {
            let p = match path.get(&f.parent) { Some(pp) => format!("{pp} / {}", f.name), None => f.name.clone() };
            path.insert(f.uuid.clone(), p.clone());
            out.push((f.uuid.clone(), p));
        }
        out
    }

    fn folder_path_of(&self, vi: usize, uuid: &str) -> String {
        if uuid.is_empty() { return self.t("folderTop"); }
        self.folder_paths(vi).into_iter().find(|(u, _)| u == uuid).map(|(_, p)| p).unwrap_or_else(|| self.t("folderTop"))
    }

    fn bank_logo_src(&self, bank: &str) -> Option<String> {
        self.tpl.bank(bank)?.products.iter().find_map(|p| self.logos_for(&p.design, None).bank)
    }

    /// Einfarbiges Banklogo für Liste und Dialog (wie die Logos der Karten).
    fn bank_mark(&mut self, bank: &str, w: f32, h: f32) -> Image {
        let Some(src) = self.bank_logo_src(bank) else { return Image::default() };
        let (bw, bh) = ((w * self.scale()).round() as u32, (h * self.scale()).round() as u32);
        let key = format!("bankmark|{src}|{bw}|{bh}");
        if let Some(i) = self.cache.get(&key) { return i.clone(); }
        let Some(buf) = card::logo_mark(&src, bw, bh) else { return Image::default() };
        let img = Image::from_rgba8(buf);
        self.cache.insert(key, img.clone());
        img
    }

    fn png_cached(&mut self, png: &[u8]) -> Image {
        let key = format!("png|{}|{}", png.len(), png.iter().take(64).map(|b| *b as u32).sum::<u32>() ^ png.iter().rev().take(64).map(|b| *b as u32).sum::<u32>());
        if let Some(i) = self.cache.get(&key) { return i.clone(); }
        let img = card::png_image(png);
        self.cache.insert(key, img.clone());
        img
    }

    /// (eigenes Bild, Banklogo, Symbolzeichen) eines Ordners.
    fn folder_visual(&mut self, f: &Folder) -> (Image, Image, String) {
        let folder = icons::icon("folder_outlined").to_string();
        if let Some(b) = f.icon.strip_prefix("bank:") {
            let logo = self.bank_mark(b, 30.0, 22.0);
            if logo.size().width > 0 { return (Image::default(), logo, String::new()); }
        }
        if let Some(n) = f.icon.strip_prefix("sym:") { return (Image::default(), Image::default(), icons::icon(n).to_string()); }
        // eigenes Bild, auch ein in KeePassXC gesetztes Gruppensymbol
        if f.icon == "img" || (f.icon.is_empty() && f.icon_png.is_some()) {
            if let Some(png) = f.icon_png.clone() { return (self.png_cached(&png), Image::default(), String::new()); }
        }
        (Image::default(), Image::default(), folder)
    }

    // ---- Liste -------------------------------------------------------------------------------

    /// Zeile für einen Eintrag (Karte mit Miniatur bzw. Logo, sonst Symbol).
    fn entry_tile(&mut self, vi: usize, uuid: &str, depth: i32, sub_extra: Option<String>, side: bool) -> Option<Tile> {
        let e = self.entry_at(vi, uuid)?.clone();
        let t = self.vaults[vi].type_of(&e.type_id);
        let sel = side && self.is_selected(vi, uuid);
        let key = format!("{vi}::{uuid}");
        let title = if e.title.is_empty() { self.t("untitled") } else { e.title.clone() };
        let large = self.st.icons_large;
        let mut tile = Tile { key: ss(key), title: ss(title), sub: ss(""), img: Image::default(), back: Image::default(), show_back: false, portrait: false, portrait_back: false, frames: model(vec![]),
            icon: ss(type_icon(&t.icon)), favorite: e.favorite, warn: ss(""), warn_error: false, selected: sel, logo: Image::default(),
            depth, folder: false, expanded: false, count: ss("") };
        if t.show_as_card {
            if !crate::doks::is_special(&t.id) {
                let d = self.design_for(&e, &t);
                tile.portrait = d.orientation == Orientation::Portrait;
                tile.portrait_back = d.side_orientation(true) == Orientation::Portrait;
            }
            // Diskrete Liste: Miniatur des Designs ohne Kartendaten, oder kleines graues Logo.
            if self.st.list_icons && self.st.list_thumbs {
                tile.img = self.card_image(vi, &e, false, false, if large { 74.0 } else { 46.0 });
            } else {
                tile.logo = self.logo_image(&e, &t);
            }
            let (warn, err) = self.entry_badge(vi, &e, &self.archive_set(vi));
            tile.warn = ss(warn);
            tile.warn_error = err;
            if let Some(s) = sub_extra { tile.sub = ss(s); }
        } else {
            let sub = ["UserName", "SSID", "URL", "Product", "Issuer"].iter().find_map(|k| e.get(k)).map(String::from).unwrap_or_else(|| self.type_name(&t));
            tile.sub = ss(match sub_extra { Some(p) => format!("{p} · {sub}"), None => sub });
        }
        Some(tile)
    }

    /// Kacheln/Zeilen der aktuellen Ansicht: im Bereich als Ordnerbaum, in der Suche flach mit Ordnerpfad.
    pub(crate) fn build_tiles(&mut self) -> (Vec<Tile>, Vec<Tile>) {
        let items = self.items.clone();
        let side = self.w().get_side();
        let searching = !self.query.trim().is_empty();
        let mut rows = vec![];
        if searching {
            for (vi, uuid) in items {
                let folder = self.entry_at(vi, &uuid).map(|e| e.folder.clone()).unwrap_or_default();
                let sub = (!folder.is_empty()).then(|| self.folder_path_of(vi, &folder));
                if let Some(t) = self.entry_tile(vi, &uuid, 0, sub, side) { rows.push(t); }
            }
            return (vec![], rows);
        }
        let Some(vi) = items.first().map(|i| i.0).or_else(|| match &self.target { Target::Section(p, _) => self.vault_index(p), _ => None }) else { return (vec![], rows) };
        let folders = self.vaults[vi].v.folders();
        let known: HashSet<String> = folders.iter().map(|f| f.uuid.clone()).collect();
        // Einträge dieses Bereichs je Ordner, in der vorhandenen Sortierung
        let mut by_folder: HashMap<String, Vec<String>> = HashMap::new();
        for (_, uuid) in &items {
            let f = self.entry_at(vi, uuid).map(|e| e.folder.clone()).filter(|f| known.contains(f)).unwrap_or_default();
            by_folder.entry(f).or_default().push(uuid.clone());
        }
        // alle Einträge (jeder Bereich) je Ordner: leere Ordner bleiben überall sichtbar
        let mut any: HashMap<String, usize> = HashMap::new();
        for e in &self.vaults[vi].live { *any.entry(e.folder.clone()).or_default() += 1; }
        let mut children: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, f) in folders.iter().enumerate() { children.entry(f.parent.clone()).or_default().push(i); }
        fn total(u: &str, own: &HashMap<String, usize>, folders: &[Folder], children: &HashMap<String, Vec<usize>>) -> usize {
            own.get(u).copied().unwrap_or(0) + children.get(u).map(|c| c.iter().map(|i| total(&folders[*i].uuid, own, folders, children)).sum()).unwrap_or(0)
        }
        let here: HashMap<String, usize> = by_folder.iter().map(|(k, v)| (k.clone(), v.len())).collect();
        let closed: HashSet<String> = self.st.folders_closed.iter().cloned().collect();
        // Abgelaufene Einträge je Ordner: der Ordner zeigt dann ein Ausrufezeichen.
        // Ordner zeigen das schlimmste Zeichen ihres Inhalts: rot = abgelaufen, gelb = läuft bald ab (Archiv meldet nichts).
        let mut expired: HashMap<String, usize> = HashMap::new();
        let mut soon: HashMap<String, usize> = HashMap::new();
        {
            let arch = self.archive_set(vi);
            for e in &self.vaults[vi].live {
                match self.expiry_status(vi, e, &arch) {
                    Some((true, _)) => *expired.entry(e.folder.clone()).or_default() += 1,
                    Some((false, _)) => *soon.entry(e.folder.clone()).or_default() += 1,
                    None => {}
                }
            }
        }

        struct Ctx<'a> { folders: &'a [Folder], children: &'a HashMap<String, Vec<usize>>, here: &'a HashMap<String, usize>, any: &'a HashMap<String, usize>,
                         by_folder: &'a HashMap<String, Vec<String>>, closed: &'a HashSet<String>, expired: &'a HashMap<String, usize>, soon: &'a HashMap<String, usize> }
        fn emit(a: &mut App, c: &Ctx, vi: usize, parent: &str, depth: i32, side: bool, rows: &mut Vec<Tile>) {
            if let Some(kids) = c.children.get(parent) {
                for &i in kids {
                    let f = &c.folders[i];
                    let n = total(&f.uuid, c.here, c.folders, c.children);
                    if n == 0 && total(&f.uuid, c.any, c.folders, c.children) > 0 { continue; }
                    let open = !c.closed.contains(&f.uuid);
                    let (img, logo, glyph) = a.folder_visual(f);
                    let has_expired = total(&f.uuid, c.expired, c.folders, c.children) > 0;
                    let has_soon = !has_expired && total(&f.uuid, c.soon, c.folders, c.children) > 0;
                    rows.push(Tile { key: ss(format!("{FOLDER_PREFIX}{vi}::{}", f.uuid)), title: ss(&f.name), sub: ss(""), img, back: Image::default(), show_back: false,
                        portrait: false, portrait_back: false, frames: model(vec![]), icon: ss(glyph), favorite: false, warn: ss(if has_expired { a.t("folderHasExpired") } else if has_soon { a.t("folderExpiresSoon") } else { String::new() }), warn_error: has_expired, selected: false, logo,
                        depth, folder: true, expanded: open, count: ss(if n > 0 { n.to_string() } else if c.children.get(&f.uuid).is_some_and(|k| !k.is_empty()) { String::new() } else { a.t("folderEmpty") }) });
                    if open {
                        emit(a, c, vi, &f.uuid, depth + 1, side, rows);
                        for u in c.by_folder.get(&f.uuid).cloned().unwrap_or_default() {
                            if let Some(t) = a.entry_tile(vi, &u, depth + 1, None, side) { rows.push(t); }
                        }
                    }
                }
            }
        }
        let c = Ctx { folders: &folders, children: &children, here: &here, any: &any, by_folder: &by_folder, closed: &closed, expired: &expired, soon: &soon };
        emit(self, &c, vi, "", 0, side, &mut rows);
        for u in by_folder.get("").cloned().unwrap_or_default() {
            if let Some(t) = self.entry_tile(vi, &u, 0, None, side) { rows.push(t); }
        }
        (vec![], rows)
    }

    /// Klick auf eine Ordnerzeile: auf- oder zuklappen. Liefert false, wenn es keine Ordnerzeile war.
    pub(crate) fn folder_clicked(&mut self, key: &str) -> bool {
        let Some(rest) = key.strip_prefix(FOLDER_PREFIX) else { return false };
        let (_, uuid) = parse_key(rest);
        if let Some(i) = self.st.folders_closed.iter().position(|u| *u == uuid) { self.st.folders_closed.remove(i); } else { self.st.folders_closed.push(uuid); }
        self.st.save();
        self.refresh_entries();
        true
    }

    pub(crate) fn is_folder_key(key: &str) -> bool { key.starts_with(FOLDER_PREFIX) }

    /// Karte wurde auf Zeile [idx] gezogen: in deren Ordner verschieben (unterhalb der Liste = oberste Ebene).
    pub(crate) fn row_drop(&mut self, key: &str, idx: i32) {
        if Self::is_folder_key(key) { return; }
        let (vi, uuid) = parse_key(key);
        let Some(e) = self.entry_at(vi, &uuid).cloned() else { return };
        let target = if idx >= 0 && (idx as usize) < self.rows.row_count() {
            let t = self.rows.row_data(idx as usize).unwrap();
            if t.folder { let (tvi, f) = parse_key(&t.key[1..]); if tvi != vi { return; } f }
            else { let (tvi, u) = parse_key(&t.key); if tvi != vi { return; } self.entry_at(vi, &u).map(|x| x.folder.clone()).unwrap_or_default() }
        } else if idx < 0 { return } else { String::new() };
        if target == e.folder { return; }
        self.move_entry_to(vi, &e, &target);
    }

    fn move_entry_to(&mut self, vi: usize, e: &Entry, folder: &str) {
        let r = self.vaults[vi].v.move_entry(&e.uuid, folder);
        let ok = r.is_ok();
        // Ziel aufklappen, damit man die Karte dort sieht
        self.st.folders_closed.retain(|u| u != folder);
        self.st.save();
        self.after_change(vi, r);
        if ok {
            let title = if e.title.is_empty() { self.t("untitled") } else { e.title.clone() };
            let path = self.folder_path_of(vi, folder);
            self.snack(self.tf("movedTo", &[("title", &title), ("folder", &path)]), None);
        }
    }

    /// „Verschieben nach …“ in der Detailansicht.
    pub(crate) fn d_move(&mut self) {
        let Some((vi, e)) = self.selected_entry() else { return };
        let mut ids = vec![String::new()];
        let mut names = vec![self.t("folderTop")];
        for (u, p) in self.folder_paths(vi) { ids.push(u); names.push(p); }
        let sel = ids.iter().position(|u| *u == e.folder).unwrap_or(0) as i32;
        let w = self.w();
        w.set_pick_title(ss(self.t("moveTo")));
        w.set_pick_items(smodel(names));
        w.set_pick_selected(sel);
        w.set_pick_open(true);
        self.list = Some(ListAct::Move(vi, e.uuid.clone(), ids));
    }

    pub(crate) fn move_chosen(&mut self, vi: usize, uuid: String, ids: Vec<String>, i: usize) {
        let Some(target) = ids.get(i).cloned() else { return };
        let Some(e) = self.entry_at(vi, &uuid).cloned() else { return };
        if e.folder != target { self.move_entry_to(vi, &e, &target); }
    }

    // ---- Ordnerdialog ------------------------------------------------------------------------

    pub(crate) fn new_folder(&mut self) {
        let Target::Section(p, _) = self.target.clone() else { return };
        let Some(vi) = self.vault_index(&p) else { return };
        self.fo_open(vi, None);
    }

    pub(crate) fn tile_edit(&mut self, key: &str) {
        let Some(rest) = key.strip_prefix(FOLDER_PREFIX) else { return };
        let (vi, uuid) = parse_key(rest);
        if vi < self.vaults.len() { self.fo_open(vi, Some(uuid)); }
    }

    fn fo_open(&mut self, vi: usize, uuid: Option<String>) {
        let folders = self.vaults[vi].v.folders();
        let f = uuid.as_ref().and_then(|u| folders.iter().find(|f| &f.uuid == u)).cloned();
        // eigene Unterordner dürfen nicht Elternordner werden
        let mut banned: HashSet<String> = HashSet::new();
        if let Some(u) = &uuid {
            banned.insert(u.clone());
            for x in &folders { if banned.contains(&x.parent) { banned.insert(x.uuid.clone()); } }
        }
        let mut parents = vec![String::new()];
        let mut names = vec![self.t("folderTop")];
        for (u, p) in self.folder_paths(vi) { if !banned.contains(&u) { parents.push(u); names.push(p); } }
        let cur_parent = f.as_ref().map(|f| f.parent.clone()).unwrap_or_default();
        let (mode, bank, glyph) = match f.as_ref().map(|f| f.icon.as_str()).unwrap_or("") {
            s if s.starts_with("bank:") => (1, Some(s[5..].to_string()), "folder_outlined".to_string()),
            s if s.starts_with("sym:") => (3, None, s[4..].to_string()),
            "img" => (2, None, "folder_outlined".into()),
            _ if f.as_ref().is_some_and(|f| f.icon_png.is_some()) => (2, None, "folder_outlined".into()),
            _ => (0, None, "folder_outlined".into()),
        };
        let png = if mode == 2 { f.as_ref().and_then(|f| f.icon_png.clone()) } else { None };
        let w = self.w();
        w.set_fo_title(ss(self.t(if uuid.is_some() { "editFolder" } else { "newFolder" })));
        w.set_fo_name(ss(f.as_ref().map(|f| f.name.clone()).unwrap_or_default()));
        w.set_fo_parents(smodel(names));
        w.set_fo_parent(parents.iter().position(|p| *p == cur_parent).unwrap_or(0) as i32);
        w.set_fo_glyphs(smodel(FOLDER_GLYPHS.iter().map(|g| icons::icon(g).to_string()).collect()));
        w.set_fo_can_delete(uuid.is_some());
        w.set_fo_error(ss(""));
        self.fo = Some(FoEdit { vi, uuid, mode, bank, png, glyph, parents });
        self.fo_preview();
        w.set_fo_open(true);
    }

    fn fo_preview(&mut self) {
        let Some(fo) = self.fo.as_ref() else { return };
        let (mode, bank, png, glyph) = (fo.mode, fo.bank.clone(), fo.png.clone(), fo.glyph.clone());
        let w = self.w();
        w.set_fo_mode(mode);
        let (mut img, mut logo, mut g) = (Image::default(), Image::default(), icons::icon("folder_outlined").to_string());
        match mode {
            1 => if let Some(b) = &bank { logo = self.bank_mark(b, 40.0, 30.0); },
            2 => if let Some(p) = &png { img = self.png_cached(p); },
            3 => g = icons::icon(&glyph).to_string(),
            _ => {}
        }
        w.set_fo_img(img);
        w.set_fo_logo(logo);
        w.set_fo_glyph(ss(g));
        w.set_fo_bank_name(ss(bank.as_deref().and_then(|b| self.tpl.bank(b)).map(|b| b.name.clone()).unwrap_or_default()));
    }

    pub(crate) fn fo_mode_set(&mut self, i: i32) {
        let Some(fo) = self.fo.as_mut() else { return };
        fo.mode = i;
        let (need_bank, need_img) = (i == 1 && fo.bank.is_none(), i == 2 && fo.png.is_none());
        self.fo_preview();
        if need_bank { self.fo_choose_bank(); }
        if need_img { self.fo_choose_image(); }
    }

    pub(crate) fn fo_choose_bank(&mut self) {
        let mut banks: Vec<&templates::BankProfile> = self.tpl.banks.iter().filter(|b| self.bank_logo_src(&b.id).is_some()).collect();
        banks.sort_by_key(|b| b.name.to_lowercase());
        let cur = self.fo.as_ref().and_then(|f| f.bank.clone());
        let ids: Vec<Option<String>> = banks.iter().map(|b| Some(b.id.clone())).collect();
        let names: Vec<String> = banks.iter().map(|b| b.name.clone()).collect();
        let sel = ids.iter().position(|i| *i == cur).map(|p| p as i32).unwrap_or(-1);
        let w = self.w();
        w.set_pick_title(ss(self.t("folderChooseBank").trim_end_matches(" …").to_string()));
        w.set_pick_items(smodel(names));
        w.set_pick_selected(sel);
        w.set_pick_open(true);
        self.list = Some(ListAct::FolderBank(ids));
    }

    pub(crate) fn fo_bank_chosen(&mut self, ids: Vec<Option<String>>, i: usize) {
        let Some(Some(b)) = ids.get(i).cloned() else { return };
        let name = self.tpl.bank(&b).map(|x| x.name.clone());
        if let Some(fo) = self.fo.as_mut() { fo.bank = Some(b); fo.mode = 1; }
        // Name vorschlagen, wenn noch leer
        if let Some(n) = name { if self.w().get_fo_name().trim().is_empty() { self.w().set_fo_name(ss(n)); } }
        self.fo_preview();
    }

    pub(crate) fn fo_choose_image(&mut self) {
        let Some(p) = rfd::FileDialog::new().set_title(self.t("chooseImage")).add_filter("Bilder", &["png", "jpg", "jpeg", "webp", "gif", "svg"]).pick_file() else { return };
        let Ok(bytes) = std::fs::read(&p) else { return };
        match card::image_png(&bytes, 128) {
            Some(png) => { if let Some(fo) = self.fo.as_mut() { fo.png = Some(png); fo.mode = 2; } self.w().set_fo_error(ss("")); }
            None => self.w().set_fo_error(ss(self.t("imageUnreadable"))),
        }
        self.fo_preview();
    }

    pub(crate) fn fo_glyph_set(&mut self, i: i32) {
        let Some(g) = FOLDER_GLYPHS.get(i.max(0) as usize) else { return };
        if let Some(fo) = self.fo.as_mut() { fo.glyph = g.to_string(); fo.mode = 3; }
        self.fo_preview();
    }

    pub(crate) fn fo_save(&mut self) {
        let w = self.w();
        let name = w.get_fo_name().trim().to_string();
        if name.is_empty() { w.set_fo_error(ss(self.t("fieldRequired"))); return; }
        let Some(fo) = self.fo.take() else { return };
        let parent = fo.parents.get(w.get_fo_parent().max(0) as usize).cloned().unwrap_or_default();
        let (icon, png) = match fo.mode {
            1 => match fo.bank.as_ref() {
                Some(b) => (format!("bank:{b}"), self.bank_logo_src(b).and_then(|s| card::logo_png(&s, 128))),
                None => (String::new(), None),
            },
            2 => match fo.png.clone() { Some(p) => ("img".to_string(), Some(p)), None => (String::new(), None) },
            3 => (format!("sym:{}", fo.glyph), None),
            _ => (String::new(), None),
        };
        let vi = fo.vi;
        let r = match &fo.uuid {
            None => self.vaults[vi].v.create_folder(&name, &parent, &icon, png).map(|_| ()),
            Some(u) => self.vaults[vi].v.update_folder(u, &name, &parent, &icon, png),
        };
        let ok = r.is_ok();
        w.set_fo_open(false);
        if !parent.is_empty() { self.st.folders_closed.retain(|u| *u != parent); self.st.save(); }
        self.after_change(vi, r);
        if ok { self.snack(if fo.uuid.is_none() { self.tf("folderCreated", &[("name", &name)]) } else { self.t("folderSaved") }, None); }
    }

    pub(crate) fn fo_delete(&mut self) {
        let Some(fo) = self.fo.as_ref() else { return };
        let Some(u) = fo.uuid.clone() else { return };
        let vi = fo.vi;
        let name = self.w().get_fo_name().to_string();
        self.ask(self.t("folderDelete"), self.tf("folderDeleteConfirm", &[("name", &name)]), self.t("folderDelete"), true, ConfirmAct::DeleteFolder(vi, u, name));
    }

    pub(crate) fn fo_delete_confirmed(&mut self, vi: usize, uuid: String, name: String) {
        self.fo = None;
        self.w().set_fo_open(false);
        let r = self.vaults[vi].v.delete_folder(&uuid);
        let ok = r.is_ok();
        self.after_change(vi, r);
        if ok { self.snack(self.tf("folderDeleted", &[("name", &name)]), None); }
    }

    // ---- Editor: Ordnerwahl ------------------------------------------------------------------

    pub(crate) fn ed_folders_init(&mut self) {
        let Some(ed) = self.ed.as_ref() else { return };
        let (vi, cur) = (ed.vi, ed.work.folder.clone());
        let mut ids = vec![String::new()];
        let mut names = vec![self.t("noFolder")];
        for (u, p) in self.folder_paths(vi) { ids.push(u); names.push(p); }
        let w = self.w();
        w.set_ed_folders(smodel(names));
        w.set_ed_folder_index(ids.iter().position(|u| *u == cur).unwrap_or(0) as i32);
        self.ed_folder_ids = ids;
    }

    pub(crate) fn ed_folder_changed(&mut self, i: i32) {
        let Some(id) = self.ed_folder_ids.get(i.max(0) as usize).cloned() else { return };
        if let Some(ed) = self.ed.as_mut() { if ed.work.folder != id { ed.work.folder = id; ed.dirty = true; } }
    }

    // ---- Leiste ------------------------------------------------------------------------------

    pub(crate) fn nav_collapse(&mut self, on: bool) {
        self.st.nav_collapsed = on;
        self.st.save();
        // Breite der Liste/Detailspalte hängt an der Leiste
        self.update_selection();
    }
}
