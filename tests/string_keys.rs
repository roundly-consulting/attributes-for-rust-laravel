//! Owners and revision actors keyed by UUID or ULID (`ATTRIBUTES_KEY_TYPE` /
//! `ATTRIBUTES_ACTOR_KEY_TYPE`), each built with its own feature: `uuid-keys` / `ulid-keys` for
//! owners, `uuid-actor-keys` / `ulid-actor-keys` for actors, in any combination:
//! `cargo test --features sqlite,uuid-keys,ulid-actor-keys --test string_keys`. The PHP twin's
//! string-keyed `attributes.key_type` and `attributes.actor_key_type`.

#![cfg(any(
    feature = "uuid-keys",
    feature = "ulid-keys",
    feature = "uuid-actor-keys",
    feature = "ulid-actor-keys"
))]
#![allow(missing_docs)]

use std::sync::Arc;

use attributes_for_rust_laravel::{
    ActorKey, Attribute, AttributeDefinition, AttributeRevisionResource, AttributeType, AttributesError,
    AttributesServiceProvider, HasAttributes, HostKey, ModelRef, RefKey, SoftDeletable, UniqueScope, actor_key_type,
    attributes, host_key_type,
};
use laravel::foundation::ApplicationBuilder;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::json;

laravel::db::migrations!(fn string_migrations = "tests/string_migrations");

/// An owner keyed by the build's owner key.
#[model(table = "gadgets", morph = "gadget")]
pub struct Gadget {
    pub id: HostKey,
    #[default]
    pub name: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl HasAttributes for Gadget {}

impl SoftDeletable for Gadget {}

/// A revision actor keyed by the build's actor key.
#[model(table = "agents", morph = "agent")]
pub struct Agent {
    pub id: ActorKey,
    #[default]
    pub name: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

fn owners_are_strings() -> bool {
    host_key_type() != "bigint"
}

fn actors_are_strings() -> bool {
    actor_key_type() != "bigint"
}

async fn gadget(name: &str) -> laravel::Result<Gadget> {
    #[cfg(feature = "uuid-keys")]
    let made = create!(Gadget {
        id: laravel::str::uuid7(),
        name: name
    });
    #[cfg(feature = "ulid-keys")]
    let made = create!(Gadget {
        id: HostKey::from(laravel::str::ulid()),
        name: name
    });
    #[cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]
    let made = create!(Gadget { name: name });
    made.await
}

async fn agent(name: &str) -> laravel::Result<Agent> {
    #[cfg(feature = "uuid-actor-keys")]
    let made = create!(Agent {
        id: laravel::str::uuid7(),
        name: name
    });
    #[cfg(feature = "ulid-actor-keys")]
    let made = create!(Agent {
        id: ActorKey::from(laravel::str::ulid()),
        name: name
    });
    #[cfg(not(any(feature = "uuid-actor-keys", feature = "ulid-actor-keys")))]
    let made = create!(Agent { name: name });
    made.await
}

fn configure(key_type: &str, actor_key_type: &str) -> ApplicationBuilder {
    let connection = std::env::var("DB_CONNECTION").unwrap_or_else(|_| "sqlite".to_owned());
    let url = std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite::memory:".to_owned());
    let provider = AttributesServiceProvider::new()
        .define(AttributeDefinition::new("code", AttributeType::String).unique(UniqueScope::Owner))
        .define(AttributeDefinition::new("sku", AttributeType::String).unique(UniqueScope::Global));
    testing_for_rust_laravel::app::configure(env!("CARGO_MANIFEST_DIR"), provider)
        .with_envs(
            [
                ("DB_CONNECTION", connection.as_str()),
                ("DATABASE_URL", url.as_str()),
                ("APP_KEY", "base64:AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8="),
                ("ATTRIBUTES_HISTORY", "true"),
                ("ATTRIBUTES_HISTORY_ACTOR", "true"),
                ("ATTRIBUTES_KEY_TYPE", key_type),
                ("ATTRIBUTES_ACTOR_KEY_TYPE", actor_key_type),
            ]
            .map(|(key, value)| (key.to_owned(), value.to_owned())),
        )
        .with_migrations(string_migrations())
        .refresh_database()
}

fn keyed() -> Application {
    configure(host_key_type(), actor_key_type()).create()
}

/// Another spelling of a string key that names no row: an upper-case UUID, a mixed-case ULID.
fn other_spelling(key: &str) -> String {
    if key.contains('-') {
        key.to_uppercase()
    } else {
        let mut mixed = key.to_lowercase();
        if let Some(at) = mixed.find(|c: char| c.is_ascii_alphabetic()) {
            mixed.replace_range(at..=at, &mixed[at..=at].to_uppercase());
        }
        mixed
    }
}

#[laravel::test(app = keyed)]
async fn string_keyed_owners_write_read_and_query_attributes(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let one = gadget("one").await?;
    let two = gadget("two").await?;
    let owner = ModelRef::of(&one);
    assert_eq!(owners_are_strings(), matches!(owner.id, RefKey::String(_)));

    one.attach_attribute("rating", 5).await?;
    two.attach_attribute("rating", 3).await?;
    assert_eq!(one.attribute("rating").await?.int(), Some(5));
    assert!(one.has_attribute("rating").await?);
    let row = Attribute::query()
        .filter(Attribute::kept() & Attribute::for_owner(&owner))
        .first()
        .await?
        .unwrap_or_else(|| panic!("stored"));
    assert_eq!(row.owner_id, Some(one.id));
    assert_eq!(row.owner(), Some(owner.clone()));

    let rated: Vec<Gadget> = Gadget::query()
        .filter(Gadget::where_attribute("rating", 5).await?)
        .get()
        .await?;
    assert_eq!(rated.iter().map(|gadget| gadget.id).collect::<Vec<_>>(), vec![one.id]);
    let ordered = Gadget::order_by_attribute(Gadget::query(), "rating", "asc")?
        .get()
        .await?;
    assert_eq!(
        ordered.iter().map(|gadget| gadget.id).collect::<Vec<_>>(),
        vec![two.id, one.id]
    );

    // Unique values among the owner type's rows, and globally: the owner's own row may keep its value.
    one.attach_attribute("code", "A").await?;
    one.attach_attribute("code", "A").await?;
    let taken = two.attach_attribute("code", "A").await;
    assert!(matches!(taken, Err(AttributesError::Duplicate { .. })), "{taken:?}");
    two.attach_attribute("code", "B").await?;
    one.attach_attribute("sku", "S-1").await?;
    let taken = two.attach_attribute("sku", "S-1").await;
    assert!(matches!(taken, Err(AttributesError::Duplicate { .. })), "{taken:?}");

    one.detach_attribute("rating").await?;
    assert!(!one.has_attribute("rating").await?);
    assert!(two.has_attribute("rating").await?);

    // The factory reads the same keys.
    let made = Attribute::factory().for_owner(&owner).named("made").create().await?;
    assert_eq!(made.owner_id, Some(one.id));

    // The list command names the owner by its key.
    app.command(&format!("attributes:list gadget {}", one.id))
        .await
        .assert_successful()
        .assert_output_contains("code");
    Ok(())
}

#[laravel::test(app = keyed)]
async fn string_keyed_actors_are_recorded_on_revisions(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, bob) = (agent("ada").await?, agent("bob").await?);
    let one = gadget("one").await?;
    let api = attributes().await?;
    let bob_ref = ModelRef::of(&bob);
    api.resolve_actor_using(Some(Arc::new(move || Some(bob_ref.clone()))));
    assert_eq!(actors_are_strings(), matches!(ModelRef::of(&ada).id, RefKey::String(_)));

    let attrs = one.attrs().await?;
    attrs.by(Some(ModelRef::of(&ada)))?.set("a", 1).await?;
    attrs.set("b", 2).await?;
    let history = one.attribute_history(None).await?;
    assert_eq!(history.len(), 2);
    let by_name = |name: &str| history.iter().find(|revision| revision.name == name);
    let first = by_name("a").unwrap_or_else(|| panic!("a"));
    assert_eq!(first.actor_id, Some(ada.id));
    assert_eq!(first.actor(), Some(ModelRef::of(&ada)));
    assert_eq!(first.owner_id, Some(one.id));
    assert_eq!(first.owner(), Some(ModelRef::of(&one)));
    assert_eq!(
        by_name("b").and_then(attributes_for_rust_laravel::AttributeRevision::actor),
        Some(ModelRef::of(&bob))
    );

    let rendered = serde_json::to_value(AttributeRevisionResource::collection(&history).await?)?;
    testing_for_rust_laravel::json::assert_no_class_names(&rendered);
    let ids: Vec<serde_json::Value> = rendered
        .as_array()
        .map_or_default(|rows| rows.iter().map(|row| row["actor"]["id"].clone()).collect());
    let expected = |agent: &Agent| match ModelRef::of(agent).id {
        RefKey::Int(id) => json!(id),
        RefKey::String(id) => json!(id),
    };
    assert!(
        ids.contains(&expected(&ada)) && ids.contains(&expected(&bob)),
        "{ids:?}"
    );
    Ok(())
}

#[laravel::test(app = keyed)]
async fn keys_this_build_does_not_store_are_refused(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let one = gadget("one").await?;
    one.attach_attribute("rating", 5).await?;
    let ada = agent("ada").await?;

    // Owners: another type's key, or another spelling of this build's, names nothing.
    let canonical = one.id.to_string();
    let mut others = vec![RefKey::from(format!(" {canonical}")), RefKey::from("abc")];
    if owners_are_strings() {
        others.extend([RefKey::Int(5), RefKey::from(other_spelling(&canonical))]);
    } else {
        others.extend([
            RefKey::from(format!("0{canonical}")),
            RefKey::from(laravel::str::uuid7().to_string()),
        ]);
    }
    for id in others {
        let other = ModelRef::new("gadget", id.clone());
        assert_eq!(
            Attribute::query().filter(Attribute::for_owner(&other)).count().await?,
            0,
            "{id:?}"
        );
        let made = Attribute::factory().for_owner(&other).named("x").create().await?;
        assert_eq!(made.owner_id, None, "{id:?}");
        made.delete().await?;
    }
    if host_key_type() == "ulid" {
        let lower = ModelRef::new("gadget", canonical.to_lowercase());
        assert_eq!(
            Attribute::query().filter(Attribute::for_owner(&lower)).count().await?,
            1
        );
    }

    // Actors: a key of another type, or another spelling, is not a saved actor.
    let canonical = ada.id.to_string();
    let mut others = vec![RefKey::from("abc"), RefKey::from(format!(" {canonical}"))];
    if actors_are_strings() {
        others.extend([RefKey::Int(5), RefKey::from(other_spelling(&canonical))]);
    } else {
        others.extend([RefKey::Int(0), RefKey::from(laravel::str::ulid().to_string())]);
    }
    for id in others {
        let error = one.attrs().await?.by(Some(ModelRef::new("agent", id.clone()))).err();
        assert!(
            matches!(error, Some(AttributesError::InvalidActor { .. })),
            "{id:?}: {error:?}"
        );
    }
    if actor_key_type() == "ulid" {
        let lower = ModelRef::new("agent", canonical.to_lowercase());
        one.attrs().await?.by(Some(lower))?.set("lower", 1).await?;
        let history = one.attribute_history(Some("lower")).await?;
        assert_eq!(history[0].actor_id, Some(ada.id));
    }
    Ok(())
}

#[laravel::test]
async fn a_key_type_other_than_the_build_stores_stops_the_boot() {
    let other = |built: &str| if built == "uuid" { "ulid" } else { "uuid" };
    for (key_type, actor, named) in [
        (other(host_key_type()), actor_key_type(), "attributes.key_type"),
        (host_key_type(), other(actor_key_type()), "attributes.actor_key_type"),
    ] {
        let error = configure(key_type, actor)
            .create()
            .boot()
            .await
            .err()
            .map_or_default(|error| error.to_string());
        assert!(error.contains(named), "{key_type}/{actor}: {error}");
        assert!(error.contains("feature for another"), "{error}");
    }
    let upper = configure(
        &format!(" {} ", host_key_type().to_uppercase()),
        &actor_key_type().to_uppercase(),
    )
    .create()
    .boot()
    .await;
    assert!(upper.is_ok(), "the build's key types in any case boot");
}

/// Q28: ULID owner and actor keys are bound and stored lower case, as PHP's `HasUlids` writes them,
/// so rows the PHP twin wrote match.
#[cfg(any(feature = "ulid-keys", feature = "ulid-actor-keys"))]
#[laravel::test(app = keyed)]
async fn ulid_keys_are_stored_lower_case(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = agent("ada").await?;
    let one = gadget("one").await?;
    one.attrs().await?.by(Some(ModelRef::of(&ada)))?.set("a", 1).await?;
    let lower = |rows: Vec<String>| rows.iter().all(|row| *row == row.to_lowercase()) && !rows.is_empty();
    if cfg!(feature = "ulid-keys") {
        let gadgets: Vec<String> = laravel::db::table("gadgets").select(["id"]).pluck("id").await?;
        let owners: Vec<String> = laravel::db::table("attributes")
            .select(["owner_id"])
            .pluck("owner_id")
            .await?;
        let revisions: Vec<String> = laravel::db::table("attribute_revisions")
            .select(["owner_id"])
            .pluck("owner_id")
            .await?;
        assert!(
            lower(gadgets.clone()) && lower(owners) && lower(revisions),
            "{gadgets:?}"
        );
        assert_eq!(one.attrs().await?.get("a").await?.int(), Some(1));
    }
    if cfg!(feature = "ulid-actor-keys") {
        let actors: Vec<String> = laravel::db::table("attribute_revisions")
            .select(["actor_id"])
            .pluck("actor_id")
            .await?;
        assert!(lower(actors.clone()), "{actors:?}");
    }
    Ok(())
}
