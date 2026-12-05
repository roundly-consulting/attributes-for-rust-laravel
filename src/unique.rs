//! The unique index: a deterministic hash of a unique definition's value (keyed for encrypted
//! values), the PHP twin's `UniqueIndex` and `UniqueScopeKey`, pinned by `unique.json`.

use crypto_for_rust_laravel::hash::{Digest, Hmac};
use laravel::context::Context;
use laravel::crypt::Encrypter;
use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};

use crate::definition::{AttributeDefinition, UniqueScope};
use crate::error::AttributesError;
use crate::php::length_prefixed;

/// The HMAC message the blind-index key is derived from (the PHP twin's, byte for byte).
const CONTEXT: &str = "roundly-consulting/attributes-for-laravel:unique-index:v1";

/// The scope an owner resolves for a `scope`-unique definition: a model (a team) or a plain key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScopeValue {
    /// A scope model, by morph name and key.
    Model(ModelRef),
    /// An integer key (a `team_id` column).
    Int(i64),
    /// A text key.
    String(String),
}

impl From<ModelRef> for ScopeValue {
    fn from(model: ModelRef) -> Self {
        Self::Model(model)
    }
}

impl From<i64> for ScopeValue {
    fn from(key: i64) -> Self {
        Self::Int(key)
    }
}

impl From<&str> for ScopeValue {
    fn from(key: &str) -> Self {
        Self::String(key.to_owned())
    }
}

impl From<String> for ScopeValue {
    fn from(key: String) -> Self {
        Self::String(key)
    }
}

/// The scope's encoded key (`len:morph` + `len:key`, the morph blank for a plain key), or `None`
/// when it names no scope (a blank text key).
pub(crate) fn scope_key(scope: &ScopeValue) -> Option<String> {
    match scope {
        ScopeValue::Model(model) => {
            let key = match &model.id {
                RefKey::Int(id) => id.to_string(),
                RefKey::String(id) if !id.is_empty() => id.clone(),
                RefKey::String(_) => return None,
            };
            Some(length_prefixed([model.kind.as_str(), key.as_str()]))
        }
        ScopeValue::Int(key) => Some(length_prefixed(["", key.to_string().as_str()])),
        ScopeValue::String(key) if !key.is_empty() => Some(length_prefixed(["", key.as_str()])),
        ScopeValue::String(_) => None,
    }
}

/// The hash `unique_hash` holds for a value under `definition`, or `None` when the definition
/// enforces nothing, the value is null, or a scope definition has no scope key.
///
/// # Errors
///
/// An encrypted definition when the application has no usable key.
pub(crate) fn unique_hash(
    definition: &AttributeDefinition,
    owner_type: &str,
    plain: Option<&str>,
    scope_key: Option<&str>,
) -> Result<Option<String>, AttributesError> {
    let Some(plain) = plain else {
        return Ok(None);
    };
    let unique = definition.unique;
    let payload = match unique {
        UniqueScope::None => return Ok(None),
        UniqueScope::Scope => match scope_key {
            Some(scope_key) => length_prefixed([unique.as_str(), owner_type, scope_key, &definition.name, plain]),
            None => return Ok(None),
        },
        UniqueScope::Owner => length_prefixed([unique.as_str(), owner_type, &definition.name, plain]),
        UniqueScope::Global => length_prefixed([unique.as_str(), "", &definition.name, plain]),
    };
    let key = if definition.encrypted {
        Some(blind_index_key()?)
    } else {
        None
    };
    Ok(Some(Digest::default().with_pepper(payload, key.as_deref())))
}

/// The blind-index key: HMAC-SHA256 of [`CONTEXT`] under the raw application key.
fn blind_index_key() -> Result<Vec<u8>, AttributesError> {
    let encrypter = Context::current()
        .ok_or(AttributesError::MissingKey)
        .and_then(|_| Encrypter::from_config(&laravel::config().app).map_err(|_| AttributesError::MissingKey))?;
    Hmac::default()
        .sign(CONTEXT, encrypter.key())
        .map_err(|_| AttributesError::MissingKey)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_keys_follow_php() {
        assert_eq!(scope_key(&ScopeValue::Int(5)).as_deref(), Some("0:1:5"));
        assert_eq!(scope_key(&"acme".into()).as_deref(), Some("0:4:acme"));
        assert_eq!(scope_key(&ScopeValue::from(String::new())), None);
        assert_eq!(
            scope_key(&ModelRef::new("team", RefKey::String("a".into())).into()).as_deref(),
            Some("4:team1:a")
        );
        assert_eq!(
            scope_key(&ModelRef::new("team", RefKey::String(String::new())).into()),
            None
        );
        assert_eq!(scope_key(&5_i64.into()).as_deref(), Some("0:1:5"));
    }

    #[test]
    fn nothing_to_hash() {
        let definition = AttributeDefinition::new("sku", crate::AttributeType::String);
        assert_eq!(unique_hash(&definition, "product", Some("a"), None).ok(), Some(None));
        let scoped = definition.unique(UniqueScope::Scope);
        assert_eq!(unique_hash(&scoped, "product", Some("a"), None).ok(), Some(None));
        assert_eq!(unique_hash(&scoped, "product", None, Some("0:1:5")).ok(), Some(None));
    }

    #[test]
    fn encrypted_hashes_need_an_application() {
        let definition = AttributeDefinition::new("sku", crate::AttributeType::String)
            .unique(UniqueScope::Global)
            .encrypted();
        assert!(matches!(
            unique_hash(&definition, "product", Some("a"), None),
            Err(AttributesError::MissingKey)
        ));
    }
}
