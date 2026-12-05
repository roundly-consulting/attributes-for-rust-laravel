//! The PHP twin's value-level contract fixtures: the stored form of every input in every type,
//! the reads back, the unique-index hashes and the encrypted reads (`tests/goldens/contract`).

use laravel::testing::prelude::*;
use laravel::time::tz::{TimeZone, offset};
use serde_json::{Value, json};

use crate::casting;
use crate::definition::{AttributeDefinition, UniqueScope};
use crate::unique::{ScopeValue, scope_key, unique_hash};
use crate::value::{AttributeType, AttributeValue, iso8601};

const KEY: &str = "base64:AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";

fn golden(name: &str) -> Value {
    let path = format!("{}/tests/goldens/contract/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// The fixture's `{kind, value}` as a Rust value. A `datetime` input is UTC in the fixture; the
/// one the PHP side built in Europe/Bratislava is rebuilt at its +01:00 offset.
fn input(kind_value: &Value) -> AttributeValue {
    let value = &kind_value["value"];
    match kind_value["kind"].as_str() {
        Some("null") => AttributeValue::Null,
        Some("bool") => AttributeValue::Bool(value.as_bool().unwrap_or_default()),
        Some("int") => AttributeValue::Int(value.as_i64().unwrap_or_default()),
        Some("float") => AttributeValue::Float(value.as_f64().unwrap_or_default()),
        Some("string") => AttributeValue::String(value.as_str().unwrap_or_default().to_owned()),
        Some("array") => AttributeValue::Array(value.clone()),
        Some("datetime") => {
            let text = value.as_str().unwrap_or_default();
            let instant: laravel::time::Timestamp = text.parse().unwrap_or_else(|error| panic!("{text}: {error}"));
            let zone = if text == "2026-03-04T04:06:07+00:00" {
                TimeZone::fixed(offset(1))
            } else {
                TimeZone::UTC
            };
            AttributeValue::DateTime(instant.to_zoned_datetime(zone))
        }
        other => panic!("unknown fixture kind {other:?}"),
    }
}

/// A value in the fixture's `{kind, value}` form.
fn output(value: &AttributeValue) -> Value {
    match value {
        AttributeValue::Null => json!({ "kind": "null", "value": null }),
        AttributeValue::Bool(flag) => json!({ "kind": "bool", "value": flag }),
        AttributeValue::Int(int) => json!({ "kind": "int", "value": int }),
        AttributeValue::Float(float) => json!({ "kind": "float", "value": float }),
        AttributeValue::String(text) => json!({ "kind": "string", "value": text }),
        AttributeValue::Array(array) => json!({ "kind": "array", "value": array }),
        AttributeValue::DateTime(date) => {
            json!({ "kind": "datetime", "value": iso8601(&date.timestamp().to_zoned_datetime(TimeZone::UTC)) })
        }
    }
}

/// Where Rust knowingly differs from the PHP fixture, by (input, type).
fn deviation(input: &Value, kind: &str) -> bool {
    // Carbon reads `1e3` as a timestamp through PHP's float parsing; Rust refuses exponent forms
    // as dates (port.md, deviations).
    input["value"] == json!("1e3") && kind == "datetime"
}

#[test]
fn every_input_stores_as_the_php_twin_stores_it() {
    let fixture = golden("casts.json");
    let writes = fixture["writes"].as_array().map_or(&[][..], Vec::as_slice);
    assert_eq!(writes.len(), 58);
    for write in writes {
        let value = input(&write["input"]);
        assert_eq!(
            AttributeType::for_value(&value).as_str(),
            write["inferred"],
            "inferred type of {}",
            write["input"]
        );
        let Some(stored) = write["stored"].as_object() else {
            assert!(value.is_null());
            continue;
        };
        for (kind, expected) in stored {
            if deviation(&write["input"], kind) {
                continue;
            }
            let kind_type = AttributeType::from_name(kind).unwrap_or_else(|| panic!("type {kind}"));
            let actual = match casting::plain(&value, Some(kind_type)) {
                Ok(stored) => json!({ "ok": stored.value }),
                Err(error) => json!({ "error": error.to_string() }),
            };
            assert_eq!(&actual, expected, "{} stored as {kind}", write["input"]);
        }
    }
}

#[test]
fn the_deviation_refuses_instead() {
    assert!(casting::plain(&"1e3".into(), Some(AttributeType::DateTime)).is_err());
}

#[test]
fn every_stored_text_reads_as_the_php_twin_reads_it() {
    let fixture = golden("casts.json");
    let reads = fixture["reads"].as_array().map_or(&[][..], Vec::as_slice);
    assert_eq!(reads.len(), 36);
    for read in reads {
        let kind = AttributeType::from_name(read["type"].as_str().unwrap_or_default()).unwrap_or_default();
        let stored = read["stored"].as_str().unwrap_or_default();
        assert_eq!(
            output(&kind.read_storage(stored)),
            read["read"],
            "{kind} read of {stored:?}"
        );
    }
}

fn create() -> Application {
    testing_for_rust_laravel::app::configure(env!("CARGO_MANIFEST_DIR"), crate::AttributesServiceProvider::new())
        .with_envs([("APP_KEY", KEY), ("ATTRIBUTES_RUN_MIGRATIONS", "false")])
        .create()
}

#[laravel::test(app = create)]
// The test macro needs an async body.
#[allow(clippy::unused_async)]
async fn unique_hashes_match_the_php_twin(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let fixture = golden("unique.json");
    assert_eq!(fixture["app_key"], KEY);
    let team = package_toolkit_for_rust_laravel::reference::ModelRef::new("team", 3);
    assert_eq!(
        scope_key(&ScopeValue::Int(5)).as_deref(),
        fixture["scope_keys"]["int"].as_str()
    );
    assert_eq!(
        scope_key(&"acme".into()).as_deref(),
        fixture["scope_keys"]["string"].as_str()
    );
    assert_eq!(
        scope_key(&team.into()).as_deref(),
        fixture["scope_keys"]["model"].as_str()
    );
    let cases = fixture["cases"].as_array().map_or(&[][..], Vec::as_slice);
    assert_eq!(cases.len(), 24);
    for case in cases {
        let unique = match case["unique"].as_str() {
            Some("owner") => UniqueScope::Owner,
            Some("global") => UniqueScope::Global,
            Some("scope") => UniqueScope::Scope,
            _ => UniqueScope::None,
        };
        let mut definition = AttributeDefinition::new("sku", AttributeType::String).unique(unique);
        if case["encrypted"] == json!(true) {
            definition = definition.encrypted();
        }
        let hash = unique_hash(
            &definition,
            case["owner_type"].as_str().unwrap_or_default(),
            case["plain"].as_str(),
            case["scope_key"].as_str(),
        )?;
        assert_eq!(hash.as_deref(), case["hash"].as_str(), "{case}");
    }
    Ok(())
}

#[laravel::test(app = create)]
// The test macro needs an async body.
#[allow(clippy::unused_async)]
async fn encrypted_values_read_back_from_php_ciphertexts(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let fixture = golden("encrypted.json");
    let cases = fixture["cases"].as_array().map_or(&[][..], Vec::as_slice);
    assert_ne!(cases.len(), 0);
    for case in cases {
        let kind = AttributeType::from_name(case["type"].as_str().unwrap_or_default()).unwrap_or_default();
        let plain = casting::decrypt("secret", case["ciphertext"].as_str().unwrap_or_default())?;
        assert_eq!(plain, case["plain"].as_str().unwrap_or_default());
        assert_eq!(output(&kind.read_storage(&plain)), case["read"]);
        // A fresh encryption of the same plain text reads back the same.
        let sealed = casting::encrypt(&plain)?;
        assert_ne!(sealed, plain);
        assert_eq!(casting::decrypt("secret", &sealed)?, plain);
    }
    Ok(())
}
