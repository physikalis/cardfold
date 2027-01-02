//! Kartengrafik: Geometrie, Stilregeln, Textplanung und SVG – Eins-zu-eins-Port
//! von card_geometry.dart, card_style.dart, card_text_plan.dart und
//! svg_export.dart. Gezeichnet wird die SVG mit resvg (Kredit + Manrope geladen),
//! dadurch sehen Rust- und Flutter-Fassung gleich aus.

#[path = "motive.rs"] pub mod motive;

use crate::design::*;
use std::f64::consts::PI;
use std::fmt::Write as _;

pub const WIDTH_MM: f64 = 85.60;
pub const HEIGHT_MM: f64 = 53.98;
pub const CORNER_MM: f64 = 3.18;
pub const ASPECT: f64 = WIDTH_MM / HEIGHT_MM;

// ---- Zahlen für SVG -----------------------------------------------------------

fn trim_num(v: f64, digits: usize) -> String {
    let mut s = format!("{v:.digits$}");
    if s.contains('.') {
        while s.ends_with('0') { s.pop(); }
        if s.ends_with('.') { s.pop(); }
    }
    if let Some(r) = s.strip_prefix("0.") { s = format!(".{r}"); }
    if let Some(r) = s.strip_prefix("-0.") { s = format!("-.{r}"); }
    if s == "-0" { s = "0".into(); }
    s
}
pub fn n2(v: f64) -> String { trim_num(v, 2) }
pub fn n3(v: f64) -> String { trim_num(v, 3) }

// ---- Geometrie ------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct MmRect { pub left: f64, pub top: f64, pub width: f64, pub height: f64 }
impl MmRect {
    pub const fn new(left: f64, top: f64, width: f64, height: f64) -> Self { MmRect { left, top, width, height } }
    pub fn right(&self) -> f64 { self.left + self.width }
    pub fn bottom(&self) -> f64 { self.top + self.height }
    pub fn cx(&self) -> f64 { self.left + self.width / 2.0 }
    pub fn cy(&self) -> f64 { self.top + self.height / 2.0 }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Align { Left, Center, Right }

pub struct Anchor { pub x: f64, pub baseline: f64, pub align: Align, pub max_width: f64 }

#[derive(Clone, Copy)]
pub struct Layout {
    pub portrait: bool,
    pub width: f64,
    pub height: f64,
    pub chip: MmRect,
    pub cl_cx: f64, pub cl_cy: f64, pub cl_h: f64,
    pub text_left: f64, pub text_right: f64,
    pub number_baseline: f64, pub number_two_lines: bool, pub number_line_gap: f64,
    pub number_emb_size: f64, pub number_print_size: f64, pub number_emb_width: f64, pub number_max_width: f64,
    /// numberWidth ausdrücklich gesetzt: auch gedruckte Nummern genau so breit (nicht nur höchstens).
    pub number_exact: bool,
    pub expiry_baseline: f64, pub expiry_label_x: f64, pub expiry_date_x: f64,
    pub valid_from_label_x: f64, pub valid_from_date_x: f64,
    pub holder_baseline: f64, pub holder_max_width: f64,
    pub network_baseline: f64, pub network_max_width: f64,
    pub network_logo_box: MmRect,
    pub stripe: MmRect, pub signature_panel: MmRect, pub cvv_box: MmRect,
    pub back_text_x: f64, pub back_text_max_width: f64,
    pub back_number_baseline: f64, pub back_holder_baseline: f64, pub back_expiry_baseline: f64,
    pub back_expiry_label_x: f64, pub back_expiry_date_x: f64, pub back_footer_baseline: f64,
    /// Aus „place“: Banklogo-Feld, Motivfeld, Lage von Name und Nummer, ausgeblendete Elemente (HIDE_…).
    pub logo: Option<MmRect>, pub motif: Option<MmRect>,
    pub holder_at: Option<(f64, f64)>, pub number_at: Option<(f64, f64)>, pub label_at: Option<(f64, f64, f64)>,
    pub holder_size: Option<f64>, pub holder_weight: Option<u32>, pub holder_mono: bool, pub holder_mixed: bool,
    pub chip_color: Option<u32>,
    /// Farbe des Kontaktlos-Zeichens (sonst Textfarbe), z. B. bei heller Prägung auf Gold.
    pub cl_color: Option<u32>,
    /// Beschriftung des Ablaufdatums (zwei Zeilen; leer = keine), Standard VALID / THRU.
    pub expiry_label: Option<(&'static str, &'static str)>, pub expiry_size: Option<f64>, pub expiry_mono: bool, pub mono_ls: f64,
    /// Beschriftung von „gültig ab“ (zwei Zeilen; leer = keine), Standard VALID / FROM.
    pub from_label: Option<(&'static str, &'static str)>,
    /// CVV ohne weißes Feld und ohne eigene Beschriftung, in Textfarbe (z. B. Deutsche Bank Card).
    pub cvv_plain: bool,
    pub hide: u16,
}

pub const HIDE_HOLDER: u16 = 1;
pub const HIDE_NUMBER: u16 = 2;
pub const HIDE_EXPIRY: u16 = 4;
pub const HIDE_CONTACTLESS: u16 = 8;
pub const HIDE_NETWORK: u16 = 16;
pub const HIDE_LOGO: u16 = 32;
pub const HIDE_CHIP: u16 = 64;
pub const HIDE_SIGNATURE: u16 = 128;
pub const HIDE_STRIPE: u16 = 256;
pub const HIDE_ISSUER: u16 = 512;
pub const HIDE_CVV: u16 = 1024;
pub const HIDE_PHONE: u16 = 2048;
pub const HIDE_CHEVRON: u16 = 4096;

pub static LANDSCAPE: Layout = Layout {
    portrait: false, width: WIDTH_MM, height: HEIGHT_MM,
    chip: MmRect::new(9.8, 18.0, 11.0, 9.0),
    cl_cx: 9.8 + 11.0 + 4.6, cl_cy: 18.0 + 4.5, cl_h: 7.0,
    text_left: 8.0, text_right: WIDTH_MM - 6.5,
    number_baseline: 33.4, number_two_lines: false, number_line_gap: 0.0,
    number_emb_size: 5.4, number_print_size: 4.1, number_emb_width: 66.0, number_max_width: 66.0, number_exact: false,
    expiry_baseline: 39.8, expiry_label_x: 34.0, expiry_date_x: 38.6,
    valid_from_label_x: 12.0, valid_from_date_x: 16.6,
    holder_baseline: 47.8, holder_max_width: 50.0,
    network_baseline: 48.8, network_max_width: 24.0,
    network_logo_box: MmRect::new(WIDTH_MM - 5.5 - 20.0, HEIGHT_MM - 4.2 - 10.0, 20.0, 10.0),
    stripe: MmRect::new(0.0, 5.54, WIDTH_MM, 10.28),
    signature_panel: MmRect::new(7.5, 19.2, 48.0, 8.4),
    cvv_box: MmRect::new(57.5, 19.2, 15.5, 8.4),
    back_text_x: 8.0, back_text_max_width: 42.0,
    back_number_baseline: 35.2, back_holder_baseline: 42.6, back_expiry_baseline: 42.6,
    back_expiry_label_x: 52.0, back_expiry_date_x: 56.6, back_footer_baseline: 49.8,
    logo: None, motif: None, holder_at: None, number_at: None, label_at: None, holder_size: None, holder_weight: None, holder_mono: false, holder_mixed: false, chip_color: None, cl_color: None, expiry_label: None, expiry_size: None, expiry_mono: false, mono_ls: 0.0, from_label: None, cvv_plain: false, hide: 0,
};

pub static PORTRAIT: Layout = Layout {
    portrait: true, width: HEIGHT_MM, height: WIDTH_MM,
    chip: MmRect::new(HEIGHT_MM - 18.0 - 9.0, 9.8, 9.0, 11.0),
    cl_cx: HEIGHT_MM - 18.0 + 5.6, cl_cy: 9.8 + 5.5, cl_h: 6.4,
    text_left: 6.5, text_right: HEIGHT_MM - 6.0,
    number_baseline: 52.0, number_two_lines: true, number_line_gap: 6.4,
    number_emb_size: 5.0, number_print_size: 4.0, number_emb_width: 30.0, number_max_width: 40.0, number_exact: false,
    expiry_baseline: 67.0, expiry_label_x: 27.0, expiry_date_x: 31.6,
    valid_from_label_x: 6.5, valid_from_date_x: 11.1,
    holder_baseline: 74.0, holder_max_width: 40.0,
    network_baseline: 80.4, network_max_width: 22.0,
    network_logo_box: MmRect::new(HEIGHT_MM - 5.0 - 18.0, WIDTH_MM - 4.2 - 9.0, 18.0, 9.0),
    stripe: MmRect::new(5.54, 0.0, 10.28, WIDTH_MM),
    signature_panel: MmRect::new(19.5, 8.0, 28.5, 7.6),
    cvv_box: MmRect::new(19.5, 20.5, 15.0, 7.6),
    back_text_x: 19.5, back_text_max_width: 29.0,
    back_number_baseline: 39.0, back_holder_baseline: 53.5, back_expiry_baseline: 61.0,
    back_expiry_label_x: 19.5, back_expiry_date_x: 24.1, back_footer_baseline: 80.0,
    logo: None, motif: None, holder_at: None, number_at: None, label_at: None, holder_size: None, holder_weight: None, holder_mono: false, holder_mixed: false, chip_color: None, cl_color: None, expiry_label: None, expiry_size: None, expiry_mono: false, mono_ls: 0.0, from_label: None, cvv_plain: false, hide: 0,
};

impl Layout {
    pub fn of(d: &CardDesign) -> Layout {
        Layout::side(d, false)
    }
    /// Geometrie einer Seite (die Rückseite kann ein anderes Format haben).
    pub fn side(d: &CardDesign, back: bool) -> Layout {
        let mut l = if d.side_orientation(back) == Orientation::Portrait { PORTRAIT } else { LANDSCAPE };
        if let Some(p) = d.place.as_ref().and_then(|p| p.get(if back { "back" } else { "front" })) { l.apply_place(p); }
        l
    }

    /// Freie Platzierung (mm, Ursprung oben links der jeweiligen Seite). Vorderseite: chip [x,y(,w,h)],
    /// contactless [Mitte x, Mitte y, Höhe], logo/network/motif [x,y,w,h], holder/number [x, Grundlinie],
    /// expiry [Grundlinie, x Beschriftung, x Datum], label [x rechts, Grundlinie, Größe] (Zusatz wie „Debit“).
    /// Rückseite: stripe/signature/cvv [x,y,w,h], text [x], number/holder [x, Grundlinie], expiry wie vorn, footer [Grundlinie].
    /// chipColor "#RRGGBB" (Chip in eigener Farbe). texts[] zusätzlich: rotate (Grad), box (Farbe der Pille), boxPad, boxRadius, font "mono".
    /// iban [x, Grundlinie, Größe] (ibanMono: true für Schreibmaschinenschrift, expiryMono: Datum ebenso, monoSpacing: Sperrung dieser Monotexte in em), holderFont "mono", holderCase "mixed" (Schreibung wie eingegeben).
    /// numberSize, numberWidth, holderSize: Schriftgröße bzw. Breite in mm; holderWeight: Schriftgewicht des Namens (400–800).
    /// texts: zusätzliche Schriftzüge [{"t": "Benefit", "x", "y" (Grundlinie), "size", "weight", "color", "align": left|center|right, "ls", "opacity"}].
    /// expiryLabel: valid (VALID THRU) | gueltig (GÜLTIG BIS) | gueltig1 (eine Zeile „Gültig bis“) | vence | vencefin | valido | valida | expires | none.
    /// fromLabel (Beschriftung von „gültig ab“, gleiche Werte und afiliado), from [x Beschriftung, x Datum] auf der Grundlinie des Ablaufdatums.
    /// numberLines 1|2, numberGap (Zeilenabstand). hide: Liste aus holder, number, expiry, contactless, network, logo, chip, signature, stripe, issuer, cvv, phone, chevron.
    /// contactlessColor: Farbe des Kontaktlos-Zeichens. expirySize: Schriftgröße des Ablaufdatums in mm. chevron [x, y, Breite]: Lage des Tastwinkels (Hochformat mit Kerbe).
    /// notchAt ["top"|"bottom"|"left"|"right", Position in mm]: Randkerbe an beliebiger Kante (ohne Angabe hinten: die vordere gespiegelt).
    pub fn apply_place(&mut self, p: &serde_json::Value) {
        let v = |k: &str| -> Vec<f64> { p.get(k).and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default() };
        let rect = |a: &[f64]| (a.len() >= 4).then(|| MmRect::new(a[0], a[1], a[2], a[3]));
        let c = v("chip");
        if c.len() >= 2 { self.chip = MmRect::new(c[0], c[1], *c.get(2).unwrap_or(&self.chip.width), *c.get(3).unwrap_or(&self.chip.height)); }
        let c = v("contactless");
        if c.len() >= 2 { self.cl_cx = c[0]; self.cl_cy = c[1]; if let Some(h) = c.get(2) { self.cl_h = *h; } }
        if let Some(r) = rect(&v("logo")) { self.logo = Some(r); }
        if let Some(r) = rect(&v("network")) { self.network_logo_box = r; }
        if let Some(r) = rect(&v("motif")) { self.motif = Some(r); }
        let a = v("holder"); if a.len() >= 2 { self.holder_at = Some((a[0], a[1])); }
        let a = v("number"); if a.len() >= 2 { self.number_at = Some((a[0], a[1])); }
        let a = v("label"); if a.len() >= 2 { self.label_at = Some((a[0], a[1], *a.get(2).unwrap_or(&2.4))); }
        let a = v("expiry");
        if a.len() >= 3 { self.expiry_baseline = a[0]; self.expiry_label_x = a[1]; self.expiry_date_x = a[2];
                          self.back_expiry_baseline = a[0]; self.back_expiry_label_x = a[1]; self.back_expiry_date_x = a[2]; }
        if let Some(r) = rect(&v("stripe")) { self.stripe = r; }
        if let Some(r) = rect(&v("signature")) { self.signature_panel = r; }
        if let Some(r) = rect(&v("cvv")) { self.cvv_box = r; }
        let a = v("text"); if let Some(x) = a.first() { self.back_text_x = *x; self.back_expiry_label_x = *x; self.back_expiry_date_x = *x + 4.6; }
        let a = v("footer"); if let Some(y) = a.first() { self.back_footer_baseline = *y; }
        if let Some(n) = p.get("numberSize").and_then(|n| n.as_f64()) { self.number_print_size = n; self.number_emb_size = n; self.number_max_width = 80.0; }
        if let Some(n) = p.get("numberWidth").and_then(|n| n.as_f64()) { self.number_emb_width = n; self.number_max_width = n; self.number_exact = true; }
        if let Some(n) = p.get("holderSize").and_then(|n| n.as_f64()) { self.holder_size = Some(n); }
        if let Some(n) = p.get("numberLines").and_then(|n| n.as_f64()) { self.number_two_lines = n >= 2.0; if n >= 2.0 && self.number_line_gap == 0.0 { self.number_line_gap = 6.4; } }
        if let Some(n) = p.get("numberGap").and_then(|n| n.as_f64()) { self.number_line_gap = n; }
        if let Some(n) = p.get("expirySize").and_then(|n| n.as_f64()) { self.expiry_size = Some(n); }
        if p.get("expiryMono").and_then(|v| v.as_bool()) == Some(true) { self.expiry_mono = true; }
        if let Some(n) = p.get("monoSpacing").and_then(|n| n.as_f64()) { self.mono_ls = n; }
        let label = |k: &str| match k { "gueltig" => ("GÜLTIG", "BIS"), "gueltig1" => ("", "Gültig bis"), "vence" => ("", "VENCE"), "good" => ("GOOD", "THRU"), "valido" => ("VÁLIDO", "HASTA"), "valida" => ("VÁLIDA", "HASTA"),
                "expires" => ("", "EXPIRES"), "vencefin" => ("VENCE", "FIN DE:"), "afiliado" => ("AFILIADO", "DESDE:"), "none" => ("", ""), _ => ("VALID", "THRU") };
        if let Some(k) = p.get("expiryLabel").and_then(|v| v.as_str()) { self.expiry_label = Some(label(k)); }
        if let Some(k) = p.get("fromLabel").and_then(|v| v.as_str()) { self.from_label = Some(label(k)); }
        let a = v("from"); if a.len() >= 2 { self.valid_from_label_x = a[0]; self.valid_from_date_x = a[1]; }
        if p.get("cvvStyle").and_then(|v| v.as_str()) == Some("plain") { self.cvv_plain = true; }
        if let Some(c) = p.get("chipColor").and_then(parse_color) { self.chip_color = Some(c); }
        if let Some(c) = p.get("contactlessColor").and_then(parse_color) { self.cl_color = Some(c); }
        if p.get("holderFont").and_then(|v| v.as_str()) == Some("mono") { self.holder_mono = true; }
        if p.get("holderCase").and_then(|v| v.as_str()) == Some("mixed") { self.holder_mixed = true; }
        if (self.holder_mono || self.holder_mixed) && self.holder_size.is_none() { self.holder_size = Some(if self.portrait { 2.8 } else { 3.1 }); }
        if let Some(n) = p.get("holderWeight").and_then(|n| n.as_f64()) { self.holder_weight = Some(n as u32); if self.holder_size.is_none() { self.holder_size = Some(if self.portrait { 2.8 } else { 3.1 }); } }
        if let Some(h) = p.get("hide").and_then(|h| h.as_array()) {
            for k in h.iter().filter_map(|k| k.as_str()) {
                self.hide |= match k { "holder" => HIDE_HOLDER, "number" => HIDE_NUMBER, "expiry" => HIDE_EXPIRY, "contactless" => HIDE_CONTACTLESS,
                    "network" => HIDE_NETWORK, "logo" => HIDE_LOGO, "chip" => HIDE_CHIP, "signature" => HIDE_SIGNATURE, "stripe" => HIDE_STRIPE,
                    "issuer" => HIDE_ISSUER, "cvv" => HIDE_CVV, "phone" => HIDE_PHONE, "chevron" => HIDE_CHEVRON, _ => 0 };
            }
        }
    }
    pub fn hides(&self, h: u16) -> bool { self.hide & h != 0 }
    fn holder_baseline_for(&self, pos: LogoPosition) -> f64 {
        if !self.portrait && pos == LogoPosition::BottomLeft { 44.8 } else { self.holder_baseline }
    }
    pub fn shows_holder_on_front(&self, p: NumberPlacement) -> bool { p == NumberPlacement::Front || !self.portrait }

    pub fn issuer_anchor(&self, pos: LogoPosition, data_front: bool) -> Anchor {
        let a = |x, baseline, align, max_width| Anchor { x, baseline, align, max_width };
        let p = self.portrait;
        match pos {
            LogoPosition::TopLeft => if p { a(6.5, 8.2, Align::Left, self.width - 13.0) } else { a(7.6, 9.6, Align::Left, 38.0) },
            LogoPosition::TopRight => a(self.text_right, if p { 27.6 } else { 9.6 }, Align::Right, 40.0),
            LogoPosition::BottomLeft => if p { a(self.text_left, 80.4, Align::Left, 24.0) } else { a(self.text_left, 50.8, Align::Left, 40.0) },
            LogoPosition::BottomRight => if p { a(self.text_right, 72.0, Align::Right, 40.0) } else { a(self.text_right, 41.6, Align::Right, 30.0) },
            LogoPosition::Center => if data_front {
                a(self.width / 2.0, if p { 34.0 } else { 9.6 }, Align::Center, self.width - 16.0)
            } else {
                a(self.width / 2.0, self.height / 2.0 + 1.6, Align::Center, self.width - 14.0)
            },
        }
    }

    fn product_anchor(&self, pos: LogoPosition, data_front: bool) -> Anchor {
        let i = self.issuer_anchor(pos, data_front);
        let bottom = matches!(pos, LogoPosition::BottomLeft | LogoPosition::BottomRight);
        if !self.portrait && pos != LogoPosition::TopRight && pos != LogoPosition::Center {
            return Anchor { x: self.text_right, baseline: 9.4, align: Align::Right, max_width: 30.0 };
        }
        if self.portrait && bottom && data_front {
            return Anchor { x: self.text_left, baseline: 8.2, align: Align::Left, max_width: self.width - 13.0 };
        }
        if self.portrait && pos == LogoPosition::TopLeft {
            return Anchor { x: i.x, baseline: i.baseline + 3.4, align: i.align, max_width: 19.0 };
        }
        Anchor { x: i.x, baseline: i.baseline + if bottom { -4.6 } else { 3.6 }, align: i.align, max_width: i.max_width }
    }

    pub fn logo_box(&self, pos: LogoPosition, data_front: bool) -> MmRect {
        let a = self.issuer_anchor(pos, data_front);
        let h = 7.0;
        let w = 34.0f64.min(self.width - 13.0);
        let top = a.baseline - 5.6;
        match a.align {
            Align::Left => MmRect::new(a.x - 1.0, top, w, h),
            Align::Right => MmRect::new(a.x - w + 1.0, top, w, h),
            Align::Center => MmRect::new(a.x - w / 2.0, top, w, h),
        }
    }

    pub fn logo_align(pos: LogoPosition) -> Align {
        match pos {
            LogoPosition::TopLeft | LogoPosition::BottomLeft => Align::Left,
            LogoPosition::TopRight | LogoPosition::BottomRight => Align::Right,
            LogoPosition::Center => Align::Center,
        }
    }
}

// ---- Pfade ----------------------------------------------------------------------

#[derive(Clone, Copy)]
enum Cmd { M(f64, f64), L(f64, f64), C([f64; 6]), Z, Circle(f64, f64, f64), Rect(f64, f64, f64, f64), RRect(f64, f64, f64, f64, f64) }

#[derive(Clone, Default)]
pub struct MmPath { cmds: Vec<Cmd> }

impl MmPath {
    fn m(&mut self, x: f64, y: f64) -> &mut Self { self.cmds.push(Cmd::M(x, y)); self }
    fn l(&mut self, x: f64, y: f64) -> &mut Self { self.cmds.push(Cmd::L(x, y)); self }
    fn c(&mut self, a: [f64; 6]) -> &mut Self { self.cmds.push(Cmd::C(a)); self }
    fn z(&mut self) -> &mut Self { self.cmds.push(Cmd::Z); self }
    fn circle(&mut self, cx: f64, cy: f64, r: f64) -> &mut Self { self.cmds.push(Cmd::Circle(cx, cy, r)); self }
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64) -> &mut Self { self.cmds.push(Cmd::Rect(x, y, w, h)); self }
    fn rrect(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64) -> &mut Self { self.cmds.push(Cmd::RRect(x, y, w, h, r)); self }

    fn map(&self, pt: impl Fn(f64, f64) -> (f64, f64), bx: impl Fn(f64, f64, f64, f64) -> (f64, f64, f64, f64)) -> MmPath {
        let cmds = self.cmds.iter().map(|c| match *c {
            Cmd::M(x, y) => { let (x, y) = pt(x, y); Cmd::M(x, y) }
            Cmd::L(x, y) => { let (x, y) = pt(x, y); Cmd::L(x, y) }
            Cmd::C(a) => {
                let (x1, y1) = pt(a[0], a[1]); let (x2, y2) = pt(a[2], a[3]); let (x, y) = pt(a[4], a[5]);
                Cmd::C([x1, y1, x2, y2, x, y])
            }
            Cmd::Z => Cmd::Z,
            Cmd::Circle(x, y, r) => { let (x, y) = pt(x, y); Cmd::Circle(x, y, r) }
            Cmd::Rect(x, y, w, h) => { let (x, y, w, h) = bx(x, y, w, h); Cmd::Rect(x, y, w, h) }
            Cmd::RRect(x, y, w, h, r) => { let (x, y, w, h) = bx(x, y, w, h); Cmd::RRect(x, y, w, h, r) }
        }).collect();
        MmPath { cmds }
    }
    fn mirrored(&self, width: f64) -> MmPath { self.map(|x, y| (width - x, y), |x, y, w, h| (width - x - w, y, w, h)) }
    fn rotated90(&self, cx: f64, cy: f64) -> MmPath {
        self.map(move |x, y| (cx - (y - cy), cy + (x - cx)), move |x, y, w, h| (cx - (y + h - cy), cy + (x - cx), h, w))
    }

    pub fn to_svg(&self) -> String {
        let mut b = String::new();
        for c in &self.cmds {
            match *c {
                Cmd::M(x, y) => { let _ = write!(b, "M{} {}", n2(x), n2(y)); }
                Cmd::L(x, y) => { let _ = write!(b, "L{} {}", n2(x), n2(y)); }
                Cmd::C(a) => { b.push('C'); b.push_str(&a.iter().map(|v| n2(*v)).collect::<Vec<_>>().join(" ")); }
                Cmd::Z => b.push('Z'),
                Cmd::Circle(cx, cy, r) => {
                    let rs = n2(r);
                    let _ = write!(b, "M{} {}a{rs} {rs} 0 1 0 {} 0a{rs} {rs} 0 1 0 {} 0", n2(cx - r), n2(cy), n2(2.0 * r), n2(-2.0 * r));
                }
                Cmd::Rect(x, y, w, h) => { let _ = write!(b, "M{} {}h{}v{}h{}z", n2(x), n2(y), n2(w), n2(h), n2(-w)); }
                Cmd::RRect(x, y, w, h, r) => {
                    let r = r.min(w.min(h) / 2.0);
                    let rs = n2(r);
                    let _ = write!(b, "M{} {}h{}a{rs} {rs} 0 0 1 {rs} {rs}v{}a{rs} {rs} 0 0 1 -{rs} {rs}h{}a{rs} {rs} 0 0 1 -{rs} -{rs}v{}a{rs} {rs} 0 0 1 {rs} -{rs}z",
                        n2(x + r), n2(y), n2(w - 2.0 * r), n2(h - 2.0 * r), n2(-(w - 2.0 * r)), n2(-(h - 2.0 * r)));
                }
            }
        }
        b
    }
}

// ---- Verläufe -----------------------------------------------------------------

#[derive(Clone, Copy)]
pub struct GLine { x1: f64, y1: f64, x2: f64, y2: f64 }

/// Verlaufslinie wie in CSS: 0° = nach oben, 90° = nach rechts.
fn gradient_line(angle: f64, left: f64, top: f64, width: f64, height: f64) -> GLine {
    let a = angle * PI / 180.0;
    let (dx, dy) = (a.sin(), -a.cos());
    let half = (width * dx.abs() + height * dy.abs()) / 2.0;
    let (cx, cy) = (left + width / 2.0, top + height / 2.0);
    GLine { x1: cx - dx * half, y1: cy - dy * half, x2: cx + dx * half, y2: cy + dy * half }
}

// ---- Formebenen -----------------------------------------------------------------

fn half_sine(p: &mut MmPath, x0: f64, y: f64, len: f64, amp: f64) {
    let k = 4.0 / 3.0;
    p.c([x0 + len * 0.364, y + amp * k, x0 + len * 0.636, y + amp * k, x0 + len, y]);
}

fn sine_line(p: &mut MmPath, x0: f64, y: f64, length: f64, period: f64, amp: f64) {
    p.m(x0, y);
    let mut x = x0;
    let mut sign = 1.0;
    while x < x0 + length - 1e-6 {
        half_sine(p, x, y, period / 2.0, amp * sign);
        x += period / 2.0;
        sign = -sign;
    }
}

pub fn shape_path(layer: &ShapeLayer, w: f64, h: f64) -> MmPath {
    let p = layer.position.clamp(-0.5, 1.5);
    let s = layer.size.clamp(0.0, 3.0);
    let mut path = MmPath::default();
    match layer.kind {
        ShapeKind::None => {}
        ShapeKind::Curve => {
            let (yc, hub) = (h * p, h * s);
            let (yl, yr) = (yc + hub / 2.0, yc - hub / 2.0);
            path.m(-1.0, yl).c([w * 0.38, yl, w * 0.58, yr, w + 1.0, yr]).l(w + 1.0, h + 1.0).l(-1.0, h + 1.0).z();
            if layer.mirror { return path.mirrored(w); }
        }
        ShapeKind::Wave => {
            let yc = h * p;
            let a = h * s * if layer.mirror { -1.0 } else { 1.0 };
            path.m(-1.0, yc);
            half_sine(&mut path, -1.0, yc, (w + 2.0) / 2.0, -a);
            half_sine(&mut path, w / 2.0, yc, (w + 2.0) / 2.0, a);
            path.l(w + 1.0, h + 1.0).l(-1.0, h + 1.0).z();
        }
        ShapeKind::Split => {
            let (y, hh) = (h * p, h * s);
            if layer.mirror { path.rect(-1.0, y - hh, w + 2.0, hh); } else { path.rect(-1.0, y, w + 2.0, hh); }
        }
        ShapeKind::Diagonal => {
            let (cx, sw) = (w * p, w * s);
            let dx = h * 0.5 * if layer.mirror { -1.0 } else { 1.0 };
            path.m(cx - sw / 2.0 + dx, -1.0).l(cx + sw / 2.0 + dx, -1.0).l(cx + sw / 2.0 - dx, h + 1.0).l(cx - sw / 2.0 - dx, h + 1.0).z();
        }
        ShapeKind::Band => { path.rect(w * p - w * s / 2.0, -1.0, w * s, h + 2.0); }
        ShapeKind::Arc => { path.circle(w * p, if layer.mirror { 0.0 } else { h }, h * s); }
        ShapeKind::Circle => { path.circle(w * p, h / 2.0, h * s / 2.0); }
    }
    path
}

// ---- Muster ---------------------------------------------------------------------

struct Prim { path: MmPath, stroke: bool, width: f64, alpha: f64 }
fn stroke(path: MmPath, width: f64, alpha: f64) -> Prim { Prim { path, stroke: true, width, alpha } }
fn fill(path: MmPath, alpha: f64) -> Prim { Prim { path, stroke: false, width: 0.08, alpha } }
struct Tile { w: f64, h: f64, prims: Vec<Prim> }

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = (self.0.wrapping_mul(1103515245).wrapping_add(12345)) & 0x7fffffff;
        self.0 as f64 / 0x7fffffff as f64
    }
}

fn pattern_tile(kind: PatternKind, scale: f64) -> Tile {
    let u = scale.clamp(0.3, 4.0);
    match kind {
        PatternKind::None => Tile { w: 10.0, h: 10.0, prims: vec![] },
        PatternKind::Guilloche => {
            let (tw, th, amp) = (12.0 * u, 1.0 * u, 1.5 * u);
            let (mut a, mut b) = (MmPath::default(), MmPath::default());
            for k in -3..=3 {
                let y = k as f64 * th + th / 2.0;
                sine_line(&mut a, 0.0, y, tw, tw, amp);
                sine_line(&mut b, 0.0, y, tw, tw, -amp);
            }
            Tile { w: tw, h: th, prims: vec![stroke(a, 0.07 * u.sqrt(), 1.0), stroke(b, 0.07 * u.sqrt(), 0.75)] }
        }
        PatternKind::Carbon => {
            let c = 0.6 * u;
            let (mut hi, mut lo) = (MmPath::default(), MmPath::default());
            for r in 0..4 {
                for col in 0..4 {
                    let (x, y, g) = (col as f64 * c, r as f64 * c, c * 0.08);
                    let t = (c - 3.0 * g) / 2.0;
                    if (r + col) % 2 == 0 {
                        hi.rect(x + g, y + g, c - 2.0 * g, t);
                        lo.rect(x + g, y + 2.0 * g + t, c - 2.0 * g, t);
                    } else {
                        lo.rect(x + g, y + g, t, c - 2.0 * g);
                        hi.rect(x + 2.0 * g + t, y + g, t, c - 2.0 * g);
                    }
                }
            }
            Tile { w: 4.0 * c, h: 4.0 * c, prims: vec![fill(hi, 1.0), fill(lo, 0.45)] }
        }
        PatternKind::Dots => {
            let (t, r) = (2.0 * u, 0.2 * u);
            let mut p = MmPath::default();
            p.circle(t * 0.25, t * 0.25, r).circle(t * 0.75, t * 0.75, r);
            Tile { w: t, h: t, prims: vec![fill(p, 1.0)] }
        }
        PatternKind::Lines => {
            let t = 1.4 * u;
            let mut p = MmPath::default();
            p.m(-t, t).l(t, -t).m(0.0, 2.0 * t).l(2.0 * t, 0.0).m(t, 2.0 * t).l(3.0 * t, 0.0);
            Tile { w: t, h: t, prims: vec![stroke(p, 0.09 * u, 1.0)] }
        }
        PatternKind::Waves => {
            let (tw, th, amp) = (8.0 * u, 2.2 * u, 0.5 * u);
            let mut p = MmPath::default();
            for k in -1..=1 { sine_line(&mut p, 0.0, k as f64 * th + th / 2.0, tw, tw, amp); }
            Tile { w: tw, h: th, prims: vec![stroke(p, 0.12 * u, 1.0)] }
        }
        PatternKind::Grid => {
            let t = 3.0 * u;
            let mut p = MmPath::default();
            p.m(t / 2.0, 0.0).l(t / 2.0, t).m(0.0, t / 2.0).l(t, t / 2.0);
            Tile { w: t, h: t, prims: vec![stroke(p, 0.08 * u, 1.0)] }
        }
        PatternKind::Brushed => brushed_tile(u),
    }
}

fn brushed_tile(u: f64) -> Tile {
    let th = 3.0 * u;
    let mut rnd = Lcg(7);
    let mut groups = [MmPath::default(), MmPath::default(), MmPath::default()];
    for _ in 0..26 {
        let y = rnd.next() * th;
        let g = ((rnd.next() * 3.0).floor() as usize).min(2);
        let x0 = rnd.next() * 20.0 - 10.0;
        groups[g].m(x0, y).l(WIDTH_MM + 10.0, y);
    }
    let [a, b, c] = groups;
    Tile { w: WIDTH_MM, h: th, prims: vec![stroke(a, 0.05 * u, 0.35), stroke(b, 0.07 * u, 0.65), stroke(c, 0.1 * u, 1.0)] }
}

// ---- Chip und Kontaktlos ----------------------------------------------------------

const CHIP_RADIUS: f64 = 1.35;
const CONTACTLESS_STROKE: f64 = 0.55;

fn chip_contact_lines(chip: MmRect, rotated: bool) -> MmPath {
    let (w, h) = if rotated { (chip.height, chip.width) } else { (chip.width, chip.height) };
    let (x, y) = (chip.cx() - w / 2.0, chip.cy() - h / 2.0);
    let (cl, cr) = (x + w * 0.33, x + w * 0.67);
    let mut p = MmPath::default();
    p.m(x, y + h / 3.0).l(cl, y + h / 3.0)
        .m(x, y + 2.0 * h / 3.0).l(cl, y + 2.0 * h / 3.0)
        .m(cr, y + h / 3.0).l(x + w, y + h / 3.0)
        .m(cr, y + 2.0 * h / 3.0).l(x + w, y + 2.0 * h / 3.0)
        .rrect(cl, y + h * 0.2, cr - cl, h * 0.6, 0.9)
        .m(x + w / 2.0, y).l(x + w / 2.0, y + h * 0.2)
        .m(x + w / 2.0, y + h * 0.8).l(x + w / 2.0, y + h);
    if rotated { p.rotated90(chip.cx(), chip.cy()) } else { p }
}

fn contactless_arcs(cx: f64, cy: f64, height: f64) -> MmPath {
    let mut p = MmPath::default();
    let half = 38.0 * PI / 180.0;
    let ox = cx - height * 0.42;
    for i in 0..4 {
        let r = height * (0.22 + i as f64 * 0.17);
        let (a0, a1) = (-half, half);
        let k = 4.0 / 3.0 * ((a1 - a0) / 4.0).tan();
        let (x0, y0) = (ox + r * a0.cos(), cy + r * a0.sin());
        let (x3, y3) = (ox + r * a1.cos(), cy + r * a1.sin());
        let (x1, y1) = (x0 - k * r * a0.sin(), y0 + k * r * a0.cos());
        let (x2, y2) = (x3 + k * r * a1.sin(), y3 - k * r * a1.cos());
        p.m(x0, y0).c([x1, y1, x2, y2, x3, y3]);
    }
    p
}

// ---- Farben -----------------------------------------------------------------------

fn ca(c: u32) -> u32 { (c >> 24) & 0xFF }
fn cr(c: u32) -> u32 { (c >> 16) & 0xFF }
fn cg(c: u32) -> u32 { (c >> 8) & 0xFF }
fn cb(c: u32) -> u32 { c & 0xFF }
pub fn opacity(c: u32) -> f64 { ca(c) as f64 / 255.0 }

pub fn rgb_hex(c: u32) -> String {
    let s = format!("{:06x}", c & 0xFFFFFF);
    let b = s.as_bytes();
    if b[0] == b[1] && b[2] == b[3] && b[4] == b[5] { format!("#{}{}{}", b[0] as char, b[2] as char, b[4] as char) } else { format!("#{s}") }
}

fn mix(a: u32, b: u32, t: f64) -> u32 {
    let ch = |x: u32, y: u32| ((x as f64 + (y as f64 - x as f64) * t).round().clamp(0.0, 255.0)) as u32;
    (ca(a) << 24) | (ch(cr(a), cr(b)) << 16) | (ch(cg(a), cg(b)) << 8) | ch(cb(a), cb(b))
}
fn lighten(c: u32, t: f64) -> u32 { mix(c, 0xFFFFFFFF, t) }
fn darken(c: u32, t: f64) -> u32 { mix(c, 0xFF000000, t) }
pub fn luminance(c: u32) -> f64 { (0.2126 * cr(c) as f64 + 0.7152 * cg(c) as f64 + 0.0722 * cb(c) as f64) / 255.0 }

fn is_goldish(c: u32) -> bool {
    let (r, g, b) = (cr(c) as f64 / 255.0, cg(c) as f64 / 255.0, cb(c) as f64 / 255.0);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    if mx < 0.35 || mx - mn < 0.18 { return false; }
    let d = mx - mn;
    let h = if mx == r { 60.0 * ((g - b) / d).rem_euclid(6.0) } else if mx == g { 60.0 * ((b - r) / d + 2.0) } else { 60.0 * ((r - g) / d + 4.0) };
    (28.0..=62.0).contains(&h) && (d / mx) > 0.25
}

pub fn average_color(g: &Gradient) -> u32 {
    let mut c = g.colors[0];
    for (i, x) in g.colors.iter().enumerate().skip(1) { c = mix(c, *x, 1.0 / (i as f64 + 1.0)); }
    c
}

fn tipping_colors(t: u32) -> [u32; 3] {
    if is_goldish(t) { return [mix(t, 0xFFFFF2C4, 0.6), t, darken(t, 0.30)]; }
    if luminance(t) < 0.35 { return [lighten(t, 0.22), t, darken(t, 0.10)]; }
    [lighten(t, 0.65), t, darken(t, 0.28)]
}

fn finish_overlays(f: FinishKind) -> Vec<(f64, Vec<(f64, u32)>)> {
    match f {
        FinishKind::Plain => vec![],
        FinishKind::Matte => vec![(180.0, vec![(0.0, 0x0DFFFFFF), (1.0, 0x14000000)])],
        FinishKind::Gloss => vec![
            (118.0, vec![(0.0, 0x52FFFFFF), (0.28, 0x1FFFFFFF), (0.40, 0x05FFFFFF), (0.62, 0x00FFFFFF), (1.0, 0x29000000)]),
            (118.0, vec![(0.50, 0x00FFFFFF), (0.56, 0x14FFFFFF), (0.60, 0x00FFFFFF)]),
        ],
        FinishKind::Metallic => vec![(102.0, vec![(0.0, 0x47FFFFFF), (0.16, 0x1F000000), (0.33, 0x4DFFFFFF), (0.50, 0x0F000000),
            (0.64, 0x38FFFFFF), (0.82, 0x24000000), (1.0, 0x2EFFFFFF)])],
        FinishKind::Holographic => vec![
            (115.0, vec![(0.0, 0x29FF2D95), (0.18, 0x29FFC400), (0.36, 0x2955FF6A), (0.54, 0x2900E5FF), (0.72, 0x293D5AFE), (0.88, 0x29D500F9), (1.0, 0x29FF2D95)]),
            (135.0, vec![(0.0, 0x33FFFFFF), (0.45, 0x00FFFFFF), (1.0, 0x1A000000)]),
        ],
    }
}

const METALLIC_BRUSH_OPACITY: f64 = 0.10;
const MATTE_NOISE_OPACITY: f64 = 0.06;
const EDGE_HIGHLIGHT: u32 = 0x26FFFFFF;
const EDGE_WIDTH: f64 = 0.25;
const STRIPE: [u32; 3] = [0xFF34332F, 0xFF151513, 0xFF22211E];
const SIGNATURE_PANEL: u32 = 0xFFF3F0E7;
const SIGNATURE_HATCH: u32 = 0xFFDCD5C3;
const SIGNATURE_HATCH_STEP: f64 = 1.1;

fn chip_colors(k: ChipKind) -> ([u32; 4], u32) {
    if k == ChipKind::Silver { ([0xFFEDEFF2, 0xFFB9BEC5, 0xFFF4F5F7, 0xFF9DA3AB], 0xB3656A72) }
    else { ([0xFFF3DE9A, 0xFFC9A24C, 0xFFF0D88E, 0xFFA8823A], 0xB37A5A1E) }
}
const CHIP_STOPS: [f64; 4] = [0.0, 0.38, 0.62, 1.0];

// ---- Netz-Wortmarken und Nummern ------------------------------------------------------

struct Wordmark { text: &'static str, size: f64, weight: u32, italic: bool, ls_em: f64, sub: Option<&'static str> }

fn wordmark(network: Option<&str>) -> Option<Wordmark> {
    let id: String = network?.trim().to_lowercase().split(|c: char| c.is_whitespace() || c == '-').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("_");
    let w = |text, size, weight, italic, ls_em, sub| Some(Wordmark { text, size, weight, italic, ls_em, sub });
    match id.as_str() {
        "visa" => w("VISA", 5.6, 800, true, 0.04, None),
        "visa_debit" => w("VISA", 5.0, 800, true, 0.04, Some("DEBIT")),
        "vpay" | "v_pay" => w("V PAY", 4.2, 800, false, 0.04, None),
        "mastercard" => w("mastercard", 3.6, 700, false, 0.0, None),
        "debit_mastercard" => w("mastercard", 3.4, 700, false, 0.0, Some("DEBIT")),
        "maestro" => w("maestro", 3.8, 700, false, 0.0, None),
        "girocard" => w("girocard", 3.7, 600, false, 0.0, None),
        "amex" | "american_express" => w("AMERICAN EXPRESS", 2.5, 800, false, 0.04, None),
        "diners" | "diners_club" => w("Diners Club", 3.2, 700, false, 0.0, None),
        "discover" => w("DISCOVER", 3.2, 800, false, 0.04, None),
        "jcb" => w("JCB", 4.6, 800, false, 0.06, None),
        "unionpay" => w("UnionPay", 3.6, 700, false, 0.0, None),
        _ => None,
    }
}

pub const MASK: char = '•';

fn group(digits: &str) -> String {
    let n = digits.len();
    let sizes: Vec<usize> = if n == 15 && (digits.starts_with("34") || digits.starts_with("37")) { vec![4, 6, 5] }
        else if n == 14 { vec![4, 6, 4] } else { vec![4; n.div_ceil(4)] };
    let mut parts = vec![];
    let mut i = 0;
    for s in sizes {
        if i >= n { break; }
        parts.push(&digits[i..(i + s).min(n)]);
        i += s;
    }
    parts.join(" ")
}

/// Gruppiert eine Kartennummer wie auf echten Karten (Amex 4-6-5, Diners 4-6-4).
pub fn format_pan(raw: &str) -> String {
    let t = raw.trim();
    if t.contains(MASK) || t.contains('*') { return t.split_whitespace().collect::<Vec<_>>().join(" "); }
    let digits: String = t.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() { return t.to_string(); }
    group(&digits)
}

/// Verdeckte Nummer: alle Ziffern außer den letzten vier als •.
pub fn mask_pan(raw: &str) -> String {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() < 5 { return format_pan(raw); }
    let masked: Vec<char> = std::iter::repeat_n(MASK, digits.len() - 4).chain(digits[digits.len() - 4..].chars()).collect();
    let mut k = 0;
    group(&digits).chars().map(|c| if c == ' ' { ' ' } else { k += 1; masked[k - 1] }).collect()
}

pub fn mask_cvv(raw: &str) -> String { MASK.to_string().repeat(raw.trim().chars().count().max(3)) }

// ---- Textplanung -------------------------------------------------------------------

/// Daten, die auf die Karte gedruckt werden.
#[derive(Clone, Default, Debug)]
pub struct Face {
    pub issuer: Option<String>,
    pub product: Option<String>,
    pub number: Option<String>,
    pub holder: Option<String>,
    pub expiry: Option<String>,
    pub valid_from: Option<String>,
    pub cvv: Option<String>,
    pub network: Option<String>,
    pub masked: bool,
    pub iban: Option<String>,
    /// Service- oder Sperrnummer der Bank, klein unten auf der Rückseite.
    pub phone: Option<String>,
    /// Kunden- und Mitgliedskarten: Strichcode (Format, Inhalt) als Streifen auf der Rückseite.
    pub barcode: Option<(String, String)>,
    /// Kleingedrucktes der Rückseite: Sperrnummer (Inland, Ausland) und Webseite der Bank.
    pub sperre: Option<String>,
    pub sperre_ausland: Option<String>,
    pub web: Option<String>,
}

/// Sprache des Kleingedruckten: dieselbe wie die der App (siehe `i18n::SPRACHE`); die App setzt sie beim Sprachwechsel.
#[allow(unused_imports)]
pub use crate::i18n::SPRACHE;

fn klein_text(k: usize) -> String {
    crate::i18n::t(["cardSmallBlock", "cardSmallAbroad", "cardSmallService"][k])
}

/// Webadresse ohne „https://“, „www.“ bleibt (wie auf Karten gedruckt).
fn web_kurz(u: &str) -> String {
    let u = u.trim();
    let u = u.strip_prefix("https://").or_else(|| u.strip_prefix("http://")).unwrap_or(u);
    u.trim_end_matches('/').to_string()
}

/// Zeilen des Kleingedruckten auf der Rückseite: Sperren (Inland, Ausland), Service-Telefon und Webseite.
pub fn kleingedruckt(f: &Face) -> Vec<String> {
    let wert = |v: &Option<String>| v.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(String::from);
    let mut out = vec![];
    if let Some(s) = wert(&f.sperre) {
        let mut z = format!("{}: {s}", klein_text(0));
        if let Some(a) = wert(&f.sperre_ausland).filter(|a| *a != s) { z.push_str(&format!(", {}: {a}", klein_text(1))); }
        out.push(z);
    }
    let mut z = vec![];
    if let Some(p) = wert(&f.phone) { z.push(format!("{} {p}", klein_text(2))); }
    if let Some(w) = wert(&f.web) { z.push(web_kurz(&w)); }
    if !z.is_empty() { out.push(z.join(" · ")); }
    out
}

fn has(v: &Option<String>) -> bool { v.as_deref().is_some_and(|s| !s.trim().is_empty()) }

impl Face {
    fn display_number(&self) -> Option<String> {
        let n = self.number.as_deref().filter(|n| !n.trim().is_empty())?;
        Some(if self.masked { mask_pan(n) } else { format_pan(n) })
    }
    fn display_cvv(&self) -> Option<String> {
        let c = self.cvv.as_deref().filter(|c| !c.trim().is_empty())?;
        Some(if self.masked { mask_cvv(c) } else { c.trim().to_string() })
    }
}

struct Run {
    text: String, x: f64, baseline: f64, size: f64, mono: bool, weight: u32, italic: bool,
    ls: f64, align: Align, max_width: Option<f64>, exact_width: Option<f64>, emboss: bool,
    color: Option<u32>, opacity: f64,
    /// Drehung in Grad um den Ankerpunkt; Hintergrundfeld (Farbe, Innenabstand, Rundung), z. B. Pille hinter „Debit“.
    rot: f64, boxc: Option<(u32, f64, f64)>, box_stroke: Option<(u32, f64)>,
    /// Welches Eintragsfeld dieser Text zeigt (für Antippen = Kopieren).
    key: Option<&'static str>,
}

impl Run {
    fn new(text: impl Into<String>, x: f64, baseline: f64, size: f64) -> Run {
        Run { text: text.into(), x, baseline, size, mono: false, weight: 400, italic: false, ls: 0.0, align: Align::Left,
              max_width: None, exact_width: None, emboss: false, color: None, opacity: 1.0, rot: 0.0, boxc: None, box_stroke: None, key: None }
    }
    fn k(mut self, key: &'static str) -> Run { self.key = Some(key); self }
    fn w(mut self, v: u32) -> Run { self.weight = v; self }
    fn ls(mut self, v: f64) -> Run { self.ls = v; self }
    fn al(mut self, v: Align) -> Run { self.align = v; self }
    fn max(mut self, v: f64) -> Run { self.max_width = Some(v); self }
    fn op(mut self, v: f64) -> Run { self.opacity = v; self }
    fn mono(mut self) -> Run { self.mono = true; self }
    fn emb(mut self) -> Run { self.emboss = true; self }
}

struct Planner<'a> { d: &'a CardDesign, f: &'a Face, embossed: bool, l: Layout, runs: Vec<Run> }

impl Planner<'_> {
    /// Der Produktname bleibt weg, wenn an seiner Stelle schon Logo, Kartennetz, Chip oder ein Text des Designs steht
    /// oder das Design den Namen selbst zeigt („Classic“ bei „Visa Classic“).
    fn produkt_verdeckt(&self, a: Anchor) -> bool {
        const GR: f64 = 2.3;
        let kasten = |x: f64, y: f64, w: f64, gr: f64, al: Align| MmRect::new(match al { Align::Left => x, Align::Right => x - w, Align::Center => x - w / 2.0 }, y - gr, w, gr * 1.25);
        let name = self.f.product.as_deref().unwrap_or("").trim().to_lowercase();
        let r = kasten(a.x, a.baseline, (name.chars().count() as f64 * GR * 0.75).min(a.max_width), GR, a.align);
        let trifft = |b: &MmRect| r.left < b.right() && b.left < r.right() && r.top < b.bottom() && b.top < r.bottom();
        let weg = |k: &str| match k { "logo" => HIDE_LOGO, "network" => HIDE_NETWORK, _ => HIDE_CHIP };
        if ["logo", "network", "chip"].iter().any(|k| !self.l.hides(weg(k)) && pl_rect(self.d, false, k).is_some_and(|b| trifft(&b))) { return true; }
        let texte = self.d.place.as_ref().and_then(|p| p.get("front")).and_then(|p| p.get("texts")).and_then(|t| t.as_array());
        texte.into_iter().flatten().any(|t| {
            let zahl = |k: &str, sonst: f64| t.get(k).and_then(|v| v.as_f64()).unwrap_or(sonst);
            let s = t.get("t").and_then(|v| v.as_str()).unwrap_or("").trim().to_lowercase();
            if s.chars().count() >= 3 && name.contains(&s) || !name.is_empty() && s.contains(&name) { return true; }
            let al = match t.get("align").and_then(|v| v.as_str()) { Some("right") => Align::Right, Some("center") => Align::Center, _ => Align::Left };
            let gr = zahl("size", 2.4);
            !s.is_empty() && trifft(&kasten(zahl("x", 0.0), zahl("y", 0.0), s.chars().count() as f64 * gr * 0.55, gr, al))
        })
    }
    /// `motif_ersatz`: Das Banklogo steckte im fehlenden Motiv, der Bankname erscheint als Text.
    fn front(&mut self, with_issuer: bool, motif_ersatz: bool, with_network: bool) {
        let (d, f, l) = (self.d, self.f, self.l);
        let np = d.number_placement;
        let data_front = l.shows_holder_on_front(np);
        let pos = d.bank_logo_position;
        // Ohne Logo steht immer der Bankname da: im Feld „issuer“ (Logo steckt im Motiv), sonst im Logofeld, sonst an der üblichen Stelle.
        let im_motiv = pl_rect(d, false, "issuer").filter(|_| l.hides(HIDE_LOGO));
        let logo_fehlt = with_issuer && !l.hides(HIDE_LOGO) && d.bank_logo_ref.is_some();
        let zeigen = if im_motiv.is_some() { motif_ersatz } else { with_issuer && (!l.hides(HIDE_ISSUER) || logo_fehlt) };
        if zeigen && has(&f.issuer) {
            if let Some(b) = im_motiv.or_else(|| pl_rect(d, false, "logo")) {
                self.issuer_in_box(b);
            } else {
                let a = l.issuer_anchor(pos, data_front);
                self.runs.push(Run::new(f.issuer.clone().unwrap(), a.x, a.baseline, 3.6).w(700).al(a.align).max(a.max_width).op(0.95));
            }
        }
        if has(&f.product) && !self.produkt_verdeckt(l.product_anchor(pos, data_front)) {
            let a = l.product_anchor(pos, data_front);
            self.runs.push(Run::new(f.product.as_ref().unwrap().to_uppercase(), a.x, a.baseline, 2.3).w(600).ls(0.14).al(a.align).max(a.max_width).op(0.85));
        }
        if np == NumberPlacement::Front {
            if !l.hides(HIDE_NUMBER) { let (x, y) = l.number_at.unwrap_or((l.text_left, l.number_baseline)); self.number(x, y); }
            if !l.hides(HIDE_EXPIRY) { self.expiry_blocks(l.expiry_baseline, l.expiry_label_x, l.expiry_date_x, true); }
        }
        if (data_front || l.holder_at.is_some()) && !l.hides(HIDE_HOLDER) {
            let (x, y) = l.holder_at.unwrap_or((l.text_left, l.holder_baseline_for(pos)));
            self.holder(x, y, l.holder_max_width);
        }
        if let (Some((x, y, size)), Some(t)) = (l.label_at, d.network_label.as_deref().filter(|t| !t.trim().is_empty())) {
            let mut r = Run::new(t, x, y, size).w(600).al(Align::Right);
            r.color = d.network_tint;
            self.runs.push(r);
        }
        if with_network && !l.hides(HIDE_NETWORK) {
            if let Some(b) = pl_rect(d, false, "network") { self.wordmark_in_box(b); } else { self.wordmark(l.network_baseline, 1.0, l.network_max_width); }
        }
    }

    /// Bankname anstelle eines fehlenden Logos: im vorgesehenen Logofeld, bei schmalen Feldern (Bildmarken) zur Kartenmitte hin verlängert.
    fn issuer_in_box(&mut self, b: MmRect) {
        let l = self.l;
        let rechts = b.left + b.width / 2.0 > l.width * 0.6;
        let breite = b.width.max(24.0).min(if rechts { b.right() - 3.0 } else { l.width - 3.0 - b.left });
        let size = (b.height * 0.62).clamp(1.8, 3.6);
        let mut r = Run::new(self.f.issuer.clone().unwrap(), if rechts { b.right() } else { b.left }, b.top + b.height / 2.0 + size * 0.36, size)
            .w(700).al(if rechts { Align::Right } else { Align::Left }).max(breite).op(0.95);
        r.color = issuer_color(self.d);
        self.runs.push(r);
    }

    /// Name des Kartennetzes anstelle eines fehlenden Logos: rechtsbündig im vorgesehenen Feld.
    fn wordmark_in_box(&mut self, b: MmRect) {
        let Some(wm) = wordmark(self.f.network.as_deref()) else { return };
        let size = wm.size.min(b.height * 0.7).max(1.6);
        let mut r = Run::new(wm.text, b.right(), b.top + b.height / 2.0 + size * 0.36, size)
            .w(wm.weight).ls(wm.ls_em * size).al(Align::Right).max(b.width).op(0.95);
        r.italic = wm.italic;
        r.color = self.d.network_tint;
        self.runs.push(r);
    }

    fn back(&mut self, with_network: bool) {
        let (d, f, l) = (self.d, self.f, self.l);
        let (sp, cbx) = (l.signature_panel, l.cvv_box);
        if !l.hides(HIDE_SIGNATURE) { self.runs.push(Run::new("AUTHORIZED SIGNATURE", sp.left, sp.bottom() + 1.7, 1.3).w(600).ls(0.12).op(0.75)); }
        if !l.hides(HIDE_CVV) && !l.cvv_plain { self.runs.push(Run::new("CVV", cbx.left, cbx.top - 0.7, 1.5).w(700).op(0.75).k("CVV")); }
        if let Some(cvv) = f.display_cvv().filter(|_| !l.hides(HIDE_CVV) && l.cvv_plain) {
            // ohne Feld: Grundlinie unten im CVV-Rechteck, Höhe des Rechtecks = Schriftgröße
            self.runs.push(Run::new(cvv, cbx.left, cbx.bottom(), cbx.height).w(500).ls(0.1).k("CVV"));
        } else if let Some(cvv) = f.display_cvv().filter(|_| !l.hides(HIDE_CVV)) {
            let mut r = Run::new(cvv, cbx.left + 2.0, cbx.top + cbx.height / 2.0 + 1.2, 3.4).w(600).ls(0.25).max(cbx.width - 3.0).k("CVV");
            r.italic = true;
            r.color = Some(0xFF1A1A1A);
            self.runs.push(r);
        }
        if d.number_placement != NumberPlacement::Front || l.holder_at.is_some() {
            if d.number_placement == NumberPlacement::Back && !l.hides(HIDE_NUMBER) { let (x, y) = l.number_at.unwrap_or((l.back_text_x, l.back_number_baseline)); self.number(x, y); }
            if !l.hides(HIDE_HOLDER) { let (x, y) = l.holder_at.unwrap_or((l.back_text_x, l.back_holder_baseline)); self.holder(x, y, l.back_text_max_width); }
            if !l.hides(HIDE_EXPIRY) && d.number_placement != NumberPlacement::Front { self.expiry_blocks(l.back_expiry_baseline, l.back_expiry_label_x, l.back_expiry_date_x, false); }
        }
        if has(&f.issuer) && !l.hides(HIDE_ISSUER) {
            let mw = if l.portrait { l.back_text_max_width - 12.0 } else { l.back_text_max_width };
            self.runs.push(Run::new(f.issuer.clone().unwrap(), l.back_text_x, l.back_footer_baseline, 2.1).w(600).max(mw).op(0.75));
        }
        if with_network && !l.hides(HIDE_NETWORK) { self.wordmark(l.back_footer_baseline, 0.6, l.network_max_width); }
        // Kleingedrucktes wie auf echten Karten (Sperren, Service, Webseite) im freien Feld unter dem Unterschriftsfeld;
        // ist dieses Feld belegt (Nummer/Name hinten, Strichcode), bleibt es bei der Telefonzeile unten.
        let klein = kleingedruckt(f);
        let frei = d.number_placement == NumberPlacement::Front && l.holder_at.is_none() && f.barcode.is_none();
        if !klein.is_empty() && frei && !l.hides(HIDE_PHONE) {
            let y0 = sp.bottom() + if l.hides(HIDE_SIGNATURE) { 2.4 } else { 4.6 };
            for (i, z) in klein.iter().enumerate() {
                let mut r = Run::new(z.clone(), l.back_text_x, y0 + i as f64 * 2.0, 1.35).w(500).max(l.back_text_max_width).op(0.8);
                if z.contains(f.phone.as_deref().unwrap_or("\u{0}")) { r = r.k("Service Phone"); }
                self.runs.push(r);
            }
        } else if let Some(t) = phone_text(f).filter(|_| !l.hides(HIDE_PHONE)) {
            self.runs.push(Run::new(t, l.back_text_x, l.height - 1.7, 1.5).w(600).max(l.back_text_max_width).op(0.75).k("Service Phone"));
        }
    }

    fn number(&mut self, x: f64, baseline: f64) {
        let Some(n) = self.f.display_number() else { return };
        let l = self.l;
        let lines: Vec<String> = if l.number_two_lines {
            let groups: Vec<&str> = n.split(' ').collect();
            let half = groups.len().div_ceil(2);
            vec![groups[..half].join(" "), groups[half..].join(" ")]
        } else { vec![n] };
        let ref_len = lines[0].chars().count();
        for (i, line) in lines.iter().enumerate() {
            if line.is_empty() { continue; }
            let y = baseline + i as f64 * l.number_line_gap;
            if self.embossed {
                let len = line.chars().count();
                let mut r = Run::new(line.clone(), x, y, l.number_emb_size).mono().w(600).emb().k("Card Number");
                if ref_len > 1 { r.exact_width = Some(l.number_emb_width * (len - 1) as f64 / (ref_len - 1) as f64); }
                self.runs.push(r);
            } else {
                let mut r = Run::new(line.clone(), x, y, l.number_print_size).w(500).ls(0.35).max(l.number_max_width).k("Card Number");
                let len = line.chars().count();
                if l.number_exact && ref_len > 1 { r.exact_width = Some(l.number_max_width * (len - 1) as f64 / (ref_len - 1) as f64); }
                self.runs.push(r);
            }
        }
    }

    /// Zusätzliche Schriftzüge aus place.front/back.texts (z. B. „Benefit“, „Platinum“).
    fn extra_texts(&mut self, back: bool) {
        let Some(list) = self.d.place.as_ref().and_then(|p| p.get(if back { "back" } else { "front" })).and_then(|p| p.get("texts")).and_then(|t| t.as_array()) else { return };
        for t in list {
            let num = |k: &str, def: f64| t.get(k).and_then(|v| v.as_f64()).unwrap_or(def);
            let Some(text) = t.get("t").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) else { continue };
            let mut r = Run::new(text, num("x", 0.0), num("y", 0.0), num("size", 2.4)).w(num("weight", 600.0) as u32).ls(num("ls", 0.0)).op(num("opacity", 1.0));
            r.align = match t.get("align").and_then(|v| v.as_str()) { Some("right") => Align::Right, Some("center") => Align::Center, _ => Align::Left };
            r.color = t.get("color").and_then(parse_color);
            r.italic = t.get("italic").and_then(|v| v.as_bool()).unwrap_or(false);
            r.rot = num("rotate", 0.0);
            if let Some(c) = t.get("box").and_then(parse_color) { r.boxc = Some((c, num("boxPad", 0.6), num("boxRadius", 1.2))); }
            if let Some(c) = t.get("boxStroke").and_then(parse_color) {
                r.box_stroke = Some((c, num("boxStrokeWidth", 0.25)));
                if r.boxc.is_none() { r.boxc = Some((0x00000000, num("boxPad", 0.6), num("boxRadius", 1.2))); }
            }
            if t.get("font").and_then(|v| v.as_str()) == Some("mono") { r.mono = true; }
            self.runs.push(r);
        }
    }

    /// IBAN an frei gesetzter Stelle (place.front/back.iban: [x, Grundlinie, Größe]; ibanMono: Schreibmaschinenschrift).
    fn place_iban(&mut self, back: bool) {
        let Some(p) = self.d.place.as_ref().and_then(|p| p.get(if back { "back" } else { "front" })) else { return };
        let a: Vec<f64> = p.get("iban").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default();
        let Some(i) = self.f.iban.as_deref().filter(|i| !i.trim().is_empty()) else { return };
        if a.len() < 2 { return; }
        // ibanSplit: Vierergruppen je Zeile (z. B. 3 → „DE12 1234 1234 / 1234 1234 12“), ibanGap: Zeilenabstand, ibanWeight
        let size = *a.get(2).unwrap_or(&2.6);
        let groups: Vec<String> = group4(i).split(' ').map(str::to_string).collect();
        let per = p.get("ibanSplit").and_then(|v| v.as_f64()).map(|n| n.max(1.0) as usize).unwrap_or(groups.len().max(1));
        let gap = p.get("ibanGap").and_then(|v| v.as_f64()).unwrap_or(size * 1.25);
        let weight = p.get("ibanWeight").and_then(|v| v.as_f64()).map(|w| w as u32).unwrap_or(500);
        let mono = p.get("ibanMono").and_then(|v| v.as_bool()).unwrap_or(false);
        for (n, line) in groups.chunks(per).enumerate() {
            let mut r = Run::new(line.join(" "), a[0], a[1] + n as f64 * gap, size).w(weight).ls(0.1).k("IBAN");
            if mono { r.mono = true; r.ls = self.l.mono_ls * size; }
            self.runs.push(r);
        }
    }

    fn holder(&mut self, x: f64, baseline: f64, max_width: f64) {
        if !has(&self.f.holder) { return; }
        let raw = self.f.holder.as_ref().unwrap();
        let h = if self.l.holder_mixed { raw.clone() } else { raw.to_uppercase() };
        if let Some(size) = self.l.holder_size {
            let mut r = Run::new(h, x, baseline, size).w(self.l.holder_weight.unwrap_or(if self.embossed { 600 } else { 500 })).ls(size * 0.06).max(max_width).k("Cardholder");
            if self.embossed { r = r.mono().emb(); } else if self.l.holder_mono { r.mono = true; r.ls = self.l.mono_ls * r.size; }
            self.runs.push(r);
            return;
        }
        if self.embossed {
            let size = if self.l.portrait { 3.7 * 0.9 } else { 3.7 };
            self.runs.push(Run::new(h, x, baseline, size).mono().w(600).ls(0.12).max(max_width).emb().k("Cardholder"));
        } else {
            self.runs.push(Run::new(h, x, baseline, 3.1).w(500).ls(0.2).max(max_width).k("Cardholder"));
        }
    }

    fn expiry_blocks(&mut self, baseline: f64, label_x: f64, date_x: f64, with_from: bool) {
        if with_from && has(&self.f.valid_from) {
            let v = self.f.valid_from.clone().unwrap();
            self.expiry(&v, "FROM", baseline, self.l.valid_from_label_x, self.l.valid_from_date_x);
        }
        if has(&self.f.expiry) {
            let v = self.f.expiry.clone().unwrap();
            self.expiry(&v, "THRU", baseline, label_x, date_x);
        }
    }

    fn expiry(&mut self, date: &str, word: &str, baseline: f64, label_x: f64, date_x: f64) {
        let key = if word == "FROM" { "Valid From" } else { "Expiry" };
        let (l1, l2) = match if word == "THRU" { self.l.expiry_label } else { self.l.from_label } { Some(p) => p, None => ("VALID", word) };
        // expirySize: Schriftgröße des Datums in mm, die Beschriftung wächst mit
        let f = self.l.expiry_size.map(|n| n / if self.embossed { 3.4 } else { 3.0 }).unwrap_or(1.0);
        for (i, w) in [l1, l2].iter().enumerate() {
            if w.is_empty() { continue; }
            self.runs.push(Run::new(*w, label_x, baseline - if i == 0 { 1.5 * f } else { 0.0 }, 1.35 * f).w(700).ls(0.05).op(0.8).k(key));
        }
        if self.embossed {
            self.runs.push(Run::new(date, date_x, baseline, 3.4 * f).mono().w(600).ls(0.1).emb().k(key));
        } else {
            let mut r = Run::new(date, date_x, baseline, 3.0 * f).w(500).ls(0.2).k(key);
            if self.l.expiry_mono { r.mono = true; r.weight = 400; r.ls = self.l.mono_ls * r.size; }
            self.runs.push(r);
        }
    }

    fn wordmark(&mut self, baseline: f64, factor: f64, max_width: f64) {
        let Some(wm) = wordmark(self.f.network.as_deref()) else { return };
        let main = baseline - if wm.sub.is_some() { 1.4 * factor } else { 0.0 };
        let tr = self.l.text_right;
        let mut r = Run::new(wm.text, tr, main, wm.size * factor).w(wm.weight).ls(wm.ls_em * wm.size * factor).al(Align::Right).max(max_width * factor).op(0.95);
        r.italic = wm.italic;
        self.runs.push(r);
        if let Some(sub) = wm.sub {
            self.runs.push(Run::new(sub, tr, main + 2.1 * factor, 1.5 * factor).w(700).ls(0.25 * factor).al(Align::Right).op(0.95));
        }
    }
}

// ---- SVG ------------------------------------------------------------------------------

/// Logos als Dateipfade (SVG), die in die Karte eingesetzt werden.
/// `short`: Kurzform für kleine Flächen (z. B. Löwenkopf, „c“), `motif`: großes Kartenmotiv,
/// `motif_logos`: Logo-Ebene über einem eingebauten Motiv (aus dem Logopaket, „<Motiv> logos.svg“),
/// `motif_ersatz`: das volle Motiv samt Logo fehlt, der Bankname kommt als Text in das Feld `place.front.issuer`,
/// `dove`: Visa-Taube der Rückseite („visa taube.svg“, sonst einfache Ersatzform).
#[derive(Clone, Default)]
pub struct Logos { pub bank: Option<String>, pub network: Option<String>, pub short: Option<String>, pub motif: Option<String>, pub motif_logos: Option<String>, pub motif_ersatz: bool, pub dove: Option<String> }

/// Sucht die Logos eines Designs. `f` liefert zu einem Logonamen (ohne .svg) die Quelle, falls vorhanden.
/// Kurzform: „<Name> kurz.svg“.
pub fn logos_with(d: &CardDesign, network: Option<&str>, f: impl Fn(&str) -> Option<String>) -> Logos {
    let name_of = |r: &Option<String>| r.as_deref().and_then(|r| r.strip_prefix("asset:logos/")).map(|n| n.trim_end_matches(".svg").to_string());
    let bank_name = bank_logo_name(d);
    let bank = bank_name.as_deref().and_then(&f);
    let short = bank_name.as_deref().and_then(|n| f(&format!("{} kurz", n.trim_end_matches(" kurz"))));
    // Volles Motiv aus dem Logo-Ordner, sonst die eingebaute freie Zeichnung und darüber die nachgeladenen Logos
    let motif_name = name_of(&d.motif);
    let mut motif = motif_name.as_deref().and_then(&f);
    let mut motif_logos = None;
    let mut motif_ersatz = false;
    if let (None, Some(n)) = (&motif, &motif_name) {
        motif = motive::quelle(n);
        motif_logos = f(&format!("{n} logos"));
        motif_ersatz = motif_logos.is_none();
    }
    let dove = network.filter(|n| n.to_lowercase().contains("visa")).and_then(|_| f("visa taube"));
    let network = name_of(&d.network_logo_ref).and_then(|n| f(&n)).or_else(|| network.and_then(&f));
    Logos { bank, network, short, motif, motif_logos, motif_ersatz, dove }
}

/// Name des Banklogos eines Designs: aus „bankLogoRef“ oder aus der Vorlagen-ID „bank.<bank>.…“.
pub fn bank_logo_name(d: &CardDesign) -> Option<String> {
    if let Some(n) = d.bank_logo_ref.as_deref().and_then(|r| r.strip_prefix("asset:logos/")) { return Some(n.trim_end_matches(".svg").to_string()); }
    let p: Vec<&str> = d.id.split('.').collect();
    if p.len() >= 3 && p[0] == "bank" {
        return Some(match p[1] { "easybank-de" => "easybank", "amex-de" => "amex", "diners-pe" => "diners", x => x }.to_string());
    }
    None
}

fn phone_text(f: &Face) -> Option<String> {
    f.phone.as_deref().map(str::trim).filter(|p| !p.is_empty()).map(|p| format!("Tel. {p}"))
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

struct Svg<'a> {
    d: &'a CardDesign, face: &'a Face, back: bool, embossed: bool, l: Layout,
    defs: String, body: String, n: usize, emboss_defs: bool,
}

impl Svg<'_> {
    fn id(&mut self) -> String { self.n += 1; format!("i{}", self.n) }
    fn full(&self) -> String { format!("width=\"{}\" height=\"{}\"", n2(self.l.width), n2(self.l.height)) }
    fn op(o: f64) -> String { if o >= 0.999 { String::new() } else { format!(" opacity=\"{}\"", n3(o)) } }
    fn attr(name: &str, v: f64) -> String { if v >= 0.999 { String::new() } else { format!(" {name}=\"{}\"", n3(v)) } }
    fn rect(&mut self, fill: &str, opacity: f64) { let s = format!("<rect {} {fill}{}/>", self.full(), Self::op(opacity)); self.body.push_str(&s); }

    fn linear(&mut self, g: GLine, stops: &[(f64, u32)]) -> String {
        let id = self.id();
        let _ = write!(self.defs, "<linearGradient id=\"{id}\" gradientUnits=\"userSpaceOnUse\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">",
            n2(g.x1), n2(g.y1), n2(g.x2), n2(g.y2));
        for (o, c) in stops {
            let _ = write!(self.defs, "<stop offset=\"{}\" stop-color=\"{}\"{}/>", n3(*o), rgb_hex(*c), Self::attr("stop-opacity", opacity(*c)));
        }
        self.defs.push_str("</linearGradient>");
        id
    }

    fn fill(&mut self, g: &Gradient) -> String {
        if g.colors.len() < 2 {
            let c = g.colors[0];
            return format!("fill=\"{}\"{}", rgb_hex(c), Self::attr("fill-opacity", opacity(c)));
        }
        let line = gradient_line(g.angle, 0.0, 0.0, self.l.width, self.l.height);
        let n = g.colors.len();
        let stops: Vec<(f64, u32)> = g.colors.iter().enumerate().map(|(i, c)| (i as f64 / (n - 1) as f64, *c)).collect();
        format!("fill=\"url(#{})\"", self.linear(line, &stops))
    }

    /// Freie Flächen und Linien der Vorlage (`areas`).
    fn areas(&mut self) {
        let (d, back) = (self.d, self.back);
        for a in d.areas.iter().filter(|a| a.back == back && a.opacity > 0.0) {
            let f = match (&a.fill, a.radial) {
                (None, _) => "fill=\"none\"".to_string(),
                (Some(g), _) if g.is_solid() => self.fill(g),
                (Some(g), radial) => {
                    let id = self.id();
                    let _ = match radial {
                        Some([x, y, r]) => write!(self.defs, "<radialGradient id=\"{id}\" gradientUnits=\"userSpaceOnUse\" cx=\"{}\" cy=\"{}\" r=\"{}\">", n2(x), n2(y), n2(r.max(0.01))),
                        None => { let l = gradient_line(g.angle, 0.0, 0.0, 1.0, 1.0);
                            write!(self.defs, "<linearGradient id=\"{id}\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">", n3(l.x1), n3(l.y1), n3(l.x2), n3(l.y2)) }
                    };
                    let n = g.colors.len();
                    for (i, c) in g.colors.iter().enumerate() {
                        let _ = write!(self.defs, "<stop offset=\"{}\" stop-color=\"{}\"{}/>", n3(i as f64 / (n - 1) as f64), rgb_hex(*c), Self::attr("stop-opacity", opacity(*c)));
                    }
                    self.defs.push_str(if radial.is_some() { "</radialGradient>" } else { "</linearGradient>" });
                    format!("fill=\"url(#{id})\"")
                }
            };
            let st = a.stroke.map(|c| format!(" stroke=\"{}\"{} stroke-width=\"{}\"", rgb_hex(c), Self::attr("stroke-opacity", opacity(c)), n3(a.stroke_width))).unwrap_or_default();
            let _ = write!(self.body, "<path d=\"{}\" fill-rule=\"evenodd\" {f}{st}{}/>", a.d, Self::op(a.opacity));
        }
    }

    fn tile(&mut self, t: &Tile, color: u32) -> String {
        let id = self.id();
        let _ = write!(self.defs, "<pattern id=\"{id}\" patternUnits=\"userSpaceOnUse\" width=\"{}\" height=\"{}\">", n3(t.w), n3(t.h));
        for p in &t.prims {
            let c = if p.alpha < 0.0 { "#000".to_string() } else { rgb_hex(color) };
            let a = p.alpha.abs();
            if p.stroke {
                let _ = write!(self.defs, "<path d=\"{}\" fill=\"none\" stroke=\"{c}\" stroke-width=\"{}\"{}/>", p.path.to_svg(), n3(p.width), Self::attr("stroke-opacity", a));
            } else {
                let _ = write!(self.defs, "<path d=\"{}\" fill=\"{c}\"{}/>", p.path.to_svg(), Self::attr("fill-opacity", a));
            }
        }
        self.defs.push_str("</pattern>");
        id
    }

    fn finish(&mut self) {
        let d = self.d;
        if d.finish == FinishKind::Matte {
            let id = self.id();
            let _ = write!(self.defs, "<filter id=\"{id}\" x=\"0\" y=\"0\" width=\"1\" height=\"1\"><feTurbulence type=\"fractalNoise\" baseFrequency=\"1.4\" seed=\"4\"/><feColorMatrix type=\"saturate\" values=\"0\"/></filter>");
            self.rect(&format!("filter=\"url(#{id})\""), MATTE_NOISE_OPACITY);
        }
        if d.finish == FinishKind::Metallic && d.pattern.as_ref().map(|p| p.kind) != Some(PatternKind::Brushed) {
            let id = self.tile(&brushed_tile(1.0), 0xFFFFFFFF);
            self.rect(&format!("fill=\"url(#{id})\""), METALLIC_BRUSH_OPACITY);
        }
        for (angle, stops) in finish_overlays(d.finish) {
            let id = self.linear(gradient_line(angle, 0.0, 0.0, self.l.width, self.l.height), &stops);
            self.rect(&format!("fill=\"url(#{id})\""), 1.0);
        }
    }

    fn chip(&mut self) { let (ch, r) = (self.l.chip, self.l.portrait); self.chip_at(ch, r); }

    fn chip_at(&mut self, ch: MmRect, rotated: bool) {
        let (colors, line) = match self.l.chip_color {
            // freie Chipfarbe (z. B. graphit, mattes Goldbraun): Verlauf um den Grundton
            Some(c) => ([mix(c, 0xFFFFFFFF, 0.35), c, mix(c, 0xFFFFFFFF, 0.25), mix(c, 0xFF000000, 0.2)], (mix(c, 0xFF000000, 0.45) & 0x00FFFFFF) | 0xB3000000),
            None => chip_colors(self.d.chip),
        };
        let geo = format!("width=\"{}\" height=\"{}\" rx=\"{}\"", n2(ch.width), n2(ch.height), n2(CHIP_RADIUS));
        let _ = write!(self.body, "<rect x=\"{}\" y=\"{}\" {geo} fill=\"#000\" fill-opacity=\".22\"/>", n2(ch.left + 0.08), n2(ch.top + 0.12));
        let stops: Vec<(f64, u32)> = CHIP_STOPS.iter().copied().zip(colors).collect();
        let gid = self.linear(gradient_line(135.0, ch.left, ch.top, ch.width, ch.height), &stops);
        let at = format!("x=\"{}\" y=\"{}\" {geo}", n2(ch.left), n2(ch.top));
        let _ = write!(self.body, "<rect {at} fill=\"url(#{gid})\"/>");
        let _ = write!(self.body, "<path d=\"{}\" fill=\"none\" stroke=\"{}\"{} stroke-width=\".16\"/>",
            chip_contact_lines(ch, rotated).to_svg(), rgb_hex(line), Self::attr("stroke-opacity", opacity(line)));
        let _ = write!(self.body, "<rect {at} fill=\"none\" stroke=\"{}\"{} stroke-width=\".12\"/>", rgb_hex(line), Self::attr("stroke-opacity", opacity(line) * 0.55));
    }

    fn bx(b: MmRect, r: f64) -> String {
        let rx = if r > 0.0 { format!(" rx=\"{}\"", n2(r)) } else { String::new() };
        format!("x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"{rx}", n2(b.left), n2(b.top), n2(b.width), n2(b.height))
    }

    fn back_furniture(&mut self) {
        let l = self.l;
        let st = l.stripe;
        let g = if l.portrait { GLine { x1: st.left, y1: 0.0, x2: st.right(), y2: 0.0 } } else { GLine { x1: 0.0, y1: st.top, x2: 0.0, y2: st.bottom() } };
        let sg = self.linear(g, &[(0.0, STRIPE[0]), (0.55, STRIPE[1]), (1.0, STRIPE[2])]);
        if !l.hides(HIDE_STRIPE) { let _ = write!(self.body, "<rect {} fill=\"url(#{sg})\"/>", Self::bx(st, 0.0)); }
        let (sp, cbx) = (l.signature_panel, l.cvv_box);
        if l.hides(HIDE_SIGNATURE) { if !l.hides(HIDE_CVV) && !l.cvv_plain { let n = self.body.len(); let _ = write!(self.body, "<rect id=\"{}\" {} fill=\"#fff\"/>", crate::klickfeld::kennung(n, "CVV"), Self::bx(cbx, 0.4)); } return; }
        let _ = write!(self.body, "<rect {} fill=\"{}\"/>", Self::bx(sp, 0.4), rgb_hex(SIGNATURE_PANEL));
        let hatch = self.id();
        // Quadratische Kachel mit 45°-Diagonale „/“ und den Eckstücken der Nachbarlinien: ergibt durchgehende Schraffur.
        let (s, e) = (SIGNATURE_HATCH_STEP, SIGNATURE_HATCH_STEP * 0.5);
        let _ = write!(self.defs, "<pattern id=\"{hatch}\" patternUnits=\"userSpaceOnUse\" width=\"{0}\" height=\"{0}\" x=\"{1}\" y=\"{2}\"><path d=\"M0 {0}L{0} 0M-{3} {3}L{3} -{3}M{4} {5}L{5} {4}\" stroke=\"{6}\" stroke-width=\".32\"/></pattern>",
            n2(s), n2(sp.left), n2(sp.top), n2(e), n2(s - e), n2(s + e), rgb_hex(SIGNATURE_HATCH));
        let _ = write!(self.body, "<rect {} fill=\"url(#{hatch})\"/>", Self::bx(sp, 0.4));
        if !l.hides(HIDE_CVV) && !l.cvv_plain { let n = self.body.len(); let _ = write!(self.body, "<rect id=\"{}\" {} fill=\"#fff\"/>", crate::klickfeld::kennung(n, "CVV"), Self::bx(cbx, 0.4)); }
    }

    fn text(&mut self, r: &Run) {
        if r.text.is_empty() { return; }
        if r.rot != 0.0 { let _ = write!(self.body, "<g transform=\"rotate({} {} {})\">", n2(r.rot), n2(r.x), n2(r.baseline)); }
        if let Some((c, pad, rx)) = r.boxc {
            let n = r.text.chars().count() as f64;
            let w = n * 0.6 * r.size + (n - 1.0).max(0.0) * r.ls;
            let left = match r.align { Align::Left => r.x, Align::Right => r.x - w, Align::Center => r.x - w / 2.0 };
            let _ = write!(self.body, "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"{}\"{}/>",
                n2(left - pad), n2(r.baseline - r.size * 0.78 - pad), n2(w + 2.0 * pad), n2(r.size * 0.98 + 2.0 * pad), n2(rx), rgb_hex(c), Self::attr("fill-opacity", opacity(c)));
            if let Some((sc, sw)) = r.box_stroke {
                let _ = write!(self.body, "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\"/>",
                    n2(left - pad), n2(r.baseline - r.size * 0.78 - pad), n2(w + 2.0 * pad), n2(r.size * 0.98 + 2.0 * pad), n2(rx), rgb_hex(sc), n3(sw));
            }
        }
        self.text_inner(r);
        if r.rot != 0.0 { self.body.push_str("</g>"); }
    }

    fn text_inner(&mut self, r: &Run) {
        let glyphs = r.text.chars().count();
        // Monotext: geprägt in „Kredit“, gedruckt in „DejaVu Sans Mono“ (schlichte Schreibmaschinenschrift wie auf echten Karten).
        let fam = if r.mono { if r.emboss { "Kredit" } else { "DejaVu Sans Mono" } } else { "Manrope" };
        let mut b = format!("<text x=\"{}\" y=\"{}\" font-family=\"{fam}\" font-size=\"{}\"", n2(r.x), n2(r.baseline), n2(r.size));
        // Kennung für den Klick auf die Karte (klickfeld.rs)
        let marke = r.key.map(|k| format!(" id=\"{}\"", crate::klickfeld::kennung(self.body.len(), k))).unwrap_or_default();
        b.push_str(&marke);
        if r.weight != 400 { let _ = write!(b, " font-weight=\"{}\"", r.weight); }
        // Manrope hat keinen Kursivschnitt; Flutter neigt synthetisch, also hier per Scherung um den Ankerpunkt.
        if r.italic { let _ = write!(b, " transform=\"translate({0} {1}) skewX(-12) translate(-{0} -{1})\"", n2(r.x), n2(r.baseline)); }
        match r.align { Align::Right => b.push_str(" text-anchor=\"end\""), Align::Center => b.push_str(" text-anchor=\"middle\""), Align::Left => {} }
        match r.exact_width {
            Some(exact) if glyphs > 1 => { let _ = write!(b, " textLength=\"{}\" lengthAdjust=\"spacing\"", n2(exact)); }
            _ => {
                if r.ls != 0.0 { let _ = write!(b, " letter-spacing=\"{}\"", n3(r.ls)); }
                if let Some(max) = r.max_width.filter(|m| *m > 0.0) {
                    let est = glyphs as f64 * 0.6 * r.size + (glyphs as f64 - 1.0) * r.ls;
                    if est > max { let _ = write!(b, " textLength=\"{}\" lengthAdjust=\"spacingAndGlyphs\"", n2(max)); }
                }
            }
        }
        let c = r.color.unwrap_or(self.d.text_color);
        let a = opacity(c) * r.opacity;
        if r.emboss {
            // Prägung nach Fotos echter Karten: schlanke Striche (mit Kanten etwa 1/7 der Ziffernhöhe) mit runden Enden wie
            // beim Prägestempel, darauf Glanzfolie, ein schmaler, harter Schatten unten rechts und eine feine
            // Lichtkante oben links. Grundlage ist die Mittellinie aus „Kredit Front“, mit fester Strichbreite nachgezogen.
            self.ensure_emboss_defs();
            let f = self.emboss_filter(r.size);
            b = b.replace("font-family=\"Kredit\"", "font-family=\"Kredit Front, Kredit\"");
            let sw = 0.045 * r.size;
            let ridge = b.replace(&marke, "");
            let _ = write!(b, " fill=\"url(#t)\" stroke=\"url(#t)\" stroke-width=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\" filter=\"url(#{f})\"{}>{}</text>",
                n3(sw), Self::attr("opacity", a), esc(&r.text));
            // Glanzgrat auf der Wölbung
            let hi = tipping_colors(c)[0];
            let _ = write!(b, "{ridge} transform=\"translate({} {})\" fill=\"{}\"{}>{}</text>",
                n3(-0.008 * r.size), n3(-0.01 * r.size), rgb_hex(mix(hi, 0xFFFFFFFF, 0.6)), Self::attr("fill-opacity", a * 0.5), esc(&r.text));
            self.body.push_str(&b);
            return;
        } else {
            let _ = write!(b, " fill=\"{}\"{}", rgb_hex(c), Self::attr("fill-opacity", a));
        }
        let _ = write!(b, ">{}</text>", esc(&r.text));
        self.body.push_str(&b);
    }

    fn ensure_emboss_defs(&mut self) {
        if self.emboss_defs { return; }
        self.emboss_defs = true;
        let tip = tipping_colors(self.d.text_color);
        self.defs.push_str("<linearGradient id=\"t\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\">");
        // Folie glänzend: hell oben, Glanzkante, dunkler Mittelteil, Rückstrahlung unten
        let stops = [(0.0, mix(tip[0], 0xFFFFFFFF, 0.5)), (0.34, tip[1]), (0.5, tip[2]), (0.62, tip[0]), (1.0, tip[1])];
        for (o, c) in stops {
            let _ = write!(self.defs, "<stop offset=\"{}\" stop-color=\"{}\"/>", n2(o), rgb_hex(c));
        }
        self.defs.push_str("</linearGradient>");
    }

    /// Schatten und Lichtkante der Prägung, passend zur Schriftgröße (scharf, nicht verwischt).
    fn emboss_filter(&mut self, size: f64) -> String {
        let id = format!("e{}", (size * 100.0).round() as i64);
        if !self.defs.contains(&format!("id=\"{id}\"")) {
            let _ = write!(self.defs, "<filter id=\"{id}\" x=\"-.05\" y=\"-.3\" width=\"1.1\" height=\"1.6\"><feOffset in=\"SourceAlpha\" dx=\"{}\" dy=\"{}\"/><feGaussianBlur stdDeviation=\"{}\"/><feColorMatrix values=\"0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 .75 0\" result=\"s\"/><feOffset in=\"SourceAlpha\" dx=\"{}\" dy=\"{}\"/><feColorMatrix values=\"0 0 0 0 1 0 0 0 0 1 0 0 0 0 1 0 0 0 .6 0\" result=\"l\"/><feMerge><feMergeNode in=\"s\"/><feMergeNode in=\"l\"/><feMergeNode in=\"SourceGraphic\"/></feMerge></filter>",
                n3(0.035 * size), n3(0.042 * size), n3(0.006 * size), n3(-0.018 * size), n3(-0.022 * size));
        }
        id
    }

    fn logo(&mut self, path: &str, b: MmRect, align: Align) { self.logo_tinted(path, b, align, None); }

    /// Logo, auf Wunsch einfarbig (Farbe auf die Deckkraft des Logos gelegt, mit leichtem Prägeschatten).
    fn logo_tinted(&mut self, path: &str, b: MmRect, align: Align, tint: Option<u32>) {
        self.logo_paint(path, b, align, tint, self.d.metallic_logos);
    }

    /// Wie `logo_tinted`, Metallglanz ausdrücklich an oder aus.
    fn logo_paint(&mut self, path: &str, b: MmRect, align: Align, tint: Option<u32>, metal: bool) {
        let par = match align { Align::Left => "xMinYMid", Align::Center => "xMidYMid", Align::Right => "xMaxYMid" };
        let href = esc(&path.replace('\\', "/"));
        if tint.is_some() && metal {
            // Silbrig-metallisch: Logo als Maske, darunter ein Metallverlauf mit Glanzstreifen und leichtem Schatten.
            let stops = [(0.0, 0xFFFFFFFF), (0.28, 0xFFEEF1F4), (0.46, 0xFF9AA5B0), (0.54, 0xFFD3D9DF), (0.68, 0xFFFFFFFF), (0.86, 0xFFC9D0D7), (1.0, 0xFFA3ADB7)];
            let g = self.linear(gradient_line(115.0, b.left, b.top, b.width, b.height), &stops);
            let (m, w, f) = (self.id(), self.id(), self.id());
            let _ = write!(self.defs, "<filter id=\"{w}\" color-interpolation-filters=\"sRGB\"><feColorMatrix values=\"0 0 0 0 1 0 0 0 0 1 0 0 0 0 1 0 0 0 1 0\"/></filter><mask id=\"{m}\" maskUnits=\"userSpaceOnUse\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"><image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"{par} meet\" href=\"{href}\" filter=\"url(#{w})\"/></mask><filter id=\"{f}\" x=\"-.05\" y=\"-.1\" width=\"1.1\" height=\"1.3\"><feOffset in=\"SourceAlpha\" dx=\".1\" dy=\".12\"/><feColorMatrix values=\"0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 .3 0\" result=\"s\"/><feMerge><feMergeNode in=\"s\"/><feMergeNode in=\"SourceGraphic\"/></feMerge></filter>",
                n2(b.left - 1.0), n2(b.top - 1.0), n2(b.width + 2.0), n2(b.height + 2.0), n2(b.left), n2(b.top), n2(b.width), n2(b.height));
            let _ = write!(self.body, "<g filter=\"url(#{f})\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"url(#{g})\" mask=\"url(#{m})\"/></g>",
                n2(b.left), n2(b.top), n2(b.width), n2(b.height));
            return;
        }
        let filter = match tint {
            Some(c) => {
                let id = self.id();
                let _ = write!(self.defs, "<filter id=\"{id}\" x=\"-.05\" y=\"-.1\" width=\"1.1\" height=\"1.3\" color-interpolation-filters=\"sRGB\"><feFlood flood-color=\"{}\"{}/><feComposite in2=\"SourceAlpha\" operator=\"in\" result=\"t\"/><feOffset in=\"SourceAlpha\" dx=\".1\" dy=\".12\"/><feColorMatrix values=\"0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 .3 0\" result=\"s\"/><feMerge><feMergeNode in=\"s\"/><feMergeNode in=\"t\"/></feMerge></filter>",
                    rgb_hex(c), Self::attr("flood-opacity", opacity(c)));
                format!(" filter=\"url(#{id})\"")
            }
            None => String::new(),
        };
        let _ = write!(self.body, "<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"{par} meet\" href=\"{href}\"{filter}/>",
            n2(b.left), n2(b.top), n2(b.width), n2(b.height));
    }
}

/// Kontrastverhältnis zweier Farben (WCAG 2, 1 bis 21).
pub fn kontrast(a: u32, b: u32) -> f64 {
    let y = |c: u32| {
        let k = |s: u32| { let v = ((c >> s) & 0xff) as f64 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
        0.2126 * k(16) + 0.7152 * k(8) + 0.0722 * k(0)
    };
    let (a, b) = (y(a), y(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

const VISA_BLAU: u32 = 0xFF1434CB;

/// Das Visa-Logo ist von Haus aus blau. Legt das Design keine Farbe fest und hebt sich Blau vom Kartengrund nicht ab
/// (dunkle und blaue Karten), wird es weiß wie auf echten Karten. Bei Fotos und Hausmotiven ist der Grund unbekannt: dort bleibt es.
fn visa_lesbar(d: &CardDesign, face: &Face, logos: &Logos, background: Option<&str>) -> bool {
    d.network_tint.is_some() || d.network_logo_ref.is_some() || background.is_some() || logos.motif.is_some() || logos.network.is_none()
        || !face.network.as_deref().is_some_and(|n| n.trim().to_lowercase().starts_with("visa"))
        || { let g = average_color(&d.base); kontrast(g, VISA_BLAU) >= 2.2 || kontrast(g, 0xFFFFFF) < 2.2 }
}

/// SVG einer Kartenseite (viewBox in mm). [style] überschreibt den Schriftstil (globaler Schalter).
pub fn design_to_svg(d: &CardDesign, face: &Face, back: bool, style: Option<TextStyleKind>, logos: &Logos, background: Option<&str>) -> String {
    let weiss;
    let d = if visa_lesbar(d, face, logos, background) { d } else { weiss = CardDesign { network_tint: Some(0xFFFFFFFF), ..d.clone() }; &weiss };
    let l = Layout::side(d, back);
    let embossed = style.unwrap_or(d.text_style) == TextStyleKind::Embossed;
    let mut s = Svg { d, face, back, embossed, l, defs: String::new(), body: String::new(), n: 0, emboss_defs: false };
    let special = is_special(d, back);
    s.body.push_str("<g clip-path=\"url(#c)\">");
    if let Some(bg) = background {
        let _ = write!(s.body, "<image {} preserveAspectRatio=\"xMidYMid slice\" href=\"{}\"/>", s.full(), esc(bg));
    } else {
        let f = s.fill(&d.base);
        s.rect(&f, 1.0);
    }
    for layer in d.shapes.iter().take(2) {
        if layer.kind == ShapeKind::None || layer.opacity <= 0.0 { continue; }
        let f = s.fill(&layer.fill);
        let _ = write!(s.body, "<path d=\"{}\" {f}{}/>", shape_path(layer, l.width, l.height).to_svg(), Svg::op(layer.opacity));
    }
    s.areas();
    if let Some(p) = d.pattern.as_ref().filter(|p| p.kind != PatternKind::None && p.opacity > 0.0) {
        let id = s.tile(&pattern_tile(p.kind, p.scale), p.color);
        s.rect(&format!("fill=\"url(#{id})\""), p.opacity * opacity(p.color));
    }
    s.finish();
    if special {
        special_graphics(&mut s, back, logos);
    } else if back {
        s.back_furniture();
    } else {
        if let Some(m) = &logos.motif {
            // Hausmotiv (z. B. großes „C“ oder „S“), als SVG über die ganze Seite oder in das place-Feld „motif“
            let b = l.motif.unwrap_or(MmRect::new(0.0, 0.0, l.width, l.height));
            s.logo(m, b, Align::Center);
            if let Some(o) = &logos.motif_logos { s.logo(o, b, Align::Center); }
        }
        if d.chip != ChipKind::None && !l.hides(HIDE_CHIP) { s.chip(); }
        if d.contactless && !l.hides(HIDE_CONTACTLESS) {
            let _ = write!(s.body, "<path d=\"{}\" fill=\"none\" stroke=\"{}\"{} stroke-width=\"{}\" stroke-linecap=\"round\"/>",
                contactless_arcs(l.cl_cx, l.cl_cy, l.cl_h).to_svg(), rgb_hex(l.cl_color.unwrap_or(d.text_color)), Svg::attr("stroke-opacity", opacity(l.cl_color.unwrap_or(d.text_color)) * 0.9), n2(CONTACTLESS_STROKE));
        }
    }
    let outline = card_outline(d, back, &l);
    if let Some(a) = d.accent.filter(|_| kind(d, back) == LayoutKind::Stacked) {
        // Farbiger Kartenkern, an der Kante sichtbar (z. B. rot bei der Hanseatic Bank).
        let _ = write!(s.body, "<path d=\"{outline}\" fill=\"none\" stroke=\"{}\" stroke-opacity=\".85\" stroke-width=\".4\"/>", rgb_hex(a));
    }
    let _ = write!(s.body, "<path d=\"{outline}\" fill=\"none\" stroke=\"#fff\"{} stroke-width=\"{}\"/>",
        Svg::attr("stroke-opacity", opacity(EDGE_HIGHLIGHT)), n2(EDGE_WIDTH * 2.0));

    // Das Banklogo steckte im fehlenden Motiv: Ein einzeln nachgeladenes Banklogo ersetzt den Banknamen an dessen Platz.
    let ersatzlogo = logos.bank.as_ref().filter(|_| !special && !back && logos.motif_ersatz && l.hides(HIDE_LOGO))
        .and_then(|b| ersatzlogo_feld(d).map(|(feld, farbe)| (b, feld, farbe)));

    let mut p = Planner { d, f: face, embossed, l, runs: vec![] };
    if special { special_runs(&mut p, back, logos.network.is_none()); }
    else if back { p.back(logos.network.is_none()); } else { p.front(logos.bank.is_none(), logos.motif_ersatz && ersatzlogo.is_none(), logos.network.is_none()); }
    p.extra_texts(back);
    p.place_iban(back);
    for r in &p.runs { s.text(r); }

    let data_front = l.shows_holder_on_front(d.number_placement);
    if special {
        special_logos(&mut s, back, logos);
    } else if !back {
        if let Some(b) = logos.bank.as_ref().filter(|_| !l.hides(HIDE_LOGO)) {
            s.logo_tinted(b, l.logo.unwrap_or(l.logo_box(d.bank_logo_position, data_front)), Layout::logo_align(d.bank_logo_position), d.logo_tint);
        }
        if let Some((b, feld, farbe)) = ersatzlogo {
            let rechts = feld.left + feld.width / 2.0 > l.width * 0.6;
            s.logo_paint(b, feld, if rechts { Align::Right } else { Align::Left }, farbe, false);
        }
        if let Some(n) = logos.network.as_ref().filter(|_| !l.hides(HIDE_NETWORK)) { s.logo_tinted(n, l.network_logo_box, Align::Right, d.network_tint); }
    } else {
        // Rückseite: Bank- und Netzlogo nur, wenn place.back sie setzt bzw. Netz an fester Stelle unten rechts.
        if let Some(r) = l.logo.filter(|_| !l.hides(HIDE_LOGO)) {
            if let Some(b) = logos.bank.as_ref() { s.logo_tinted(b, r, Align::Left, d.logo_tint); }
        }
        if let Some(n) = logos.network.as_ref().filter(|_| !l.hides(HIDE_NETWORK)) {
            let r = pl_rect(d, true, "network").unwrap_or(MmRect::new(l.text_right - 12.0, l.back_footer_baseline - 4.6, 12.0, 6.0));
            s.logo_tinted(n, r, Align::Right, d.network_tint);
        }
    }
    // Kundenkarte: Strichcode auf weißem Streifen unten auf der Rückseite (nicht in der diskreten Ansicht).
    if back && !face.masked {
        if let Some((fmt, v)) = &face.barcode {
            let (bw, bh) = (l.width * 0.7, 13.0);
            // über der Fußzeile (Bankname, Sperrnummer)
            let (bx, by) = ((l.width - bw) / 2.0, (l.back_footer_baseline - 4.2 - bh).min(l.height - bh - 4.0));
            if let Some(code) = crate::strichcode::svg(bx + 2.0, by + 1.0, bw - 4.0, bh - 2.0, fmt, v) {
                let _ = write!(s.body, "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"1\" fill=\"#ffffff\"/>{code}", n2(bx), n2(by), n2(bw), n2(bh));
            }
        }
    }
    s.body.push_str("</g>");

    let _ = s.back;
    let _ = s.face;
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"><defs><clipPath id=\"c\"><path d=\"{outline}\"/></clipPath>{}</defs>{}</svg>",
        s.defs, s.body, w = n2(l.width), h = n2(l.height))
}


// ---- Mustertypen (Hochformat mit Kerbe, Chip unten, Nummernblöcke, großes Logo) -----------------

/// Zeichnen die Mustertypen diese Seite selbst? (großes Logo: nur vorn, hinten klassisch quer)
/// Mustertyp der Seite (die Rückseite kann einen eigenen haben).
fn kind(d: &CardDesign, back: bool) -> LayoutKind { if back { d.back_layout.unwrap_or(d.layout) } else { d.layout } }

/// Farbe des Banknamens bzw. Banklogos im Feld `place.front.issuer`.
fn issuer_color(d: &CardDesign) -> Option<u32> {
    d.place.as_ref().and_then(|p| p.get("front")).and_then(|p| p.get("issuerColor")).and_then(parse_color).or(d.logo_tint)
}

/// Platz und Farbe eines nachgeladenen Banklogos, dessen Motiv fehlt. `issuerLogo`: „original“ = nicht einfärben,
/// „none“ = die Logodatei passt nicht zu dieser Karte, der Name bleibt stehen.
fn ersatzlogo_feld(d: &CardDesign) -> Option<(MmRect, Option<u32>)> {
    let feld = pl_rect(d, false, "issuer")?;
    match d.place.as_ref().and_then(|p| p.get("front")).and_then(|p| p.get("issuerLogo")).and_then(|v| v.as_str()) {
        Some("none") => None,
        Some("original") => Some((feld, None)),
        _ => Some((feld, Some(issuer_color(d).unwrap_or(d.text_color)))),
    }
}

fn is_special(d: &CardDesign, back: bool) -> bool {
    match kind(d, back) {
        LayoutKind::Classic => false,
        LayoutKind::BigLogo => !back,
        _ => true,
    }
}

/// Lage der Randkerbe: Kante (t, r, b, l) und Mitte in mm entlang der Kante (oben/unten von links, seitlich von oben).
/// place.<seite>.notchAt ["top"|"bottom"|"left"|"right", Position] oder "none"; fehlt sie hinten, gilt die vordere gespiegelt;
/// ohne Angabe beim Mustertyp „Kerbe“ oben bei 39,6 mm.
fn notch_spec(d: &CardDesign, back: bool, l: &Layout) -> Option<(char, f64)> {
    // eigene Angabe der Seite geht vor; sonst die der Vorderseite, hinten gespiegelt
    let own = d.place.as_ref().and_then(|p| p.get(if back { "back" } else { "front" })).and_then(|f| f.get("notchAt"));
    let mirror = back && own.is_none();
    let v = own.or_else(|| d.place.as_ref().and_then(|p| p.get("front")).and_then(|f| f.get("notchAt")));
    let (e, pos) = match v {
        Some(serde_json::Value::Array(a)) => {
            let e = match a.first().and_then(|x| x.as_str())? { "top" => 't', "bottom" => 'b', "left" => 'l', "right" => 'r', _ => return None };
            (e, a.get(1).and_then(|x| x.as_f64())?)
        }
        Some(_) => return None,
        None if d.layout == LayoutKind::Notch && l.portrait => ('t', 39.6),
        None => return None,
    };
    // Rückseite: waagerecht gespiegelt
    Some(if !mirror { (e, pos) } else { match e { 't' | 'b' => (e, l.width - pos), 'l' => ('r', pos), _ => ('l', pos) } })
}

/// Kartenumriss mit abgerundeten Ecken, auf Wunsch mit Aussparung an einer Kante (siehe notch_spec).
/// Maße nach der ING-Karte: 14,6 mm breit, 2,6 mm tief.
fn card_outline(d: &CardDesign, back: bool, l: &Layout) -> String {
    let (w, h, r) = (l.width, l.height, CORNER_MM);
    let (hw, dp) = (7.3, 2.6);
    let nt = notch_spec(d, back, l);
    let at = |e: char| nt.filter(|n| n.0 == e).map(|n| n.1);
    let k = r * 0.4477;
    let mut p = format!("M{} 0", n2(r));
    if let Some(c) = at('t') {
        let _ = write!(p, "H{}C{} 0 {} {} {} {}C{} {} {} 0 {} 0", n2(c - hw), n2(c - hw + 2.8), n2(c - 4.0), n2(dp), n2(c), n2(dp),
            n2(c + 4.0), n2(dp), n2(c + hw - 2.8), n2(c + hw));
    }
    let _ = write!(p, "H{}C{} 0 {w} {} {w} {r}", n2(w - r), n2(w - k), n2(k), w = n2(w), r = n2(r));
    if let Some(c) = at('r') {
        let _ = write!(p, "V{}C{w} {} {} {} {} {}C{} {} {w} {} {w} {}", n2(c - hw), n2(c - hw + 2.8), n2(w - dp), n2(c - 4.0), n2(w - dp), n2(c),
            n2(w - dp), n2(c + 4.0), n2(c + hw - 2.8), n2(c + hw), w = n2(w));
    }
    let _ = write!(p, "V{}C{w} {} {} {h} {} {h}", n2(h - r), n2(h - k), n2(w - k), n2(w - r), w = n2(w), h = n2(h));
    if let Some(c) = at('b') {
        let _ = write!(p, "H{}C{} {h} {} {} {} {}C{} {} {} {h} {} {h}", n2(c + hw), n2(c + hw - 2.8), n2(c + 4.0), n2(h - dp), n2(c), n2(h - dp),
            n2(c - 4.0), n2(h - dp), n2(c - hw + 2.8), n2(c - hw), h = n2(h));
    }
    let _ = write!(p, "H{r}C{} {h} 0 {} 0 {}", n2(k), n2(h - k), n2(h - r), h = n2(h), r = n2(r));
    if let Some(c) = at('l') {
        let _ = write!(p, "V{}C0 {} {} {} {} {}C{} {} 0 {} 0 {}", n2(c + hw), n2(c + hw - 2.8), n2(dp), n2(c + 4.0), n2(dp), n2(c),
            n2(dp), n2(c - 4.0), n2(c - hw + 2.8), n2(c - hw));
    }
    let _ = write!(p, "V{r}C0 {} {} 0 {r} 0Z", n2(k), n2(k), r = n2(r));
    p
}

fn holo_patch(s: &mut Svg, b: MmRect, logos: &Logos) {
    if let Some(dv) = &logos.dove { s.logo(dv, b, Align::Center); return; }
    let stops = [(0.0, 0xFFE9E4F5), (0.3, 0xFFC9E7F2), (0.55, 0xFFF4F1D8), (0.8, 0xFFD9D2EE), (1.0, 0xFFBFC6CF)];
    let id = s.linear(gradient_line(125.0, b.left, b.top, b.width, b.height), &stops);
    // Hologramm-Taube (Visa): Umriss im Feld 10 × 10, eingepasst in b, schillernd gefüllt.
    let k = b.width.min(b.height) / 10.0;
    let _ = write!(s.body, "<path transform=\"translate({} {}) scale({})\" d=\"M1.2 6.4C2.6 5.2 4.2 5 5.4 5.6C5.2 3.4 6.4 1.2 9.2 0C8.4 1.8 8.2 3.6 8.6 5.4C9.4 5.8 10 6.6 10 7.2C8.8 6.9 7.9 7.2 7.2 8C6 9.4 4 9.8 2.4 9.2C3.4 8.8 4.2 8.2 4.6 7.4C3.4 7.2 2.2 6.9 1.2 6.4Z\" fill=\"url(#{id})\" stroke=\"#fff\" stroke-opacity=\".7\" stroke-width=\"{}\"/>",
        n2(b.left), n2(b.top), n3(k), n3(0.12 / k));
}

fn magstripe_v(s: &mut Svg, x: f64) {
    let h = s.l.height;
    let sg = s.linear(GLine { x1: x, y1: 0.0, x2: x + 10.28, y2: 0.0 }, &[(0.0, STRIPE[0]), (0.55, STRIPE[1]), (1.0, STRIPE[2])]);
    let _ = write!(s.body, "<rect x=\"{}\" y=\"0\" width=\"10.28\" height=\"{}\" fill=\"url(#{sg})\"/>", n2(x), n2(h));
}

fn signature_panel_at(s: &mut Svg, b: MmRect) {
    let _ = write!(s.body, "<rect {} fill=\"{}\"/>", Svg::bx(b, 0.4), rgb_hex(SIGNATURE_PANEL));
}

/// Hanseatic-Globus (nach den Kartenfotos): Ring als fast gleich breites Band (oben etwas schmaler), Längsellipse als Sichel
/// (links dick, rechts dünn), Mittelstrich und drei
/// Breitenlinien, nach rechts geneigt. Auf dunklen Karten Glanzschicht in Kartenfarbe, sonst eingeprägt.
fn globe(s: &mut Svg, cx: f64, cy: f64, r: f64) {
    let base = average_color(&s.d.base);
    let dark = luminance(base) < 0.3;
    let circle = |x: f64, y: f64, rr: f64| format!("M{} {}a{rr} {rr} 0 1 0 {} 0a{rr} {rr} 0 1 0 -{} 0Z", n2(x - rr), n2(y), n2(2.0 * rr), n2(2.0 * rr), rr = n2(rr));
    let crescent = format!("{}{}", circle(cx, cy, r), circle(cx - 0.005 * r, cy - 0.012 * r, 0.915 * r));
    let ellipse = |x: f64, rx: f64, ry: f64| format!("M{} {}a{rx} {ry} 0 1 0 {} 0a{rx} {ry} 0 1 0 -{} 0Z", n2(x - rx), n2(cy), n2(2.0 * rx), n2(2.0 * rx), rx = n2(rx), ry = n2(ry));
    let meridian = format!("{}{}", ellipse(cx, 0.44 * r, 0.93 * r), ellipse(cx + 0.02 * r, 0.385 * r, 0.89 * r));
    let lat = |y: f64, a: f64, b: f64| format!("M{} {}H{}", n2(cx + a * r), n2(cy + y * r), n2(cx + b * r));
    let lines = format!("M{} {}V{}{}{}{}", n2(cx), n2(cy - 0.8 * r), n2(cy + 0.8 * r), lat(-0.52, -0.63, 0.72), lat(0.0, -0.82, 0.87), lat(0.53, -0.67, 0.68));
    let geom = |dx: f64, dy: f64, paint: &str, sw: f64, op: f64| format!(
        "<g transform=\"translate({} {})\" opacity=\"{}\"><path d=\"{crescent}\" fill=\"{paint}\" fill-rule=\"evenodd\"/><g transform=\"rotate(21 {} {})\"><path d=\"{meridian}\" fill=\"{paint}\" fill-rule=\"evenodd\"/><path d=\"{lines}\" fill=\"none\" stroke=\"{paint}\" stroke-width=\"{}\"/></g></g>",
        n3(dx), n3(dy), n2(op), n2(cx), n2(cy), n3(sw));
    let draw = |s: &mut Svg, dx: f64, dy: f64, paint: &str, sw: f64, op: f64| s.body.push_str(&geom(dx, dy, paint, sw, op));
    if dark {
        // Glanzschicht: dieselbe Farbe, glänzend aufgehellt, mit weichem Schatten
        let g = s.linear(gradient_line(125.0, cx - r, cy - r, 2.0 * r, 2.0 * r),
            &[(0.0, lighten(base, 0.30)), (0.40, lighten(base, 0.12)), (0.75, lighten(base, 0.03)), (1.0, lighten(base, 0.10))]);
        draw(s, 0.12, 0.14, &rgb_hex(darken(base, 0.5)), 0.055 * r, 0.6);
        draw(s, 0.0, 0.0, &format!("url(#{g})"), 0.055 * r, 1.0);
    } else {
        // eingeprägte Rillen (wie auf der GoldCard): nur die Kanten sind zu sehen, innen bleibt die Kartenfarbe.
        // Oben links liegt die Rillenwand im Schatten, unten rechts im Licht.
        let (w, h) = (s.l.width, s.l.height);
        for (dx, dy, c, op) in [(0.16, 0.18, darken(base, 0.35), 0.85), (-0.14, -0.16, lighten(base, 0.55), 0.95)] {
            let m = s.id();
            let _ = write!(s.defs, "<mask id=\"{m}\" maskUnits=\"userSpaceOnUse\" x=\"0\" y=\"0\" width=\"{}\" height=\"{}\"><rect width=\"{}\" height=\"{}\" fill=\"#fff\"/>{}</mask>",
                n2(w), n2(h), n2(w), n2(h), geom(dx, dy, "#000", 0.06 * r, 1.0));
            let _ = write!(s.body, "<g mask=\"url(#{m})\">{}</g>", geom(0.0, 0.0, &rgb_hex(c), 0.06 * r, op));
        }
    }
}

/// Feine, leicht geneigte Querlinien über die ganze Karte (DKB). Ausgespart bleiben das Logofeld, ein Rand um das
/// Netzlogo, das Feld um „Debit“ und das kleine Logo unten links.
fn stripes(s: &mut Svg, logos: &Logos) {
    let (w, h) = (s.l.width, s.l.height);
    let mut d = String::new();
    let mut y = -3.0;
    while y < h + 3.0 { let _ = write!(d, "M-1 {}L{} {}", n2(y), n2(w + 1.0), n2(y - 1.6)); y += 0.8; }
    let (m, f) = (s.id(), s.id());
    let _ = write!(s.defs, "<filter id=\"{f}\" x=\"-.1\" y=\"-.3\" width=\"1.2\" height=\"1.6\"><feColorMatrix values=\"0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 9 0\"/><feMorphology operator=\"dilate\" radius=\".55\"/></filter><mask id=\"{m}\" maskUnits=\"userSpaceOnUse\" x=\"0\" y=\"0\" width=\"{}\" height=\"{}\"><rect width=\"{}\" height=\"{}\" fill=\"#fff\"/>",
        n2(w), n2(h), n2(w), n2(h));
    if s.d.bank_logo_position == LogoPosition::Center {
        s.defs.push_str("<rect x=\"14\" y=\"29.3\" width=\"25.98\" height=\"16.8\" rx=\"1.6\"/><rect x=\"1.5\" y=\"75.4\" width=\"4.2\" height=\"8.4\" rx=\"1.2\"/><rect x=\"43.4\" y=\"80.0\" width=\"8.8\" height=\"3.9\" rx=\"1.1\"/>");
        if let Some(n) = &logos.network {
            let _ = write!(s.defs, "<image x=\"31.6\" y=\"72.4\" width=\"19.4\" height=\"6.8\" preserveAspectRatio=\"xMaxYMid meet\" href=\"{}\" filter=\"url(#{f})\"/>", esc(&n.replace('\\', "/")));
        }
    }
    s.defs.push_str("</mask>");
    let _ = write!(s.body, "<g mask=\"url(#{m})\"><path d=\"{d}\" fill=\"none\" stroke=\"#003a6e\" stroke-opacity=\".2\" stroke-width=\".32\"/><path d=\"{d}\" transform=\"translate(0 .4)\" fill=\"none\" stroke=\"#fff\" stroke-opacity=\".09\" stroke-width=\".2\"/></g>");
}

/// Feld kleiner Ringe, nach oben ausblendend (BanBif).
fn rings(s: &mut Svg) {
    let (w, h) = (s.l.width, s.l.height);
    let c = s.d.text_color;
    let pid = s.id();
    let _ = write!(s.defs, "<pattern id=\"{pid}\" patternUnits=\"userSpaceOnUse\" width=\"2.7\" height=\"2.7\"><circle cx=\"1.35\" cy=\"1.35\" r=\".72\" fill=\"none\" stroke=\"{}\" stroke-width=\".28\"/></pattern>", rgb_hex(c));
    let gid = s.linear(GLine { x1: 0.0, y1: h * 0.3, x2: 0.0, y2: h }, &[(0.0, 0x00FFFFFF), (0.6, 0x99FFFFFF), (1.0, 0x55FFFFFF)]);
    let mid = s.id();
    let _ = write!(s.defs, "<mask id=\"{mid}\" maskUnits=\"userSpaceOnUse\" x=\"0\" y=\"0\" width=\"{}\" height=\"{}\"><rect width=\"{}\" height=\"{}\" fill=\"url(#{gid})\"/></mask>", n2(w), n2(h), n2(w), n2(h));
    let _ = write!(s.body, "<rect width=\"{}\" height=\"{}\" fill=\"url(#{pid})\" mask=\"url(#{mid})\" opacity=\".35\"/>", n2(w), n2(h));
}

fn contactless_at(s: &mut Svg, cx: f64, cy: f64, h: f64) {
    let c = s.d.text_color;
    let _ = write!(s.body, "<path d=\"{}\" fill=\"none\" stroke=\"{}\"{} stroke-width=\"{}\" stroke-linecap=\"round\"/>",
        contactless_arcs(cx, cy, h).to_svg(), rgb_hex(c), Svg::attr("stroke-opacity", opacity(c) * 0.9), n2(CONTACTLESS_STROKE * h / 7.0 * 1.25));
}

/// Wert aus place.<seite>.<key> als Zahlenliste (für die Mustertypen mit fester Lage).
fn pl(d: &CardDesign, back: bool, key: &str) -> Option<Vec<f64>> {
    let v: Vec<f64> = d.place.as_ref()?.get(if back { "back" } else { "front" })?.get(key)?.as_array()?.iter().filter_map(|x| x.as_f64()).collect();
    (!v.is_empty()).then_some(v)
}
fn pl_rect(d: &CardDesign, back: bool, key: &str) -> Option<MmRect> {
    pl(d, back, key).filter(|v| v.len() >= 4).map(|v| MmRect::new(v[0], v[1], v[2], v[3]))
}

/// Flächen, Chip, Streifen und Motive der Mustertypen.
fn special_graphics(s: &mut Svg, back: bool, logos: &Logos) {
    let d = s.d;
    let w = s.l.width;
    match (kind(d, back), back) {
        (LayoutKind::Notch | LayoutKind::PortraitBottom, false) => {
            if d.motif.as_deref() == Some("rings") { rings(s); }
            if d.motif.as_deref() == Some("corner") || d.motif.as_deref() == Some("rings") {
                // silberne Ecke unten links mit Tastdreieck (Ausrichtung beim Einstecken)
                let id = s.linear(gradient_line(45.0, 0.0, 74.0, 10.0, 11.6), &[(0.0, 0xFFF4F6F8), (1.0, 0xFFB7BEC6)]);
                let _ = write!(s.body, "<path d=\"M0 75.6C1.6 80.4 4.6 84 9.6 85.6H0Z\" fill=\"url(#{id})\"/><path d=\"M1.6 82.2h1.9l-.95 1.3z\" fill=\"{}\"/>", rgb_hex(darken(d.base.colors[0], 0.2)));
            }
            if kind(d, back) == LayoutKind::Notch {
                if d.chip != ChipKind::None && !s.l.hides(HIDE_CHIP) {
                    let r = pl_rect(d, back, "chip").unwrap_or(MmRect::new(18.3, 65.0, 8.7, 11.2));
                    s.chip_at(r, r.height > r.width);
                }
                if d.contactless && !s.l.hides(HIDE_CONTACTLESS) {
                    let c = pl(d, back, "contactless").filter(|v| v.len() >= 3).unwrap_or(vec![48.6, 10.9, 4.0]);
                    contactless_at(s, c[0], c[1], c[2]);
                }
                if !s.l.hides(HIDE_CHEVRON) {
                    // Tastwinkel unter dem Chip; place.chevron [x links, y oben, Breite] verschiebt und skaliert sie
                    let n = pl(d, back, "chevron").filter(|v| v.len() >= 2).unwrap_or(vec![20.5, 78.6, 4.3]);
                    let k = n.get(2).copied().unwrap_or(4.3) / 4.3;
                    let _ = write!(s.body, "<path d=\"M{:.2} {:.2}L{:.2} {:.2}L{:.2} {:.2}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.2}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
                        n[0], n[1], n[0] + 2.15 * k, n[1] + 1.7 * k, n[0] + 4.3 * k, n[1], rgb_hex(d.text_color), 0.45 * k);
                }
            } else {
                if d.chip != ChipKind::None { s.chip_at(MmRect::new(16.5, 63.0, 8.7, 11.2), true); }
                if d.contactless { contactless_at(s, 47.6, 6.9, 5.0); }
            }
        }
        (LayoutKind::Notch | LayoutKind::PortraitBottom, true) => {
            magstripe_v(s, w - 5.54 - 10.28);
            if s.face.network.as_deref().is_some_and(|n| n.to_lowercase().contains("visa")) { holo_patch(s, MmRect::new(4.3, 64.6, 7.6, 9.6), logos); }
        }
        (LayoutKind::Stacked, false) => {
            if d.motif.as_deref() == Some("stripes") { stripes(s, logos); }
            if d.chip != ChipKind::None { s.chip_at(MmRect::new(26.3, 9.6, 8.7, 11.1), true); }
            if d.bank_logo_position == LogoPosition::Center {
                // helles Feld hinter dem Banklogo
                let _ = write!(s.body, "<rect x=\"14\" y=\"29.3\" width=\"25.98\" height=\"16.8\" rx=\"1.6\" fill=\"#fff\" fill-opacity=\".07\"/>");
            } else if d.contactless { contactless_at(s, 39.9, 15.2, 5.0); }
            if d.motif.as_deref() == Some("globe") { globe(s, 28.4, 47.4, 19.8); }
            if d.bank_logo_position == LogoPosition::Center && d.contactless { contactless_at(s, 47.5, 15.2, 4.4); }
        }
        (LayoutKind::Stacked, true) => {
            magstripe_v(s, 5.54);
            if d.number_boxes && has(&s.face.number) {
                let groups = s.face.display_number().map(|n| n.split(' ').count()).unwrap_or(4);
                // Lesepfad (wie Hanseatic, easybank, Barclays, comdirect), nach dem Kartenfoto: rechts hinter dem Block
                // von Oberkante bis knapp unter die Grundlinie, schräg nach links unten, links senkrecht bis zur
                // Grundlinie der nächsten Reihe. Nach der letzten Reihe nichts mehr.
                let (x0, x1, cap) = (19.1, 33.7, 3.4);
                let mut path = String::new();
                for i in 0..groups.saturating_sub(1) {
                    let b = 21.0 + i as f64 * 6.6;
                    let _ = write!(path, "M{} {}V{}L{} {}V{}", n2(x1), n2(b - cap), n2(b + 0.7), n2(x0), n2(b + 1.8), n2(b + 6.6));
                }
                let _ = write!(s.body, "<path d=\"{path}\" fill=\"none\" stroke=\"{}\" stroke-opacity=\".85\" stroke-width=\".15\" stroke-linejoin=\"round\"/>", rgb_hex(d.text_color));
            }
            if d.signature_panel { signature_panel_at(s, MmRect::new(19.5, 55.6, 29.5, 5.6)); }
            if s.face.network.as_deref().is_some_and(|n| n.to_lowercase().contains("visa")) { holo_patch(s, MmRect::new(42.2, 70.6, 7.6, 9.0), logos); }
        }
        (LayoutKind::BigLogo, false) => {
            if let Some(m) = &logos.motif { s.logo(m, MmRect::new(5.6, 22.5, 42.6, 35.2), Align::Center); }
            else if let Some(b) = &logos.bank { s.logo_tinted(b, MmRect::new(6.0, 32.0, 42.0, 18.0), Align::Center, d.logo_tint); }
            if d.chip != ChipKind::None { s.chip_at(MmRect::new(18.1, 64.2, 8.5, 11.3), true); }
            if d.contactless { contactless_at(s, 36.4, 69.8, 4.6); }
        }
        _ => {}
    }
}

/// Logos der Mustertypen (über dem Text).
fn special_logos(s: &mut Svg, back: bool, logos: &Logos) {
    let d = s.d;
    let (bt, nt) = (d.logo_tint, d.network_tint);
    match (kind(d, back), back) {
        (LayoutKind::Notch, false) => {
            let lr = pl_rect(d, back, "logo");
            if s.l.hides(HIDE_LOGO) {}
            else if let Some(k) = logos.short.as_ref() { s.logo_tinted(k, lr.unwrap_or(MmRect::new(4.2, 4.0, 15.0, 15.0)), Align::Left, bt); }
            else if let Some(b) = logos.bank.as_ref() { s.logo_tinted(b, lr.unwrap_or(MmRect::new(4.2, 6.0, 30.0, 8.0)), Align::Left, bt); }
            if let Some(n) = logos.network.as_ref().filter(|_| !s.l.hides(HIDE_NETWORK)) { s.logo_tinted(n, pl_rect(d, back, "network").unwrap_or(MmRect::new(30.4, 75.3, 19.4, 6.9)), Align::Right, nt); }
        }
        (LayoutKind::PortraitBottom, false) => {
            if let Some(b) = logos.bank.as_ref() { s.logo_tinted(b, MmRect::new(4.0, 5.2, 27.2, 9.6), Align::Left, bt); }
            if let Some(n) = logos.network.as_ref() { s.logo_tinted(n, MmRect::new(30.2, 72.0, 20.0, 6.6), Align::Right, nt); }
        }
        (LayoutKind::Notch | LayoutKind::PortraitBottom, true) => {
            if let Some(b) = logos.bank.as_ref() { s.logo_tinted(b, MmRect::new(4.0, 6.4, 20.5, 5.8), Align::Left, bt); }
        }
        (LayoutKind::Stacked, false) => {
            if d.bank_logo_position == LogoPosition::Center {
                let src = logos.short.as_ref().or(logos.bank.as_ref());
                if let Some(b) = src { s.logo_tinted(b, MmRect::new(16.6, 31.0, 20.8, 8.6), Align::Center, bt); }
                if let Some(b) = src {
                    // kleines Logo senkrecht am unteren linken Rand
                    let mut body = std::mem::take(&mut s.body);
                    body.push_str("<g transform=\"translate(2.0 82.4) rotate(-90)\">");
                    s.body = String::new();
                    s.logo_paint(b, MmRect::new(0.0, 0.0, 7.6, 2.4), Align::Left, bt, false);
                    body.push_str(&s.body);
                    body.push_str("</g>");
                    s.body = body;
                }
                if let Some(n) = logos.network.as_ref() { s.logo_tinted(n, MmRect::new(31.6, 72.4, 19.4, 6.8), Align::Right, nt); }
            } else {
                if let Some(n) = logos.network.as_ref() { s.logo_tinted(n, MmRect::new(3.9, 3.6, 17.6, 5.2), Align::Left, nt); }
                if let Some(b) = logos.bank.as_ref() { s.logo_tinted(b, MmRect::new(3.0, 72.6, 31.0, 10.0), Align::Left, bt); }
            }
        }
        (LayoutKind::BigLogo, false) => {
            if let Some(n) = logos.network.as_ref() { s.logo_tinted(n, MmRect::new(32.0, 3.6, 18.6, 6.0), Align::Right, nt); }
        }
        _ => {}
    }
}

pub fn group4(raw: &str) -> String {
    let t: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    t.chars().collect::<Vec<_>>().chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join(" ")
}

/// Texte der Mustertypen.
fn special_runs(p: &mut Planner, back: bool, with_network: bool) {
    let (d, f) = (p.d, p.f);
    let c = d.text_color;
    let label = d.network_label.clone().filter(|s| !s.trim().is_empty());
    match (kind(d, back), back) {
        (LayoutKind::Notch, false) => {
            if let Some(t) = label { let (x, y) = p.l.label_at.map(|l| (l.0, l.1)).unwrap_or((22.6, 11.7)); p.runs.push(Run::new(t, x, y, 3.0).w(600)); }
            if let Some(h) = f.holder.clone().filter(|h| !h.trim().is_empty() && !p.l.hides(HIDE_HOLDER)) {
                let (x, y) = p.l.holder_at.unwrap_or((4.2, 44.9));
                p.runs.push(Run::new(h, x, y, p.l.holder_size.unwrap_or(3.1)).w(p.l.holder_weight.unwrap_or(600)).max(45.0).k("Cardholder"));
            }
            if with_network && !p.l.hides(HIDE_NETWORK) { p.wordmark(81.2, 1.0, 20.0); }
        }
        (LayoutKind::PortraitBottom, false) => {
            if let Some(h) = f.holder.clone().filter(|h| !h.trim().is_empty()) {
                p.runs.push(Run::new(h.to_uppercase(), 4.0, 56.9, 2.9).w(600).ls(0.25).max(45.0).k("Cardholder"));
            }
            if let Some(t) = label { p.runs.push(Run::new(t, 50.0, 81.9, 2.5).w(500).al(Align::Right)); }
            if with_network { p.wordmark(78.0, 1.0, 20.0); }
        }
        (LayoutKind::Notch | LayoutKind::PortraitBottom, true) => {
            let de = kind(d, back) == LayoutKind::Notch;
            if let Some(n) = f.display_number() { p.runs.push(Run::new(n, 4.3, 40.9, 2.95).w(600).ls(0.05).max(31.8).k("Card Number")); }
            if has(&f.expiry) {
                p.runs.push(Run::new(if de { "Gültig bis" } else { "VALID THRU" }, 4.3, 49.1, 1.75).w(600).op(0.9).k("Expiry"));
                p.runs.push(Run::new(f.expiry.clone().unwrap(), 4.3, 53.0, 3.0).w(600).ls(0.1).k("Expiry"));
            }
            if let Some(v) = f.display_cvv() {
                p.runs.push(Run::new("CVV", 27.2, 49.1, 1.75).w(600).op(0.9).k("CVV"));
                p.runs.push(Run::new(v, 27.2, 53.0, 3.0).w(600).ls(0.1).k("CVV"));
            }
            if let Some(i) = f.iban.as_deref().filter(|i| !i.trim().is_empty()) {
                p.runs.push(Run::new("IBAN", 4.3, 58.0, 1.75).w(600).op(0.9).k("IBAN"));
                p.runs.push(Run::new(group4(i), 4.3, 61.6, 2.4).w(600).max(33.0).k("IBAN"));
            }
            if !de { if let Some(h) = f.holder.clone().filter(|h| !h.trim().is_empty()) { p.runs.push(Run::new(h.to_uppercase(), 4.3, 33.0, 2.6).w(600).ls(0.15).max(33.0).k("Cardholder")); } }
            let note = d.back_note.clone().filter(|s| !s.trim().is_empty());
            let phone = phone_text(f);
            if let Some(n) = &note { p.runs.push(Run::new(n.clone(), 4.3, if phone.is_some() { 79.6 } else { 81.3 }, 2.5).w(600)); }
            if let Some(t) = phone { p.runs.push(Run::new(t, 4.3, if note.is_some() { 82.9 } else { 81.3 }, 1.8).w(600).op(0.85).max(33.0).k("Service Phone")); }
        }
        (LayoutKind::Stacked, false) => {
            if let Some(t) = d.tagline.clone().filter(|_| d.bank_logo_position == LogoPosition::Center) {
                let mut r = Run::new(t, 27.0, 43.5, 2.9).w(700).al(Align::Center);
                r.color = d.logo_tint;
                p.runs.push(r);
            }
            if let Some(t) = label.filter(|_| d.bank_logo_position == LogoPosition::Center) {
                let mut r = Run::new(t, 51.0, 82.8, 2.4).w(600).al(Align::Right);
                r.color = d.network_tint;
                p.runs.push(r);
            }
            if with_network {
                if d.bank_logo_position == LogoPosition::Center { p.wordmark(79.0, 1.0, 20.0); }
                else if let Some(wm) = wordmark(f.network.as_deref()) {
                    let mut r = Run::new(wm.text, 3.9, 8.4, wm.size).w(wm.weight).ls(wm.ls_em * wm.size).max(20.0);
                    r.italic = wm.italic;
                    r.color = d.network_tint;
                    p.runs.push(r);
                }
            }
        }
        (LayoutKind::Stacked, true) => {
            let x = 19.5;
            if let Some(n) = f.display_number() {
                for (i, g) in n.split(' ').enumerate() {
                    let y = 21.0 + i as f64 * 6.6;
                    if d.number_boxes {
                        p.runs.push(Run::new(g, x + 0.9, y, 4.8).w(600).ls(0.35).k("Card Number"));
                    } else {
                        p.runs.push(Run::new(g, x, y, 4.4).w(600).ls(0.55).k("Card Number"));
                    }
                }
            }
            let mut y = 21.0 + 3.0 * 6.6 + 6.2;
            if has(&f.expiry) {
                p.runs.push(Run::new("VALID", x, y - 1.5, 1.2).w(700).op(0.8).k("Expiry"));
                p.runs.push(Run::new("THRU", x, y, 1.2).w(700).op(0.8).k("Expiry"));
                p.runs.push(Run::new(f.expiry.clone().unwrap(), x + 6.6, y, 2.8).w(600).ls(0.15).k("Expiry"));
            }
            if let Some(v) = f.display_cvv() {
                p.runs.push(Run::new("CVV", x + 21.0, y, 1.3).w(700).op(0.8).k("CVV"));
                p.runs.push(Run::new(v, x + 25.4, y, 2.8).w(600).ls(0.15).k("CVV"));
            }
            y = if d.signature_panel { 64.8 } else { y + 6.6 };
            if let Some(h) = f.holder.clone().filter(|h| !h.trim().is_empty()) {
                p.runs.push(Run::new(h.to_uppercase(), x, y, 2.7).w(600).ls(0.15).max(31.5).k("Cardholder"));
                y += 5.4;
            }
            if let Some(i) = f.iban.as_deref().filter(|i| !i.trim().is_empty()) {
                p.runs.push(Run::new("IBAN", x, y - 3.3, 1.3).w(700).op(0.8).k("IBAN"));
                p.runs.push(Run::new(group4(i), x, y, 2.2).w(600).max(31.5).k("IBAN"));
            }
            if let Some(t) = label { p.runs.push(Run::new(t, 41.0, 78.6, 2.6).w(500).al(Align::Right)); }
            let note = d.back_note.clone().filter(|s| !s.trim().is_empty());
            let phone = phone_text(f);
            if let Some(n) = &note { p.runs.push(Run::new(n.clone(), x, 79.6, 2.0).w(600).max(22.0)); }
            if let Some(t) = phone { p.runs.push(Run::new(t, x, 83.0, 1.7).w(600).op(0.85).max(31.5).k("Service Phone")); }
        }
        (LayoutKind::BigLogo, false) => {
            if with_network { p.wordmark(9.0, 1.0, 20.0); }
        }
        _ => {}
    }
    let _ = c;
}

/// Breite × Höhe in Pixeln einer Karte im Raster mit Querformatbreite [w].
pub fn card_size_px(w: f64, o: Orientation) -> (f64, f64) {
    let h = w / ASPECT;
    if o == Orientation::Portrait { (h / ASPECT, h) } else { (w, h) }
}

// ---- Zeichnen mit resvg ---------------------------------------------------------------------
// (nicht in der Browserfassung: dort zeichnet der Browser die SVG selbst)

#[cfg(not(target_arch = "wasm32"))]
pub use raster::*;

#[cfg(not(target_arch = "wasm32"))]
mod raster {
    use super::*;
    use resvg::{tiny_skia, usvg};
    use std::sync::OnceLock;

    /// Schriften zum Zeichnen. Enthält der Text andere als lateinische Schrift (Japanisch, Koreanisch, Kyrillisch …),
    /// kommen die Schriften des Systems dazu; das kostet beim ersten Mal etwas Zeit und bleibt sonst aus.
    fn options_fuer(text: &str) -> &'static usvg::Options<'static> {
        static WEIT: OnceLock<usvg::Options<'static>> = OnceLock::new();
        if !text.chars().any(|c| matches!(c as u32, 0x370..=0x1dff | 0x2e80..=0xdfff | 0xf900..=0xfdff | 0xfe70..=0x1ffff | 0x20000..=0x3ffff)) { return options(); }
        WEIT.get_or_init(|| {
            let mut o = grundschriften();
            let db = o.fontdb_mut();
            #[cfg(windows)]
            {
                let dir = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:/Windows".into())).join("Fonts");
                for f in ["YuGothM.ttc", "YuGothB.ttc", "msgothic.ttc", "malgun.ttf", "malgunbd.ttf", "msyh.ttc", "msyhbd.ttc", "Nirmala.ttc", "Nirmala.ttf", "LeelawUI.ttf", "ebrima.ttf"] { let _ = db.load_font_file(dir.join(f)); }
            }
            #[cfg(not(windows))]
            for d in ["/system/fonts", "/usr/share/fonts", "/System/Library/Fonts"] { db.load_fonts_dir(d); }
            // Die Ausweichschrift soll zu Manrope passen: japanische, chinesische und koreanische Schriften mit Serifen weglassen
            let serifen: Vec<_> = db.faces().filter(|f| f.families.iter().any(|(n, _)| ["Serif CJK", "Serif JP", "Serif KR", "Serif SC", "Serif TC", "Mincho", "Songti", "Myungjo"].iter().any(|s| n.contains(s)))).map(|f| f.id).collect();
            for id in serifen { db.remove_face(id); }
            db.set_sans_serif_family("Manrope");
            db.set_monospace_family("Kredit");
            o
        })
    }

    fn options() -> &'static usvg::Options<'static> {
        static OPT: OnceLock<usvg::Options<'static>> = OnceLock::new();
        OPT.get_or_init(grundschriften)
    }

    /// Die mitgelieferten Schriften
    fn grundschriften() -> usvg::Options<'static> {
        let mut o = usvg::Options::default();
        let db = o.fontdb_mut();
        for data in [&include_bytes!("../ui/fonts/Kredit.otf")[..], &include_bytes!("../ui/fonts/Kredit Front.otf")[..], &include_bytes!("../ui/fonts/Manrope-Variable.ttf")[..], &include_bytes!("../ui/fonts/DejaVu Sans Mono.ttf")[..]] {
            db.load_font_data(data.to_vec());
        }
        // Ausweichschrift für Zeichen, die Kredit/Manrope nicht haben (z. B. •).
        for f in ["C:/Windows/Fonts/segoeui.ttf", "C:/Windows/Fonts/arial.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/system/fonts/Roboto-Regular.ttf"] {
            if let Ok(data) = std::fs::read(f) { db.load_font_data(data); break; }
        }
        db.set_sans_serif_family("Manrope");
        db.set_monospace_family("Kredit");
        o
    }

    /// Zeichnet eine SVG in die Pixelgröße [w]×[h] (vorab multipliziertes RGBA).
    /// Logo als einfarbige Marke für Listen: Deckkraft × Dunkelheit wird zur Alphamaske (weiß, in der Oberfläche eingefärbt),
    /// auf den sichtbaren Inhalt zugeschnitten und in die Box bw × bh eingepasst.
    pub fn logo_mark(src: &str, bw: u32, bh: u32) -> Option<slint::SharedPixelBuffer<slint::Rgba8Pixel>> {
        let svg = |vb: (f32, f32, f32, f32), w: u32, h: u32| format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w}\" height=\"{h}\" viewBox=\"{} {} {} {}\"><image xlink:href=\"{src}\" x=\"0\" y=\"0\" width=\"448\" height=\"160\" preserveAspectRatio=\"xMidYMid meet\"/></svg>",
            vb.0, vb.1, vb.2, vb.3);
        // vormultipliziertes RGBA zurückrechnen
        let ink = |p: &slint::Rgba8Pixel| -> u8 {
            if p.a == 0 { return 0; }
            let un = |c: u8| (c as u32 * 255 / p.a as u32).min(255) as f32;
            // Abstand zu Weiß über den dunkelsten Kanal: Weiß bleibt frei, kräftige helle Farben
            // (z. B. das Gelb von comdirect) werden wie dunkle voll eingefärbt.
            let min = un(p.r).min(un(p.g)).min(un(p.b));
            (p.a as f32 * ((255.0 - min) * 1.8).min(255.0) / 255.0).round() as u8
        };
        let big = rasterize(&svg((0.0, 0.0, 448.0, 160.0), 448, 160), 448, 160)?;
        let (mut x0, mut y0, mut x1, mut y1) = (448u32, 160u32, 0u32, 0u32);
        for (i, p) in big.as_slice().iter().enumerate() {
            if ink(p) > 8 { let (x, y) = (i as u32 % 448, i as u32 / 448); x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x + 1); y1 = y1.max(y + 1); }
        }
        if x1 <= x0 || y1 <= y0 { return None; }
        let (cw, ch) = ((x1 - x0) as f32, (y1 - y0) as f32);
        let f = (bw as f32 / cw).min(bh as f32 / ch);
        let (w, h) = ((cw * f).round().max(1.0) as u32, (ch * f).round().max(1.0) as u32);
        let small = rasterize(&svg((x0 as f32, y0 as f32, cw, ch), w, h), w, h)?;
        let mut out = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(w, h);
        for (o, p) in out.make_mut_slice().iter_mut().zip(small.as_slice()) { *o = slint::Rgba8Pixel { r: 255, g: 255, b: 255, a: ink(p) }; }
        Some(out)
    }

    /// Texte und gekennzeichnete Flächen des Kartenbilds am Punkt (fx, fy = Anteil von Breite/Höhe, 0…1) mit etwas Rand:
    /// (Kennung, Inhalt, Abstand). Gemessen wird am gezeichneten Text, also auch gedreht, gestaucht und im Hochformat richtig.
    pub fn texte_bei(svg: &str, fx: f64, fy: f64) -> Vec<(String, String, f64)> { am_punkt(alle_texte(svg), fx, fy) }

    /// Wie `texte_bei`, aus den schon gelesenen Texten (`alle_texte`).
    pub fn am_punkt(alle: Vec<KartenText>, fx: f64, fy: f64) -> Vec<(String, String, f64)> {
        let rand = 1.6 / 85.6;
        alle.into_iter().filter_map(|(id, text, [l, t, r, u], k)| {
            // In Anteilen der langen Kartenseite gerechnet: waagerecht und senkrecht gleicher Maßstab
            let (x, y) = (fx * k.0, fy * k.1);
            let d = (l - x).max(x - r).max(0.0).hypot((t - y).max(y - u).max(0.0));
            // Bei mehreren Kästen unter dem Punkt zählt der mit der näheren Mitte
            (d <= rand).then(|| (id, text, d + 1e-3 * ((l + r) / 2.0 - x).hypot((t + u) / 2.0 - y)))
        }).collect()
    }

    /// Kennung, Inhalt, [links, oben, rechts, unten], Breite und Höhe der Karte; Maße als Anteil der langen Kartenseite.
    pub type KartenText = (String, String, [f64; 4], (f64, f64));

    /// Alle Texte und gekennzeichneten Flächen des Kartenbilds.
    pub fn alle_texte(svg: &str) -> Vec<KartenText> {
        // Bilder (Fotos, Logos) braucht die Suche nicht; sie zu lesen dauert am längsten.
        let mut ohne = String::new();
        let mut rest = svg;
        while let Some(i) = rest.find("<image") {
            ohne.push_str(&rest[..i]);
            let Some(j) = rest[i..].find('>') else { rest = ""; break };
            rest = &rest[i + j + 1..];
        }
        ohne.push_str(rest);
        let Ok(tree) = usvg::Tree::from_str(&ohne.replace("</image>", ""), options_fuer(svg)) else { return vec![] };
        let (b, h) = (tree.size().width() as f64, tree.size().height() as f64);
        let lang = b.max(h);
        fn sammeln(g: &usvg::Group, out: &mut Vec<(String, String, usvg::Rect)>) {
            for n in g.children() {
                match n {
                    usvg::Node::Group(g) => sammeln(g, out),
                    usvg::Node::Text(t) => out.push((t.id().into(), t.chunks().iter().map(|c| c.text()).collect(), t.abs_bounding_box())),
                    usvg::Node::Path(p) if p.id().contains("feld-") => out.push((p.id().into(), String::new(), p.abs_bounding_box())),
                    _ => {}
                }
            }
        }
        let mut alle = vec![];
        sammeln(tree.root(), &mut alle);
        alle.into_iter().map(|(id, text, r)| (id, text, [r.left(), r.top(), r.right(), r.bottom()].map(|x| x as f64 / lang), (b / lang, h / lang))).collect()
    }

    pub fn rasterize(svg: &str, w: u32, h: u32) -> Option<slint::SharedPixelBuffer<slint::Rgba8Pixel>> {
        let tree = usvg::Tree::from_str(svg, options_fuer(svg)).ok()?;
        let mut pix = tiny_skia::Pixmap::new(w.max(1), h.max(1))?;
        let sz = tree.size();
        resvg::render(&tree, tiny_skia::Transform::from_scale(w as f32 / sz.width(), h as f32 / sz.height()), &mut pix.as_mut());
        // tiny-skia liefert vormultipliziertes RGBA, Slint erwartet hier dasselbe.
        let mut buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(w.max(1), h.max(1));
        buf.make_mut_bytes().copy_from_slice(pix.data());
        Some(buf)
    }

    /// Kartenbild für die Oberfläche.
    pub fn render(d: &CardDesign, face: &Face, back: bool, style: Option<TextStyleKind>, logos: &Logos, background: Option<&str>, landscape_w: f64) -> slint::Image {
        let svg = design_to_svg(d, face, back, style, logos, background);
        let (w, h) = card_size_px(landscape_w, d.side_orientation(back));
        match rasterize(&svg, w.round() as u32, h.round() as u32) {
            Some(buf) => slint::Image::from_rgba8_premultiplied(buf),
            None => slint::Image::default(),
        }
    }


    /// Seitenlänge der quadratischen Drehbilder im Verhältnis zur langen Kartenseite (etwas Luft für die Schräglage).
    pub const FLIP_STAGE: f32 = 1.2;

    /// Zwischenbilder für Karten, die vorn hoch und hinten quer sind (oder umgekehrt).
    /// Die Karte klappt um ihre eigene Längsachse und dreht sich dabei in der Ebene um 90°: Die Achse wandert
    /// von senkrecht über die Diagonale nach waagerecht, die Karte bleibt in jedem Bild ein Rechteck ohne Scherung.
    /// Lange Kartenseite = `long` Pixel; jedes Bild ist ein Quadrat mit Seite FLIP_STAGE · long.
    pub fn flip_frames(front: &slint::Image, back: &slint::Image, long: u32, n: usize) -> Vec<slint::Image> {
        let (Some(fb), Some(bb)) = (front.to_rgba8_premultiplied(), back.to_rgba8_premultiplied()) else { return vec![] };
        let pm = |b: &slint::SharedPixelBuffer<slint::Rgba8Pixel>| tiny_skia::PixmapRef::from_bytes(b.as_bytes(), b.width(), b.height()).map(|p| p.to_owned());
        let (Some(fp), Some(bp)) = (pm(&fb), pm(&bb)) else { return vec![] };
        let side = (long as f32 * FLIP_STAGE).round() as u32;
        let l = long as f32;
        // T(θ) = Drehung(−90° · θ/180°) · Stauchung(cos θ) quer zur Längsachse; Rückseite: T(θ) · T(180°)⁻¹.
        let t = |th: f32| { let a = -std::f32::consts::FRAC_PI_2 * th / std::f32::consts::PI; let (s, c) = a.sin_cos(); let k = th.cos();
            [c * k, s * k, -s, c] }; // Spalten: (m00, m10, m01, m11)
        let mul = |a: [f32; 4], b: [f32; 4]| [a[0] * b[0] + a[2] * b[1], a[1] * b[0] + a[3] * b[1], a[0] * b[2] + a[2] * b[3], a[1] * b[2] + a[3] * b[3]];
        let inv = |m: [f32; 4]| { let d = m[0] * m[3] - m[2] * m[1]; [m[3] / d, -m[1] / d, -m[2] / d, m[0] / d] };
        let t180i = inv(t(std::f32::consts::PI));
        (0..n).map(|i| {
            let th = std::f32::consts::PI * i as f32 / (n - 1).max(1) as f32;
            let mut out = tiny_skia::Pixmap::new(side.max(1), side.max(1)).unwrap();
            if th.cos().abs() > 0.02 {
                let (src, m) = if th < std::f32::consts::FRAC_PI_2 { (&fp, t(th)) } else { (&bp, mul(t(th), t180i)) };
                let k = l / src.width().max(src.height()) as f32;
                let tr = tiny_skia::Transform::from_translate(-(src.width() as f32) / 2.0, -(src.height() as f32) / 2.0)
                    .post_scale(k, k)
                    .post_concat(tiny_skia::Transform::from_row(m[0], m[1], m[2], m[3], 0.0, 0.0))
                    .post_translate(side as f32 / 2.0, side as f32 / 2.0);
                let paint = tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bicubic, ..Default::default() };
                out.draw_pixmap(0, 0, src.as_ref(), &paint, tr, None);
            }
            let mut buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(side.max(1), side.max(1));
            buf.make_mut_bytes().copy_from_slice(out.data());
            slint::Image::from_rgba8_premultiplied(buf)
        }).collect()
    }

    // ---- Ordnersymbole (auch als KDBX-Gruppensymbol für KeePassXC) ----------------------------

    pub fn svg_png(svg: &str, size: u32) -> Option<Vec<u8>> {
        let tree = usvg::Tree::from_str(svg, options_fuer(svg)).ok()?;
        let mut pix = tiny_skia::Pixmap::new(size, size)?;
        let sz = tree.size();
        let f = (size as f32 / sz.width()).min(size as f32 / sz.height());
        let (dx, dy) = ((size as f32 - sz.width() * f) / 2.0, (size as f32 - sz.height() * f) / 2.0);
        resvg::render(&tree, tiny_skia::Transform::from_row(f, 0.0, 0.0, f, dx, dy), &mut pix.as_mut());
        pix.encode_png().ok()
    }

    /// Farbiges Banklogo (SVG-Datei) mittig in einem quadratischen PNG.
    pub fn logo_png(src: &str, size: u32) -> Option<Vec<u8>> {
        svg_png(&format!("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"448\" height=\"448\" viewBox=\"0 0 448 448\"><image xlink:href=\"{src}\" x=\"0\" y=\"144\" width=\"448\" height=\"160\" preserveAspectRatio=\"xMidYMid meet\"/></svg>"), size)
    }

    /// Eigenes Bild (PNG, JPEG, GIF, WebP oder SVG) als quadratisches PNG.
    pub fn image_png(bytes: &[u8], size: u32) -> Option<Vec<u8>> {
        use base64::Engine;
        let head = &bytes[..bytes.len().min(512)];
        let text = String::from_utf8_lossy(head).to_lowercase();
        if text.contains("<svg") || text.starts_with("<?xml") {
            let tree = usvg::Tree::from_data(bytes, options()).ok()?;
            let mut pix = tiny_skia::Pixmap::new(size, size)?;
            let sz = tree.size();
            let f = (size as f32 / sz.width()).min(size as f32 / sz.height());
            let (dx, dy) = ((size as f32 - sz.width() * f) / 2.0, (size as f32 - sz.height() * f) / 2.0);
            resvg::render(&tree, tiny_skia::Transform::from_row(f, 0.0, 0.0, f, dx, dy), &mut pix.as_mut());
            return pix.encode_png().ok();
        }
        let mime = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) { "image/png" } else if bytes.starts_with(&[0xFF, 0xD8]) { "image/jpeg" }
            else if bytes.starts_with(b"GIF8") { "image/gif" } else if bytes.len() > 12 && &bytes[8..12] == b"WEBP" { "image/webp" } else { return None };
        let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
        svg_png(&format!("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"256\" height=\"256\" viewBox=\"0 0 256 256\"><image xlink:href=\"data:{mime};base64,{b64}\" x=\"0\" y=\"0\" width=\"256\" height=\"256\" preserveAspectRatio=\"xMidYMid meet\"/></svg>"), size)
    }

    /// PNG-Daten als Slint-Bild.
    pub fn png_image(png: &[u8]) -> slint::Image {
        let Ok(pix) = tiny_skia::Pixmap::decode_png(png) else { return slint::Image::default() };
        let mut buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(pix.width(), pix.height());
        buf.make_mut_bytes().copy_from_slice(pix.data());
        slint::Image::from_rgba8_premultiplied(buf)
    }
}

#[cfg(all(test, any(windows, target_os = "linux")))]
mod schrift_tests {
    /// Nicht lateinische Zeichen kommen als Buchstaben an: Zwei verschiedene ergeben zwei verschiedene Bilder.
    #[test]
    fn japanisch_koreanisch_kyrillisch() {
        let bild = |s: &str| super::rasterize(&format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"60\" height=\"40\"><text x=\"5\" y=\"30\" font-family=\"Manrope\" font-size=\"28\">{s}</text></svg>"), 60, 40).unwrap();
        for (a, b) in [("保", "管"), ("보", "함"), ("Ж", "Ю")] {
            let (x, y) = (bild(a), bild(b));
            assert!(x.as_slice().iter().any(|p| p.a > 100), "{a} bleibt leer");
            assert!(x.as_slice() != y.as_slice(), "{a} und {b} sehen gleich aus (Ersatzkästchen)");
        }
    }
}
