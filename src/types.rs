//! Kartentypen und Felder (wie card_type.dart / builtin_types.dart).
//! Die eingebauten Typen stammen unverändert aus der Flutter-Fassung (JSON-Export).

use serde_json::{json, Map, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct FieldDef {
    pub key: String,
    pub kind: String,
    pub group: String,
    pub label_key: Option<String>,
    pub custom_label: Option<String>,
    pub protected: bool,
    pub show_on_card: bool,
    pub options: Vec<String>,
    pub default_value: Option<String>,
    /// Kopierknopf unter der offenen Karte (Vorgabe: wie „Auf Karte“).
    pub copy: Option<bool>,
}

pub const FIELD_KINDS: [&str; 18] = ["text", "multiline", "number", "pan", "expiry", "date", "secret", "password", "phone", "url", "email", "iban", "select", "boolean",
    "username", "link", "bic", "select_free"];

/// Feldtypen im Kartentyp-Editor, gruppiert: (Gruppe, Feldtyp).
pub const KIND_MENU: [(&str, &str); 18] = [
    ("browser", "username"), ("browser", "password"), ("browser", "url"),
    ("general", "text"), ("general", "multiline"), ("general", "number"), ("general", "date"), ("general", "email"), ("general", "phone"), ("general", "link"), ("general", "secret"),
    ("card", "pan"), ("card", "expiry"), ("card", "iban"), ("card", "bic"), ("card", "select"), ("card", "select_free"), ("card", "boolean"),
];

/// Gruppen in der Reihenfolge ihres ersten Feldes (eigene Gruppen eingeschlossen).
pub fn group_order(fields: &[FieldDef]) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for f in fields { if !v.contains(&f.group) { v.push(f.group.clone()); } }
    v
}
pub const FIELD_GROUPS: [&str; 12] = ["card", "secrets", "account", "online", "emergency", "benefits", "login", "identity", "front", "back", "eid", "other"];

impl FieldDef {
    /// Bekommt das Feld einen Kopierknopf unter der Karte?
    pub fn copy_below(&self) -> bool { self.copy.unwrap_or(self.show_on_card) }

    pub fn custom(key: &str, kind: &str) -> Self {
        FieldDef { key: key.into(), kind: kind.into(), group: "other".into(), label_key: None, custom_label: Some(key.into()),
                   protected: matches!(kind, "secret" | "password"), show_on_card: false, options: vec![], default_value: None, copy: None }
    }
    pub fn from_json(j: &Value) -> Option<Self> {
        let s = |k: &str| j.get(k).and_then(Value::as_str).map(String::from);
        let kind = s("kind").filter(|k| FIELD_KINDS.contains(&k.as_str())).unwrap_or("text".into());
        let group = s("group").filter(|g| !g.trim().is_empty()).unwrap_or("other".into());
        Some(FieldDef {
            key: s("key")?,
            kind,
            group,
            label_key: s("labelKey"),
            custom_label: s("customLabel"),
            protected: j.get("protected").and_then(Value::as_bool).unwrap_or(false),
            show_on_card: j.get("showOnCard").and_then(Value::as_bool).unwrap_or(false),
            options: j.get("options").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default(),
            default_value: s("defaultValue"),
            copy: j.get("copyBelow").and_then(Value::as_bool),
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("key".into(), json!(self.key));
        m.insert("kind".into(), json!(self.kind));
        m.insert("group".into(), json!(self.group));
        if let Some(v) = &self.label_key { m.insert("labelKey".into(), json!(v)); }
        if let Some(v) = &self.custom_label { m.insert("customLabel".into(), json!(v)); }
        m.insert("protected".into(), json!(self.protected));
        m.insert("showOnCard".into(), json!(self.show_on_card));
        if !self.options.is_empty() { m.insert("options".into(), json!(self.options)); }
        if let Some(v) = &self.default_value { m.insert("defaultValue".into(), json!(v)); }
        if let Some(v) = self.copy { m.insert("copyBelow".into(), json!(v)); }
        Value::Object(m)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CardType {
    pub id: String,
    pub name_key: Option<String>,
    pub custom_name: Option<String>,
    pub icon: String,
    pub built_in: bool,
    pub is_payment_card: bool,
    pub show_as_card: bool,
    pub default_design_id: Option<String>,
    pub fields: Vec<FieldDef>,
    /// Tag, den neue Einträge dieses Typs bekommen (z. B. „Bankkarte“).
    pub new_tag: Option<String>,
    /// Eigene Vorwarnzeit in Tagen; `None` = wie in den Einstellungen.
    pub warn_days: Option<i64>,
}

impl CardType {
    pub fn field(&self, key: &str) -> Option<&FieldDef> { self.fields.iter().find(|f| f.key == key) }

    pub fn from_json(j: &Value) -> Option<Self> {
        let s = |k: &str| j.get(k).and_then(Value::as_str).map(String::from);
        Some(CardType {
            id: s("id")?,
            name_key: s("nameKey"),
            custom_name: s("customName"),
            icon: s("icon").unwrap_or("credit_card".into()),
            built_in: j.get("builtIn").and_then(Value::as_bool).unwrap_or(false),
            is_payment_card: j.get("isPaymentCard").and_then(Value::as_bool).unwrap_or(false),
            show_as_card: j.get("showAsCard").and_then(Value::as_bool).unwrap_or(true),
            default_design_id: s("defaultDesignId"),
            fields: j.get("fields").and_then(Value::as_array).map(|a| a.iter().filter_map(FieldDef::from_json).collect()).unwrap_or_default(),
            new_tag: s("newEntryTag").filter(|t| !t.trim().is_empty()),
            warn_days: j.get("warnDays").and_then(Value::as_i64),
        })
    }

    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("id".into(), json!(self.id));
        if let Some(v) = &self.name_key { m.insert("nameKey".into(), json!(v)); }
        if let Some(v) = &self.custom_name { m.insert("customName".into(), json!(v)); }
        m.insert("icon".into(), json!(self.icon));
        m.insert("builtIn".into(), json!(self.built_in));
        m.insert("isPaymentCard".into(), json!(self.is_payment_card));
        m.insert("showAsCard".into(), json!(self.show_as_card));
        if let Some(v) = &self.default_design_id { m.insert("defaultDesignId".into(), json!(v)); }
        m.insert("fields".into(), Value::Array(self.fields.iter().map(FieldDef::to_json).collect()));
        if let Some(v) = &self.new_tag { m.insert("newEntryTag".into(), json!(v)); }
        if let Some(v) = self.warn_days { m.insert("warnDays".into(), json!(v)); }
        Value::Object(m)
    }
}

pub fn builtin_types() -> &'static [CardType] {
    static T: std::sync::OnceLock<Vec<CardType>> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        serde_json::from_str::<Value>(include_str!("../data/builtin_types.json")).ok()
            .and_then(|v| v.as_array().map(|a| a.iter().filter_map(CardType::from_json).collect()))
            .unwrap_or_default()
    })
}

pub fn builtin_type(id: &str) -> Option<&'static CardType> { builtin_types().iter().find(|t| t.id == id) }

/// Eigene Zusatzfelder eines Eintrags (JSON im Feld „Cardfold Fields“).
pub const EXTRA_FIELDS_KEY: &str = "Cardfold Fields";
pub const F_TYPE: &str = "Cardfold Type";
pub const F_DESIGN: &str = "Cardfold Design";
/// Merkmal eines abgelehnten Hinweises „Aktualisierte Daten verfügbar“.
pub const F_BANKDATEN: &str = "Cardfold Bankdaten";
/// Allzweckkarte: welche Felder nicht auf die Karte kommen und wie viele Spalten (JSON {"off":[…],"cols":0|1|2}).
pub const F_LAYOUT: &str = "Cardfold Layout";
pub const INTERNAL_KEYS: [&str; 5] = [F_TYPE, F_DESIGN, EXTRA_FIELDS_KEY, F_BANKDATEN, F_LAYOUT];

/// Anordnung der Allzweckkarte aus dem Eintrag: (Felder nicht auf der Karte, Spalten 0 = automatisch).
pub fn general_layout(get: Option<&str>) -> (Vec<String>, u8) {
    let Some(v) = get.and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok()) else { return (vec![], 0) };
    let off = v["off"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    (off, v["cols"].as_u64().unwrap_or(0).min(2) as u8)
}

pub fn general_layout_json(off: &[String], cols: u8) -> String { serde_json::json!({ "off": off, "cols": cols }).to_string() }

pub fn parse_extra_fields(json: Option<&str>) -> Vec<FieldDef> {
    let Some(s) = json.filter(|s| !s.trim().is_empty()) else { return vec![] };
    serde_json::from_str::<Value>(s).ok().and_then(|v| v.as_array().map(|a| a.iter().filter_map(FieldDef::from_json).collect())).unwrap_or_default()
}

/// Feld-Ikone (Material-Name) → Zeichen der eingebauten Ikonenschrift.
pub fn icon_names() -> &'static [&'static str] {
    &["credit_card", "account_balance", "badge", "card_membership", "health_and_safety", "key", "wifi", "verified", "sticky_note_2", "person", "directions_car", "local_library", "fitness_center", "shopping_bag", "flight", "school", "work", "home", "star", "lock"]
}
