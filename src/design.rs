//! Datenmodell eines Kartendesigns (wie lib/core/model/card_design.dart).
//! Gelesen und geschrieben als JSON im Feld „Cardfold Design“; dieselben
//! Schlüssel und Standardwerte wie die Flutter-Fassung.

use serde_json::{json, Map, Value};

macro_rules! named_enum {
    ($name:ident { $($v:ident = $s:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name { $($v),+ }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$v),+];
            pub fn name(self) -> &'static str { match self { $($name::$v => $s),+ } }
            pub fn parse(s: Option<&str>, fallback: $name) -> $name {
                match s { $(Some($s) => $name::$v,)+ _ => fallback }
            }
            pub fn index(self) -> i32 { Self::ALL.iter().position(|x| *x == self).unwrap_or(0) as i32 }
            pub fn from_index(i: i32) -> $name { *Self::ALL.get(i.max(0) as usize).unwrap_or(&Self::ALL[0]) }
        }
    };
}

named_enum!(ShapeKind { None = "none", Curve = "curve", Diagonal = "diagonal", Wave = "wave", Band = "band", Arc = "arc", Circle = "circle", Split = "split" });
named_enum!(PatternKind { None = "none", Guilloche = "guilloche", Carbon = "carbon", Dots = "dots", Lines = "lines", Waves = "waves", Grid = "grid", Brushed = "brushed" });
named_enum!(FinishKind { Matte = "matte", Gloss = "gloss", Metallic = "metallic", Holographic = "holographic", Plain = "plain" });
named_enum!(TextStyleKind { Embossed = "embossed", Printed = "printed" });
named_enum!(ChipKind { Gold = "gold", Silver = "silver", None = "none" });
named_enum!(NumberPlacement { Front = "front", Back = "back", None = "none" });
named_enum!(Orientation { Landscape = "landscape", Portrait = "portrait" });
// Mustertyp: Grundaufbau der Karte (wo Chip, Logo, Daten sitzen).
named_enum!(LayoutKind { Classic = "classic", Notch = "notch", PortraitBottom = "portraitBottom", Stacked = "stacked", BigLogo = "bigLogo" });
named_enum!(LogoPosition { TopLeft = "topLeft", TopRight = "topRight", BottomLeft = "bottomLeft", BottomRight = "bottomRight", Center = "center" });

#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    pub colors: Vec<u32>,
    pub angle: f64,
}

impl Gradient {
    pub fn solid(c: u32) -> Self { Gradient { colors: vec![c], angle: 0.0 } }
    pub fn is_solid(&self) -> bool { self.colors.len() == 1 }
    fn from_json(j: &Value) -> Self {
        let colors: Vec<u32> = j.get("colors").and_then(Value::as_array)
            .map(|a| a.iter().filter_map(parse_color).collect())
            .unwrap_or_default();
        Gradient {
            colors: if colors.is_empty() { vec![0xFF808080] } else { colors },
            angle: j.get("angle").and_then(Value::as_f64).unwrap_or(135.0),
        }
    }
    fn to_json(&self) -> Value { json!({"colors": self.colors.iter().map(|c| hex(*c)).collect::<Vec<_>>(), "angle": self.angle}) }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShapeLayer {
    pub kind: ShapeKind,
    pub fill: Gradient,
    pub position: f64,
    pub size: f64,
    pub mirror: bool,
    pub opacity: f64,
}

impl ShapeLayer {
    fn from_json(j: &Value) -> Self {
        ShapeLayer {
            kind: ShapeKind::parse(j.get("kind").and_then(Value::as_str), ShapeKind::None),
            fill: j.get("fill").map(Gradient::from_json).unwrap_or(Gradient::solid(0xFF808080)),
            position: num(j, "position", 0.5),
            size: num(j, "size", 0.5),
            mirror: j.get("mirror").and_then(Value::as_bool).unwrap_or(false),
            opacity: num(j, "opacity", 1.0),
        }
    }
    fn to_json(&self) -> Value {
        json!({"kind": self.kind.name(), "fill": self.fill.to_json(), "position": self.position,
               "size": self.size, "mirror": self.mirror, "opacity": self.opacity})
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PatternLayer {
    pub kind: PatternKind,
    pub color: u32,
    pub opacity: f64,
    pub scale: f64,
}

impl PatternLayer {
    fn from_json(j: &Value) -> Self {
        PatternLayer {
            kind: PatternKind::parse(j.get("kind").and_then(Value::as_str), PatternKind::None),
            color: j.get("color").and_then(parse_color).unwrap_or(0xFFFFFFFF),
            opacity: num(j, "opacity", 0.08),
            scale: num(j, "scale", 1.0),
        }
    }
    fn to_json(&self) -> Value {
        json!({"kind": self.kind.name(), "color": hex(self.color), "opacity": self.opacity, "scale": self.scale})
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CardDesign {
    pub id: String,
    pub name: String,
    pub base: Gradient,
    pub shapes: Vec<ShapeLayer>,
    pub pattern: Option<PatternLayer>,
    pub finish: FinishKind,
    pub text_style: TextStyleKind,
    pub text_color: u32,
    pub chip: ChipKind,
    pub contactless: bool,
    pub number_placement: NumberPlacement,
    pub orientation: Orientation,
    pub bank_logo_position: LogoPosition,
    pub background_image_ref: Option<String>,
    pub bank_logo_ref: Option<String>,
    pub network_logo_ref: Option<String>,
    /// Mustertyp (Standard: klassisch).
    pub layout: LayoutKind,
    /// Mustertyp der Rückseite, falls anders als vorn (z. B. vorn frei gesetzt, hinten Lesepfad wie „stacked“).
    pub back_layout: Option<LayoutKind>,
    /// Rückseite in anderem Format als die Vorderseite (z. B. vorn hoch, hinten quer).
    pub back_orientation: Option<Orientation>,
    /// Banklogo einfarbig in dieser Farbe (z. B. silbern).
    pub logo_tint: Option<u32>,
    /// Netzlogo einfarbig in dieser Farbe (z. B. gold).
    pub network_tint: Option<u32>,
    /// Akzentfarbe (Kartenkante, Motivlinien).
    pub accent: Option<u32>,
    /// Kurzer Zusatz zum Netz, z. B. „Debit“, „Débito“, „Credit“.
    pub network_label: Option<String>,
    /// Werbespruch unter dem Logo, z. B. „Das kann Bank“.
    pub tagline: Option<String>,
    /// Hinweis unten auf der Rückseite, z. B. „Fragen? ing.de“.
    pub back_note: Option<String>,
    /// Motiv: „globe“, „rings“, „stripes“, „corner“ oder „asset:logos/…svg“.
    pub motif: Option<String>,
    /// Nummernblöcke hinten mit Rahmen.
    pub number_boxes: bool,
    /// Getönte Logos silbrig-metallisch (Verlauf statt Flächenfarbe), z. B. DKB.
    pub metallic_logos: bool,
    /// Unterschriftsfeld auf der Rückseite (Standard: ja).
    pub signature_panel: bool,
    /// Freie Platzierung je Seite in mm, z. B. {"front": {"chip": [x, y], "network": [x, y, w, h],
    /// "hide": ["holder"]}, "back": {…}} (Schlüssel siehe card::Layout::apply_place).
    pub place: Option<Value>,
    /// Freie Flächen und Linien der Karte (Maße in mm, unter Muster, Glanz und Motiv), siehe [`Area`].
    pub areas: Vec<Area>,
}

/// Eine frei geformte Fläche oder Linie: {"d": "M0 0L20 0…Z", "fill": "#RRGGBB" oder {"colors": […], "angle": 90}
/// oder {"colors": […], "radial": [x, y, Radius]}, "stroke": "#RRGGBB", "strokeWidth": 0.3, "opacity": 0.8, "back": true}.
/// So steckt ein einfaches Kartenmotiv ganz in der Vorlage und braucht keine Datei.
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub d: String,
    pub fill: Option<Gradient>,
    pub radial: Option<[f64; 3]>,
    pub stroke: Option<u32>,
    pub stroke_width: f64,
    pub opacity: f64,
    pub back: bool,
}

impl Area {
    /// Vorlagen kommen auch aus importierten Paketen: nur Pfadzeichen, begrenzte Länge.
    fn from_json(j: &Value) -> Option<Self> {
        let d = j.get("d")?.as_str()?;
        let erlaubt = |c: char| c.is_ascii_digit() || matches!(c, ' ' | '.' | ',' | '-' | '+' | 'e' | 'E') || "MmLlHhVvCcSsQqTtAaZz".contains(c);
        if d.is_empty() || d.len() > 60_000 || !d.chars().all(erlaubt) { return None; }
        let fill = j.get("fill").filter(|v| !v.is_null()).map(|v| if v.is_object() { Gradient::from_json(v) } else { Gradient::solid(parse_color(v).unwrap_or(0xFF808080)) });
        let radial = j.get("fill").and_then(|v| v.get("radial")).and_then(Value::as_array)
            .and_then(|a| Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?]));
        Some(Area { d: d.into(), fill, radial, stroke: j.get("stroke").and_then(parse_color), stroke_width: num(j, "strokeWidth", 0.3),
            opacity: num(j, "opacity", 1.0), back: j.get("back").and_then(Value::as_bool).unwrap_or(false) })
    }
    fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("d".into(), json!(self.d));
        if let Some(g) = &self.fill {
            m.insert("fill".into(), match self.radial {
                Some(r) => json!({"colors": g.colors.iter().map(|c| hex(*c)).collect::<Vec<_>>(), "radial": r}),
                None if g.is_solid() => json!(hex(g.colors[0])),
                None => g.to_json(),
            });
        }
        if let Some(c) = self.stroke { m.insert("stroke".into(), json!(hex(c))); m.insert("strokeWidth".into(), json!(self.stroke_width)); }
        if self.opacity < 1.0 { m.insert("opacity".into(), json!(self.opacity)); }
        if self.back { m.insert("back".into(), json!(true)); }
        Value::Object(m)
    }
}

impl CardDesign {
    /// Neutrales Standarddesign, falls nichts gewählt ist.
    pub fn fallback() -> Self {
        CardDesign {
            id: "base.plain-slate".into(),
            name: "Schiefer".into(),
            base: Gradient { colors: vec![0xFF2C2C2A, 0xFF444441], angle: 135.0 },
            shapes: vec![],
            pattern: None,
            finish: FinishKind::Matte,
            text_style: TextStyleKind::Embossed,
            text_color: 0xFFF1EFE8,
            chip: ChipKind::Gold,
            contactless: true,
            number_placement: NumberPlacement::Front,
            orientation: Orientation::Landscape,
            bank_logo_position: LogoPosition::TopLeft,
            background_image_ref: None,
            bank_logo_ref: None,
            network_logo_ref: None,
            layout: LayoutKind::Classic,
            back_layout: None,
            back_orientation: None,
            logo_tint: None,
            network_tint: None,
            accent: None,
            network_label: None,
            tagline: None,
            back_note: None,
            motif: None,
            number_boxes: false,
            metallic_logos: false,
            signature_panel: true,
            place: None,
            areas: vec![],
        }
    }

    /// Format der Vorder- oder Rückseite.
    pub fn side_orientation(&self, back: bool) -> Orientation {
        if back { self.back_orientation.unwrap_or(self.orientation) } else { self.orientation }
    }

    pub fn from_json(j: &Value) -> Option<Self> {
        let o = j.as_object()?;
        let s = |k: &str| o.get(k).and_then(Value::as_str);
        Some(CardDesign {
            id: s("id").unwrap_or("custom").into(),
            name: s("name").unwrap_or("").into(),
            base: Gradient::from_json(o.get("base")?),
            shapes: o.get("shapes").and_then(Value::as_array)
                .map(|a| a.iter().take(2).map(ShapeLayer::from_json).collect()).unwrap_or_default(),
            pattern: o.get("pattern").filter(|p| !p.is_null()).map(PatternLayer::from_json),
            finish: FinishKind::parse(s("finish"), FinishKind::Matte),
            text_style: TextStyleKind::parse(s("textStyle"), TextStyleKind::Embossed),
            text_color: o.get("textColor").and_then(parse_color).unwrap_or(0xFFF1EFE8),
            chip: ChipKind::parse(s("chip"), ChipKind::Gold),
            contactless: o.get("contactless").and_then(Value::as_bool).unwrap_or(true),
            number_placement: NumberPlacement::parse(s("numberPlacement"), NumberPlacement::Front),
            orientation: Orientation::parse(s("orientation"), Orientation::Landscape),
            bank_logo_position: LogoPosition::parse(s("bankLogoPosition").or(s("logoPosition")), LogoPosition::TopLeft),
            background_image_ref: s("backgroundImageRef").map(Into::into),
            bank_logo_ref: s("bankLogoRef").map(Into::into),
            network_logo_ref: s("networkLogoRef").map(Into::into),
            layout: LayoutKind::parse(s("layout"), LayoutKind::Classic),
            back_layout: s("backLayout").map(|v| LayoutKind::parse(Some(v), LayoutKind::Classic)),
            back_orientation: s("backOrientation").map(|v| Orientation::parse(Some(v), Orientation::Landscape)),
            logo_tint: o.get("logoTint").or_else(|| o.get("bankLogoTint")).and_then(parse_color),
            network_tint: o.get("networkTint").and_then(parse_color),
            accent: o.get("accentColor").and_then(parse_color),
            network_label: s("networkLabel").map(Into::into),
            tagline: s("tagline").map(Into::into),
            back_note: s("backNote").map(Into::into),
            motif: s("motif").map(Into::into),
            number_boxes: o.get("numberBoxes").and_then(Value::as_bool).unwrap_or(false),
            metallic_logos: o.get("metallicLogos").and_then(Value::as_bool).unwrap_or(false),
            signature_panel: o.get("signaturePanel").and_then(Value::as_bool).unwrap_or(true),
            place: o.get("place").filter(|v| v.is_object()).cloned(),
            areas: o.get("areas").and_then(Value::as_array).map(|a| a.iter().take(400).filter_map(Area::from_json).collect()).unwrap_or_default(),
        })
    }

    pub fn parse(text: &str) -> Option<Self> {
        serde_json::from_str::<Value>(text).ok().as_ref().and_then(Self::from_json)
    }

    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("id".into(), json!(self.id));
        m.insert("name".into(), json!(self.name));
        m.insert("base".into(), self.base.to_json());
        m.insert("shapes".into(), Value::Array(self.shapes.iter().map(ShapeLayer::to_json).collect()));
        if let Some(p) = &self.pattern { m.insert("pattern".into(), p.to_json()); }
        m.insert("finish".into(), json!(self.finish.name()));
        m.insert("textStyle".into(), json!(self.text_style.name()));
        m.insert("textColor".into(), json!(hex(self.text_color)));
        m.insert("chip".into(), json!(self.chip.name()));
        m.insert("contactless".into(), json!(self.contactless));
        m.insert("numberPlacement".into(), json!(self.number_placement.name()));
        m.insert("orientation".into(), json!(self.orientation.name()));
        m.insert("bankLogoPosition".into(), json!(self.bank_logo_position.name()));
        if let Some(v) = &self.background_image_ref { m.insert("backgroundImageRef".into(), json!(v)); }
        if let Some(v) = &self.bank_logo_ref { m.insert("bankLogoRef".into(), json!(v)); }
        if let Some(v) = &self.network_logo_ref { m.insert("networkLogoRef".into(), json!(v)); }
        if self.layout != LayoutKind::Classic { m.insert("layout".into(), json!(self.layout.name())); }
        if let Some(b) = self.back_layout { m.insert("backLayout".into(), json!(b.name())); }
        if let Some(v) = self.back_orientation { m.insert("backOrientation".into(), json!(v.name())); }
        if let Some(v) = self.logo_tint { m.insert("logoTint".into(), json!(hex(v))); }
        if let Some(v) = self.network_tint { m.insert("networkTint".into(), json!(hex(v))); }
        if let Some(v) = self.accent { m.insert("accentColor".into(), json!(hex(v))); }
        for (k, v) in [("networkLabel", &self.network_label), ("tagline", &self.tagline), ("backNote", &self.back_note), ("motif", &self.motif)] {
            if let Some(v) = v { m.insert(k.into(), json!(v)); }
        }
        if self.number_boxes { m.insert("numberBoxes".into(), json!(true)); }
        if self.metallic_logos { m.insert("metallicLogos".into(), json!(true)); }
        if !self.signature_panel { m.insert("signaturePanel".into(), json!(false)); }
        if let Some(p) = &self.place { m.insert("place".into(), p.clone()); }
        if !self.areas.is_empty() { m.insert("areas".into(), Value::Array(self.areas.iter().map(Area::to_json).collect())); }
        Value::Object(m)
    }

    pub fn to_json_string(&self) -> String { self.to_json().to_string() }
}

fn num(j: &Value, k: &str, d: f64) -> f64 { j.get(k).and_then(Value::as_f64).unwrap_or(d) }

/// Farbe als „#AARRGGBB“ oder „#RRGGBB“ (dann deckend) oder Zahl.
pub fn parse_color(v: &Value) -> Option<u32> {
    if let Some(n) = v.as_u64() { return Some(n as u32); }
    let s = v.as_str()?.trim_start_matches('#');
    let s = if s.len() == 6 { format!("FF{s}") } else { s.to_string() };
    u32::from_str_radix(&s, 16).ok()
}

pub fn hex(c: u32) -> String { format!("#{c:08X}") }
