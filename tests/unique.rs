//! Unique values: per owner type, global, within a scope (a config column or a resolver), legacy
//! rows without a hash, and encrypted unique values.

// Integer-keyed owners and actors: the string-key builds run tests/string_keys.rs.
#![cfg(not(any(
    feature = "uuid-keys",
    feature = "ulid-keys",
    feature = "uuid-actor-keys",
    feature = "ulid-actor-keys"
)))]

mod common;

use attributes_for_rust_laravel::{
    Attribute, AttributeDefinition, AttributeType, AttributesError, HasAttributes, Owner, ScopeResolver, ScopeValue,
    UniqueScope, attributes,
};
use laravel::model::create;
use laravel::testing::prelude::*;

use common::{Product, Team, r};

fn create() -> Application {
    common::app_with(
        vec![
            AttributeDefinition::new("code", AttributeType::String).unique(UniqueScope::Owner),
            AttributeDefinition::new("sku", AttributeType::String).unique(UniqueScope::Global),
            AttributeDefinition::new("secret", AttributeType::String)
                .unique(UniqueScope::Global)
                .encrypted(),
            AttributeDefinition::new("slot", AttributeType::Integer).unique(UniqueScope::Scope),
            AttributeDefinition::new("seat", AttributeType::Integer)
                .unique_within(ScopeResolver::using(|owner| owner.column("tenant"))),
            AttributeDefinition::new("badge", AttributeType::String).unique_within("team_id"),
            AttributeDefinition::new("plain", AttributeType::String).unique(UniqueScope::None),
        ],
        &[("ATTRIBUTES_UNIQUE_SCOPE", "team_id")],
    )
}

fn create_without_scope() -> Application {
    common::app_with(
        vec![AttributeDefinition::new("slot", AttributeType::Integer).unique(UniqueScope::Scope)],
        &[],
    )
}

fn duplicate<T: std::fmt::Debug>(result: Result<T, AttributesError>) -> UniqueScope {
    match result {
        Err(AttributesError::Duplicate { scope, .. }) => scope,
        other => panic!("expected a duplicate, got {other:?}"),
    }
}

#[laravel::test(app = create)]
async fn owner_scope_is_unique_per_owner_type(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (one, two): (Product, Product) = (common::product().await?, common::product().await?);
    one.attach_attribute("code", "A").await?;
    assert_eq!(duplicate(two.attach_attribute("code", "A").await), UniqueScope::Owner);
    // The same owner rewrites its own value; another owner type may hold it.
    one.attach_attribute("code", "A").await?;
    let team: Team = common::team().await?;
    team.attach_attribute("code", "A").await?;
    // Null is never a duplicate.
    two.attach_attribute("code", attributes_for_rust_laravel::AttributeValue::Null)
        .await?;
    one.attach_attribute("code", attributes_for_rust_laravel::AttributeValue::Null)
        .await?;
    two.attach_attribute("code", "A").await?;
    Ok(())
}

#[laravel::test(app = create)]
async fn global_scope_spans_owner_types_and_a_detach_frees_the_value(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    let team: Team = common::team().await?;
    product.attach_attribute("sku", "ABC").await?;
    let error = team.attach_attribute("sku", "ABC").await.err();
    assert_eq!(
        error.as_ref().map(ToString::to_string).as_deref(),
        Some("Attribute [sku] must be unique (global); the given value already exists.")
    );
    assert_eq!(
        error.map(|error| laravel::Error::from(error).status().as_u16()),
        Some(409)
    );
    product.detach_attribute("sku").await?;
    team.attach_attribute("sku", "ABC").await?;
    // The trashed row gave its hash up.
    let trashed = Attribute::query().filter(Attribute::only_trashed()).get().await?;
    assert_eq!(trashed.len(), 1);
    assert_eq!(trashed[0].unique_hash, None);
    Ok(())
}

#[laravel::test(app = create)]
async fn the_database_index_refuses_what_the_pre_check_cannot_see(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (one, two, three): (Product, Product, Product) = (
        common::product().await?,
        common::product().await?,
        common::product().await?,
    );
    one.attach_attribute("sku", "RACE").await?;
    // Keep the hash on a trashed row: the pre-check skips trashed rows, the unique index doesn't,
    // as with a writer that committed between our check and our insert.
    Attribute::query()
        .update()
        .deleted_at(Some(common::at("2026-01-01T00:00:00Z")))
        .await?;
    assert_eq!(
        duplicate(two.attach_attribute("sku", "RACE").await),
        UniqueScope::Global
    );
    // The same on an update of an existing row.
    three.attach_attribute("sku", "OTHER").await?;
    assert_eq!(
        duplicate(three.attach_attribute("sku", "RACE").await),
        UniqueScope::Global
    );
    assert_eq!(three.attribute("sku").await?.string().as_deref(), Some("OTHER"));
    Ok(())
}

#[laravel::test(app = create)]
async fn legacy_rows_without_a_hash_still_count(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (one, two): (Product, Product) = (common::product().await?, common::product().await?);
    let legacy = |owner: i64, name: &'static str, value: &'static str| async move {
        create!(Attribute {
            owner_type: Some("product".to_owned()),
            owner_id: Some(owner),
            name: name.to_owned(),
            value: Some(value.to_owned()),
            value_type: Some("string".to_owned()),
            is_encrypted: false,
            unique_hash: None,
            meta: None,
            deleted_at: None,
        })
        .await
    };
    legacy(one.id, "code", "OLD").await?;
    assert_eq!(duplicate(two.attach_attribute("code", "OLD").await), UniqueScope::Owner);
    legacy(one.id, "badge", "B1").await?;
    let mut one_in_team = one.clone();
    laravel::model::update!(one_in_team { team_id: Some(7) }).await?;
    let three: Product = common::product_in(7).await?;
    assert_eq!(
        duplicate(three.attach_attribute("badge", "B1").await),
        UniqueScope::Scope
    );
    let four: Product = common::product_in(8).await?;
    four.attach_attribute("badge", "B1").await?;
    Ok(())
}

#[laravel::test(app = create)]
async fn scope_uniqueness_follows_the_configured_column(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (red, blue) = (common::product_in(1).await?, common::product_in(2).await?);
    let red_two = common::product_in(1).await?;
    red.attach_attribute("slot", 1).await?;
    blue.attach_attribute("slot", 1).await?;
    assert_eq!(duplicate(red_two.attach_attribute("slot", 1).await), UniqueScope::Scope);

    let nowhere: Product = common::product().await?;
    let error = nowhere.attach_attribute("slot", 1).await.err();
    assert_eq!(
        error.map(|error| error.to_string()).as_deref(),
        Some(
            "Attribute [slot] is unique per scope, but its owner resolved no scope (null); give the owner its scope model first."
        )
    );
    Ok(())
}

#[laravel::test(app = create)]
async fn scope_uniqueness_follows_a_resolver(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let tenant = |name: &str| {
        let name = name.to_owned();
        async move { create!(Product { tenant: Some(name) }).await }
    };
    let (acme, acme_two, globex) = (tenant("acme").await?, tenant("acme").await?, tenant("globex").await?);
    acme.attach_attribute("seat", 4).await?;
    globex.attach_attribute("seat", 4).await?;
    assert!(acme_two.attach_attribute("seat", 4).await.is_err());

    let blank = tenant("").await?;
    let error = blank.attach_attribute("seat", 4).await.err();
    assert!(matches!(
        error,
        Some(AttributesError::UnresolvedScope { resolved: "string", .. })
    ));
    assert_eq!(
        format!("{:?}", ScopeResolver::using(|_| Some(ScopeValue::Int(1)))),
        "Using(..)"
    );
    assert_eq!(format!("{:?}", ScopeResolver::from("team_id")), "Column(\"team_id\")");
    Ok(())
}

#[laravel::test(app = create_without_scope)]
async fn scope_uniqueness_needs_a_scope(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product_in(1).await?;
    let error = product.attach_attribute("slot", 1).await.err();
    assert!(matches!(error, Some(AttributesError::NoScope { .. })));
    Ok(())
}

#[laravel::test(app = create)]
async fn encrypted_unique_values_compare_through_a_blind_index(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (one, two): (Product, Product) = (common::product().await?, common::product().await?);
    one.attach_attribute("secret", "s3cr3t").await?;
    let row = Attribute::query()
        .first()
        .await?
        .ok_or_else(|| laravel::Error::msg("no row"))?;
    assert!(row.is_encrypted);
    assert_ne!(row.value.as_deref(), Some("s3cr3t"));
    assert!(row.unique_hash.is_some());
    let error = two.attach_attribute("secret", "s3cr3t").await.err();
    assert!(!format!("{error:?}").contains("s3cr3t"));
    assert!(matches!(error, Some(AttributesError::Duplicate { .. })));
    two.attach_attribute("secret", "other").await?;
    assert_eq!(two.attribute("secret").await?.string().as_deref(), Some("other"));
    Ok(())
}

#[laravel::test(app = create)]
async fn non_unique_definitions_allow_repeats(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (one, two): (Product, Product) = (common::product().await?, common::product().await?);
    one.attach_attribute("plain", "x").await?;
    two.attach_attribute("plain", "x").await?;
    let api = attributes().await?;
    api.assert_unique(&Owner::new(&two), "plain", &"x".into())
        .await
        .map_err(laravel::Error::from)?;
    api.assert_unique(&Owner::new(&two), "undefined", &"x".into())
        .await
        .map_err(laravel::Error::from)?;
    assert!(api.assert_unique(&Owner::new(&two), "sku", &"y".into()).await.is_ok());
    assert_eq!(r(&one).kind, "product");
    Ok(())
}

#[laravel::test(app = create)]
async fn uuid_and_ulid_scope_columns_resolve_as_text(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let team = laravel::str::uuid();
    let batch = laravel::str::ulid();
    let gadget = create!(common::Gadget {
        team_id: Some(team),
        batch: Some(batch),
    })
    .await?;
    let owner = Owner::new(&gadget);
    assert_eq!(owner.column("team_id"), Some(ScopeValue::String(team.to_string())));
    // PHP's `HasUlids` stores (and reads back) a ULID lower case.
    assert_eq!(
        owner.column("batch"),
        Some(ScopeValue::String(batch.to_string().to_lowercase()))
    );

    let mate = create!(common::Gadget { team_id: Some(team) }).await?;
    let stranger = create!(common::Gadget {
        team_id: Some(laravel::str::uuid())
    })
    .await?;
    gadget.attach_attribute("badge", "G1").await?;
    assert_eq!(
        duplicate(mate.attach_attribute("badge", "G1").await),
        UniqueScope::Scope
    );
    stranger.attach_attribute("badge", "G1").await?;
    Ok(())
}

/// Q25: a legacy row whose owner is trashed doesn't hold its value within a scope, as PHP's
/// `with('owner')` loads no trashed owner under `SoftDeletes`.
#[laravel::test(app = create)]
async fn a_trashed_owners_legacy_row_holds_no_scoped_value(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let one: Product = common::product_in(7).await?;
    create!(Attribute {
        owner_type: Some("product".to_owned()),
        owner_id: Some(one.id),
        name: "badge".to_owned(),
        value: Some("B1".to_owned()),
        value_type: Some("string".to_owned()),
        is_encrypted: false,
        unique_hash: None,
        meta: None,
        deleted_at: None,
    })
    .await?;
    laravel::db::default_connection()?
        .query(laravel::db::AssertSqlSafe(format!(
            "update products set deleted_at = CURRENT_TIMESTAMP where id = {}",
            one.id
        )))
        .statement()
        .await?;
    let two: Product = common::product_in(7).await?;
    two.attach_attribute("badge", "B1").await?;
    assert_eq!(two.attribute("badge").await?.string().as_deref(), Some("B1"));
    Ok(())
}
