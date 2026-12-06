//! The PHP twin's contract fixtures: the two tables, whole-value validation messages and a fixed
//! scenario's stored rows, revisions (as the API renders them), reads and error messages.

// Integer-keyed owners and actors: the string-key builds run tests/string_keys.rs.
#![cfg(not(any(
    feature = "uuid-keys",
    feature = "ulid-keys",
    feature = "uuid-actor-keys",
    feature = "ulid-actor-keys"
)))]

mod common;

use attributes_for_rust_laravel::{
    Attribute, AttributeData, AttributeDefinition, AttributeRevision, AttributeRevisionResource, AttributeType,
    AttributeValue, AttributesError, HasAttributes, Owner, UniqueScope, attributes,
};
use indexmap::IndexMap;
use laravel::testing::prelude::*;
use laravel::time::tz::TimeZone;
use laravel::validation::Rule;
use serde_json::{Value, json};

use common::{Product, r};

fn golden(name: &str) -> Value {
    let path = format!("{}/tests/goldens/contract/{name}", common::DIR);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn input(kind_value: &Value) -> AttributeValue {
    let value = &kind_value["value"];
    match kind_value["kind"].as_str() {
        Some("bool") => AttributeValue::Bool(value.as_bool().unwrap_or_default()),
        Some("int") => AttributeValue::Int(value.as_i64().unwrap_or_default()),
        Some("float") => AttributeValue::Float(value.as_f64().unwrap_or_default()),
        Some("string") => AttributeValue::String(value.as_str().unwrap_or_default().to_owned()),
        Some("array") => AttributeValue::Array(value.clone()),
        _ => AttributeValue::Null,
    }
}

fn output(value: &AttributeValue) -> Value {
    match value {
        AttributeValue::Null => json!({ "kind": "null", "value": null }),
        AttributeValue::Bool(flag) => json!({ "kind": "bool", "value": flag }),
        AttributeValue::Int(int) => json!({ "kind": "int", "value": int }),
        AttributeValue::Float(float) => json!({ "kind": "float", "value": float }),
        AttributeValue::String(text) => json!({ "kind": "string", "value": text }),
        AttributeValue::Array(array) => json!({ "kind": "array", "value": array }),
        AttributeValue::DateTime(date) => json!({
            "kind": "datetime",
            "value": date.timestamp().to_zoned_datetime(TimeZone::UTC).strftime("%Y-%m-%dT%H:%M:%S%:z").to_string(),
        }),
    }
}

/// A PHP rule string as the Rust rule it maps to, for a value of `kind`.
fn rule(text: &str, kind: AttributeType) -> Rule {
    let (name, argument) = text.split_once(':').unwrap_or((text, ""));
    let number = |text: &str| text.parse::<i64>().unwrap_or_else(|_| panic!("number in {text}"));
    let size = |text: &str| usize::try_from(number(text)).unwrap_or_default();
    match (name, kind) {
        ("min", AttributeType::String) => Rule::min_length(size(argument)),
        ("max", AttributeType::String) => Rule::max_length(size(argument)),
        ("min", AttributeType::Array) => Rule::min_items(size(argument)),
        ("max", AttributeType::Array) => Rule::max_items(size(argument)),
        ("min", _) => Rule::min_value(number(argument)),
        ("max", _) => Rule::max_value(number(argument)),
        ("between", _) => {
            let (min, max) = argument.split_once(',').unwrap_or_default();
            Rule::between(number(min), number(max))
        }
        ("in", _) => Rule::one_of(argument.split(',')),
        ("email", _) => Rule::email(),
        ("gte", _) => Rule::gte(argument),
        ("required_if", _) => {
            let (field, value) = argument.split_once(',').unwrap_or_default();
            Rule::required_if(field, value)
        }
        _ => panic!("no Rust rule for [{text}]"),
    }
}

fn definition(name: &str, kind: &str, rules: &Value) -> AttributeDefinition {
    let kind = AttributeType::from_name(kind).unwrap_or_else(|| panic!("type {kind}"));
    let rules = rules
        .as_array()
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .map(|text| rule(text.as_str().unwrap_or_default(), kind));
    AttributeDefinition::new(name, kind).rules(rules)
}

#[laravel::test(app = common::create)]
async fn the_schema_matches_the_php_twin(app: Application) -> laravel::Result<()> {
    let _ = &app;
    // The golden is the PHP twin's SQLite schema; the PostgreSQL leg checks behaviour only.
    if laravel::db::default_connection()?.driver() != laravel::db::Driver::Sqlite {
        return Ok(());
    }
    testing_for_rust_laravel::schema::assert_matches_golden(
        common::DIR,
        "contract/schema.sqlite.json",
        &["attributes", "attribute_revisions"],
    )
    .await
}

#[laravel::test(app = common::create)]
async fn single_values_validate_with_the_php_messages(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let fixture = golden("validation.json");
    let cases = fixture["single"].as_array().map_or(&[][..], Vec::as_slice);
    assert_eq!(cases.len(), 20);
    let api = attributes().await?;
    for case in cases {
        api.flush_definitions();
        api.define(definition(
            "rating_value",
            case["type"].as_str().unwrap_or_default(),
            &case["rules"],
        ));
        let outcome = match api.validate("rating_value", &input(&case["value"])).await {
            Ok(()) => json!({ "valid": true }),
            Err(error) => json!({ "message": error.to_string(), "messages": error.messages() }),
        };
        let expected = match case.get("valid") {
            Some(valid) => json!({ "valid": valid }),
            None => json!({ "message": case["message"], "messages": case["messages"] }),
        };
        assert_eq!(outcome, expected, "{case}");
    }
    Ok(())
}

#[laravel::test(app = common::create)]
async fn whole_sets_validate_with_the_php_messages(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let fixture = golden("validation.json");
    let api = attributes().await?;
    api.flush_definitions();
    for item in fixture["set"]["definitions"].as_array().map_or(&[][..], Vec::as_slice) {
        api.define(definition(
            item["name"].as_str().unwrap_or_default(),
            item["type"].as_str().unwrap_or_default(),
            &item["rules"],
        ));
    }
    let product = common::product().await?;
    let owner = Owner::new(&product);
    let cases = fixture["set"]["cases"].as_array().map_or(&[][..], Vec::as_slice);
    assert_eq!(cases.len(), 5);
    for case in cases {
        let values: IndexMap<String, AttributeValue> =
            case["values"].as_object().map_or_else(IndexMap::new, |values| {
                values
                    .iter()
                    .map(|(name, value)| (name.clone(), input(value)))
                    .collect()
            });
        let outcome = match api.validate_set(&owner, &values).await {
            Ok(()) => json!({ "valid": true }),
            Err(error) => json!({
                "message": error.to_string(),
                "attribute": error.attribute(),
                "messages": error.messages(),
            }),
        };
        let mut expected = match case.get("valid") {
            Some(valid) => json!({ "valid": valid }),
            None => json!({ "message": case["message"], "attribute": case["attribute"], "messages": case["messages"] }),
        };
        // Laravel Rust's `gte` reports a non-numeric value as not a number; Laravel reports the
        // comparison. Only a later line of `messages()` differs (port.md, deviations).
        if let Some(messages) = expected.get_mut("messages").and_then(Value::as_array_mut) {
            for message in messages {
                if message == "price: The price field must be greater than or equal to min_price." {
                    *message = json!("price: The price field must be a number.");
                }
            }
        }
        assert_eq!(outcome, expected, "{case}");
    }
    Ok(())
}

fn scenario_definitions() -> Vec<AttributeDefinition> {
    vec![
        AttributeDefinition::new("rating", AttributeType::Integer).rules([Rule::min_value(1), Rule::max_value(5)]),
        AttributeDefinition::new("price", AttributeType::Float),
        AttributeDefinition::new("sku", AttributeType::String).unique(UniqueScope::Global),
        AttributeDefinition::new("token", AttributeType::String).encrypted(),
        AttributeDefinition::new("launched", AttributeType::DateTime),
        AttributeDefinition::new("retries", AttributeType::Integer).default_value(3),
        AttributeDefinition::new("required_note", AttributeType::String).required(),
    ]
}

fn create_scenario() -> Application {
    common::app_with(
        scenario_definitions(),
        &[("ATTRIBUTES_HISTORY", "true"), ("ATTRIBUTES_HISTORY_ACTOR", "true")],
    )
}

fn create_strict() -> Application {
    common::app_with(scenario_definitions(), &[("ATTRIBUTES_STRICT", "true")])
}

fn error_of<T: std::fmt::Debug>(result: Result<T, AttributesError>) -> String {
    match result {
        Ok(value) => panic!("expected an error, got {value:?}"),
        Err(error) => error.to_string(),
    }
}

#[laravel::test(app = create_scenario)]
async fn the_scenario_matches_the_php_twin(app: Application) -> laravel::Result<()> {
    app.travel_to(common::at("2026-10-01T12:00:00Z"));
    let fixture = golden("scenario.json");
    let ada = common::user("ada").await?;
    let first = common::product().await?;
    let second = common::product().await?;

    let attrs = first.attrs().await?;
    attrs
        .by(Some(r(&ada)))?
        .write(AttributeData::new("rating", "4").meta(json!({ "source": "import" })))
        .await?;
    attrs.set("rating", 5).await?;
    attrs
        .set_many([
            AttributeData::new("price", "9.90"),
            AttributeData::new("sku", "ABC-1"),
            AttributeData::new("token", "sk_live_secret"),
            AttributeData::new("launched", "2026-03-04T05:06:07+02:00"),
        ])
        .await?;
    attrs.meta("color", Some(json!({ "hex": "#f00" }))).await?;
    attrs.set("tags", AttributeValue::array(json!(["a", "b"]))).await?;
    attrs.set("flag", true).await?;
    attrs.forget(["flag"]).await?;

    let other = second.attrs().await?;
    other
        .sync(
            [AttributeData::new("sku", "ABC-2"), AttributeData::new("price", 1)],
            false,
        )
        .await?;
    other.sync([AttributeData::new("price", 2.0)], false).await?;

    let errors = json!({
        "unknown": fixture["errors"]["unknown"],
        "duplicate": error_of(other.set("sku", "ABC-1").await),
        "invalid_type": error_of(other.set("rating", "abc").await),
        "invalid_rule": error_of(other.set("rating", 9).await),
        "missing_required": error_of(first.validate_attributes().await),
        "invalid_cast": error_of(other.set("launched", "not a date").await),
    });
    assert_eq!(errors, fixture["errors"]);

    assert_eq!(stored_rows(first.id).await?, fixture["rows"]);
    assert_eq!(rendered_revisions(first.id, ada.id).await?, fixture["revisions"]);

    let fresh = first.attrs().await?;
    let mut reads = serde_json::Map::new();
    for name in [
        "rating", "price", "sku", "token", "launched", "retries", "color", "tags", "flag",
    ] {
        reads.insert(name.to_owned(), output(&fresh.get(name).await?));
    }
    assert_eq!(Value::Object(reads), fixture["reads"]);
    Ok(())
}

/// The stored rows as the fixture lists them: owners relative to the first product.
async fn stored_rows(first: i64) -> laravel::Result<Value> {
    let mut rows = Attribute::query().get().await?;
    rows.sort_by(|left, right| (left.owner_id, &left.name).cmp(&(right.owner_id, &right.name)));
    let rows: Vec<Value> = rows
        .iter()
        .map(|row| {
            json!({
                "owner_type": row.owner_type,
                "owner": row.owner_id.unwrap_or_default() - first + 1,
                "name": row.name,
                "value": if row.is_encrypted { json!("<ciphertext>") } else { json!(row.value) },
                "value_type": row.value_type,
                "is_encrypted": row.is_encrypted,
                "unique_hash": row.unique_hash,
                "meta": row.meta,
                "trashed": row.trashed(),
            })
        })
        .collect();
    Ok(Value::Array(rows))
}

/// The revisions as the API renders them, with relative ids.
async fn rendered_revisions(first: i64, ada: i64) -> laravel::Result<Value> {
    let revisions = AttributeRevision::query()
        .order_by(AttributeRevision::id.asc())
        .get()
        .await?;
    let base = revisions.first().map_or(0, |revision| revision.id);
    let mut rendered = Vec::new();
    for revision in &revisions {
        let mut resource = serde_json::to_value(AttributeRevisionResource::make(revision).await?)?;
        testing_for_rust_laravel::json::assert_no_class_names(&resource);
        resource["id"] = json!(revision.id - base + 1);
        if revision.name == "token" {
            for column in ["old_value", "new_value"] {
                if !resource[column].is_null() {
                    resource[column] = json!("<ciphertext>");
                }
            }
        }
        if resource["actor"].is_object() {
            resource["actor"]["id"] = json!(resource["actor"]["id"].as_i64().unwrap_or_default() - ada + 1);
            // The fleet renders a reference's type as the morph name; the PHP twin's default is the
            // class basename (port.md, deviations).
            assert_eq!(resource["actor"]["type"], "user");
            resource["actor"]["type"] = json!("User");
        }
        let mut entry = serde_json::Map::new();
        entry.insert("owner".into(), json!(revision.owner_id.unwrap_or_default() - first + 1));
        if let Value::Object(fields) = resource {
            entry.extend(fields);
        }
        rendered.push(Value::Object(entry));
    }
    Ok(Value::Array(rendered))
}

#[laravel::test(app = create_strict)]
async fn the_strict_mode_error_matches_the_php_twin(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let fixture = golden("scenario.json");
    let product: Product = common::product().await?;
    assert_eq!(
        error_of(product.attach_attribute("nope", 1).await),
        fixture["errors"]["unknown"]
    );
    Ok(())
}
