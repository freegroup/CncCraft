//! The values a plugin draws with.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A value a plugin is given.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Bool(bool),
    Number(f64),
    Text(String),
    /// A number typed as a formula or variable: worked out before the plugin gets it.
    Formula { formula: String },
}

impl Value {
    pub fn formula(text: impl Into<String>) -> Value {
        Value::Formula { formula: text.into() }
    }

    pub fn uses(&self, name: &str) -> bool {
        matches!(self, Value::Formula { formula } if crate::calc::names_in(formula).iter().any(|n| n == name))
    }
}

pub type Values = BTreeMap<String, Value>;
