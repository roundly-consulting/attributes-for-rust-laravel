//! The models, their scopes and factories, the events' `Debug` and the error helpers.

// Integer-keyed owners and actors: the string-key builds run tests/string_keys.rs.
#![cfg(not(any(
    feature = "uuid-keys",
    feature = "ulid-keys",
    feature = "uuid-actor-keys",
    feature = "ulid-actor-keys"
)))]

mod common;

use attributes_for_rust_laravel::events::{AttributeAttached, AttributeDetached, AttributesSynced};
use attributes_for_rust_laravel::{
    Attribute, AttributeData, AttributeRevision, AttributeType, AttributeValue, AttributesError, HasAttributes,
    RevisionType,
};
use laravel::testing::prelude::*;
use serde_json::json;

use common::{Product, r};

#[laravel::test(app = common::create)]
async fn the_attribute_factory_builds_every_kind_of_row(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    let owner = r(&product);
    let plain = Attribute::factory().create().await?;
    assert_eq!(plain.attribute_type(), AttributeType::String);
    assert_eq!(plain.owner(), None);

    Attribute::factory()
        .for_owner(&owner)
        .named("count")
        .integer_value(7)
        .create()
        .await?;
    Attribute::factory()
        .for_owner(&owner)
        .named("on")
        .boolean_value(true)
        .create()
        .await?;
    Attribute::factory()
        .for_owner(&owner)
        .named("token")
        .encrypted(AttributeType::String, "secret")
        .create()
        .await?;
    Attribute::factory()
        .for_owner(&owner)
        .named("tags")
        .of_type(AttributeType::Array, AttributeValue::array(json!(["a"])))
        .with_meta(json!({ "x": 1 }))
        .create()
        .await?;
    Attribute::factory()
        .for_owner(&owner)
        .named("nothing")
        .of_type(AttributeType::Integer, AttributeValue::Null)
        .create()
        .await?;
    Attribute::factory()
        .for_owner(&owner)
        .named("gone")
        .trashed(common::at("2026-01-01T00:00:00Z"))
        .create()
        .await?;

    let attrs = product.attrs().await?;
    assert_eq!(attrs.get("count").await?, AttributeValue::Int(7));
    assert_eq!(attrs.get("on").await?, AttributeValue::Bool(true));
    assert_eq!(attrs.get("token").await?.string().as_deref(), Some("secret"));
    assert_eq!(attrs.get("tags").await?.to_array(), Some(json!(["a"])));
    assert_eq!(attrs.meta_of("tags").await?, Some(json!({ "x": 1 })));
    assert_eq!(attrs.get("nothing").await?, AttributeValue::Null);
    assert!(!attrs.has("gone").await?);

    let mine = Attribute::query().filter(Attribute::for_owner(&owner)).count().await?;
    assert_eq!(mine, 6);
    let integers = Attribute::query()
        .filter(Attribute::kept() & Attribute::of_type(AttributeType::Integer))
        .count()
        .await?;
    assert_eq!(integers, 2);
    let named = Attribute::query().filter(Attribute::for_name("on")).first().await?;
    assert_eq!(named.and_then(|row| row.owner()), Some(owner.clone()));
    let string_owner = package_toolkit_for_rust_laravel::reference::ModelRef::new("product", product.id.to_string());
    let by_string = Attribute::factory()
        .for_owner(&string_owner)
        .named("s")
        .create()
        .await?;
    assert_eq!(by_string.owner_id, Some(product.id));

    // Only the canonical spelling names the owner: "05" never names row 5.
    for spelling in [
        format!("0{}", product.id),
        format!("+{}", product.id),
        format!(" {}", product.id),
    ] {
        let padded = package_toolkit_for_rust_laravel::reference::ModelRef::new("product", spelling.as_str());
        let matched = Attribute::query().filter(Attribute::for_owner(&padded)).count().await?;
        assert_eq!(matched, 0, "{spelling:?}");
        let ownerless = Attribute::factory().for_owner(&padded).named("p").create().await?;
        assert_eq!(ownerless.owner_id, None, "{spelling:?}");
        ownerless.delete().await?;
    }
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_revision_factory_builds_revisions(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let attached = AttributeRevision::factory().create().await?;
    assert_eq!(attached.r#type, RevisionType::Attached);
    assert_eq!(attached.owner(), None);
    assert_eq!(attached.actor(), None);
    let detached = AttributeRevision::factory()
        .of_type(RevisionType::Detached)
        .create()
        .await?;
    assert_eq!(detached.r#type.as_str(), "detached");
    assert_eq!(RevisionType::Updated.as_str(), "updated");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn events_never_print_a_value(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let product: Product = common::product().await?;
    let row = product.attach_attribute("a", "visible").await?;
    let attached = AttributeAttached {
        owner: r(&product),
        attribute: row,
    };
    assert!(format!("{attached:?}").contains("AttributeAttached"));
    let detached = AttributeDetached {
        owner: r(&product),
        name: "a".into(),
    };
    assert!(format!("{detached:?}").contains("\"a\""));
    let synced = AttributesSynced {
        owner: r(&product),
        attributes: vec![AttributeData::new("pin", "4321")],
    };
    let printed = format!("{synced:?}");
    assert!(printed.contains("pin") && !printed.contains("4321"), "{printed}");
    Ok(())
}

#[test]
fn errors_name_their_attribute_and_lift_back() {
    let error = AttributesError::Unknown { name: "a".into() };
    assert_eq!(error.attribute(), Some("a"));
    assert_eq!(error.messages().len(), 0);
    let lifted = AttributesError::lift(laravel::Error::from(error.clone()));
    assert_eq!(lifted.to_string(), error.to_string());
    let framework = AttributesError::lift(laravel::Error::msg("boom"));
    assert!(matches!(framework, AttributesError::Framework(_)));
    assert_eq!(framework.attribute(), None);
    assert_eq!(laravel::Error::from(framework).status().as_u16(), 500);
    for (error, status) in [
        (AttributesError::MissingKey, 500),
        (AttributesError::Decryption { name: "a".into() }, 500),
        (AttributesError::NoScope { name: "a".into() }, 500),
        (
            AttributesError::UnsavedOwner {
                name: "a".into(),
                owner: "product".into(),
            },
            409,
        ),
        (AttributesError::MissingRequired { name: "a".into() }, 422),
    ] {
        assert_eq!(laravel::Error::from(error).status().as_u16(), status);
    }
    assert_eq!(
        AttributesError::MissingKey.to_string(),
        "The application key is missing or invalid: encrypted attributes need APP_KEY."
    );
}
