//! `laravel attributes:list` and `laravel attributes:prune`.

// Integer-keyed owners and actors: the string-key builds run tests/string_keys.rs.
#![cfg(not(any(
    feature = "uuid-keys",
    feature = "ulid-keys",
    feature = "uuid-actor-keys",
    feature = "ulid-actor-keys"
)))]

mod common;

use attributes_for_rust_laravel::{Attribute, AttributeData, AttributeDefinition, AttributeType, HasAttributes};
use laravel::testing::prelude::*;
use serde_json::json;

use common::Product;

fn create() -> Application {
    common::app_with(
        vec![AttributeDefinition::new("token", AttributeType::String).encrypted()],
        &[],
    )
}

#[laravel::test(app = create)]
async fn the_list_shows_an_owners_attributes(app: Application) -> laravel::Result<()> {
    let product: Product = common::product().await?;
    let attrs = product.attrs().await?;
    attrs
        .set_many([
            AttributeData::new("rating", 5).meta(json!({ "source": "a/b" })),
            AttributeData::new("active", false),
            AttributeData::new("tags", attributes_for_rust_laravel::AttributeValue::array(json!(["x"]))),
            AttributeData::new("launched", common::at("2026-03-04T05:06:07Z")),
            AttributeData::new("token", "sk_live_secret"),
            AttributeData::new("empty", attributes_for_rust_laravel::AttributeValue::Null).meta(json!([])),
        ])
        .await?;

    let id = product.id.to_string();
    app.command(&format!("attributes:list product {id}"))
        .await
        .assert_successful()
        .assert_output_contains("rating")
        .assert_output_contains("{\"source\":\"a\\/b\"}")
        .assert_output_contains("false")
        .assert_output_contains("[\"x\"]")
        .assert_output_contains("\"2026-03-04T05:06:07.000000Z\"")
        .assert_output_contains("[encrypted]")
        .assert_output_missing("sk_live_secret");
    Ok(())
}

#[laravel::test(app = create)]
async fn the_list_says_when_there_is_nothing(app: Application) -> laravel::Result<()> {
    app.command("attributes:list product 999")
        .await
        .assert_successful()
        .assert_error_output_contains("No attributes found for [product#999].");
    // Only the canonical spelling names a key: `05` and ` 5` aren't row 5.
    let product: Product = common::product().await?;
    product.attach_attribute("rating", 5).await?;
    for spelling in [format!("0{}", product.id), format!("+{}", product.id)] {
        app.command(&format!("attributes:list product {spelling}"))
            .await
            .assert_successful()
            .assert_error_output_contains(&format!("No attributes found for [product#{spelling}]."));
    }
    app.command("attributes:list product abc")
        .await
        .assert_successful()
        .assert_error_output_contains("No attributes found for [product#abc].");
    Ok(())
}

#[laravel::test(app = create)]
async fn pruning_asks_first_unless_forced(app: Application) -> laravel::Result<()> {
    let product: Product = common::product().await?;
    app.command("attributes:prune --force")
        .await
        .assert_successful()
        .assert_error_output_contains("No attributes to prune.");

    app.travel_to(common::at("2026-01-01T00:00:00Z"));
    product.attach_attribute("a", 1).await?;
    product.detach_attribute("a").await?;
    app.travel_to(common::at("2026-03-01T00:00:00Z"));

    app.command("attributes:prune")
        .expects_confirmation("Permanently delete 1 trashed attribute(s)?", false)
        .await
        .assert_successful()
        .assert_error_output_contains("Pruning cancelled.");
    assert_eq!(Attribute::query().count().await?, 1);

    app.command("attributes:prune --days=100 --force")
        .await
        .assert_successful()
        .assert_error_output_contains("No attributes to prune.");

    app.command("attributes:prune")
        .expects_confirmation("Permanently delete 1 trashed attribute(s)?", true)
        .await
        .assert_successful()
        .assert_error_output_contains("Pruned 1 attribute(s).");
    assert_eq!(Attribute::query().count().await?, 0);
    Ok(())
}

#[laravel::test(app = create)]
async fn pruning_refuses_a_junk_age(app: Application) -> laravel::Result<()> {
    for days in ["-1", "abc", "1.5"] {
        app.command(&format!("attributes:prune --days={days} --force"))
            .await
            .assert_exit_code(1)
            .assert_error_output_contains("--days must be a whole number of days (0 or more).");
    }
    Ok(())
}
