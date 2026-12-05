//! Validating values against definitions: each type's own rule (Laravel's `string`, `integer`,
//! `numeric`, `boolean`, `array` and `date`, with their messages), then the definition's rules.
//! Pinned by `validation.json`.

use indexmap::IndexMap;
use laravel::validation::{Field, Rule, RuleError, Rules, ValidationError, ValidationRule};
use serde_json::{Map, Value};

use crate::casting;
use crate::definition::AttributeDefinition;
use crate::error::AttributesError;
use crate::php;
use crate::value::{AttributeType, AttributeValue, passes_date_rule};

/// Laravel's rule for a type, checked against the value as given (not its JSON form).
struct TypeRule {
    kind: AttributeType,
    value: AttributeValue,
}

impl TypeRule {
    fn passes(&self) -> bool {
        let value = &self.value;
        match self.kind {
            AttributeType::String => matches!(value, AttributeValue::String(_)),
            // `filter_var($value, FILTER_VALIDATE_INT)`.
            AttributeType::Integer => match value {
                AttributeValue::Int(_) | AttributeValue::Bool(true) => true,
                AttributeValue::Float(float) => float.is_finite() && float.fract() == 0.0,
                AttributeValue::String(text) => php::filter_int(text).is_some(),
                _ => false,
            },
            // `is_numeric($value)`.
            AttributeType::Float => match value {
                AttributeValue::Int(_) | AttributeValue::Float(_) => true,
                AttributeValue::String(text) => php::is_numeric(text),
                _ => false,
            },
            // `in_array($value, [true, false, 0, 1, '0', '1'], true)`.
            AttributeType::Boolean => match value {
                AttributeValue::Bool(_) => true,
                AttributeValue::Int(int) => *int == 0 || *int == 1,
                AttributeValue::String(text) => text == "0" || text == "1",
                _ => false,
            },
            AttributeType::Array => matches!(value, AttributeValue::Array(_)),
            AttributeType::DateTime => match value {
                AttributeValue::DateTime(_) => true,
                AttributeValue::String(text) => passes_date_rule(text),
                // `strtotime` reads the number's string form.
                AttributeValue::Int(_) | AttributeValue::Float(_) => passes_date_rule(&value.php_string()),
                _ => false,
            },
        }
    }

    const fn message(&self) -> &'static str {
        match self.kind {
            AttributeType::String => "The :attribute field must be a string.",
            AttributeType::Integer => "The :attribute field must be an integer.",
            AttributeType::Float => "The :attribute field must be a number.",
            AttributeType::Boolean => "The :attribute field must be true or false.",
            AttributeType::Array => "The :attribute field must be an array.",
            AttributeType::DateTime => "The :attribute field must be a valid date.",
        }
    }
}

impl ValidationRule for TypeRule {
    // The trait's method is async; the check needs no await.
    #[allow(clippy::unused_async_trait_impl)]
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        if self.passes() {
            Ok(())
        } else {
            Err(field.reject(self.message()))
        }
    }
}

/// The rules of `definition` for its value: the type's, then its own.
fn field_rules(definition: &AttributeDefinition, value: &AttributeValue) -> Vec<Rule> {
    let mut rules = vec![Rule::custom(TypeRule {
        kind: definition.kind,
        value: value.clone(),
    })];
    rules.extend(definition.rules.iter().cloned());
    rules
}

/// Validates one value against its definition (the PHP `validateFor`).
pub(crate) async fn validate_one(
    definition: &AttributeDefinition,
    value: &AttributeValue,
) -> Result<(), AttributesError> {
    if value.is_null() {
        return Ok(());
    }
    // Under a fixed key, as the PHP twin does: a name may hold a dot, which a rule key reads as
    // a path.
    let name = definition.name.clone();
    let rules = Rules::new()
        .field("value", field_rules(definition, value))
        .label("value", name.clone());
    let mut input = Map::new();
    input.insert("value".to_owned(), value.to_json());
    let secrets = if definition.encrypted {
        secrets_of([(definition, value)])
    } else {
        Vec::new()
    };
    match rules.validate(&input).await {
        Ok(()) => Ok(()),
        Err(ValidationError::Invalid(errors)) => {
            let messages: Vec<String> = errors
                .errors()
                .values()
                .flatten()
                .map(|message| redact(message, &secrets))
                .collect();
            let first = messages.first().cloned().unwrap_or_default();
            Err(AttributesError::FailedValidation {
                messages: messages.iter().map(|message| format!("{name}: {message}")).collect(),
                name,
                first,
            })
        }
        Err(ValidationError::Failed(error)) => Err(AttributesError::from(error)),
    }
}

/// Validates a whole set against `definitions` in one pass, so rules may refer to other
/// attributes (the PHP `validateSet`).
pub(crate) async fn validate_set(
    definitions: &[AttributeDefinition],
    values: &IndexMap<String, AttributeValue>,
) -> Result<(), AttributesError> {
    if definitions.is_empty() {
        return Ok(());
    }
    let mut rules = Rules::new();
    for definition in definitions {
        let value = values.get(&definition.name).cloned().unwrap_or_default();
        let key = key_of(&definition.name);
        rules = rules
            .field(key.clone(), field_rules(definition, &value))
            .nullable(key.clone())
            .label(key, definition.name.clone());
    }
    let input: Map<String, Value> = values
        .iter()
        .map(|(name, value)| (key_of(name), value.to_json()))
        .collect();
    let secrets = secrets_of(
        definitions
            .iter()
            .filter(|definition| definition.encrypted)
            .filter_map(|definition| values.get(&definition.name).map(|value| (definition, value))),
    );
    match rules.validate(&input).await {
        Ok(()) => Ok(()),
        Err(ValidationError::Invalid(errors)) => {
            let mut messages = Vec::new();
            let mut first = None;
            for (key, list) in errors.errors() {
                let name = name_of(key);
                for message in list {
                    let message = redact(message, &secrets);
                    first.get_or_insert_with(|| (name.clone(), message.clone()));
                    messages.push(format!("{name}: {message}"));
                }
            }
            let (name, first) = first.unwrap_or_default();
            Err(AttributesError::FailedValidation { name, first, messages })
        }
        Err(ValidationError::Failed(error)) => Err(AttributesError::from(error)),
    }
}

/// A name as a rule key: a dot would read as a path, so it becomes a one-dot leader (`·`-like
/// `U+2024`). A rule can't refer to such a name (the PHP twin needs `gte:a\.b` there too).
fn key_of(name: &str) -> String {
    name.replace('.', "\u{2024}")
}

/// The name behind a rule key.
fn name_of(key: &str) -> String {
    key.replace('\u{2024}', ".")
}

/// The plain texts of encrypted values, as a message could quote them (`gte` quotes the other
/// field's value).
fn secrets_of<'a>(values: impl IntoIterator<Item = (&'a AttributeDefinition, &'a AttributeValue)>) -> Vec<String> {
    let mut secrets = Vec::new();
    for (definition, value) in values {
        if let Ok(stored) = casting::plain(value, Some(definition.kind)) {
            secrets.extend(stored.value);
        }
        secrets.extend(value.to_json().as_str().map(str::to_owned));
        if let Some(number) = value.to_json().as_number() {
            secrets.push(number.to_string());
        }
    }
    secrets.retain(|secret| !secret.is_empty());
    secrets.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
    secrets.dedup();
    secrets
}

/// `message` with every whole-token occurrence of a secret replaced by `[encrypted]`.
fn redact(message: &str, secrets: &[String]) -> String {
    let mut message = message.to_owned();
    for secret in secrets {
        let mut out = String::with_capacity(message.len());
        let mut rest = message.as_str();
        let mut previous: Option<char> = None;
        while let Some(at) = rest.find(secret.as_str()) {
            let before = rest[..at].chars().next_back().or(previous);
            let after = rest[at + secret.len()..].chars().next();
            out.push_str(&rest[..at]);
            if before.is_some_and(char::is_alphanumeric) || after.is_some_and(char::is_alphanumeric) {
                out.push_str(secret);
            } else {
                out.push_str("[encrypted]");
            }
            previous = secret.chars().next_back();
            rest = &rest[at + secret.len()..];
        }
        out.push_str(rest);
        message = out;
    }
    message
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redaction_replaces_whole_tokens_only() {
        let secrets = vec!["42".to_owned()];
        assert_eq!(
            redact("The price field must be greater than or equal to 42.", &secrets),
            "The price field must be greater than or equal to [encrypted]."
        );
        assert_eq!(redact("at least 142 or 42x", &secrets), "at least 142 or 42x");
        assert_eq!(redact("42 and 42", &secrets), "[encrypted] and [encrypted]");
    }

    #[test]
    fn type_rules_follow_laravel() {
        let rule = |kind, value: AttributeValue| TypeRule { kind, value }.passes();
        assert!(rule(AttributeType::Integer, true.into()));
        assert!(!rule(AttributeType::Integer, false.into()));
        assert!(rule(AttributeType::Integer, 5.0.into()));
        assert!(!rule(AttributeType::Integer, vec![1].into()));
        assert!(!rule(AttributeType::Float, true.into()));
        assert!(rule(AttributeType::Boolean, 0.into()));
        assert!(!rule(AttributeType::Boolean, 2.5.into()));
        assert!(!rule(AttributeType::DateTime, 5.5.into()));
        assert!(!rule(AttributeType::DateTime, 0.into()));
        assert!(rule(AttributeType::DateTime, 20_260_304.into()));
        assert!(!rule(AttributeType::DateTime, "1e3".into()));
        assert!(!rule(AttributeType::DateTime, true.into()));
        assert!(rule(
            AttributeType::DateTime,
            laravel::time::Timestamp::UNIX_EPOCH.into()
        ));
        assert!(rule(AttributeType::Array, vec![1].into()));
        assert!(!rule(AttributeType::String, 1.into()));
    }
}
