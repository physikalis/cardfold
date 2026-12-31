//! Eigenes Kartendesign: Zustand und Regeln des Design-Editors, gemeinsam für PC, Android und iOS.
//! Die Oberflächen (ui/app.slint, android/rust/ui/gestalt.slint) zeigen nur an und melden `set`, `farbe_setzen`, `fertig`.

use crate::card::{Face, Logos};
use crate::design::{self, *};

pub const SWATCHES: [u32; 32] = [0xFF0D0D0F, 0xFF1B1B1D, 0xFF2C2C2A, 0xFF444441, 0xFF6B6E73, 0xFF9EA4AC, 0xFFC9CED4, 0xFFF1EFE8, 0xFFFFFFFF, 0xFFB8913F,
    0xFFE2C47F, 0xFFF3DE9A, 0xFF8C6B3E, 0xFFB76E79, 0xFFE8C5B5, 0xFF3A2A10, 0xFF002A8D, 0xFF0B2A6B, 0xFF12408F, 0xFF2F6FEB, 0xFF00A3E0, 0xFF0E4D3A,
    0xFF1E6E55, 0xFF00B140, 0xFF7A0C1E, 0xFFD7261E, 0xFFF07A1A, 0xFFFFC72C, 0xFF5B1F7A, 0xFF8A2F9E, 0xFFC2185B, 0xFF00897B];

/// Farben im Block GESTALTUNG der Allzweckkarte.
pub const GEN_COLORS: [u32; 12] = [0xFF37474F, 0xFF0F5E63, 0xFF1565C0, 0xFF283593, 0xFF6A1B9A, 0xFFAD1457, 0xFFC62828, 0xFFEF6C00, 0xFFFFD200, 0xFF2E7D32, 0xFF795548, 0xFFECEFF1];

pub fn shade(c: u32, f: f64) -> u32 {
    let ch = |s: u32| ((((c >> s) & 0xff) as f64) * f).round().clamp(0.0, 255.0) as u32;
    0xFF000000 | (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

pub fn luminance(c: u32) -> f64 {
    let ch = |s: u32| ((c >> s) & 0xff) as f64 / 255.0;
    0.299 * ch(16) + 0.587 * ch(8) + 0.114 * ch(0)
}

pub fn shift(c: u32) -> u32 {
    let (r, g, b) = ((c >> 16) & 0xFF, (c >> 8) & 0xFF, c & 0xFF);
    let light = (r + g + b) as f64 / 3.0 > 128.0;
    let ch = |v: u32| -> u32 { (if light { v as f64 * 0.8 } else { v as f64 + (255 - v) as f64 * 0.25 }).round().clamp(0.0, 255.0) as u32 };
    (c & 0xFF000000) | (ch(r) << 16) | (ch(g) << 8) | ch(b)
}

pub fn parse_hex(s: &str) -> Option<u32> {
    let h = s.trim().trim_start_matches('#');
    let v = u32::from_str_radix(h, 16).ok()?;
    match h.len() { 6 => Some(0xFF000000 | v), 8 => Some(v), _ => None }
}

/// Banklogo, das zu einem Bank-Design gehört (Kennung `bank.<bank>.<produkt>`), als Logoname.
pub fn bank_logo_of_design_id(id: &str) -> Option<String> {
    let p: Vec<&str> = id.split('.').collect();
    if p.len() >= 3 && p[0] == "bank" { Some(bank_logo_name(p[1])) } else { None }
}

/// Logoname (Dateiname ohne .svg) zu einer Bankkennung.
pub fn bank_logo_name(bank_id: &str) -> String {
    match bank_id { "easybank-de" => "easybank", "amex-de" => "amex", "diners-pe" => "diners", x => x }.to_string()
}

/// Name des Banklogos, das ein Design tatsächlich zeigt (None = keins).
pub fn design_logo_name(d: &CardDesign) -> Option<String> {
    match d.bank_logo_ref.as_deref() {
        Some(r) => r.strip_prefix("asset:logos/").map(|n| n.trim_end_matches(".svg").to_string()),
        None => bank_logo_of_design_id(&d.id),
    }
}

/// Allzweckkarte: Farbe (`act` = "color", `val` = Platz in `GEN_COLORS`) bzw. Verlauf ("gradient", 0/1) setzen.
pub fn flaeche(d: &mut CardDesign, act: &str, val: i32) {
    let c = if act == "color" { GEN_COLORS.get(val as usize).copied().unwrap_or(GEN_COLORS[0]) } else { d.base.colors.first().copied().unwrap_or(GEN_COLORS[0]) };
    let verlauf = if act == "gradient" { val != 0 } else { d.base.colors.len() > 1 };
    d.base = design::Gradient { colors: if verlauf { vec![c, shade(c, 0.72)] } else { vec![c] }, angle: 135.0 };
    d.text_color = if luminance(c) > 0.55 { 0xFF1A1C1C } else { 0xFFFFFFFF };
}

/// Offener Design-Editor.
pub struct De {
    pub design: CardDesign, pub shape: usize, pub preview_w: f32, pub face: Face, pub background: Option<String>, pub logos: Logos,
    /// Verfügbare Logos (Dateinamen ohne .svg), Logo der erkannten Bank
    pub logo_names: Vec<String>, pub bank_logo: Option<String>,
}

impl De {
    fn ebene(&mut self) -> &mut ShapeLayer {
        while self.design.shapes.len() <= self.shape {
            let base = self.design.base.colors[0];
            self.design.shapes.push(ShapeLayer { kind: ShapeKind::None, fill: Gradient::solid(shift(base)), position: 0.6, size: 0.5, mirror: false, opacity: 0.9 });
        }
        &mut self.design.shapes[self.shape]
    }

    /// Einstellung ändern; `logos` sucht nach einem Wechsel des Logos die Dateien neu.
    pub fn set(&mut self, what: &str, v: f32, logos: impl Fn(&CardDesign, Option<&str>) -> Logos) {
        let d = &mut self.design;
        let i = v.round() as i32;
        match what {
            "gradient" => {
                if v > 0.5 { let c = d.base.colors[0]; d.base.colors = vec![c, shift(c)]; if d.base.angle == 0.0 { d.base.angle = 135.0; } }
                else { d.base.colors.truncate(1); }
            }
            "angle" => d.base.angle = v.round() as f64,
            "s-kind" => {
                let k = ShapeKind::from_index(i);
                if k == ShapeKind::None { if self.shape < self.design.shapes.len() { self.design.shapes.remove(self.shape); } }
                else { let base = self.design.base.colors[0]; let l = self.ebene(); if l.kind == ShapeKind::None { l.fill = Gradient::solid(shift(base)); } l.kind = k; }
            }
            "s-position" => self.ebene().position = v as f64,
            "s-size" => self.ebene().size = v as f64,
            "s-opacity" => self.ebene().opacity = v as f64,
            "s-mirror" => self.ebene().mirror = v > 0.5,
            "p-kind" => {
                let k = PatternKind::from_index(i);
                if k == PatternKind::None { d.pattern = None; }
                else { let p = d.pattern.get_or_insert(PatternLayer { kind: k, color: 0xFFFFFFFF, opacity: 0.08, scale: 1.0 }); p.kind = k; }
            }
            "p-opacity" => if let Some(p) = d.pattern.as_mut() { p.opacity = v as f64 },
            "p-scale" => if let Some(p) = d.pattern.as_mut() { p.scale = v as f64 },
            "finish" => d.finish = FinishKind::from_index(i),
            "text-style" => d.text_style = TextStyleKind::from_index(i),
            "chip" => d.chip = ChipKind::from_index(i),
            "contactless" => d.contactless = v > 0.5,
            "number" => d.number_placement = NumberPlacement::from_index(i),
            "orientation" => d.orientation = Orientation::from_index(i),
            "logo-pos" => d.bank_logo_position = LogoPosition::from_index(i),
            "logo" => d.bank_logo_ref = Some(match i { 0 => "none".into(), _ => self.logo_names.get(i as usize - 1).map(|n| format!("asset:logos/{n}.svg")).unwrap_or_else(|| "none".into()) }),
            "logo-bank" => if let Some(n) = &self.bank_logo { d.bank_logo_ref = Some(format!("asset:logos/{n}.svg")); },
            "logo-tint" => d.logo_tint = if v > 0.5 { Some(d.logo_tint.unwrap_or(0xFFFFFFFF)) } else { None },
            _ => {}
        }
        if what.starts_with("logo") && what != "logo-pos" { self.logos = logos(&self.design, self.face.network.as_deref()); }
    }

    /// Farbe eines Farbfelds: Grundfarben "c1"/"c2", Form "s", Muster "p", Logo "l", sonst die Schrift.
    pub fn farbe(&self, target: &str) -> u32 {
        let d = &self.design;
        match target {
            "c1" => d.base.colors[0], "c2" => *d.base.colors.last().unwrap(),
            "s" => d.shapes.get(self.shape).map(|l| l.fill.colors[0]).unwrap_or(0xFF808080),
            "p" => d.pattern.as_ref().map(|p| p.color).unwrap_or(0xFFFFFFFF), "l" => d.logo_tint.unwrap_or(0xFFFFFFFF), _ => d.text_color,
        }
    }

    pub fn farbe_setzen(&mut self, target: &str, c: u32) {
        match target {
            "c1" => self.design.base.colors[0] = c,
            "c2" => { if self.design.base.colors.len() < 2 { self.design.base.colors.push(c) } else { *self.design.base.colors.last_mut().unwrap() = c } }
            "s" => self.ebene().fill = Gradient::solid(c),
            "p" => if let Some(p) = self.design.pattern.as_mut() { p.color = c },
            "l" => self.design.logo_tint = Some(c),
            _ => self.design.text_color = c,
        }
    }

    /// Übernehmen: leere Formen fallen weg, das Design zählt als eigenes.
    pub fn fertig(mut self) -> CardDesign {
        self.design.shapes.retain(|l| l.kind != ShapeKind::None);
        if self.design.id.is_empty() || !self.design.id.starts_with("custom") {
            // Wird aus einem Bank-Design ein eigenes, bleibt das Banklogo fest eingetragen (sonst stünde nur der Bankname als Text da).
            if self.design.bank_logo_ref.is_none() { self.design.bank_logo_ref = bank_logo_of_design_id(&self.design.id).map(|n| format!("asset:logos/{n}.svg")); }
            self.design.id = "custom".into();
        }
        self.design
    }
}

/// Vorlage auf eine Karte legen; beim Wechsel auf ein allgemeines Muster bleibt das Banklogo der bisherigen Karte.
pub fn mit_banklogo(mut d: CardDesign, old: &CardDesign) -> CardDesign {
    if d.bank_logo_ref.is_none() && bank_logo_of_design_id(&d.id).is_none() {
        d.bank_logo_ref = old.bank_logo_ref.clone().or_else(|| bank_logo_of_design_id(&old.id).map(|n| format!("asset:logos/{n}.svg")));
        if d.bank_logo_ref.is_some() { d.bank_logo_position = old.bank_logo_position; d.logo_tint = old.logo_tint; }
    }
    d
}
