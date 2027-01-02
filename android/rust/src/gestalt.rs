//! Gestaltung der Karte auf Handy und Tablet: eigenes Kartenbild, Design-Editor, Block „Gestaltung“ der Allzweckkarte.
//! Regeln des Design-Editors stehen in src/entwurf.rs (gemeinsam mit dem PC), die Seite in ui/gestalt.slint.

use crate::edit::{ed_design, ed_rebuild, ed_set_design, ed_type};
use crate::entwurf::{self, De, GEN_COLORS, SWATCHES};
use crate::{logos_for, sonder, ss, tr, trf, types, with_st, AppWindow, DesignUi, Gestalt, St};
use slint::{Color, ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};
use std::cell::{Cell, RefCell};

/// Zweck der Bildauswahl (`edit::bild_waehlen`)
pub const BILD: &str = "KARTENBILD";
pub const LOGO: &str = "KARTENLOGO";
/// Längere Seite eigener Bilder: reicht für die große Ansicht, hält den Tresor klein.
const LAENGSTENS: u32 = 1600;

thread_local! {
    static DE: RefCell<Option<De>> = const { RefCell::new(None) };
    static ZIEL: RefCell<String> = const { RefCell::new(String::new()) };
    /// Vorschau wird gerade gezeichnet bzw. ist inzwischen überholt (Schieberegler)
    static ZEICHNET: Cell<bool> = const { Cell::new(false) };
    static NOCHMAL: Cell<bool> = const { Cell::new(false) };
}

fn farbe(c: u32) -> Color { Color::from_argb_encoded(c) }
fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> { ModelRc::new(VecModel::from(v)) }
fn texte(k: &[&str]) -> ModelRc<SharedString> { model(k.iter().map(|k| ss(tr(k))).collect()) }

/// Beim Sperren: offenen Entwurf verwerfen.
pub fn vergessen(w: &AppWindow) {
    DE.with(|d| *d.borrow_mut() = None);
    let g = w.global::<Gestalt>();
    g.set_farbe_offen(false);
    g.set_vorschau(Image::default());
}

/// Nicht übernommene Änderungen im Design-Editor, so wie „Übernehmen“ sie eintrüge; `None` = geschlossen oder unverändert.
pub fn entwurf(s: &St) -> Option<crate::design::CardDesign> {
    s.ed.as_ref()?;
    DE.with(|d| {
        let d = d.borrow();
        let de = d.as_ref().filter(|de| de.design != ed_design(s))?;
        Some(De { design: de.design.clone(), shape: 0, preview_w: 0.0, face: de.face.clone(), background: None, logos: Default::default(), logo_names: vec![], bank_logo: None }.fertig())
    })
}

// ---- Block im Editor -----------------------------------------------------------------------------

/// Karten mit eigenem Block „Gestaltung“ (Allzweckkarte; Kunden- und Mitgliedskarten nur mit Logo)
pub fn mit_flaeche(typ: &str) -> bool { typ == "general_card" || crate::codekarte::ist_codekarte(typ) }

/// Stand des Blocks anzeigen (aus `edit::rebuild`).
pub fn zeigen(s: &St) {
    let Some(ed) = s.ed.as_ref() else { return };
    let (t, d) = (ed_type(s), ed_design(s));
    let w = s.w();
    let g = w.global::<Gestalt>();
    let c = d.base.colors.first().copied().unwrap_or(0) | 0xFF000000;
    g.set_eigenes_bild(d.background_image_ref.as_deref().is_some_and(|r| r.starts_with("attachment:")));
    g.set_allzweck(t.id == "general_card");
    g.set_als_typ(t.id == "general_card" || !ed.custom.is_empty());
    g.set_farbe(GEN_COLORS.iter().position(|x| *x == c).map(|i| i as i32).unwrap_or(-1));
    g.set_verlauf(d.base.colors.len() > 1);
    g.set_spalten(types::general_layout(ed.work.get(types::F_LAYOUT)).1 as i32);
    g.set_hat_logo(d.bank_logo_ref.as_deref().is_some_and(|r| r.starts_with("attachment:")));
}

fn flaeche(act: &str, val: i32) {
    if act == "cols" {
        with_st(|s| {
            let Some(ed) = s.ed.as_mut() else { return };
            let (off, _) = types::general_layout(ed.work.get(types::F_LAYOUT));
            ed.work.set(types::F_LAYOUT, &types::general_layout_json(&off, val.clamp(0, 2) as u8));
            ed.dirty = true;
        });
        ed_rebuild(false);
        return;
    }
    let Some(mut d) = with_st(|s| s.ed.as_ref().map(|_| ed_design(s))).flatten() else { return };
    if act == "logo-clear" { anhang_weg(d.bank_logo_ref.take()); } else { entwurf::flaeche(&mut d, act, val); }
    ed_set_design(d);
    if act == "logo-clear" { ed_rebuild(true); }
}

/// Allzweckkarte: Haken „Auf Karte“ je Feld.
fn auf_karte(i: usize, an: bool) {
    with_st(|s| {
        let Some(key) = s.w().get_ed_fields().row_data(i).map(|f| f.key.to_string()) else { return };
        let Some(ed) = s.ed.as_mut() else { return };
        let (mut off, cols) = types::general_layout(ed.work.get(types::F_LAYOUT));
        off.retain(|k| *k != key);
        if !an { off.push(key); }
        ed.work.set(types::F_LAYOUT, &types::general_layout_json(&off, cols));
        ed.dirty = true;
    });
    ed_rebuild(false);
}

/// Bild aufrecht drehen und verkleinern; Durchsichtiges bleibt PNG, sonst JPEG.
fn verkleinert(bytes: &[u8]) -> Option<(&'static str, Vec<u8>)> {
    use image::ImageDecoder;
    let mut dec = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?.into_decoder().ok()?;
    let lage = dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut b = image::DynamicImage::from_decoder(dec).ok()?;
    b.apply_orientation(lage);
    if b.width().max(b.height()) > LAENGSTENS { b = b.resize(LAENGSTENS, LAENGSTENS, image::imageops::FilterType::Triangle); }
    let durchsichtig = b.color().has_alpha() && b.to_rgba8().pixels().any(|p| p.0[3] < 255);
    let mut out = std::io::Cursor::new(vec![]);
    if durchsichtig { b.write_to(&mut out, image::ImageFormat::Png).ok()?; return Some(("png", out.into_inner())); }
    image::DynamicImage::ImageRgb8(b.to_rgb8()).write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88)).ok()?;
    Some(("jpg", out.into_inner()))
}

/// Gewähltes Bild als Kartenhintergrund bzw. Logo vormerken; Rückgabe = Hinweis.
pub fn bild_gewaehlt(zweck: &str, bytes: &[u8]) -> String {
    let Some((ext, b)) = verkleinert(bytes) else { return tr("imageUnreadable") };
    let stamm = if zweck == LOGO { "logo" } else { "kartenbild" };
    let name = format!("{stamm}.{ext}");
    let Some(mut d) = with_st(|s| s.ed.as_ref().map(|_| ed_design(s))).flatten() else { return String::new() };
    anhang_weg(if zweck == LOGO { d.bank_logo_ref.take() } else { d.background_image_ref.take() });
    let r = Some(format!("attachment:{name}"));
    if zweck == LOGO { d.bank_logo_ref = r; } else { d.background_image_ref = r; }
    with_st(|s| {
        let Some(ed) = s.ed.as_mut() else { return };
        ed.pending.retain(|(n, _)| *n != name);
        ed.removed.retain(|n| *n != name);
        ed.pending.push((name.clone(), b));
    });
    ed_set_design(d);
    if zweck == LOGO { trf("attachAdded", &[("name", &name)]) } else { trf("imageAttached", &[("name", &name)]) }
}

/// Von hier angelegten Anhang mit entfernen, sobald ihn die Karte nicht mehr zeigt; fremde Anhänge bleiben.
fn anhang_weg(verweis: Option<String>) {
    let Some(name) = verweis.as_deref().and_then(|r| r.strip_prefix("attachment:")).filter(|n| n.starts_with("logo.") || n.starts_with("kartenbild.")).map(String::from) else { return };
    with_st(|s| {
        let Some(ed) = s.ed.as_mut() else { return };
        ed.pending.retain(|(n, _)| *n != name);
        if ed.work.attachments.contains(&name) && !ed.removed.contains(&name) { ed.removed.push(name); }
    });
}

fn bild_entfernen() {
    let Some(mut d) = with_st(|s| s.ed.as_ref().map(|_| ed_design(s))).flatten() else { return };
    anhang_weg(d.background_image_ref.take());
    ed_set_design(d);
    ed_rebuild(true);
}

// ---- Design-Editor -------------------------------------------------------------------------------

fn logo_label(s: &St, n: &str) -> String {
    s.tpl.banks.iter().find(|b| entwurf::bank_logo_name(&b.id) == n).map(|b| b.name.clone()).unwrap_or_else(|| n.replace(['-', '_'], " "))
}

fn oeffnen() {
    let ok = with_st(|s| {
        let ed = s.ed.as_ref()?;
        let dir = s.data_dir.join("logos");
        let d = ed_design(s);
        let face = crate::face_of(&ed.work, &ed_type(s), false);
        let logos = logos_for(&dir, &d, face.network.as_deref());
        let background = sonder::background(s.vault.as_ref(), &ed.work, &d, &ed.pending);
        let logo_names = crate::logolager::logo_namen(&dir);
        let bank_logo = ed.bank.as_deref().map(entwurf::bank_logo_name).or_else(|| entwurf::bank_logo_of_design_id(&d.id)).filter(|n| logo_names.contains(n));
        let namen: Vec<SharedString> = std::iter::once(ss(tr("design_logoNone"))).chain(logo_names.iter().map(|n| ss(logo_label(s, n)))).collect();
        DE.with(|x| *x.borrow_mut() = Some(De { design: d, shape: 0, preview_w: 0.0, face, background, logos, logo_names, bank_logo }));
        let w = s.w();
        let g = w.global::<Gestalt>();
        g.set_logos(model(namen));
        g.set_vorlagen(w.get_ed_templates());
        Some(())
    }).flatten().is_some();
    if !ok { return; }
    listen();
    auffrischen();
    with_st(|s| s.w().set_screen(ss("gestalt")));
}

/// Auswahllisten in der eingestellten Sprache
fn listen() {
    let Some(w) = with_st(|s| s.w()) else { return };
    let g = w.global::<Gestalt>();
    g.set_formen(texte(&["design_shape_none", "design_shape_curve", "design_shape_diagonal", "design_shape_wave", "design_shape_band", "design_shape_arc", "design_shape_circle", "design_shape_split"]));
    g.set_muster(texte(&["design_pattern_none", "design_pattern_guilloche", "design_pattern_carbon", "design_pattern_dots", "design_pattern_lines", "design_pattern_waves", "design_pattern_grid", "design_pattern_brushed"]));
    g.set_oberflaechen(texte(&["design_finish_matte", "design_finish_gloss", "design_finish_metallic", "design_finish_holographic", "design_finish_plain"]));
    g.set_schriften(texte(&["design_textStyle_embossed", "design_textStyle_printed"]));
    g.set_chips(texte(&["design_chip_gold", "design_chip_silver", "design_chip_none"]));
    g.set_nummern(texte(&["design_number_front", "design_number_back", "design_number_none"]));
    g.set_formate(texte(&["design_orientation_landscape", "design_orientation_portrait"]));
    g.set_lagen(texte(&["design_logo_topLeft", "design_logo_topRight", "design_logo_bottomLeft", "design_logo_bottomRight", "design_logo_center"]));
}

/// Regler und Vorschau dem Entwurf anpassen.
fn auffrischen() {
    with_st(|s| DE.with(|x| {
        let x = x.borrow();
        let Some(de) = x.as_ref() else { return };
        let d = &de.design;
        let l = d.shapes.get(de.shape);
        let p = d.pattern.as_ref();
        let logo = entwurf::design_logo_name(d);
        s.w().global::<Gestalt>().set_d(DesignUi {
            c1: farbe(d.base.colors[0]), c2: farbe(*d.base.colors.last().unwrap()), gradient: !d.base.is_solid(), angle: d.base.angle as f32,
            shape_index: de.shape as i32, s_kind: l.map_or(0, |l| l.kind.index()), s_color: farbe(l.map_or(0xFF808080, |l| l.fill.colors[0])),
            s_position: l.map_or(0.6, |l| l.position) as f32, s_size: l.map_or(0.5, |l| l.size) as f32,
            s_mirror: l.is_some_and(|l| l.mirror), s_opacity: l.map_or(0.9, |l| l.opacity) as f32,
            p_kind: p.map_or(0, |p| p.kind.index()), p_color: farbe(p.map_or(0xFFFFFFFF, |p| p.color)),
            p_opacity: p.map_or(0.08, |p| p.opacity) as f32, p_scale: p.map_or(1.0, |p| p.scale) as f32,
            finish: d.finish.index(), text_style: d.text_style.index(), text_color: farbe(d.text_color), chip: d.chip.index(), contactless: d.contactless,
            number: d.number_placement.index(), orientation: d.orientation.index(), logo_pos: d.bank_logo_position.index(),
            logo_index: logo.as_ref().and_then(|n| de.logo_names.iter().position(|x| x == n)).map_or(0, |i| i as i32 + 1),
            logo_tint: d.logo_tint.is_some(), logo_color: farbe(d.logo_tint.unwrap_or(0xFFFFFFFF)),
            logo_bank: ss(de.bank_logo.as_ref().filter(|n| logo.as_ref() != Some(*n)).map(|n| logo_label(s, n)).unwrap_or_default()),
        });
    }));
    zeichnen();
}

/// Vorschau im Hintergrund zeichnen; während des Zeichnens gemeldete Änderungen kommen danach einmal gesammelt dran.
fn zeichnen() {
    if ZEICHNET.get() { NOCHMAL.set(true); return; }
    let Some((svg, hoch, px)) = with_st(|s| DE.with(|x| {
        let x = x.borrow();
        let de = x.as_ref()?;
        let svg = crate::card::design_to_svg(&de.design, &de.face, false, s.cfg.style(), &de.logos, de.background.as_deref());
        let w = s.w();
        let k = w.window().scale_factor();
        Some((svg, de.design.orientation == crate::design::Orientation::Portrait, ((w.window().size().width as f32 - 32.0 * k).min(520.0 * k)).max(64.0) as f64))
    })).flatten() else { return };
    ZEICHNET.set(true);
    std::thread::spawn(move || {
        let buf = sonder::Bild { svg, portrait: hoch }.raster(px);
        let _ = slint::invoke_from_event_loop(move || {
            ZEICHNET.set(false);
            let offen = DE.with(|d| d.borrow().is_some());
            if let (true, Some(buf)) = (offen, buf) {
                with_st(|s| { let w = s.w(); let g = w.global::<Gestalt>(); g.set_hochkant(hoch); g.set_vorschau(Image::from_rgba8_premultiplied(buf)); });
            }
            if NOCHMAL.replace(false) && offen { zeichnen(); }
        });
    });
}

fn aendern(f: impl FnOnce(&mut De, &St)) {
    with_st(|s| DE.with(|x| { if let Some(de) = x.borrow_mut().as_mut() { f(de, s); } }));
    auffrischen();
}

fn farbe_waehlen(ziel: &str) {
    let Some(c) = DE.with(|x| x.borrow().as_ref().map(|de| de.farbe(ziel))) else { return };
    ZIEL.with(|z| *z.borrow_mut() = ziel.into());
    with_st(|s| {
        let w = s.w();
        let g = w.global::<Gestalt>();
        g.set_farbe_hex(ss(format!("#{:06X}", c & 0xFFFFFF)));
        g.set_farbe_fehler(ss(""));
        g.set_farbe_offen(true);
    });
}

fn farbe_setzen(c: u32) {
    with_st(|s| s.w().global::<Gestalt>().set_farbe_offen(false));
    let ziel = ZIEL.with(|z| z.borrow().clone());
    aendern(|de, _| de.farbe_setzen(&ziel, c));
}

fn svg_ausgeben() {
    let Some((name, svg)) = with_st(|s| DE.with(|x| {
        let x = x.borrow();
        let de = x.as_ref()?;
        let name = format!("{}.svg", if de.design.name.is_empty() { tr("group_card") } else { de.design.name.clone() });
        // Ausgegeben wird die Karte mit verdeckten Nummern (wie am PC).
        let face = crate::card::Face { masked: true, ..de.face.clone() };
        Some((name, crate::card::design_to_svg(&de.design, &face, false, s.cfg.style(), &de.logos, de.background.as_deref())))
    })).flatten() else { return };
    crate::anhang::ausgeben(&name, svg.into_bytes());
}

pub fn abbrechen() {
    with_st(|s| { let w = s.w(); vergessen(&w); w.set_screen(ss(if s.ed.is_some() { "editor" } else { "list" })); });
}

fn uebernehmen() {
    let Some(de) = DE.with(|d| d.borrow_mut().take()) else { return };
    let design = de.fertig();
    abbrechen();
    ed_set_design(design);
}

pub fn connect(w: &AppWindow) {
    let g = w.global::<Gestalt>();
    g.set_farben(model(GEN_COLORS.iter().map(|c| farbe(*c)).collect()));
    g.set_palette(model(SWATCHES.iter().map(|c| farbe(*c)).collect()));
    g.on_bild_waehlen(|| crate::edit::bild_waehlen(BILD));
    g.on_logo_waehlen(|| crate::edit::bild_waehlen(LOGO));
    g.on_bild_entfernen(bild_entfernen);
    g.on_flaeche(|a, v| flaeche(&a, v));
    g.on_auf_karte(|i, an| auf_karte(i.max(0) as usize, an));
    g.on_oeffnen(oeffnen);
    g.on_setzen(|k, v| aendern(|de, s| de.set(&k, v, |d, n| logos_for(&s.data_dir.join("logos"), d, n))));
    g.on_form(|i| aendern(|de, _| de.shape = i.clamp(0, 1) as usize));
    g.on_vorlage(|id| aendern(|de, s| if let Some(d) = s.tpl.design_by_id(&id).cloned() {
        de.design = entwurf::mit_banklogo(d, &de.design);
        de.shape = 0;
        de.background = None;
        de.logos = logos_for(&s.data_dir.join("logos"), &de.design, de.face.network.as_deref());
    }));
    g.on_svg(svg_ausgeben);
    g.on_uebernehmen(uebernehmen);
    g.on_abbrechen(abbrechen);
    g.on_farbe_waehlen(|z| farbe_waehlen(&z));
    g.on_palette_gewaehlt(|i| farbe_setzen(SWATCHES[(i.max(0) as usize).min(SWATCHES.len() - 1)]));
    g.on_hex_gewaehlt(|h| match entwurf::parse_hex(&h) {
        Some(c) => farbe_setzen(c),
        None => { with_st(|s| s.w().global::<Gestalt>().set_farbe_fehler(ss(tr("design_hexInvalid")))); }
    });
}
