//! The README's usage example, run as written.

// Integer-keyed owners and actors: the string-key builds run tests/string_keys.rs.
#![cfg(not(any(
    feature = "uuid-keys",
    feature = "ulid-keys",
    feature = "uuid-actor-keys",
    feature = "ulid-actor-keys"
)))]

mod common;

use attributes_for_rust_laravel::{AttributeData, AttributeDefinition, AttributeType, HasAttributes, UniqueScope};
use laravel::testing::prelude::*;
use laravel::validation::Rule;

use common::Product;

fn create() -> Application {
    common::app_with(
        vec![
            AttributeDefinition::new("rating", AttributeType::Integer).rules([Rule::min_value(1), Rule::max_value(5)]),
            AttributeDefinition::new("sku", AttributeType::String).unique(UniqueScope::Global),
        ],
        &[],
    )
}

#[laravel::test(app = create)]
async fn the_readme_example_works(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;

    // README: Usage
    product.attach_attribute("rating", 5).await?;

    let attrs = product.attrs().await?;
    attrs
        .set_many([AttributeData::new("sku", "ABC-1"), AttributeData::new("color", "red")])
        .await?;

    assert_eq!(attrs.get("rating").await?.int(), Some(5));
    assert!(attrs.has("sku").await?);

    let rated = Product::query()
        .filter(Product::where_attribute("rating", 5).await?)
        .get()
        .await?;
    assert_eq!(rated.len(), 1);

    let error = product.attach_attribute("rating", 9).await.err();
    assert_eq!(
        error.map(|error| error.to_string()).as_deref(),
        Some("Attribute [rating] failed validation: The rating field must not be greater than 5.")
    );
    // README end
    Ok(())
}
