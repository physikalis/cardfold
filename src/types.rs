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
}

pub const FIELD_KINDS: [&str; 14] = ["text", "multiline", "number", "pan", "expiry", "date", "secret", "password", "phone", "url", "email", "iban", "select", "boolean"];
pub const FIELD_GROUPS: [&str; 9] = ["card", "secrets", "account", "online", "emergency", "benefits", "login", "identity", "other"];

impl FieldDef {
    pub fn custom(key: &str, kind: &str) -> Self {
        FieldDef { key: key.into(), kind: kind.into(), group: "other".into(), label_key: None, custom_label: Some(key.into()),
                   protected: matches!(kind, "secret" | "password"), show_on_card: false, options: vec![], default_value: None }
    }
    pub fn from_json(j: &Value) -> Option<Self> {
        let s = |k: &str| j.get(k).and_then(Value::as_str).map(String::from);
        let kind = s("kind").filter(|k| FIELD_KINDS.contains(&k.as_str())).unwrap_or("text".into());
        let group = s("group").filter(|g| FIELD_GROUPS.contains(&g.as_str())).unwrap_or("other".into());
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
pub const INTERNAL_KEYS: [&str; 4] = [F_TYPE, F_DESIGN, EXTRA_FIELDS_KEY, F_BANKDATEN];

pub fn parse_extra_fields(json: Option<&str>) -> Vec<FieldDef> {
    let Some(s) = json.filter(|s| !s.trim().is_empty()) else { return vec![] };
    serde_json::from_str::<Value>(s).ok().and_then(|v| v.as_array().map(|a| a.iter().filter_map(FieldDef::from_json).collect())).unwrap_or_default()
}

/// Feld-Ikone (Material-Name) → Zeichen der eingebauten Ikonenschrift.
pub fn icon_names() -> &'static [&'static str] {
    &["credit_card", "account_balance", "badge", "card_membership", "health_and_safety", "key", "wifi", "verified", "sticky_note_2", "person", "directions_car", "local_library", "fitness_center", "shopping_bag", "flight", "school", "work", "home", "star", "lock"]
}
