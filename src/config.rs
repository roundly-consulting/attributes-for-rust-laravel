//! The package settings (`ATTRIBUTES_*`), the PHP twin's `config/attributes.php`.

use std::fmt;
use std::str::FromStr;

use laravel::config::Section;
use laravel::context::Context;
use package_toolkit_for_rust_laravel::config::{ConfigError, Ranged};

/// The package's settings, read from the environment.
///
/// A blank value is not set, so the default applies. The key types are checked when the
/// application boots, so a typo stops it instead of quietly falling back. Attribute definitions
/// are registered in code ([`AttributesServiceProvider::define`](crate::AttributesServiceProvider::define),
/// [`HasAttributes::attribute_definitions`](crate::HasAttributes::attribute_definitions)), not
/// here.
#[derive(Clone, Debug, Section)]
pub struct AttributesConfig {
    /// Run the package migrations (`ATTRIBUTES_RUN_MIGRATIONS`); off when the host copies them.
    #[env("ATTRIBUTES_RUN_MIGRATIONS", default = true)]
    pub run_migrations: bool,

    /// The key type of the owner columns (`ATTRIBUTES_KEY_TYPE`: `bigint`, `uuid` or `ulid`). It
    /// must be the type this build stores: `uuid` and `ulid` need the `uuid-keys` / `ulid-keys`
    /// feature.
    #[env("ATTRIBUTES_KEY_TYPE", default = "bigint")]
    pub key_type: String,

    /// The key type of a revision's actor columns (`ATTRIBUTES_ACTOR_KEY_TYPE`: `bigint`, `uuid` or
    /// `ulid`). It must be the type this build stores: `uuid` and `ulid` need the
    /// `uuid-actor-keys` / `ulid-actor-keys` feature.
    #[env("ATTRIBUTES_ACTOR_KEY_TYPE", default = "bigint")]
    pub actor_key_type: String,

    /// Refuse writes of names no definition knows (`ATTRIBUTES_STRICT`).
    #[env("ATTRIBUTES_STRICT", default = "false")]
    pub strict: Flag,

    /// The default age, in days, `attributes:prune` removes trashed attributes past
    /// (`ATTRIBUTES_PRUNE_AFTER_DAYS`, 0 or more).
    #[env("ATTRIBUTES_PRUNE_AFTER_DAYS", default = "30")]
    pub prune_after_days: Ranged<0, { i64::MAX }>,

    /// [`HasAttributes::purge_attributes`](crate::HasAttributes::purge_attributes), called when an
    /// owner is deleted, removes its attribute rows (`ATTRIBUTES_DELETE_WITH_OWNER`).
    #[env("ATTRIBUTES_DELETE_WITH_OWNER", default = "true")]
    pub delete_with_owner: Flag,

    /// Record an old → new revision for every change (`ATTRIBUTES_HISTORY`).
    #[env("ATTRIBUTES_HISTORY", default = "false")]
    pub history: Flag,

    /// Record who made each revision (`ATTRIBUTES_HISTORY_ACTOR`).
    #[env("ATTRIBUTES_HISTORY_ACTOR", default = "false")]
    pub history_actor: Flag,

    /// Validate the owner's whole attribute set on every value write
    /// (`ATTRIBUTES_VALIDATE_WHOLE_SET`), so rules may refer to other attributes.
    #[env("ATTRIBUTES_VALIDATE_WHOLE_SET", default = "false")]
    pub validate_whole_set: Flag,

    /// The owner column a `scope`-unique definition without its own resolver is unique within
    /// (`ATTRIBUTES_UNIQUE_SCOPE`, `team_id` say); blank = no default.
    #[env("ATTRIBUTES_UNIQUE_SCOPE", default = "")]
    pub unique_scope: String,
}

impl AttributesConfig {
    /// The settings of the running application; the defaults outside one (a unit test, a raw
    /// Tokio task), never a panic.
    #[must_use]
    pub fn current() -> Self {
        Context::current()
            .and_then(|_| laravel::config().get::<Self>().cloned())
            .unwrap_or_default()
    }

    /// Checks the settings together, as the PHP twin's strict readers do one by one.
    ///
    /// # Errors
    ///
    /// The first problem: a key type other than the one this build stores
    /// ([`host_key_type`](crate::host_key_type), [`actor_key_type`](crate::actor_key_type)).
    pub fn validate(&self) -> Result<(), ConfigError> {
        crate::keys::check_config(&self.key_type, &self.actor_key_type)
    }

    /// The default unique scope column, if one is set.
    #[must_use]
    pub fn unique_scope_column(&self) -> Option<&str> {
        Some(self.unique_scope.trim()).filter(|column| !column.is_empty())
    }
}

/// A boolean setting with the PHP twin's spellings: `true`/`1`/`yes`/`on` and
/// `false`/`0`/`no`/`off`; blank is `false`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Flag(pub bool);

impl FromStr for Flag {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Ok(Self(true)),
            "" | "0" | "false" | "no" | "off" => Ok(Self(false)),
            other => Err(format!(
                "expected a boolean (true/false, 1/0, yes/no, on/off), got [{other}]"
            )),
        }
    }
}

impl From<&str> for Flag {
    /// A default written in code.
    ///
    /// # Panics
    ///
    /// On a value that isn't a boolean: a bug in the package.
    fn from(value: &str) -> Self {
        match value.parse() {
            Ok(flag) => flag,
            Err(error) => panic!("{error}"),
        }
    }
}

impl From<bool> for Flag {
    fn from(value: bool) -> Self {
        Self(value)
    }
}

impl fmt::Display for Flag {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}
