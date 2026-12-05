//! The actions' input (the PHP twin's DTOs).

use std::fmt;

use serde_json::Value;

use crate::models::RevisionType;
use crate::value::{AttributeType, AttributeValue};

/// One attribute to write: its name, value and, optionally, its meta (a JSON object).
///
/// `Debug` never prints the value: it may be a secret an encrypted definition protects.
#[derive(Clone, PartialEq)]
pub struct AttributeData {
    /// The attribute name.
    pub name: String,
    /// The value.
    pub value: AttributeValue,
    /// The meta; `None` keeps what a value write finds stored.
    pub meta: Option<Value>,
}

impl AttributeData {
    /// `name` holding `value`, without meta.
    pub fn new(name: impl Into<String>, value: impl Into<AttributeValue>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
            meta: None,
        }
    }

    /// With `meta`.
    #[must_use]
    pub fn meta(mut self, meta: Value) -> Self {
        self.meta = Some(meta);
        self
    }

    /// One item per `(name, value)` pair (the PHP `AttributeData::collection`).
    pub fn collection<N, V>(items: impl IntoIterator<Item = (N, V)>) -> Vec<Self>
    where
        N: Into<String>,
        V: Into<AttributeValue>,
    {
        items.into_iter().map(|(name, value)| Self::new(name, value)).collect()
    }
}

impl fmt::Debug for AttributeData {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AttributeData")
            .field("name", &self.name)
            .field("value", &"[redacted]")
            .field("meta", &self.meta.as_ref().map(|_| "[redacted]"))
            .finish()
    }
}

/// One revision to record.
#[derive(Clone)]
pub(crate) struct RevisionData {
    pub name: String,
    pub kind: RevisionType,
    pub old_value: Option<String>,
    pub new_value: Option<String>,
    pub old_value_type: Option<AttributeType>,
    pub new_value_type: Option<AttributeType>,
    pub old_meta: Option<Value>,
    pub new_meta: Option<Value>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_never_prints_a_value() {
        let data = AttributeData::new("token", "sk_live_secret").meta(serde_json::json!({"note": "hush"}));
        let printed = format!("{data:?}");
        assert!(!printed.contains("sk_live_secret"));
        assert!(!printed.contains("hush"));
        assert_eq!(AttributeData::collection([("a", 1)]), vec![AttributeData::new("a", 1)]);
    }
}
