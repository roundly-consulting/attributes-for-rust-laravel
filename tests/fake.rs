//! The recording fake: it runs every call and records the writes for its assertions.

// Integer-keyed owners and actors: the string-key builds run tests/string_keys.rs.
#![cfg(not(any(
    feature = "uuid-keys",
    feature = "ulid-keys",
    feature = "uuid-actor-keys",
    feature = "ulid-actor-keys"
)))]

mod common;

use std::sync::Arc;

use attributes_for_rust_laravel::{
    AttributeData, AttributeValue, AttributesApi, AttributesFake, HasAttributes, Verb, attributes,
};
use laravel::testing::prelude::*;
use serde_json::json;

use common::{Product, r};

async fn fake(app: &Application) -> laravel::Result<Arc<AttributesFake>> {
    let fake = Arc::new(AttributesFake::new(attributes().await?));
    app.swap_as(fake.clone() as Arc<dyn AttributesApi>);
    Ok(fake)
}

#[laravel::test(app = common::create)]
async fn the_fake_records_every_write(app: Application) -> laravel::Result<()> {
    let fake = fake(&app).await?;
    fake.assert_nothing_written();
    let product: Product = common::product().await?;
    let owner = r(&product);

    product.attach_attribute("rating", 5).await?;
    let attrs = product.attrs().await?;
    attrs.set_many([AttributeData::new("a", 1)]).await?;
    attrs.set_validated([AttributeData::new("b", 2)]).await?;
    attrs.meta("rating", Some(json!({ "x": 1 }))).await?;
    attrs.forget(["a", "missing"]).await?;
    attrs.forget_except(["rating", "b"], false).await?;
    attrs
        .sync([AttributeData::new("rating", 4), AttributeData::new("b", 2)], false)
        .await?;
    attributes().await?.prune(None).await.map_err(laravel::Error::from)?;

    fake.assert_set(&owner, "rating", Some(&5.into()));
    fake.assert_set(&owner, "a", None);
    fake.assert_set(&owner, "b", Some(&2.into()));
    fake.assert_meta_set(&owner, "rating", Some(&json!({ "x": 1 })));
    fake.assert_meta_set(&owner, "rating", None);
    fake.assert_forgotten(&owner, "a");
    fake.assert_synced(&owner, Some(&[("b", 2.into()), ("rating", 4.into())]));
    fake.assert_synced(&owner, None);
    fake.assert_pruned();
    let verbs: Vec<Verb> = fake.recorded().iter().map(|write| write.verb).collect();
    assert_eq!(
        verbs,
        [
            Verb::Set,
            Verb::Set,
            Verb::Set,
            Verb::Meta,
            Verb::Forget,
            Verb::Sync,
            Verb::Prune
        ]
    );
    // The real writes happened.
    assert_eq!(product.attribute("rating").await?.int(), Some(4));
    assert!(!format!("{fake:?}").contains("Int(5)"), "Debug never prints a value");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn purges_are_recorded_as_forced_forgets(app: Application) -> laravel::Result<()> {
    let fake = fake(&app).await?;
    let product: Product = common::product().await?;
    product.purge_attributes().await?;
    fake.assert_nothing_forgotten();
    product.attach_attribute("a", 1).await?;
    product.purge_attributes().await?;
    fake.assert_forgotten(&r(&product), "a");
    assert!(
        fake.recorded()
            .iter()
            .any(|write| write.verb == Verb::Forget && write.force)
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_fake_passes_reads_and_definitions_through(app: Application) -> laravel::Result<()> {
    let fake = fake(&app).await?;
    let product: Product = common::product().await?;
    product.attach_attribute("a", 1).await?;
    let api = attributes().await?;
    let owner = attributes_for_rust_laravel::Owner::new(&product);
    assert_eq!(
        api.get(&owner, "a").await.map_err(laravel::Error::from)?,
        AttributeValue::Int(1)
    );
    assert!(api.has(&owner, "a").await.map_err(laravel::Error::from)?);
    assert!(api.find(&owner, "a").await.map_err(laravel::Error::from)?.is_some());
    assert_eq!(api.all(&owner).await.map_err(laravel::Error::from)?.len(), 1);
    assert!(
        api.history(&owner, None)
            .await
            .map_err(laravel::Error::from)?
            .is_empty()
    );
    api.validate_owner(&owner).await.map_err(laravel::Error::from)?;
    api.define(attributes_for_rust_laravel::AttributeDefinition::new(
        "n",
        attributes_for_rust_laravel::AttributeType::Integer,
    ));
    assert!(api.has_definition("n"));
    assert!(api.definition("n").is_some());
    assert_eq!(api.definitions().len(), 1);
    assert_eq!(api.definitions_for(&owner).len(), 1);
    assert!(api.resolve_for(Some(&owner), "n").is_some());
    assert_eq!(api.default_for("n", None), AttributeValue::Null);
    assert_eq!(api.required_names().len(), 0);
    assert!(api.validate("n", &"x".into()).await.is_err());
    assert!(api.validate_for(Some(&owner), "n", &"x".into()).await.is_err());
    assert!(api.validate_set(&owner, &indexmap::IndexMap::new()).await.is_ok());
    assert!(api.assert_unique(&owner, "n", &1.into()).await.is_ok());
    assert!(!api.is_strict());
    assert!(api.assert_known("zzz", None).is_ok());
    api.resolve_actor_using(None);
    api.forget_definition("n");
    api.flush_definitions();
    assert_eq!(api.definitions().len(), 0);
    fake.assert_nothing_synced();
    fake.assert_nothing_meta_set();
    fake.assert_nothing_pruned();
    fake.assert_nothing_forgotten();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_refused_write_is_not_recorded(app: Application) -> laravel::Result<()> {
    let fake = fake(&app).await?;
    let mut unsaved: Product = common::product().await?;
    unsaved.id = 0;
    assert!(unsaved.attach_attribute("a", 1).await.is_err());
    fake.assert_nothing_set();
    Ok(())
}

#[test]
#[should_panic(expected = "Failed asserting that attribute [rating] was set to the given value.")]
fn a_missing_set_fails() {
    let fake = recording_fake();
    fake.assert_set(
        &package_toolkit_for_rust_laravel::reference::ModelRef::new("product", 1),
        "rating",
        Some(&1.into()),
    );
}

#[test]
#[should_panic(expected = "Failed asserting that attribute [rating] was set.")]
fn a_missing_set_of_any_value_fails() {
    recording_fake().assert_set(
        &package_toolkit_for_rust_laravel::reference::ModelRef::new("product", 1),
        "rating",
        None,
    );
}

#[test]
#[should_panic(expected = "Failed asserting that attribute [a] was forgotten.")]
fn a_missing_forget_fails() {
    recording_fake().assert_forgotten(
        &package_toolkit_for_rust_laravel::reference::ModelRef::new("product", 1),
        "a",
    );
}

#[test]
#[should_panic(expected = "Failed asserting that the owner's attributes were synced.")]
fn a_missing_sync_fails() {
    recording_fake().assert_synced(
        &package_toolkit_for_rust_laravel::reference::ModelRef::new("product", 1),
        None,
    );
}

#[test]
#[should_panic(expected = "Failed asserting that the owner's attributes were synced to the given set.")]
fn a_missing_sync_to_a_set_fails() {
    recording_fake().assert_synced(
        &package_toolkit_for_rust_laravel::reference::ModelRef::new("product", 1),
        Some(&[]),
    );
}

#[test]
#[should_panic(expected = "Failed asserting that the meta of attribute [a] was set.")]
fn a_missing_meta_fails() {
    recording_fake().assert_meta_set(
        &package_toolkit_for_rust_laravel::reference::ModelRef::new("product", 1),
        "a",
        None,
    );
}

#[test]
#[should_panic(expected = "Failed asserting that attributes were pruned.")]
fn a_missing_prune_fails() {
    recording_fake().assert_pruned();
}

/// A fake over an API that can't be reached: only the assertions are exercised.
fn recording_fake() -> AttributesFake {
    AttributesFake::new(laravel::container::Inject::from(Arc::new(
        attributes_for_rust_laravel::AttributesManager::with_definitions([]),
    ) as Arc<dyn AttributesApi>))
}
