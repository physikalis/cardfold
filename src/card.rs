//! Kartengrafik: Geometrie, Stilregeln, Textplanung und SVG – Eins-zu-eins-Port
//! von card_geometry.dart, card_style.dart, card_text_plan.dart und
//! svg_export.dart. Gezeichnet wird die SVG mit resvg (Kredit + Manrope geladen),
//! dadurch sehen Rust- und Flutter-Fassung gleich aus.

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

pub struct Layout {
    pub portrait: bool,
    pub width: f64,
    pub height: f64,
    pub chip: MmRect,
    pub cl_cx: f64, pub cl_cy: f64, pub cl_h: f64,
    pub text_left: f64, pub text_right: f64,
    pub number_baseline: f64, pub number_two_lines: bool, pub number_line_gap: f64,
    pub number_emb_size: f64, pub number_print_size: f64, pub number_emb_width: f64, pub number_max_width: f64,
    pub expiry_baseline: f64, pub expiry_label_x: f64, pub expiry_date_x: f64,
    pub valid_from_label_x: f64, pub valid_from_date_x: f64,
    pub holder_baseline: f64, pub holder_max_width: f64,
    pub network_baseline: f64, pub network_max_width: f64,
    pub network_logo_box: MmRect,
    pub stripe: MmRect, pub signature_panel: MmRect, pub cvv_box: MmRect,
    pub back_text_x: f64, pub back_text_max_width: f64,
    pub back_number_baseline: f64, pub back_holder_baseline: f64, pub back_expiry_baseline: f64,
    pub back_expiry_label_x: f64, pub back_expiry_date_x: f64, pub back_footer_baseline: f64,
}

pub static LANDSCAPE: Layout = Layout {
    portrait: false, width: WIDTH_MM, height: HEIGHT_MM,
    chip: MmRect::new(9.8, 18.0, 11.0, 9.0),
    cl_cx: 9.8 + 11.0 + 4.6, cl_cy: 18.0 + 4.5, cl_h: 7.0,
    text_left: 8.0, text_right: WIDTH_MM - 6.5,
    number_baseline: 33.4, number_two_lines: false, number_line_gap: 0.0,
    number_emb_size: 5.4, number_print_size: 4.1, number_emb_width: 66.0, number_max_width: 66.0,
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
};

pub static PORTRAIT: Layout = Layout {
    portrait: true, width: HEIGHT_MM, height: WIDTH_MM,
    chip: MmRect::new(HEIGHT_MM - 18.0 - 9.0, 9.8, 9.0, 11.0),
    cl_cx: HEIGHT_MM - 18.0 + 5.6, cl_cy: 9.8 + 5.5, cl_h: 6.4,
    text_left: 6.5, text_right: HEIGHT_MM - 6.0,
    number_baseline: 52.0, number_two_lines: true, number_line_gap: 6.4,
    number_emb_size: 5.0, number_print_size: 4.0, number_emb_width: 30.0, number_max_width: 40.0,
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
};

impl Layout {
    pub fn of(d: &CardDesign) -> &'static Layout {
        if d.orientation == Orientation::Portrait { &PORTRAIT } else { &LANDSCAPE }
    }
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
    /// Welches Eintragsfeld dieser Text zeigt (für Antippen = Kopieren).
    key: Option<&'static str>,
}

impl Run {
    fn new(text: impl Into<String>, x: f64, baseline: f64, size: f64) -> Run {
        Run { text: text.into(), x, baseline, size, mono: false, weight: 400, italic: false, ls: 0.0, align: Align::Left,
              max_width: None, exact_width: None, emboss: false, color: None, opacity: 1.0, key: None }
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

struct Planner<'a> { d: &'a CardDesign, f: &'a Face, embossed: bool, l: &'static Layout, runs: Vec<Run> }

impl Planner<'_> {
    fn front(&mut self, with_issuer: bool, with_network: bool) {
        let (d, f, l) = (self.d, self.f, self.l);
        let np = d.number_placement;
        let data_front = l.shows_holder_on_front(np);
        let pos = d.bank_logo_position;
        if with_issuer && has(&f.issuer) {
            let a = l.issuer_anchor(pos, data_front);
            self.runs.push(Run::new(f.issuer.clone().unwrap(), a.x, a.baseline, 3.6).w(700).al(a.align).max(a.max_width).op(0.95));
        }
        if has(&f.product) {
            let a = l.product_anchor(pos, data_front);
            self.runs.push(Run::new(f.product.as_ref().unwrap().to_uppercase(), a.x, a.baseline, 2.3).w(600).ls(0.14).al(a.align).max(a.max_width).op(0.85));
        }
        if np == NumberPlacement::Front {
            self.number(l.text_left, l.number_baseline);
            self.expiry_blocks(l.expiry_baseline, l.expiry_label_x, l.expiry_date_x, true);
        }
        if data_front { self.holder(l.text_left, l.holder_baseline_for(pos), l.holder_max_width); }
        if with_network { self.wordmark(l.network_baseline, 1.0, l.network_max_width); }
    }

    fn back(&mut self, with_network: bool) {
        let (d, f, l) = (self.d, self.f, self.l);
        let (sp, cbx) = (l.signature_panel, l.cvv_box);
        self.runs.push(Run::new("AUTHORIZED SIGNATURE", sp.left, sp.bottom() + 1.7, 1.3).w(600).ls(0.12).op(0.75));
        self.runs.push(Run::new("CVV", cbx.left, cbx.top - 0.7, 1.5).w(700).op(0.75).k("CVV"));
        if let Some(cvv) = f.display_cvv() {
            let mut r = Run::new(cvv, cbx.left + 2.0, cbx.top + cbx.height / 2.0 + 1.2, 3.4).w(600).ls(0.25).max(cbx.width - 3.0).k("CVV");
            r.italic = true;
            r.color = Some(0xFF1A1A1A);
            self.runs.push(r);
        }
        if d.number_placement != NumberPlacement::Front {
            if d.number_placement == NumberPlacement::Back { self.number(l.back_text_x, l.back_number_baseline); }
            self.holder(l.back_text_x, l.back_holder_baseline, l.back_text_max_width);
            self.expiry_blocks(l.back_expiry_baseline, l.back_expiry_label_x, l.back_expiry_date_x, false);
        }
        if has(&f.issuer) {
            let mw = if l.portrait { l.back_text_max_width - 12.0 } else { l.back_text_max_width };
            self.runs.push(Run::new(f.issuer.clone().unwrap(), l.back_text_x, l.back_footer_baseline, 2.1).w(600).max(mw).op(0.75));
        }
        if with_network { self.wordmark(l.back_footer_baseline, 0.6, l.network_max_width); }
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
                self.runs.push(Run::new(line.clone(), x, y, l.number_print_size).w(500).ls(0.35).max(l.number_max_width).k("Card Number"));
            }
        }
    }

    fn holder(&mut self, x: f64, baseline: f64, max_width: f64) {
        if !has(&self.f.holder) { return; }
        let h = self.f.holder.as_ref().unwrap().to_uppercase();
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
        for (i, w) in ["VALID", word].iter().enumerate() {
            self.runs.push(Run::new(*w, label_x, baseline - if i == 0 { 1.5 } else { 0.0 }, 1.35).w(700).ls(0.05).op(0.8).k(key));
        }
        if self.embossed {
            self.runs.push(Run::new(date, date_x, baseline, 3.4).mono().w(600).ls(0.1).emb().k(key));
        } else {
            self.runs.push(Run::new(date, date_x, baseline, 3.0).w(500).ls(0.2).k(key));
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
#[derive(Clone, Default)]
pub struct Logos { pub bank: Option<String>, pub network: Option<String> }

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

struct Svg<'a> {
    d: &'a CardDesign, face: &'a Face, back: bool, embossed: bool, l: &'static Layout,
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

    fn chip(&mut self) {
        let ch = self.l.chip;
        let (colors, line) = chip_colors(self.d.chip);
        let geo = format!("width=\"{}\" height=\"{}\" rx=\"{}\"", n2(ch.width), n2(ch.height), n2(CHIP_RADIUS));
        let _ = write!(self.body, "<rect x=\"{}\" y=\"{}\" {geo} fill=\"#000\" fill-opacity=\".22\"/>", n2(ch.left + 0.08), n2(ch.top + 0.12));
        let stops: Vec<(f64, u32)> = CHIP_STOPS.iter().copied().zip(colors).collect();
        let gid = self.linear(gradient_line(135.0, ch.left, ch.top, ch.width, ch.height), &stops);
        let at = format!("x=\"{}\" y=\"{}\" {geo}", n2(ch.left), n2(ch.top));
        let _ = write!(self.body, "<rect {at} fill=\"url(#{gid})\"/>");
        let _ = write!(self.body, "<path d=\"{}\" fill=\"none\" stroke=\"{}\"{} stroke-width=\".16\"/>",
            chip_contact_lines(ch, self.l.portrait).to_svg(), rgb_hex(line), Self::attr("stroke-opacity", opacity(line)));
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
        let _ = write!(self.body, "<rect {} fill=\"url(#{sg})\"/>", Self::bx(st, 0.0));
        let (sp, cbx) = (l.signature_panel, l.cvv_box);
        let _ = write!(self.body, "<rect {} fill=\"{}\"/>", Self::bx(sp, 0.4), rgb_hex(SIGNATURE_PANEL));
        let hatch = self.id();
        // Quadratische Kachel mit 45°-Diagonale „/“ und den Eckstücken der Nachbarlinien: ergibt durchgehende Schraffur.
        let (s, e) = (SIGNATURE_HATCH_STEP, SIGNATURE_HATCH_STEP * 0.5);
        let _ = write!(self.defs, "<pattern id=\"{hatch}\" patternUnits=\"userSpaceOnUse\" width=\"{0}\" height=\"{0}\" x=\"{1}\" y=\"{2}\"><path d=\"M0 {0}L{0} 0M-{3} {3}L{3} -{3}M{4} {5}L{5} {4}\" stroke=\"{6}\" stroke-width=\".32\"/></pattern>",
            n2(s), n2(sp.left), n2(sp.top), n2(e), n2(s - e), n2(s + e), rgb_hex(SIGNATURE_HATCH));
        let _ = write!(self.body, "<rect {} fill=\"url(#{hatch})\"/>", Self::bx(sp, 0.4));
        let _ = write!(self.body, "<rect {} fill=\"#fff\"/>", Self::bx(cbx, 0.4));
    }

    fn text(&mut self, r: &Run) {
        if r.text.is_empty() { return; }
        let glyphs = r.text.chars().count();
        let fam = if r.mono { "Kredit" } else { "Manrope" };
        let mut b = format!("<text x=\"{}\" y=\"{}\" font-family=\"{fam}\" font-size=\"{}\"", n2(r.x), n2(r.baseline), n2(r.size));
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
            self.ensure_emboss_defs();
            let _ = write!(b, " fill=\"url(#t)\" filter=\"url(#e)\"{}", Self::attr("fill-opacity", a));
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
        for (i, c) in tip.iter().enumerate() {
            let _ = write!(self.defs, "<stop offset=\"{}\" stop-color=\"{}\"/>", n2([0.0, 0.5, 1.0][i]), rgb_hex(*c));
        }
        self.defs.push_str("</linearGradient>");
        let _ = write!(self.defs, "<filter id=\"e\" x=\"-.05\" y=\"-.3\" width=\"1.1\" height=\"1.6\"><feOffset in=\"SourceAlpha\" dx=\"{}\" dy=\"{}\"/><feGaussianBlur stdDeviation=\"{}\"/><feColorMatrix values=\"0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 {} 0\" result=\"s\"/><feOffset in=\"SourceAlpha\" dx=\"{}\" dy=\"{}\"/><feColorMatrix values=\"0 0 0 0 1 0 0 0 0 1 0 0 0 0 1 0 0 0 {} 0\" result=\"l\"/><feMerge><feMergeNode in=\"s\"/><feMergeNode in=\"l\"/><feMergeNode in=\"SourceGraphic\"/></feMerge></filter>",
            n3(0.11), n3(0.13), n3(0.05), n3(0.55), n3(-0.07), n3(-0.07), n3(0.45));
    }

    fn logo(&mut self, path: &str, b: MmRect, align: Align) { self.logo_tinted(path, b, align, None); }

    /// Logo, auf Wunsch einfarbig: Jede deckende Fläche bekommt die Farbe `tint` (Form bleibt, Farben verschwinden).
    fn logo_tinted(&mut self, path: &str, b: MmRect, align: Align, tint: Option<u32>) {
        let par = match align { Align::Left => "xMinYMid", Align::Center => "xMidYMid", Align::Right => "xMaxYMid" };
        let filter = match tint {
            Some(c) => {
                let _ = write!(self.body, "<filter id=\"logotint\" x=\"0\" y=\"0\" width=\"1\" height=\"1\" color-interpolation-filters=\"sRGB\"><feFlood flood-color=\"#{:06X}\" flood-opacity=\"{}\"/><feComposite in2=\"SourceAlpha\" operator=\"in\"/></filter>",
                    c & 0xFFFFFF, n2(((c >> 24) & 0xFF) as f64 / 255.0));
                " filter=\"url(#logotint)\""
            }
            None => "",
        };
        let _ = write!(self.body, "<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"{par} meet\"{filter} href=\"{}\"/>",
            n2(b.left), n2(b.top), n2(b.width), n2(b.height), esc(&path.replace('\\', "/")));
    }
}

/// SVG einer Kartenseite (viewBox in mm). [style] überschreibt den Schriftstil (globaler Schalter).
/// Welches Feld liegt an der angetippten Stelle? fx, fy: Anteil der Kartenbreite/-höhe (0…1).
/// Liefert den Eintragsschlüssel („Card Number“, „Cardholder“, „Expiry“, „Valid From“, „CVV“) oder None (= umdrehen).
pub fn field_at(d: &CardDesign, face: &Face, back: bool, style: Option<TextStyleKind>, fx: f64, fy: f64) -> Option<&'static str> {
    let l = Layout::of(d);
    let embossed = style.unwrap_or(d.text_style) == TextStyleKind::Embossed;
    let mut p = Planner { d, f: face, embossed, l, runs: vec![] };
    if back { p.back(false); } else { p.front(false, false); }
    let (x, y) = (fx * l.width, fy * l.height);
    const PAD: f64 = 1.6;
    let mut zones: Vec<(&'static str, MmRect)> = p.runs.iter().filter_map(|r| {
        let key = r.key?;
        let n = r.text.chars().count() as f64;
        let est = n * r.size * if r.mono { 0.62 } else { 0.58 } + r.ls * n;
        let w = r.exact_width.map(|e| e + r.size * 0.62).unwrap_or(est);
        let w = r.max_width.map_or(w, |m| w.min(m));
        let left = match r.align { Align::Left => r.x, Align::Right => r.x - w, Align::Center => r.x - w / 2.0 };
        Some((key, MmRect::new(left - PAD, r.baseline - r.size * 0.8 - PAD, w + 2.0 * PAD, r.size * 1.05 + 2.0 * PAD)))
    }).collect();
    if back && has(&face.cvv) { let c = l.cvv_box; zones.push(("CVV", MmRect::new(c.left - PAD, c.top - 2.5, c.width + 2.0 * PAD, c.height + 2.5 + PAD))); }
    zones.iter().filter(|(_, r)| x >= r.left && x <= r.right() && y >= r.top && y <= r.bottom())
        .min_by(|a, b| {
            let d = |r: &MmRect| (r.cx() - x).powi(2) + (r.cy() - y).powi(2);
            d(&a.1).total_cmp(&d(&b.1))
        }).map(|(k, _)| *k)
}

pub fn design_to_svg(d: &CardDesign, face: &Face, back: bool, style: Option<TextStyleKind>, logos: &Logos, background: Option<&str>) -> String {
    let l = Layout::of(d);
    let embossed = style.unwrap_or(d.text_style) == TextStyleKind::Embossed;
    let mut s = Svg { d, face, back, embossed, l, defs: String::new(), body: String::new(), n: 0, emboss_defs: false };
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
    if let Some(p) = d.pattern.as_ref().filter(|p| p.kind != PatternKind::None && p.opacity > 0.0) {
        let id = s.tile(&pattern_tile(p.kind, p.scale), p.color);
        s.rect(&format!("fill=\"url(#{id})\""), p.opacity * opacity(p.color));
    }
    s.finish();
    if back {
        s.back_furniture();
    } else {
        if d.chip != ChipKind::None { s.chip(); }
        if d.contactless {
            let _ = write!(s.body, "<path d=\"{}\" fill=\"none\" stroke=\"{}\"{} stroke-width=\"{}\" stroke-linecap=\"round\"/>",
                contactless_arcs(l.cl_cx, l.cl_cy, l.cl_h).to_svg(), rgb_hex(d.text_color), Svg::attr("stroke-opacity", opacity(d.text_color) * 0.9), n2(CONTACTLESS_STROKE));
        }
    }
    let inset = EDGE_WIDTH / 2.0;
    let _ = write!(s.body, "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"none\" stroke=\"#fff\"{} stroke-width=\"{}\"/>",
        n2(inset), n2(inset), n2(l.width - 2.0 * inset), n2(l.height - 2.0 * inset), n2(CORNER_MM - inset), Svg::attr("stroke-opacity", opacity(EDGE_HIGHLIGHT)), n2(EDGE_WIDTH));

    let mut p = Planner { d, f: face, embossed, l, runs: vec![] };
    if back { p.back(logos.network.is_none()); } else { p.front(logos.bank.is_none(), logos.network.is_none()); }
    for r in &p.runs { s.text(r); }

    let data_front = l.shows_holder_on_front(d.number_placement);
    if !back {
        if let Some(b) = &logos.bank { s.logo_tinted(b, l.logo_box(d.bank_logo_position, data_front), Layout::logo_align(d.bank_logo_position), d.bank_logo_tint); }
        if let Some(n) = &logos.network { s.logo(n, l.network_logo_box, Align::Right); }
    } else if let Some(n) = &logos.network {
        s.logo(n, MmRect::new(l.text_right - 12.0, l.back_footer_baseline - 4.6, 12.0, 6.0), Align::Right);
    }
    s.body.push_str("</g>");

    let _ = s.back;
    let _ = s.face;
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"><defs><clipPath id=\"c\"><rect width=\"{w}\" height=\"{h}\" rx=\"{}\"/></clipPath>{}</defs>{}</svg>",
        n2(CORNER_MM), s.defs, s.body, w = n2(l.width), h = n2(l.height))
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

    fn options() -> &'static usvg::Options<'static> {
        static OPT: OnceLock<usvg::Options<'static>> = OnceLock::new();
        OPT.get_or_init(|| {
            let mut o = usvg::Options::default();
            let db = o.fontdb_mut();
            for data in [&include_bytes!("../ui/fonts/Kredit.otf")[..], &include_bytes!("../ui/fonts/Manrope-Variable.ttf")[..]] {
                db.load_font_data(data.to_vec());
            }
            // Ausweichschrift für Zeichen, die Kredit/Manrope nicht haben (z. B. •).
            for f in ["C:/Windows/Fonts/segoeui.ttf", "C:/Windows/Fonts/arial.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/system/fonts/Roboto-Regular.ttf"] {
                if let Ok(data) = std::fs::read(f) { db.load_font_data(data); break; }
            }
            db.set_sans_serif_family("Manrope");
            db.set_monospace_family("Kredit");
            o
        })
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
            let lum = 0.299 * un(p.r) + 0.587 * un(p.g) + 0.114 * un(p.b);
            (p.a as f32 * ((255.0 - lum) * 1.8).min(255.0) / 255.0).round() as u8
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

    pub fn rasterize(svg: &str, w: u32, h: u32) -> Option<slint::SharedPixelBuffer<slint::Rgba8Pixel>> {
        let tree = usvg::Tree::from_str(svg, options()).ok()?;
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
        let (w, h) = card_size_px(landscape_w, d.orientation);
        match rasterize(&svg, w.round() as u32, h.round() as u32) {
            Some(buf) => slint::Image::from_rgba8_premultiplied(buf),
            None => slint::Image::default(),
        }
    }


    // ---- Ordnersymbole (auch als KDBX-Gruppensymbol für KeePassXC) ----------------------------

    fn svg_png(svg: &str, size: u32) -> Option<Vec<u8>> {
        let tree = usvg::Tree::from_str(svg, options()).ok()?;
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
