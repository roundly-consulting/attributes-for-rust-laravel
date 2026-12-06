//! The settings: defaults, spellings, and the values that stop the application.

// Integer-keyed owners and actors: the string-key builds run tests/string_keys.rs.
#![cfg(not(any(
    feature = "uuid-keys",
    feature = "ulid-keys",
    feature = "uuid-actor-keys",
    feature = "ulid-actor-keys"
)))]

mod common;

use attributes_for_rust_laravel::{Attribute, AttributesConfig, Flag};
use laravel::testing::prelude::*;

fn spelled() -> Application {
    common::app_with(
        Vec::new(),
        &[
            ("ATTRIBUTES_STRICT", " On "),
            ("ATTRIBUTES_HISTORY", "yes"),
            ("ATTRIBUTES_DELETE_WITH_OWNER", "0"),
            ("ATTRIBUTES_PRUNE_AFTER_DAYS", " 7 "),
            ("ATTRIBUTES_UNIQUE_SCOPE", " team_id "),
            ("ATTRIBUTES_KEY_TYPE", ""),
        ],
    )
}

fn without_migrations() -> Application {
    common::app_with(Vec::new(), &[("ATTRIBUTES_RUN_MIGRATIONS", "false")])
}

#[laravel::test(app = common::create)]
async fn the_defaults_match_the_php_twin(app: Application) -> laravel::Result<()> {
    app.boot().await?;
    let config = AttributesConfig::current();
    assert!(config.run_migrations);
    assert_eq!(config.key_type, "bigint");
    assert_eq!(config.actor_key_type, "bigint");
    assert_eq!(config.strict, Flag(false));
    assert_eq!(config.prune_after_days.get(), 30);
    assert_eq!(config.delete_with_owner, Flag(true));
    assert_eq!(config.history, Flag(false));
    assert_eq!(config.history_actor, Flag(false));
    assert_eq!(config.validate_whole_set, Flag(false));
    assert_eq!(config.unique_scope_column(), None);
    assert!(config.validate().is_ok());
    Ok(())
}

#[laravel::test(app = spelled)]
async fn reads_every_spelling(app: Application) -> laravel::Result<()> {
    app.boot().await?;
    let config = AttributesConfig::current();
    assert!(config.strict.0);
    assert!(config.history.0);
    assert!(!config.delete_with_owner.0);
    assert_eq!(config.prune_after_days.get(), 7);
    assert_eq!(config.unique_scope_column(), Some("team_id"));
    assert!(config.validate().is_ok());
    assert_eq!(Flag(true).to_string(), "true");
    assert_eq!(Flag::from(false), Flag(false));
    Ok(())
}

#[laravel::test(app = without_migrations)]
async fn the_migrations_can_be_switched_off(app: Application) -> laravel::Result<()> {
    let _ = &app;
    assert!(Attribute::query().count().await.is_err());
    Ok(())
}

#[test]
fn outside_an_application_the_defaults_apply() {
    assert_eq!(AttributesConfig::current().prune_after_days.get(), 30);
    assert!(!AttributesConfig::current().strict.0);
}

#[tokio::test]
async fn outside_an_application_the_api_is_an_error_not_a_panic() {
    let error = attributes_for_rust_laravel::attributes().await.err();
    assert!(
        error.is_some_and(|error| error.to_string().contains("needs a running Laravel Rust application")),
        "attributes() must refuse outside an app"
    );
}

#[test]
#[should_panic(expected = "ATTRIBUTES_STRICT")]
fn a_switch_typo_stops_the_app() {
    let _ = common::app_with(Vec::new(), &[("ATTRIBUTES_STRICT", "maybe")]);
}

#[test]
#[should_panic(expected = "ATTRIBUTES_PRUNE_AFTER_DAYS")]
fn a_negative_age_stops_the_app() {
    let _ = common::app_with(Vec::new(), &[("ATTRIBUTES_PRUNE_AFTER_DAYS", "-1")]);
}

#[test]
#[should_panic(expected = "expected a boolean")]
fn an_invalid_code_default_panics() {
    let _ = Flag::from("x");
}

#[laravel::test]
async fn an_unsupported_key_type_stops_the_boot() {
    common::create().boot().await.unwrap_or_else(|error| panic!("{error}"));
    for (key, value, named) in [
        ("ATTRIBUTES_KEY_TYPE", "uuid", "attributes.key_type"),
        ("ATTRIBUTES_ACTOR_KEY_TYPE", "ulid", "attributes.actor_key_type"),
    ] {
        let error = common::app_with(Vec::new(), &[(key, value)])
            .boot()
            .await
            .err()
            .map_or_else(String::new, |error| error.to_string());
        assert!(error.contains(named), "{key}={value}: {error}");
        assert!(error.contains("expected bigint"), "{error}");
        assert!(error.contains("feature for another"), "{error}");
    }
    let error = common::app_with(Vec::new(), &[("ATTRIBUTES_KEY_TYPE", "string")])
        .boot()
        .await
        .err()
        .map_or_else(String::new, |error| error.to_string());
    assert!(error.contains("attributes.key_type"), "{error}");
    let upper = common::app_with(
        Vec::new(),
        &[("ATTRIBUTES_KEY_TYPE", " BIGINT "), ("ATTRIBUTES_ACTOR_KEY_TYPE", "")],
    )
    .boot()
    .await;
    assert!(upper.is_ok(), "the build's key type in any case boots");
}
