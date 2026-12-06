//! The console commands, with the PHP twin's names, arguments, options and messages.

use laravel::console::{Console, command};
use package_toolkit_for_rust_laravel::reference::RefKey;

use crate::actions::cutoff;
use crate::config::AttributesConfig;
use crate::helper::attributes;
use crate::models::Attribute;
use crate::php;
use crate::resources::to_json;
use crate::value::AttributeValue;

/// List the attributes attached to a given owner record
#[command("attributes:list")]
pub async fn list(
    /// The owner morph type
    owner_type: String,
    /// The owner key
    owner_id: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    // Only the canonical spelling names a key: `05`, `+5` and ` 5` aren't row 5.
    let rows = match crate::keys::parse(&RefKey::from(owner_id.as_str())) {
        Some(id) => {
            Attribute::query()
                .filter(
                    Attribute::kept()
                        & Attribute::owner_type.eq(Some(owner_type.clone()))
                        & Attribute::owner_id.eq(Some(id)),
                )
                .order_by(Attribute::name.asc())
                .get()
                .await?
        }
        None => Vec::new(),
    };
    if rows.is_empty() {
        console.info(format!("No attributes found for [{owner_type}#{owner_id}]."));
        return Ok(0);
    }
    let table: Vec<[String; 4]> = rows
        .iter()
        .map(|attribute| {
            [
                attribute.name.clone(),
                attribute.attribute_type().as_str().to_owned(),
                value_cell(attribute),
                meta_cell(attribute.meta.as_ref()),
            ]
        })
        .collect();
    console.table(["Name", "Type", "Value", "Meta"], table);
    Ok(0)
}

/// The meta as the list shows it: empty when there is none.
fn meta_cell(meta: Option<&serde_json::Value>) -> String {
    let empty = match meta {
        None | Some(serde_json::Value::Null) => true,
        Some(serde_json::Value::Object(map)) => map.is_empty(),
        Some(serde_json::Value::Array(list)) => list.is_empty(),
        Some(_) => false,
    };
    if empty {
        String::new()
    } else {
        meta.map_or_else(String::new, php::json_encode_plain)
    }
}

/// An attribute's value as the list shows it; an encrypted one is never printed.
fn value_cell(attribute: &Attribute) -> String {
    if attribute.is_encrypted && attribute.value.is_some() {
        return "[encrypted]".to_owned();
    }
    match attribute.read() {
        Ok(AttributeValue::Null) | Err(_) => String::new(),
        Ok(AttributeValue::Bool(flag)) => if flag { "true" } else { "false" }.to_owned(),
        Ok(AttributeValue::Array(array)) => php::json_encode_plain(&array),
        Ok(AttributeValue::DateTime(date)) => format!("\"{}\"", to_json(date.timestamp())),
        Ok(other) => other.string().unwrap_or_default(),
    }
}

/// Permanently delete soft-deleted attributes older than the configured age
#[command("attributes:prune")]
pub async fn prune(
    /// Permanently remove trashed attributes older than this many days
    #[arg(long)]
    days: Option<String>,
    /// Skip the confirmation prompt
    #[arg(long)]
    force: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    let Some(days) = resolve_days(days.as_deref()) else {
        console.error("--days must be a whole number of days (0 or more).");
        return Ok(1);
    };
    let count = match cutoff(laravel::now().timestamp(), days) {
        Some(cutoff) => {
            Attribute::query()
                .filter(Attribute::only_trashed() & Attribute::deleted_at.lt(Some(cutoff)))
                .count()
                .await?
        }
        None => 0,
    };
    if count == 0 {
        console.info("No attributes to prune.");
        return Ok(0);
    }
    if !force
        && !console
            .confirm(format!("Permanently delete {count} trashed attribute(s)?"))
            .default(false)
            .await?
    {
        console.info("Pruning cancelled.");
        return Ok(0);
    }
    let pruned = attributes()
        .await?
        .prune(Some(days))
        .await
        .map_err(crate::error::framework)?;
    console.info(format!("Pruned {pruned} attribute(s)."));
    Ok(0)
}

/// `--days` as the PHP command reads it: whole digits with optional surrounding whitespace; no
/// option is the configured age.
fn resolve_days(option: Option<&str>) -> Option<i64> {
    let Some(option) = option else {
        return Some(AttributesConfig::current().prune_after_days.get());
    };
    let trimmed = option.trim_matches(|character: char| character.is_ascii_whitespace() || character == '\u{0b}');
    if trimmed.is_empty() || !trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    // All digits: only an overflow fails the parse, and PHP's `(int)` saturates.
    Some(trimmed.parse().unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_days_as_php_does() {
        assert_eq!(resolve_days(Some(" 7 ")), Some(7));
        assert_eq!(resolve_days(Some("0")), Some(0));
        assert_eq!(resolve_days(Some("-1")), None);
        assert_eq!(resolve_days(Some("1.5")), None);
        assert_eq!(resolve_days(Some("")), None);
        assert_eq!(resolve_days(Some("99999999999999999999")), Some(i64::MAX));
        assert_eq!(resolve_days(None), Some(30));
    }
}
