//! The key types of the owner and actor columns (the PHP twin's `attributes.key_type` and
//! `attributes.actor_key_type`), chosen at build time because a model's field types can't follow
//! runtime config.
//!
//! The default build stores integer keys (`bigint`). `uuid-keys` / `ulid-keys` retype the owner
//! columns of both tables (`ATTRIBUTES_KEY_TYPE`), `uuid-actor-keys` / `ulid-actor-keys` a
//! revision's actor columns (`ATTRIBUTES_ACTOR_KEY_TYPE`), independently, as in PHP. Each
//! variable must name its build's type or the boot stops.

use laravel::str::Uuid;
use package_toolkit_for_rust_laravel::config::{ConfigError, ensure_one_of};
use package_toolkit_for_rust_laravel::reference::RefKey;
use package_toolkit_for_rust_laravel::ulid::LowerUlid;

#[cfg(all(feature = "ulid-keys", feature = "uuid-keys"))]
compile_error!("enable one of the `ulid-keys` and `uuid-keys` features, not both");
#[cfg(all(feature = "ulid-actor-keys", feature = "uuid-actor-keys"))]
compile_error!("enable one of the `ulid-actor-keys` and `uuid-actor-keys` features, not both");

/// An owner's key as the `owner_id` columns store it: an integer by default.
#[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
pub type HostKey = i64;
/// An owner's key as the `owner_id` columns store it (the `ulid-keys` feature), bound and stored
/// lower case as PHP's `HasUlids` writes it.
#[cfg(feature = "ulid-keys")]
pub type HostKey = LowerUlid;
/// An owner's key as the `owner_id` columns store it (the `uuid-keys` feature).
#[cfg(feature = "uuid-keys")]
pub type HostKey = Uuid;

/// A revision actor's key as the `actor_id` column stores it: an integer by default.
#[cfg(not(any(feature = "ulid-actor-keys", feature = "uuid-actor-keys")))]
pub type ActorKey = i64;
/// A revision actor's key as the `actor_id` column stores it (the `ulid-actor-keys` feature),
/// bound and stored lower case as PHP's `HasUlids` writes it.
#[cfg(feature = "ulid-actor-keys")]
pub type ActorKey = LowerUlid;
/// A revision actor's key as the `actor_id` column stores it (the `uuid-actor-keys` feature).
#[cfg(feature = "uuid-actor-keys")]
pub type ActorKey = Uuid;

/// The owner key type this build stores (`bigint`, `ulid` or `uuid`): what `ATTRIBUTES_KEY_TYPE`
/// must say.
#[must_use]
pub const fn host_key_type() -> &'static str {
    if cfg!(feature = "ulid-keys") {
        "ulid"
    } else if cfg!(feature = "uuid-keys") {
        "uuid"
    } else {
        "bigint"
    }
}

/// The actor key type this build stores (`bigint`, `ulid` or `uuid`): what
/// `ATTRIBUTES_ACTOR_KEY_TYPE` must say.
#[must_use]
pub const fn actor_key_type() -> &'static str {
    if cfg!(feature = "ulid-actor-keys") {
        "ulid"
    } else if cfg!(feature = "uuid-actor-keys") {
        "uuid"
    } else {
        "bigint"
    }
}

/// `key` as this build's owner key, only in its canonical spelling ([`parse_int`],
/// [`parse_uuid`], [`parse_ulid`]).
#[must_use]
pub(crate) fn parse(key: &RefKey) -> Option<HostKey> {
    #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
    {
        parse_int(key)
    }
    #[cfg(feature = "uuid-keys")]
    {
        parse_uuid(key)
    }
    #[cfg(feature = "ulid-keys")]
    {
        parse_ulid(key)
    }
}

/// `key` as this build's actor key, only in its canonical spelling.
#[must_use]
pub(crate) fn parse_actor(key: &RefKey) -> Option<ActorKey> {
    #[cfg(not(any(feature = "ulid-actor-keys", feature = "uuid-actor-keys")))]
    {
        parse_int(key)
    }
    #[cfg(feature = "uuid-actor-keys")]
    {
        parse_uuid(key)
    }
    #[cfg(feature = "ulid-actor-keys")]
    {
        parse_ulid(key)
    }
}

/// An integer as `5` or `"5"`, never `"05"`, `"+5"` or `" 5"`.
#[cfg_attr(
    all(
        any(feature = "ulid-keys", feature = "uuid-keys"),
        any(feature = "ulid-actor-keys", feature = "uuid-actor-keys"),
        not(test)
    ),
    allow(dead_code)
)]
fn parse_int(key: &RefKey) -> Option<i64> {
    key.as_int()
}

/// A UUID only in its lowercase hyphenated form, the one `Uuid` prints.
#[cfg_attr(not(any(feature = "uuid-keys", feature = "uuid-actor-keys", test)), allow(dead_code))]
fn parse_uuid(key: &RefKey) -> Option<Uuid> {
    let RefKey::String(text) = key else {
        return None;
    };
    text.parse::<Uuid>().ok().filter(|uuid| uuid.to_string() == *text)
}

/// A ULID in its 26 characters, all upper case (as `Ulid` prints it) or all lower case (as PHP's
/// `HasUlids` stores it); never mixed.
#[cfg_attr(not(any(feature = "ulid-keys", feature = "ulid-actor-keys", test)), allow(dead_code))]
fn parse_ulid(key: &RefKey) -> Option<LowerUlid> {
    let RefKey::String(text) = key else {
        return None;
    };
    text.parse::<LowerUlid>().ok()
}

/// Whether an owner key names a stored row: a positive integer, or a non-nil UUID / ULID (a model
/// built in memory has none).
#[must_use]
#[allow(clippy::trivially_copy_pass_by_ref)] // `HostKey` is `Copy` in every build; one signature for all
pub(crate) fn is_set(key: &HostKey) -> bool {
    #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
    {
        *key > 0
    }
    #[cfg(feature = "uuid-keys")]
    {
        !key.is_nil()
    }
    #[cfg(feature = "ulid-keys")]
    {
        !key.ulid().is_nil()
    }
}

/// Checks `ATTRIBUTES_KEY_TYPE` and `ATTRIBUTES_ACTOR_KEY_TYPE` (trimmed, any case; blank means
/// `bigint`) against this build.
pub(crate) fn check_config(owner_raw: &str, actor_raw: &str) -> Result<(), ConfigError> {
    check(
        "attributes.key_type",
        owner_raw,
        host_key_type(),
        "`uuid-keys` or `ulid-keys`",
    )?;
    check(
        "attributes.actor_key_type",
        actor_raw,
        actor_key_type(),
        "`uuid-actor-keys` or `ulid-actor-keys`",
    )
}

fn check(key: &str, raw: &str, built: &str, features: &str) -> Result<(), ConfigError> {
    let value = raw.trim().to_ascii_lowercase();
    let value = if value.is_empty() { "bigint".to_owned() } else { value };
    ensure_one_of(key, &value, &["bigint", "uuid", "ulid"])?;
    if value == built {
        return Ok(());
    }
    Err(ConfigError::invalid(
        key,
        raw,
        format!("expected {built}, the key type this build stores (enable the {features} feature for another)"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_keys_are_canonical() {
        assert_eq!(parse_int(&RefKey::Int(7)), Some(7));
        assert_eq!(parse_int(&RefKey::String("7".into())), Some(7));
        for spelling in ["05", "+5", " 5", "abc", "9223372036854775808"] {
            assert_eq!(parse_int(&RefKey::String(spelling.into())), None, "{spelling}");
        }
    }

    #[test]
    fn uuid_keys_are_canonical() {
        let spelled = "0193b6a2-6f1e-7c3a-9d2b-4c5e6f708192";
        let parsed = parse_uuid(&RefKey::String(spelled.into()));
        assert_eq!(parsed.map(|id| id.to_string()).as_deref(), Some(spelled));
        for other in [
            spelled.to_uppercase(),
            spelled.replace('-', ""),
            format!("{{{spelled}}}"),
        ] {
            assert_eq!(parse_uuid(&RefKey::String(other.clone())), None, "{other}");
        }
        assert_eq!(parse_uuid(&RefKey::Int(5)), None);
    }

    #[test]
    fn ulid_keys_are_canonical() {
        let spelled = "01HZY3M5Q8V2N4K6R9T0W1X2Y3";
        let parsed = parse_ulid(&RefKey::String(spelled.into()));
        assert_eq!(
            parsed.map(|id| id.to_string()).as_deref(),
            Some(spelled.to_lowercase().as_str())
        );
        assert_eq!(
            parse_ulid(&RefKey::String(spelled.to_lowercase())),
            parsed,
            "PHP's lower case"
        );
        assert_eq!(
            parse_ulid(&RefKey::String("01hzY3M5Q8V2N4K6R9T0W1X2Y3".into())),
            None,
            "mixed case"
        );
        assert_eq!(parse_ulid(&RefKey::String(format!(" {spelled}"))), None);
        assert_eq!(parse_ulid(&RefKey::Int(5)), None);
    }

    #[test]
    fn the_build_types_are_named() {
        let expected = |uuid: bool, ulid: bool| match (uuid, ulid) {
            (true, _) => "uuid",
            (_, true) => "ulid",
            _ => "bigint",
        };
        assert_eq!(
            host_key_type(),
            expected(cfg!(feature = "uuid-keys"), cfg!(feature = "ulid-keys"))
        );
        assert_eq!(
            actor_key_type(),
            expected(cfg!(feature = "uuid-actor-keys"), cfg!(feature = "ulid-actor-keys"))
        );
        assert!(check_config(&host_key_type().to_uppercase(), &format!(" {} ", actor_key_type())).is_ok());
        let other = if host_key_type() == "uuid" { "ulid" } else { "uuid" };
        let error = check_config(other, actor_key_type())
            .err()
            .map(|error| error.to_string());
        assert!(error.is_some_and(|error| error.contains("attributes.key_type")));
        let error = check_config(host_key_type(), "string")
            .err()
            .map(|error| error.to_string());
        assert!(error.is_some_and(|error| error.contains("attributes.actor_key_type")));
    }
}
