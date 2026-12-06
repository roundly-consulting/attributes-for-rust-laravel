//! The revision history and its actor, events, pruning and purging.

// Integer-keyed owners and actors: the string-key builds run tests/string_keys.rs.
#![cfg(not(any(
    feature = "uuid-keys",
    feature = "ulid-keys",
    feature = "uuid-actor-keys",
    feature = "ulid-actor-keys"
)))]

mod common;

use std::sync::{Arc, LazyLock, Mutex};

use attributes_for_rust_laravel::events::{AttributeAttached, AttributeDetached, AttributesSynced};
use attributes_for_rust_laravel::{
    Attribute, AttributeData, AttributeRevision, AttributeRevisionResource, AttributesError, HasAttributes,
    RevisionType, attributes,
};
use laravel::event::Event;
use laravel::testing::prelude::*;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde_json::json;

use common::{Product, r};

fn create_history() -> Application {
    common::app_with(
        Vec::new(),
        &[("ATTRIBUTES_HISTORY", "true"), ("ATTRIBUTES_HISTORY_ACTOR", "true")],
    )
}

fn create_history_without_actor() -> Application {
    common::app_with(Vec::new(), &[("ATTRIBUTES_HISTORY", "true")])
}

fn create_keeping_rows() -> Application {
    common::app_with(Vec::new(), &[("ATTRIBUTES_DELETE_WITH_OWNER", "false")])
}

static EVENTS: LazyLock<Mutex<Vec<String>>> = LazyLock::new(Mutex::default);

fn record(event: String) {
    if let Ok(mut events) = EVENTS.lock() {
        events.push(event);
    }
}

fn recorded() -> Vec<String> {
    EVENTS.lock().map_or_else(|_| Vec::new(), |events| events.clone())
}

fn create_listening() -> Application {
    common::configure_with(attributes_for_rust_laravel::AttributesServiceProvider::new(), &[])
        .with_events(|events, _| {
            events.listen(async |event: Event<AttributeAttached>| {
                record(format!("attached {} {}", event.attribute.name, event.owner.kind));
            });
            events.listen(async |event: Event<AttributeDetached>| {
                record(format!("detached {}", event.name));
            });
            events.listen(async |event: Event<AttributesSynced>| {
                let names: Vec<&str> = event.attributes.iter().map(|data| data.name.as_str()).collect();
                record(format!("synced {}", names.join(",")));
            });
        })
        .create()
}

#[laravel::test(app = common::create)]
async fn history_is_off_by_default(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    product.attach_attribute("a", 1).await?;
    product.detach_attribute("a").await?;
    assert_eq!(product.attribute_history(None).await?.len(), 0);
    Ok(())
}

#[laravel::test(app = create_history)]
async fn every_change_is_recorded_with_its_actor(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob) = (common::user("ada").await?, common::user("bob").await?);
    let product: Product = common::product().await?;
    let api = attributes().await?;
    let bob_ref = r(&bob);
    api.resolve_actor_using(Some(Arc::new(move || Some(bob_ref.clone()))));

    let attrs = product.attrs().await?;
    attrs.by(Some(r(&ada)))?.set("a", 1).await?;
    attrs.set("a", 2).await?;
    attrs.by(None)?.forget(["a"]).await?;
    attrs.set("b", 1).await?;

    let history = product.attribute_history(None).await?;
    let summary: Vec<(String, RevisionType, Option<ModelRef>)> = history
        .iter()
        .map(|revision| (revision.name.clone(), revision.r#type, revision.actor()))
        .collect();
    assert_eq!(
        summary,
        vec![
            ("b".to_owned(), RevisionType::Attached, Some(r(&bob))),
            ("a".to_owned(), RevisionType::Detached, None),
            ("a".to_owned(), RevisionType::Updated, Some(r(&bob))),
            ("a".to_owned(), RevisionType::Attached, Some(r(&ada))),
        ]
    );
    assert_eq!(product.attribute_history(Some("b")).await?.len(), 1);
    assert_eq!(history[0].owner(), Some(r(&product)));

    let rendered = serde_json::to_value(AttributeRevisionResource::collection(&history).await?)?;
    testing_for_rust_laravel::json::assert_no_class_names(&rendered);
    assert_eq!(rendered[0]["actor"], json!({ "id": bob.id, "type": "user" }));
    assert_eq!(rendered[1]["actor"], json!(null));
    assert_eq!(rendered[0]["type"], "attached");

    api.resolve_actor_using(None);
    attrs.set("c", 1).await?;
    assert_eq!(product.attribute_history(Some("c")).await?[0].actor(), None);
    Ok(())
}

#[laravel::test(app = create_history)]
async fn a_named_actor_must_be_saved(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    let error = product.attrs().await?.by(Some(ModelRef::new("user", 0))).err();
    assert_eq!(
        error.map(|error| error.to_string()).as_deref(),
        Some("A revision actor must be a saved model or null, [user] given.")
    );
    let error = product.attrs().await?.by(Some(ModelRef::new("user", "abc"))).err();
    assert!(matches!(error, Some(AttributesError::InvalidActor { .. })));
    Ok(())
}

#[laravel::test(app = create_history_without_actor)]
async fn the_actor_is_left_out_when_actor_recording_is_off(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = common::user("ada").await?;
    let product: Product = common::product().await?;
    product.attrs().await?.by(Some(r(&ada)))?.set("a", 1).await?;
    let history = product.attribute_history(None).await?;
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].actor(), None);
    Ok(())
}

#[laravel::test(app = create_history)]
async fn a_failed_write_records_nothing(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    attributes()
        .await?
        .define(attributes_for_rust_laravel::AttributeDefinition::new(
            "n",
            attributes_for_rust_laravel::AttributeType::Integer,
        ));
    let result = product
        .attrs()
        .await?
        .set_many([AttributeData::new("a", 1), AttributeData::new("n", "x")])
        .await;
    assert!(result.is_err());
    assert_eq!(AttributeRevision::query().count().await?, 0);
    Ok(())
}

#[laravel::test(app = create_listening)]
async fn writes_announce_themselves_after_commit(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    let attrs = product.attrs().await?;
    attrs.set("a", 1).await?;
    attrs.meta("a", Some(json!({ "x": 1 }))).await?;
    attrs.forget(["a", "a", "missing"]).await?;
    attrs.sync([AttributeData::new("b", 1)], false).await?;
    assert_eq!(
        recorded(),
        [
            "attached a product",
            "attached a product",
            "detached a",
            "attached b product",
            "synced b"
        ]
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn pruning_removes_rows_detached_long_ago(app: Application) -> laravel::Result<()> {
    let product: Product = common::product().await?;
    app.travel_to(common::at("2026-01-01T00:00:00Z"));
    product.attach_attribute("old", 1).await?;
    product.detach_attribute("old").await?;
    app.travel_to(common::at("2026-02-20T00:00:00Z"));
    product.attach_attribute("recent", 1).await?;
    product.detach_attribute("recent").await?;
    product.attach_attribute("live", 1).await?;
    app.travel_to(common::at("2026-03-01T00:00:00Z"));

    let api = attributes().await?;
    assert_eq!(api.prune(None).await.map_err(laravel::Error::from)?, 1);
    assert_eq!(api.prune(Some(100)).await.map_err(laravel::Error::from)?, 0);
    assert_eq!(
        api.prune(Some(-5)).await.map_err(laravel::Error::from)?,
        1,
        "a negative age is zero"
    );
    assert_eq!(api.prune(Some(i64::MAX)).await.map_err(laravel::Error::from)?, 0);
    assert_eq!(Attribute::query().count().await?, 1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn purging_removes_every_row_of_the_owner(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (product, other): (Product, Product) = (common::product().await?, common::product().await?);
    product.attach_attribute("a", 1).await?;
    product.attach_attribute("b", 1).await?;
    product.detach_attribute("b").await?;
    other.attach_attribute("a", 1).await?;
    assert_eq!(product.purge_attributes().await?, 2);
    assert_eq!(Attribute::query().count().await?, 1);
    Ok(())
}

#[laravel::test(app = create_keeping_rows)]
async fn purging_is_off_when_rows_outlive_their_owner(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    product.attach_attribute("a", 1).await?;
    assert_eq!(product.purge_attributes().await?, 0);
    assert_eq!(Attribute::query().count().await?, 1);
    Ok(())
}
