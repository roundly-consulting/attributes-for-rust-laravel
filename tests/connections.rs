//! An owner model on its own connection: whole-set writes lock its row in a transaction on that
//! connection (PHP's `OwnerTransaction::runLocked`), and the attribute rows stay on the default one.

// Integer-keyed owners and actors: the string-key builds run tests/string_keys.rs.
#![cfg(not(any(
    feature = "uuid-keys",
    feature = "ulid-keys",
    feature = "uuid-actor-keys",
    feature = "ulid-actor-keys"
)))]

mod common;

use attributes_for_rust_laravel::{
    Attribute, AttributeData, AttributeDefinition, AttributeType, AttributesError, AttributesServiceProvider,
    HasAttributes, Owner, SoftDeletable, attributes,
};
use laravel::config::database::ConnectionConfig;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

/// A product stored on a second connection.
#[model(table = "products", morph = "remote_product", connection = "secondary")]
pub struct RemoteProduct {
    /// The key.
    pub id: i64,
    /// The name.
    #[default]
    pub name: String,
    /// The team.
    pub team_id: Option<i64>,
    /// The tenant.
    pub tenant: Option<String>,
    /// Created.
    pub created_at: Option<Timestamp>,
    /// Updated.
    pub updated_at: Option<Timestamp>,
}

impl HasAttributes for RemoteProduct {}

impl SoftDeletable for RemoteProduct {}

/// MySQL commits the test's transaction at the first DDL statement (the second database's
/// migrations), so there the test runs on a database of its own, without one.
fn create() -> Application {
    let definitions = vec![
        AttributeDefinition::new("color", AttributeType::String),
        AttributeDefinition::new("size", AttributeType::Integer),
    ];
    let envs = [("ATTRIBUTES_VALIDATE_WHOLE_SET", "true")];
    if !common::on_mysql() {
        return common::app_with(definitions, &envs);
    }
    let mut provider = AttributesServiceProvider::new();
    for definition in definitions {
        provider = provider.define(definition);
    }
    let database = common::own_database("connections");
    common::configure_without_refresh(provider, &[envs[0], ("DATABASE_URL", database.as_str())]).create()
}

/// A second database with every table: in memory on SQLite, a database of its own on PostgreSQL and MySQL.
async fn secondary(app: &Application) -> laravel::Result<()> {
    let url = match std::env::var("DATABASE_URL") {
        Ok(base) if !common::on_sqlite() => {
            // Outside the test's transaction: CREATE DATABASE can't run inside one.
            let admin = laravel::db::manager().connect(ConnectionConfig::new(base.clone()))?;
            // PostgreSQL drops a database other sessions still hold only with `force`; MySQL has no such clause.
            let drop = if common::on_mysql() {
                "drop database if exists attributes_secondary"
            } else {
                "drop database if exists attributes_secondary with (force)"
            };
            admin.query(drop).statement().await?;
            admin.query("create database attributes_secondary").statement().await?;
            let (server, _) = base.rsplit_once('/').expect("a database URL");
            format!("{server}/attributes_secondary")
        }
        _ => "sqlite::memory:".to_owned(),
    };
    laravel::db::manager().add_connection("secondary", ConnectionConfig::new(url));
    app.command("migrate --database=secondary --force")
        .await
        .assert_successful();
    Ok(())
}

#[laravel::test(app = create)]
async fn an_owner_on_another_connection_writes_its_whole_set(app: Application) -> laravel::Result<()> {
    if common::on_mysql() {
        app.command("migrate:fresh --force").await.assert_successful();
    }
    secondary(&app).await?;
    let product = create!(RemoteProduct {}).await?;
    let owner = Owner::new(&product);
    let written = attributes()
        .await?
        .set_validated(
            &owner,
            vec![AttributeData::new("color", "red"), AttributeData::new("size", 3)],
        )
        .await?;
    assert_eq!(written.len(), 2);
    assert_eq!(Attribute::query().count().await?, 2);

    laravel::db::table("products")
        .connection("secondary")
        .filter(laravel::db::col("id").eq(product.id))
        .delete()
        .await?;
    let refused = attributes()
        .await?
        .set_many(&owner, vec![AttributeData::new("color", "blue")])
        .await;
    assert!(
        matches!(refused, Err(AttributesError::UnsavedOwner { .. })),
        "{refused:?}"
    );
    Ok(())
}
