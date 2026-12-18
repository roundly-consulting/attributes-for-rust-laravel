//! Host fixtures: `Product` (an owner with a `team_id` scope column), `Team` and `User`, with the
//! morph names the PHP contract scenario maps, and the test application.

#![allow(dead_code)]

use attributes_for_rust_laravel::{
    AttributeDefinition, AttributeType, AttributesServiceProvider, HasAttributes, SoftDeletable,
};
use laravel::foundation::ApplicationBuilder;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::ModelRef;

laravel::db::migrations!(fn fixture_migrations = "tests/migrations");

pub const DIR: &str = env!("CARGO_MANIFEST_DIR");

/// The PHP contract fixtures' application key.
pub const CONTRACT_KEY: &str = "base64:AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";

#[model(table = "products", morph = "product")]
pub struct Product {
    pub id: i64,
    #[default]
    pub name: String,
    pub team_id: Option<i64>,
    pub tenant: Option<String>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl HasAttributes for Product {}

/// Soft-deleted, as a PHP model with `SoftDeletes`; the model doesn't map the column.
impl SoftDeletable for Product {
    const DELETED_AT: Option<&'static str> = Some("deleted_at");
}

#[model(table = "teams", morph = "team")]
pub struct Team {
    pub id: i64,
    #[default]
    pub name: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl SoftDeletable for Team {}

/// A team defines `rating` as text: its own definition overrides the global one for teams.
impl HasAttributes for Team {
    fn attribute_definitions() -> Vec<AttributeDefinition> {
        vec![AttributeDefinition::new("rating", AttributeType::String)]
    }
}

/// An owner whose scope columns are a UUID (`team_id`) and a ULID (`batch`).
#[model(table = "gadgets", morph = "gadget")]
pub struct Gadget {
    pub id: i64,
    pub team_id: Option<laravel::str::Uuid>,
    pub batch: Option<laravel::str::Ulid>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl HasAttributes for Gadget {}

impl SoftDeletable for Gadget {}

#[model(table = "users", morph = "user")]
pub struct User {
    pub id: i64,
    #[default]
    pub name: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// Whether the tests run on MySQL.
pub fn on_mysql() -> bool {
    std::env::var("DB_CONNECTION").is_ok_and(|connection| connection == "mysql")
}

/// `name`, a database of its own next to the one in `DATABASE_URL` (PostgreSQL and MySQL).
pub fn own_database(name: &str) -> String {
    let url = std::env::var("DATABASE_URL").unwrap_or_default();
    let (base, database) = url.rsplit_once('/').unwrap_or((url.as_str(), "testing"));
    format!("{base}/{database}_attributes_{name}")
}

pub fn on_sqlite() -> bool {
    std::env::var("DB_CONNECTION").map_or(true, |connection| connection == "sqlite")
}

/// The test application with `provider` and extra environment.
pub fn configure_with(provider: AttributesServiceProvider, envs: &[(&str, &str)]) -> ApplicationBuilder {
    configure_without_refresh(provider, envs).refresh_database()
}

/// The test application with `provider` and extra environment, without a per-test database or
/// transaction.
pub fn configure_without_refresh(provider: AttributesServiceProvider, envs: &[(&str, &str)]) -> ApplicationBuilder {
    let mut all = vec![
        (
            "DB_CONNECTION".to_owned(),
            std::env::var("DB_CONNECTION").unwrap_or_else(|_| "sqlite".to_owned()),
        ),
        (
            "DATABASE_URL".to_owned(),
            std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite::memory:".to_owned()),
        ),
        ("APP_KEY".to_owned(), CONTRACT_KEY.to_owned()),
    ];
    all.extend(envs.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())));
    testing_for_rust_laravel::app::configure(DIR, provider)
        .with_envs(all)
        .with_migrations(fixture_migrations())
}

/// The application with `definitions` and extra environment.
pub fn app_with(definitions: Vec<AttributeDefinition>, envs: &[(&str, &str)]) -> Application {
    let mut provider = AttributesServiceProvider::new();
    for definition in definitions {
        provider = provider.define(definition);
    }
    configure_with(provider, envs).create()
}

pub fn create() -> Application {
    app_with(Vec::new(), &[])
}

pub fn r<M: laravel::model::Model<Key = i64>>(model: &M) -> ModelRef {
    ModelRef::new(M::META.morph, *M::META.key.get(model))
}

pub async fn product() -> laravel::Result<Product> {
    create!(Product {}).await
}

pub async fn product_in(team: i64) -> laravel::Result<Product> {
    create!(Product { team_id: Some(team) }).await
}

pub async fn user(name: &str) -> laravel::Result<User> {
    create!(User { name: name }).await
}

pub async fn team() -> laravel::Result<Team> {
    create!(Team {}).await
}

/// The instant `text` (`2026-10-01T12:00:00Z`).
pub fn at(text: &str) -> Timestamp {
    text.parse()
        .unwrap_or_else(|error| panic!("bad test instant [{text}]: {error}"))
}
