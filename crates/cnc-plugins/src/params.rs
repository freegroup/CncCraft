//! The values a plugin asks for: what the properties panel shows, and what `draw` is given.

use crate::Problem;
use serde::Deserialize;

pub use shape_edit::{Value, Values};

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Int,
    Number,
    /// Millimetres.
    Length,
    /// Degrees.
    Angle,
    Bool,
    Text,
    Choice,
}

impl Kind {
    pub fn is_number(self) -> bool {
        matches!(self, Kind::Int | Kind::Number | Kind::Length | Kind::Angle)
    }
}

/// One value a plugin asks for, as it declares it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Param {
    pub id: String,
    pub label: String,
    #[serde(rename = "type")]
    pub kind: Kind,
    pub default: Value,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    /// A choice's options: key and shown text, in the order the plugin gives them.
    #[serde(default)]
    pub options: Vec<(String, String)>,
    #[serde(default)]
    pub help: String,
}

impl Param {
    /// Read one entry of `params`; every message names the field.
    pub(crate) fn read(entry: serde_json::Value) -> Result<Param, Problem> {
        let id = entry["id"].as_str().unwrap_or_default().to_string();
        let wrong = |what: String| Problem::new(t!("Feld „%{id}“: %{what}", id = id, what = what));
        let named = id.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !named {
            return Err(wrong(t!("der Name darf nur aus Buchstaben, Ziffern und _ bestehen")));
        }
        for (key, what) in [("label", t!("„label“ fehlt")), ("type", t!("„type“ fehlt")), ("default", t!("„default“ fehlt"))] {
            if entry.get(key).is_none_or(serde_json::Value::is_null) {
                return Err(wrong(what));
            }
        }
        let mut param: Param = serde_json::from_value(entry).map_err(|e| wrong(e.to_string()))?;
        if param.kind == Kind::Choice && param.options.is_empty() {
            return Err(wrong(t!("eine Auswahl braucht „options“")));
        }
        // a text in a number's place is a formula: worked out, and checked then, where the drawing's
        // variables are known
        if let (true, Value::Text(text)) = (param.kind.is_number(), &param.default) {
            param.default = Value::formula(text.as_str());
        } else {
            param.check(&param.default)?;
        }
        Ok(param)
    }

    /// The value with its formula worked out, checked.
    pub fn worked_out(&self, value: &Value, vars: &dyn shape_edit::calc::Lookup) -> Result<Value, Problem> {
        let value = match value {
            Value::Formula { formula } => {
                // WHY eval_len: a plugin works in mm; a length's formula is written in the document's unit
                let n = if self.kind == Kind::Length { shape_edit::calc::eval_len(formula, vars) } else { shape_edit::calc::eval(formula, vars) };
                let n = n.map_err(|_| Problem::new(t!("Feld „%{id}“: %{what}", id = self.label, what = t!("„%{formula}“ lässt sich nicht berechnen", formula = formula))))?;
                // a whole number may come out of a division a hair off
                Value::Number(if self.kind == Kind::Int && (n - n.round()).abs() < 1e-9 { n.round() } else { n })
            }
            other => other.clone(),
        };
        self.check(&value)?;
        Ok(value)
    }

    /// The text shown for a choice's option `key`.
    pub fn option(&self, key: &str) -> Option<&str> {
        self.options.iter().find(|(k, _)| k == key).map(|(_, text)| text.as_str())
    }

    /// Whether `value` (worked out, no formula) may be handed to the plugin for this field.
    pub fn check(&self, value: &Value) -> Result<(), Problem> {
        let wrong = |what: String| Err(Problem::new(t!("Feld „%{id}“: %{what}", id = self.label, what = what)));
        match (self.kind, value) {
            (k, Value::Number(n)) if k.is_number() => {
                if !n.is_finite() || (k == Kind::Int && n.fract() != 0.0) {
                    return wrong(if k == Kind::Int { t!("eine ganze Zahl wird erwartet") } else { t!("eine Zahl wird erwartet") });
                }
                match (self.min, self.max) {
                    (Some(min), _) if *n < min => wrong(t!("mindestens %{n}", n = min)),
                    (_, Some(max)) if *n > max => wrong(t!("höchstens %{n}", n = max)),
                    _ => Ok(()),
                }
            }
            (Kind::Bool, Value::Bool(_)) | (Kind::Text, Value::Text(_)) => Ok(()),
            (Kind::Choice, Value::Text(key)) if self.option(key).is_some() => Ok(()),
            (Kind::Choice, _) => wrong(t!("diese Auswahl gibt es nicht")),
            _ => wrong(t!("der Wert passt nicht zum Typ")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn param(kind: &str) -> Param {
        Param::read(serde_json::json!({ "id": "a", "label": "A", "type": kind, "default": 1 })).unwrap()
    }

    #[test]
    fn a_plugin_gets_a_length_formula_in_mm_and_a_count_as_it_is() {
        let inch = shape_edit::Variables::default().resolve_in(&[("platte_d", 0.75)], shape_edit::units::Unit::Inch);
        let formula = Value::formula("platte_d / 2");
        let Value::Number(mm) = param("length").worked_out(&formula, &inch).unwrap() else { panic!("a number") };
        assert!((mm - 9.525).abs() < 1e-9, "{mm}");
        assert_eq!(param("number").worked_out(&formula, &inch).unwrap(), Value::Number(0.375));
    }
}
