//! An owner can carry its own definitions, resolved per instance (the PHP twin's instance
//! `attributeDefinitions()`), instead of the model type's static ones.

// Integer-keyed owners and actors: the string-key builds run tests/string_keys.rs.
#![cfg(not(any(
    feature = "uuid-keys",
    feature = "ulid-keys",
    feature = "uuid-actor-keys",
    feature = "ulid-actor-keys"
)))]

mod common;

use attributes_for_rust_laravel::{AttributeDefinition, AttributeType, AttributeValue, Owner, OwnerAttributes};
use laravel::model::create;
use laravel::testing::prelude::*;

use common::Product;

#[laravel::test(app = common::create)]
async fn an_owner_with_its_own_definitions_casts_by_them(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product = create!(Product { name: "Lamp" }).await?;
    let owner = Owner::new(&product).with_definitions(vec![AttributeDefinition::new("stock", AttributeType::Integer)]);
    let attributes = OwnerAttributes::resolve(owner).await?;
    attributes.set("stock", "42").await?;
    assert_eq!(attributes.get("stock").await?, AttributeValue::Int(42));
    Ok(())
}
