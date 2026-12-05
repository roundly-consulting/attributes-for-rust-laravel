//! The value cast: plain stored text in a type, then sealed (encrypted) when the definition says
//! so. The PHP twin's `AttributeValueCaster` and the `AttributeValue` cast's `set()`.

use laravel::context::Context;

use crate::error::AttributesError;
use crate::value::{AttributeType, AttributeValue};

/// A value in its column form.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Stored {
    /// The stored text (ciphertext when encrypted); `None` for null.
    pub value: Option<String>,
    /// Its type.
    pub kind: AttributeType,
    /// Whether `value` is ciphertext.
    pub encrypted: bool,
}

impl std::fmt::Debug for Stored {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Stored")
            .field("value", &self.value.as_ref().map(|_| "[redacted]"))
            .field("kind", &self.kind)
            .field("encrypted", &self.encrypted)
            .finish()
    }
}

/// The plain stored text of `value` in `kind` (inferred when `None`). The error names the type,
/// as the PHP enum's does.
pub(crate) fn plain(value: &AttributeValue, kind: Option<AttributeType>) -> Result<Stored, AttributesError> {
    let kind = kind.unwrap_or_else(|| AttributeType::for_value(value));
    if value.is_null() {
        return Ok(Stored {
            value: None,
            kind,
            encrypted: false,
        });
    }
    let text = kind.to_storage(value).map_err(|reason| AttributesError::InvalidValue {
        name: kind.as_str().to_owned(),
        reason: reason.to_owned(),
    })?;
    Ok(Stored {
        value: Some(text),
        kind,
        encrypted: false,
    })
}

/// The plain text of `value` for the attribute `name` in `kind`: a refusal reads as the PHP
/// cast's `expected a value of type [kind]`.
pub(crate) fn plain_for(
    name: &str,
    value: &AttributeValue,
    kind: Option<AttributeType>,
) -> Result<Stored, AttributesError> {
    plain(value, kind).map_err(|_| AttributesError::InvalidValue {
        name: name.to_owned(),
        reason: format!(
            "expected a value of type [{}]",
            kind.unwrap_or_else(|| AttributeType::for_value(value))
        ),
    })
}

/// `plain` sealed: encrypted when `encrypt` (a null value never is).
pub(crate) fn seal(plain: Stored, encrypt: bool) -> Result<Stored, AttributesError> {
    let value = match plain.value {
        Some(text) if encrypt => Some(self::encrypt(&text)?),
        other => other,
    };
    Ok(Stored {
        value,
        kind: plain.kind,
        encrypted: encrypt,
    })
}

/// Encrypts with the application key; never panics outside an application.
pub(crate) fn encrypt(plain: &str) -> Result<String, AttributesError> {
    if Context::current().is_none() {
        return Err(AttributesError::MissingKey);
    }
    laravel::crypt::encrypt_string(plain).map_err(|_| AttributesError::MissingKey)
}

/// Decrypts `name`'s stored ciphertext; the error never holds it.
pub(crate) fn decrypt(name: &str, stored: &str) -> Result<String, AttributesError> {
    if Context::current().is_none() {
        return Err(AttributesError::MissingKey);
    }
    laravel::crypt::decrypt_string(stored).map_err(|_| AttributesError::Decryption { name: name.to_owned() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outside_an_application_nothing_is_sealed() {
        assert!(matches!(encrypt("secret"), Err(AttributesError::MissingKey)));
        assert!(matches!(decrypt("token", "x"), Err(AttributesError::MissingKey)));
        let stored = plain(&AttributeValue::from("secret"), None).ok();
        assert!(!format!("{stored:?}").contains("secret"));
        assert!(seal(stored.clone().unwrap_or_else(|| unreachable!()), true).is_err());
        let open = seal(stored.unwrap_or_else(|| unreachable!()), false)
            .ok()
            .map(|stored| stored.value);
        assert_eq!(open, Some(Some("secret".to_owned())));
    }
}
