//! Reads, writes, detaching, typing, meta and definitions through an owner's handle.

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
    Owner, OwnerAttributes, attributes,
};
use laravel::testing::prelude::*;
use laravel::validation::Rule;
use serde_json::json;

use common::{Product, Team, r};

fn create() -> Application {
    common::app_with(
        vec![
            AttributeDefinition::new("rating", AttributeType::Integer).rules([Rule::min_value(1), Rule::max_value(5)]),
            AttributeDefinition::new("retries", AttributeType::Integer).default_value(3),
            AttributeDefinition::new("note", AttributeType::String).required(),
            AttributeDefinition::new("launched", AttributeType::DateTime),
            AttributeDefinition::new("price", AttributeType::Float),
        ],
        &[],
    )
}

fn create_strict() -> Application {
    common::app_with(
        vec![AttributeDefinition::new("rating", AttributeType::Integer)],
        &[("ATTRIBUTES_STRICT", "true")],
    )
}

#[laravel::test(app = create)]
async fn values_keep_their_type(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    let attrs = product.attrs().await?;
    attrs.set("rating", "4").await?;
    attrs.set("color", "red").await?;
    attrs.set("price", 9).await?;
    attrs.set("active", true).await?;
    attrs.set("tags", AttributeValue::array(json!(["a", "b"]))).await?;
    attrs.set("launched", "2026-03-04T05:06:07+02:00").await?;
    attrs.set("empty", AttributeValue::Null).await?;

    assert_eq!(attrs.get("rating").await?, AttributeValue::Int(4));
    assert_eq!(attrs.get("color").await?, AttributeValue::String("red".into()));
    assert_eq!(attrs.get("price").await?, AttributeValue::Float(9.0));
    assert_eq!(attrs.get("active").await?, AttributeValue::Bool(true));
    assert_eq!(attrs.get("tags").await?.to_array(), Some(json!(["a", "b"])));
    let launched = attrs.get("launched").await?.date().map(|date| date.timestamp());
    assert_eq!(launched, Some(common::at("2026-03-04T03:06:07Z")));
    assert_eq!(attrs.get("empty").await?, AttributeValue::Null);
    assert_eq!(
        attrs.keys().await?,
        ["rating", "color", "price", "active", "tags", "launched", "empty"]
    );
    assert_eq!(attrs.rows().await?.len(), 7);
    assert_eq!(
        attrs.all().await?.get("color"),
        Some(&AttributeValue::String("red".into()))
    );
    assert!(attrs.has("empty").await?);
    assert!(!attrs.has("missing").await?);
    assert!(attrs.find("missing").await?.is_none());
    assert_eq!(product.attribute("rating").await?.int(), Some(4));
    assert!(product.has_attribute("rating").await?);
    Ok(())
}

#[laravel::test(app = create)]
async fn unattached_names_read_their_default(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    let attrs = product.attrs().await?;
    assert_eq!(attrs.get("retries").await?, AttributeValue::Int(3));
    assert_eq!(attrs.get("undefined").await?, AttributeValue::Null);
    assert!(!attrs.has("retries").await?);
    attrs.set("retries", 7).await?;
    assert_eq!(attrs.get("retries").await?.int(), Some(7));
    Ok(())
}

#[laravel::test(app = create)]
async fn a_value_write_keeps_the_meta_and_new_meta_replaces_it(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    let attrs = product.attrs().await?;
    attrs
        .write(AttributeData::new("rating", 4).meta(json!({ "source": "import" })))
        .await?;
    attrs.set("rating", 5).await?;
    assert_eq!(attrs.meta_of("rating").await?, Some(json!({ "source": "import" })));
    attrs
        .write(AttributeData::new("rating", 5).meta(json!({ "source": "manual" })))
        .await?;
    assert_eq!(attrs.meta_of("rating").await?, Some(json!({ "source": "manual" })));

    // Meta alone leaves the value; an unattached name is attached with a null value.
    attrs.meta("rating", Some(json!({ "checked": true }))).await?;
    assert_eq!(attrs.get("rating").await?.int(), Some(5));
    attrs.meta("color", Some(json!({ "hex": "#f00" }))).await?;
    assert_eq!(attrs.get("color").await?, AttributeValue::Null);
    assert_eq!(attrs.meta_of("color").await?, Some(json!({ "hex": "#f00" })));
    attrs.meta("color", None).await?;
    assert_eq!(attrs.meta_of("color").await?, None);
    assert_eq!(attrs.meta_of("missing").await?, None);
    Ok(())
}

#[laravel::test(app = create)]
async fn detaching_trashes_and_a_reattach_starts_fresh(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    let attrs = product.attrs().await?;
    attrs
        .write(AttributeData::new("color", "red").meta(json!({ "a": 1 })))
        .await?;
    assert_eq!(product.detach_attribute("color").await?, 1);
    assert_eq!(attrs.forget(["color"]).await?, 0);
    assert!(!attrs.has("color").await?);
    let trashed = Attribute::query().filter(Attribute::only_trashed()).get().await?;
    assert_eq!(trashed.len(), 1);
    assert!(trashed[0].trashed());

    attrs.set("color", "blue").await?;
    let row = attrs
        .find("color")
        .await?
        .ok_or_else(|| laravel::Error::msg("no row"))?;
    assert_eq!(row.id, trashed[0].id, "the trashed row comes back");
    assert_eq!(row.meta, None, "its old meta isn't revived");
    assert_eq!(attrs.get("color").await?.string().as_deref(), Some("blue"));

    assert_eq!(attrs.forget_with(["color"], true).await?, 1);
    assert_eq!(Attribute::query().count().await?, 0);
    assert_eq!(attrs.forget(Vec::<String>::new()).await?, 0);
    Ok(())
}

#[laravel::test(app = create)]
async fn forget_except_and_sync_keep_only_the_given_names(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    let attrs = product.attrs().await?;
    attrs
        .set_many(AttributeData::collection([("a", 1), ("b", 2), ("c", 3)]))
        .await?;
    assert_eq!(attrs.forget_except(["b"], false).await?, ["a", "c"]);
    assert_eq!(attrs.keys().await?, ["b"]);

    attrs
        .sync(AttributeData::collection([("c", 4), ("d", 5)]), false)
        .await?;
    assert_eq!(attrs.keys().await?, ["c", "d"]);
    assert_eq!(attrs.get("c").await?.int(), Some(4));
    assert_eq!(Attribute::query().filter(Attribute::only_trashed()).count().await?, 2);

    attrs.sync(AttributeData::collection([("d", 6)]), true).await?;
    assert_eq!(
        Attribute::query().count().await?,
        1,
        "a forced sync purges the trashed rows too"
    );
    assert_eq!(attrs.forget_except(Vec::<String>::new(), true).await?, ["d"]);
    assert_eq!(Attribute::query().count().await?, 0);
    Ok(())
}

#[laravel::test(app = create)]
async fn refused_values_name_the_attribute(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    let attrs = product.attrs().await?;
    let error = attrs
        .set("rating", 9)
        .await
        .err()
        .ok_or_else(|| laravel::Error::msg("no error"))?;
    assert_eq!(error.attribute(), Some("rating"));
    assert_eq!(
        error.messages(),
        ["rating: The rating field must not be greater than 5."]
    );
    assert_eq!(laravel::Error::from(error.clone()).status().as_u16(), 422);

    let error = attrs
        .set("launched", "not a date")
        .await
        .err()
        .ok_or_else(|| laravel::Error::msg("no error"))?;
    assert_eq!(
        error.to_string(),
        "Attribute [launched] failed validation: The launched field must be a valid date."
    );
    // A value the type takes but can't store is refused by the cast.
    let error = attrs
        .set("price", AttributeValue::array(json!([1])))
        .await
        .err()
        .ok_or_else(|| laravel::Error::msg("no error"))?;
    assert_eq!(
        error.to_string(),
        "Attribute [price] failed validation: The price field must be a number."
    );
    assert!(!attrs.has("rating").await?);
    Ok(())
}

#[laravel::test(app = create)]
async fn set_many_writes_nothing_when_one_value_is_refused(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    let attrs = product.attrs().await?;
    let result = attrs
        .set_many([AttributeData::new("color", "red"), AttributeData::new("rating", 9)])
        .await;
    assert!(matches!(result, Err(AttributesError::FailedValidation { .. })));
    assert_eq!(Attribute::query().count().await?, 0);
    Ok(())
}

#[laravel::test(app = create)]
async fn required_attributes_are_checked_on_validate(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    let error = product.validate_attributes().await.err();
    assert!(matches!(&error, Some(AttributesError::MissingRequired { name }) if name == "note"));
    product.attach_attribute("note", "hi").await?;
    product.validate_attributes().await?;
    assert_eq!(attributes().await?.required_names(), ["note"]);
    Ok(())
}

#[laravel::test(app = create)]
async fn an_unsaved_owner_is_refused(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let mut unsaved: Product = common::product().await?;
    unsaved.id = 0;
    let error = unsaved.attach_attribute("color", "red").await.err();
    assert!(matches!(&error, Some(AttributesError::UnsavedOwner { owner, .. }) if owner == "product"));
    assert_eq!(
        error.map(|error| error.to_string()).as_deref(),
        Some("Attribute [color] cannot be written to an unsaved owner [product]; save the owner first.")
    );
    let error = unsaved
        .attrs()
        .await?
        .set_validated([AttributeData::new("color", "red")])
        .await
        .err();
    assert!(matches!(error, Some(AttributesError::UnsavedOwner { .. })));
    Ok(())
}

#[laravel::test(app = create_strict)]
async fn strict_mode_refuses_unknown_names(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    let attrs = product.attrs().await?;
    assert!(matches!(
        attrs.set("nope", 1).await,
        Err(AttributesError::Unknown { .. })
    ));
    assert!(matches!(
        attrs.meta("nope", None).await,
        Err(AttributesError::Unknown { .. })
    ));
    attrs.set("rating", 1).await?;
    let api = attributes().await?;
    assert!(api.is_strict());
    assert!(api.assert_known("rating", None).is_ok());
    // A model's own definition makes a name known for that model only.
    let team: Team = common::team().await?;
    team.attach_attribute("rating", "gold").await?;
    assert!(api.assert_known("motto", Some(&Owner::new(&team))).is_err());
    Ok(())
}

#[laravel::test(app = create)]
async fn a_model_definition_overrides_the_global_one(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let team: Team = common::team().await?;
    team.attach_attribute("rating", "gold").await?;
    assert_eq!(team.attribute("rating").await?.string().as_deref(), Some("gold"));

    let api = attributes().await?;
    let owner = Owner::new(&team);
    assert_eq!(
        api.resolve_for(Some(&owner), "rating")
            .map(|definition| definition.kind),
        Some(AttributeType::String)
    );
    assert_eq!(
        api.resolve_for(None, "rating").map(|definition| definition.kind),
        Some(AttributeType::Integer)
    );
    let names: Vec<String> = api
        .definitions_for(&owner)
        .into_iter()
        .map(|definition| definition.name)
        .collect();
    assert_eq!(names, ["rating", "retries", "note", "launched", "price"]);
    assert_eq!(api.default_for("retries", Some(&owner)), AttributeValue::Int(3));
    Ok(())
}

#[laravel::test(app = create)]
async fn definitions_can_change_at_runtime(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let api = attributes().await?;
    assert!(api.has_definition("rating"));
    api.define(AttributeDefinition::new("motto", AttributeType::String));
    assert_eq!(
        api.definition("motto").map(|definition| definition.kind),
        Some(AttributeType::String)
    );
    assert_eq!(api.definitions().len(), 6);
    api.forget_definition("motto");
    assert!(!api.has_definition("motto"));
    api.validate("rating", &AttributeValue::Int(3))
        .await
        .map_err(laravel::Error::from)?;
    api.validate("undefined", &AttributeValue::Int(3))
        .await
        .map_err(laravel::Error::from)?;
    api.flush_definitions();
    assert_eq!(api.definitions().len(), 0);
    assert!(!api.is_strict());
    Ok(())
}

#[laravel::test(app = create)]
async fn the_writer_stages_values_and_saves_them_together(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    let writer = product
        .stage_attributes()
        .set("a", 1)
        .set("b", 2)
        .set("c", 3)
        .meta("a", json!({ "x": 1 }))
        .forget(["c"]);
    assert_eq!(writer.staged().len(), 2);
    assert!(
        !format!("{writer:?}").contains("Int"),
        "Debug shows names, never values"
    );
    writer.save().await?;
    let attrs = product.attrs().await?;
    assert_eq!(attrs.keys().await?, ["a", "b"]);
    assert_eq!(attrs.meta_of("a").await?, Some(json!({ "x": 1 })));

    attrs.stage().set("b", 5).set("d", 6).except(["d"]).sync(false).await?;
    assert_eq!(attrs.keys().await?, ["b"]);
    attrs.stage().set("e", 1).set("f", 2).only(["f"]).save().await?;
    assert_eq!(attrs.keys().await?, ["b", "f"]);
    assert_eq!(attrs.stage().save().await?.len(), 0);
    Ok(())
}

#[laravel::test(app = create)]
async fn a_handle_resolves_from_any_owner(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    let handle = OwnerAttributes::resolve(Owner::new(&product)).await?;
    handle.set("a", 1).await?;
    assert_eq!(handle.owner().reference(), r(&product));
    assert_eq!(handle.owner(), &Owner::new(&product));
    assert!(format!("{handle:?}").contains("product"));
    assert_eq!(Owner::new(&product).column("team_id"), None);
    assert_eq!(Owner::new(&product).column("name"), Some("product".into()));
    Ok(())
}

fn dotted(envs: &[(&str, &str)]) -> Application {
    common::app_with(
        vec![AttributeDefinition::new("size.width", AttributeType::Integer).rules([Rule::max_value(10)])],
        envs,
    )
}

fn create_dotted() -> Application {
    dotted(&[])
}

fn create_dotted_whole_set() -> Application {
    dotted(&[("ATTRIBUTES_VALIDATE_WHOLE_SET", "true")])
}

const DOTTED: &str = "Attribute [size.width] failed validation: The size.width field must not be greater than 10.";

#[laravel::test(app = create_dotted)]
async fn a_dotted_name_is_validated_as_one_name(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    let error = product.attach_attribute("size.width", 11).await.err();
    assert_eq!(error.map(|error| error.to_string()).as_deref(), Some(DOTTED));
    product.attach_attribute("size.width", 9).await?;
    Ok(())
}

#[laravel::test(app = create_dotted_whole_set)]
async fn a_dotted_name_is_validated_as_one_name_in_a_set(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    let error = product.attach_attribute("size.width", 11).await.err();
    assert_eq!(error.as_ref().map(ToString::to_string).as_deref(), Some(DOTTED));
    assert_eq!(error.as_ref().and_then(AttributesError::attribute), Some("size.width"));
    product.attach_attribute("size.width", 9).await?;
    Ok(())
}

// Docs finding: every exported action is host-constructible and runs the manager's code.
#[laravel::test(app = create)]
async fn hosts_build_every_action_from_the_container(app: Application) -> laravel::Result<()> {
    use attributes_for_rust_laravel::actions::{
        AttachAttribute, AttachAttributes, AttachValidatedAttributes, DetachAttributes, DetachAttributesExcept,
        PruneAttributes, SyncAttributeMeta, SyncAttributes,
    };

    let _ = &app;
    let product: Product = common::product().await?;
    let owner = Owner::new(&product);
    AttachAttribute::from_container()
        .await?
        .execute(&owner, AttributeData::new("note", "hi"))
        .await?;
    AttachAttributes::from_container()
        .await?
        .execute(&owner, vec![AttributeData::new("color", "red")])
        .await?;
    AttachValidatedAttributes::from_container()
        .await?
        .execute(
            &owner,
            vec![AttributeData::new("note", "set"), AttributeData::new("rating", 4)],
        )
        .await?;
    SyncAttributeMeta::from_container()
        .await?
        .execute(&owner, "color", Some(json!({"unit": "none"})))
        .await?;
    let attrs = product.attrs().await?;
    assert_eq!(attrs.get("rating").await?, AttributeValue::Int(4));
    assert_eq!(
        DetachAttributes::from_container()
            .await?
            .execute(&owner, &["rating".to_owned()], false)
            .await?,
        1
    );
    assert_eq!(
        DetachAttributesExcept::from_container()
            .await?
            .execute(&owner, &["note".to_owned()], false)
            .await?,
        ["color"]
    );
    SyncAttributes::from_container()
        .await?
        .execute(&owner, vec![AttributeData::new("note", "synced")], true)
        .await?;
    assert_eq!(attrs.keys().await?, ["note"]);
    assert_eq!(PruneAttributes::new().execute(Some(0)).await?, 0);
    Ok(())
}

fn ghost_app(whole_set: &str) -> Application {
    common::app_with(
        vec![
            AttributeDefinition::new("sku", AttributeType::String)
                .unique(attributes_for_rust_laravel::UniqueScope::Global),
            AttributeDefinition::new("color", AttributeType::String),
        ],
        &[("ATTRIBUTES_VALIDATE_WHOLE_SET", whole_set)],
    )
}

fn create_ghost() -> Application {
    ghost_app("false")
}

fn create_ghost_whole_set() -> Application {
    ghost_app("true")
}

/// A product whose row is gone (a stale copy of a deleted one).
async fn ghost() -> laravel::Result<Product> {
    let product = common::product().await?;
    laravel::db::table("products")
        .filter(laravel::db::col("id").eq(product.id))
        .delete()
        .await?;
    Ok(product)
}

async fn refuses_every_write_to_a_ghost() -> laravel::Result<()> {
    let product = ghost().await?;
    let owner = Owner::new(&product);
    let api = attributes().await?;
    let unsaved = |result: Result<_, AttributesError>| matches!(result, Err(AttributesError::UnsavedOwner { .. }));
    assert!(unsaved(product.attach_attribute("sku", "X").await.map(|_| ())));
    assert!(unsaved(
        api.set(&owner, AttributeData::new("sku", "X")).await.map(|_| ())
    ));
    assert!(unsaved(
        api.set_many(&owner, vec![AttributeData::new("sku", "X")])
            .await
            .map(|_| ())
    ));
    assert!(unsaved(
        api.set_validated(&owner, vec![AttributeData::new("sku", "X")])
            .await
            .map(|_| ())
    ));
    assert!(unsaved(
        api.sync(&owner, vec![AttributeData::new("sku", "X")], false)
            .await
            .map(|_| ())
    ));
    assert!(unsaved(
        api.set_meta(&owner, "color", Some(json!({"a": 1}))).await.map(|_| ())
    ));
    assert_eq!(Attribute::query().count().await?, 0);
    // A real product can still take the value.
    common::product().await?.attach_attribute("sku", "X").await?;
    Ok(())
}

#[laravel::test(app = create_ghost)]
async fn a_missing_owner_row_is_refused(app: Application) -> laravel::Result<()> {
    let _ = &app;
    refuses_every_write_to_a_ghost().await
}

#[laravel::test(app = create_ghost_whole_set)]
async fn a_missing_owner_row_is_refused_under_whole_set_validation(app: Application) -> laravel::Result<()> {
    let _ = &app;
    refuses_every_write_to_a_ghost().await
}
