//! The owner-side query scopes: typed equality, lists, ranges, presence and ordering.

// Integer-keyed owners and actors: the string-key builds run tests/string_keys.rs.
#![cfg(not(any(
    feature = "uuid-keys",
    feature = "ulid-keys",
    feature = "uuid-actor-keys",
    feature = "ulid-actor-keys"
)))]

mod common;

use attributes_for_rust_laravel::{AttributeDefinition, AttributeType, AttributeValue, HasAttributes};
use laravel::db::Condition;
use laravel::testing::prelude::*;
use serde_json::json;

use common::{Product, Team};

fn create() -> Application {
    common::app_with(
        vec![
            AttributeDefinition::new("rating", AttributeType::Integer),
            AttributeDefinition::new("weight", AttributeType::Float),
            AttributeDefinition::new("secret", AttributeType::Integer).encrypted(),
        ],
        &[],
    )
}

async fn ids(condition: Condition) -> laravel::Result<Vec<i64>> {
    let mut ids: Vec<i64> = Product::query()
        .filter(condition)
        .get()
        .await?
        .iter()
        .map(|product| product.id)
        .collect();
    ids.sort_unstable();
    Ok(ids)
}

#[laravel::test(app = create)]
async fn equality_is_typed(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (a, b, c, d) = (
        common::product().await?,
        common::product().await?,
        common::product().await?,
        common::product().await?,
    );
    a.attach_attribute("rating", 5).await?;
    b.attach_attribute("rating", "5").await?;
    c.attach_attribute("rating", 4).await?;
    d.attach_attribute("color", "5").await?;
    // A team with the same name and value never matches a product.
    let team: Team = common::team().await?;
    team.attach_attribute("rating", "5").await?;

    assert_eq!(ids(Product::where_attribute("rating", 5).await?).await?, [a.id, b.id]);
    // The needle takes the defined type: "5" is the integer 5 here.
    assert_eq!(ids(Product::where_attribute("rating", "5").await?).await?, [a.id, b.id]);
    // A needle the type can't take matches nothing of that type.
    assert_eq!(ids(Product::where_attribute("rating", "five").await?).await?.len(), 0);
    // An undefined name compares in the value's own type: text "5" isn't the integer 5.
    assert_eq!(ids(Product::where_attribute("color", "5").await?).await?, [d.id]);
    assert_eq!(ids(Product::where_attribute("color", 5).await?).await?.len(), 0);
    Ok(())
}

#[laravel::test(app = create)]
async fn integers_and_floats_match_each_other(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (a, b) = (common::product().await?, common::product().await?);
    a.attach_attribute("size", 2).await?;
    b.attach_attribute("size", 2.0).await?;
    assert_eq!(ids(Product::where_attribute("size", 2).await?).await?, [a.id, b.id]);
    assert_eq!(ids(Product::where_attribute("size", 2.0).await?).await?, [a.id, b.id]);
    Ok(())
}

#[laravel::test(app = create)]
async fn null_and_presence(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (a, b, c) = (
        common::product().await?,
        common::product().await?,
        common::product().await?,
    );
    a.attach_attribute("note", AttributeValue::Null).await?;
    b.attach_attribute("note", "hi").await?;
    c.attach_attribute("other", 1).await?;
    b.attach_attribute("gone", 1).await?;
    b.detach_attribute("gone").await?;

    assert_eq!(
        ids(Product::where_attribute("note", AttributeValue::Null).await?).await?,
        [a.id]
    );
    assert_eq!(ids(Product::where_attribute_null("note")).await?, [a.id]);
    assert_eq!(ids(Product::where_attribute_not_null("note")).await?, [b.id]);
    assert_eq!(ids(Product::where_has_attribute("note")).await?, [a.id, b.id]);
    assert_eq!(ids(Product::where_doesnt_have_attribute("note")).await?, [c.id]);
    assert!(
        ids(Product::where_has_attribute("gone")).await?.is_empty(),
        "a detached value isn't there"
    );
    Ok(())
}

#[laravel::test(app = create)]
async fn lists_match_any_value(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (a, b, c) = (
        common::product().await?,
        common::product().await?,
        common::product().await?,
    );
    a.attach_attribute("rating", 1).await?;
    b.attach_attribute("rating", 2).await?;
    c.attach_attribute("rating", AttributeValue::Null).await?;
    assert_eq!(
        ids(Product::where_attribute_in("rating", [1, 2]).await?).await?,
        [a.id, b.id]
    );
    assert_eq!(
        ids(Product::where_attribute_in("rating", [AttributeValue::Int(2), AttributeValue::Null]).await?).await?,
        [b.id, c.id]
    );
    assert_eq!(
        ids(Product::where_attribute_in("rating", Vec::<i64>::new()).await?)
            .await?
            .len(),
        0
    );
    Ok(())
}

#[laravel::test(app = create)]
async fn ranges_compare_numbers_as_numbers_and_dates_in_order(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (a, b, c, d) = (
        common::product().await?,
        common::product().await?,
        common::product().await?,
        common::product().await?,
    );
    a.attach_attribute("weight", 9.5).await?;
    b.attach_attribute("weight", 10).await?;
    c.attach_attribute("weight", 100).await?;
    // Text never takes part in a numeric range, nor does an encrypted number.
    d.attach_attribute("weight_text", "50").await?;
    d.attach_attribute("secret", 50).await?;

    assert_eq!(
        ids(Product::where_attribute_between("weight", 9, 10).await?).await?,
        [a.id, b.id]
    );
    assert_eq!(
        ids(Product::where_attribute_between("weight", "10", "200").await?).await?,
        [b.id, c.id]
    );
    assert_eq!(
        ids(Product::where_attribute_between("secret", 1, 100).await?)
            .await?
            .len(),
        0
    );

    a.attach_attribute("launched", common::at("2026-01-05T00:00:00Z"))
        .await?;
    b.attach_attribute("launched", common::at("2026-02-05T00:00:00Z"))
        .await?;
    c.attach_attribute("launched", "2026-03-05").await?;
    let between = Product::where_attribute_between(
        "launched",
        common::at("2026-01-01T00:00:00Z"),
        common::at("2026-02-28T00:00:00Z"),
    )
    .await?;
    // `launched` is undefined: the stored type is whatever each write inferred.
    assert_eq!(ids(between).await?, [a.id, b.id]);
    assert_eq!(
        ids(Product::where_attribute_between("weight_text", "1", "9").await?).await?,
        [d.id]
    );
    Ok(())
}

#[laravel::test(app = create)]
async fn owners_sort_by_an_attribute(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (a, b, c, d) = (
        common::product().await?,
        common::product().await?,
        common::product().await?,
        common::product().await?,
    );
    a.attach_attribute("weight", 10).await?;
    b.attach_attribute("weight", 9.5).await?;
    c.attach_attribute("weight", 100).await?;
    d.attach_attribute("label", "x").await?;

    let sorted = |direction: &'static str| async move {
        let query = Product::order_by_attribute(
            Product::query().filter(Product::where_has_attribute("weight")),
            "weight",
            direction,
        )?;
        let products: Vec<Product> = query.get().await?;
        Ok::<_, laravel::Error>(products.iter().map(|product| product.id).collect::<Vec<_>>())
    };
    assert_eq!(sorted("asc").await?, [b.id, a.id, c.id], "numerically, not as text");
    assert_eq!(sorted("DESC").await?, [c.id, a.id, b.id]);
    assert_eq!(sorted("sideways").await?, [b.id, a.id, c.id]);

    a.attach_attribute("name", "beta").await?;
    b.attach_attribute("name", "alpha").await?;
    let by_name = Product::order_by_attribute(
        Product::query().filter(Product::where_has_attribute("name")),
        "name",
        "asc",
    )?
    .get()
    .await?;
    assert_eq!(
        by_name.iter().map(|product| product.id).collect::<Vec<_>>(),
        [b.id, a.id]
    );
    assert_eq!(json!(by_name.len()), json!(2));
    Ok(())
}
