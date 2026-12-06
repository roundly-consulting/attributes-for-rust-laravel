//! Encrypted values stay secret: never in an error message, `Debug` output or a rendered
//! revision; and whole-set validation, where a rule may quote another attribute's value.

// Integer-keyed owners and actors: the string-key builds run tests/string_keys.rs.
#![cfg(not(any(
    feature = "uuid-keys",
    feature = "ulid-keys",
    feature = "uuid-actor-keys",
    feature = "ulid-actor-keys"
)))]

mod common;

use attributes_for_rust_laravel::{
    Attribute, AttributeData, AttributeDefinition, AttributeType, AttributeValue, AttributesError, HasAttributes,
};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::validation::Rule;

use common::Product;

fn definitions() -> Vec<AttributeDefinition> {
    vec![
        AttributeDefinition::new("floor", AttributeType::Integer).encrypted(),
        AttributeDefinition::new("price", AttributeType::Integer).rules([Rule::gte("floor")]),
        AttributeDefinition::new("pin", AttributeType::String)
            .encrypted()
            .rules([Rule::max_length(4)]),
        AttributeDefinition::new("type", AttributeType::String),
        AttributeDefinition::new("weight", AttributeType::Float).rules([Rule::required_if("type", "physical")]),
    ]
}

fn create() -> Application {
    common::app_with(definitions(), &[("ATTRIBUTES_HISTORY", "true")])
}

fn create_whole_set() -> Application {
    common::app_with(definitions(), &[("ATTRIBUTES_VALIDATE_WHOLE_SET", "true")])
}

fn assert_secret_free(error: &AttributesError, secret: &str) {
    assert!(!error.to_string().contains(secret), "{error}");
    assert!(!format!("{error:?}").contains(secret), "{error:?}");
    for message in error.messages() {
        assert!(!message.contains(secret), "{message}");
    }
    assert!(!laravel::Error::from(error.clone()).to_string().contains(secret));
}

#[laravel::test(app = create)]
async fn a_rule_quoting_an_encrypted_value_is_redacted(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    let attrs = product.attrs().await?;
    let error = attrs
        .set_validated([AttributeData::new("floor", 4242), AttributeData::new("price", 10)])
        .await
        .err()
        .ok_or_else(|| laravel::Error::msg("no error"))?;
    assert_eq!(
        error.to_string(),
        "Attribute [price] failed validation: The price field must be greater than or equal to [encrypted]."
    );
    assert_secret_free(&error, "4242");
    assert_eq!(Attribute::query().count().await?, 0);
    Ok(())
}

#[laravel::test(app = create)]
async fn an_encrypted_value_never_reaches_a_message_or_debug(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    let attrs = product.attrs().await?;
    let error = attrs
        .set("pin", "12345")
        .await
        .err()
        .ok_or_else(|| laravel::Error::msg("no error"))?;
    assert_eq!(
        error.to_string(),
        "Attribute [pin] failed validation: The pin field must not be greater than 4 characters."
    );
    assert_secret_free(&error, "12345");

    attrs.set("pin", "1234").await?;
    let row = attrs.find("pin").await?.ok_or_else(|| laravel::Error::msg("no row"))?;
    assert!(!format!("{row:?}").contains("1234"));
    assert!(!serde_json::to_string(&row)?.contains("1234"));
    let history = product.attribute_history(Some("pin")).await?;
    assert!(!format!("{history:?}").contains("1234"));
    let data = AttributeData::new("pin", "1234");
    assert!(!format!("{data:?}").contains("1234"));
    assert_eq!(row.plain()?.as_deref(), Some("1234"));
    assert_eq!(row.read()?, AttributeValue::String("1234".into()));
    Ok(())
}

#[laravel::test(app = create)]
async fn a_ciphertext_from_another_key_fails_without_echoing_it(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    create!(Attribute {
        owner_type: Some("product".to_owned()),
        owner_id: Some(product.id),
        name: "pin".to_owned(),
        value: Some("eyJpdiI6ImJhZCJ9".to_owned()),
        value_type: Some("string".to_owned()),
        is_encrypted: true,
        unique_hash: None,
        meta: None,
        deleted_at: None,
    })
    .await?;
    let error = product
        .attribute("pin")
        .await
        .err()
        .ok_or_else(|| laravel::Error::msg("no error"))?;
    assert_eq!(error.to_string(), "Attribute [pin] could not be decrypted.");
    assert!(!format!("{error:?}").contains("eyJpdiI6ImJhZCJ9"));
    Ok(())
}

#[laravel::test(app = create_whole_set)]
async fn whole_set_mode_validates_every_write_against_the_set(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    let attrs = product.attrs().await?;
    let error = attrs.set("type", "physical").await.err();
    assert_eq!(
        error.map(|error| error.to_string()).as_deref(),
        Some("Attribute [weight] failed validation: The weight field is required when type is physical.")
    );
    attrs
        .set_many([
            AttributeData::new("type", "physical"),
            AttributeData::new("weight", 1.5),
        ])
        .await?;
    // A single write is checked with the stored set around it.
    assert!(attrs.set("weight", AttributeValue::Null).await.is_err());
    attrs.set("type", "digital").await?;
    attrs.set("weight", AttributeValue::Null).await?;
    // A sync is checked as the set it leaves.
    let error = attrs.sync([AttributeData::new("type", "physical")], false).await.err();
    assert!(matches!(error, Some(AttributesError::FailedValidation { name, .. }) if name == "weight"));
    attrs.sync([AttributeData::new("type", "digital")], true).await?;
    assert_eq!(attrs.keys().await?, ["type"]);
    product.validate_attributes().await?;
    // Like Laravel, `gte` refuses a value whose other field is missing.
    assert!(attrs.set("price", 3).await.is_err());
    Ok(())
}
