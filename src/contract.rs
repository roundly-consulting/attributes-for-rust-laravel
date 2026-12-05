//! The package's API (the PHP `Attributes` facade's surface).

use indexmap::IndexMap;
use package_toolkit_for_rust_laravel::async_trait;
use serde_json::Value;

use crate::actor::ActorResolver;
use crate::data::AttributeData;
use crate::definition::AttributeDefinition;
use crate::error::AttributesError;
use crate::models::{Attribute, AttributeRevision};
use crate::owner::Owner;
use crate::value::AttributeValue;

/// Everything the package offers an application: per-owner reads and writes, definitions,
/// validation and maintenance. Most code reaches it through an owner's handle
/// ([`HasAttributes::attrs`](crate::HasAttributes::attrs)).
#[async_trait]
pub trait AttributesApi: Send + Sync {
    /// The owner's attached values, by name in row order.
    async fn all(&self, owner: &Owner) -> Result<IndexMap<String, AttributeValue>, AttributesError>;

    /// The owner's attached rows, in row order.
    async fn rows(&self, owner: &Owner) -> Result<Vec<Attribute>, AttributesError>;

    /// The value of `name` (its definition's default while it isn't attached).
    async fn get(&self, owner: &Owner, name: &str) -> Result<AttributeValue, AttributesError>;

    /// The attached row of `name`.
    async fn find(&self, owner: &Owner, name: &str) -> Result<Option<Attribute>, AttributesError>;

    /// Whether `name` is attached.
    async fn has(&self, owner: &Owner, name: &str) -> Result<bool, AttributesError>;

    /// The owner's revisions (of `name` only, when given), newest first.
    async fn history(&self, owner: &Owner, name: Option<&str>) -> Result<Vec<AttributeRevision>, AttributesError>;

    /// Checks the owner's attached attributes: required ones present, each valid (the whole set
    /// in one pass with `ATTRIBUTES_VALIDATE_WHOLE_SET`).
    async fn validate_owner(&self, owner: &Owner) -> Result<(), AttributesError>;

    /// Writes one attribute.
    async fn set(&self, owner: &Owner, data: AttributeData) -> Result<Attribute, AttributesError>;

    /// Writes several attributes in one transaction.
    async fn set_many(&self, owner: &Owner, data: Vec<AttributeData>) -> Result<Vec<Attribute>, AttributesError>;

    /// Writes several attributes after validating the owner's whole set.
    async fn set_validated(&self, owner: &Owner, data: Vec<AttributeData>) -> Result<Vec<Attribute>, AttributesError>;

    /// Makes the owner's attributes exactly `data` (detached others purged with `force`).
    async fn sync(
        &self,
        owner: &Owner,
        data: Vec<AttributeData>,
        force: bool,
    ) -> Result<Vec<Attribute>, AttributesError>;

    /// Detaches `names` (purged with `force`); returns how many rows went.
    async fn forget(&self, owner: &Owner, names: Vec<String>, force: bool) -> Result<u64, AttributesError>;

    /// Detaches every name outside `keep`; returns the detached names.
    async fn forget_except(
        &self,
        owner: &Owner,
        keep: Vec<String>,
        force: bool,
    ) -> Result<Vec<String>, AttributesError>;

    /// Replaces `name`'s meta (`None` clears it).
    async fn set_meta(&self, owner: &Owner, name: &str, meta: Option<Value>) -> Result<Attribute, AttributesError>;

    /// Removes every attribute row of the owner, trashed ones included, when
    /// `ATTRIBUTES_DELETE_WITH_OWNER` is on; returns how many went.
    async fn purge(&self, owner: &Owner) -> Result<u64, AttributesError>;

    /// Force-deletes attributes detached more than `days` ago (default
    /// `ATTRIBUTES_PRUNE_AFTER_DAYS`); returns how many went.
    async fn prune(&self, days: Option<i64>) -> Result<u64, AttributesError>;

    /// Sets (or, with `None`, clears) who revisions record when a write names no actor.
    fn resolve_actor_using(&self, resolver: Option<ActorResolver>);

    /// Registers (or replaces) a global definition.
    fn define(&self, definition: AttributeDefinition);

    /// Whether a global definition of `name` exists.
    fn has_definition(&self, name: &str) -> bool;

    /// The global definition of `name`.
    fn definition(&self, name: &str) -> Option<AttributeDefinition>;

    /// Every global definition, in registration order.
    fn definitions(&self) -> Vec<AttributeDefinition>;

    /// Removes the global definition of `name`.
    fn forget_definition(&self, name: &str);

    /// Removes every global definition.
    fn flush_definitions(&self);

    /// The definition of `name` for `owner`: the owner model's own, else the global one.
    fn resolve_for(&self, owner: Option<&Owner>, name: &str) -> Option<AttributeDefinition>;

    /// Every definition that applies to `owner`.
    fn definitions_for(&self, owner: &Owner) -> Vec<AttributeDefinition>;

    /// The default value of `name` (for `owner`).
    fn default_for(&self, name: &str, owner: Option<&Owner>) -> AttributeValue;

    /// The names of the required global definitions.
    fn required_names(&self) -> Vec<String>;

    /// Validates `value` against the global definition of `name`.
    async fn validate(&self, name: &str, value: &AttributeValue) -> Result<(), AttributesError>;

    /// Validates `value` against the definition of `name` for `owner`.
    async fn validate_for(
        &self,
        owner: Option<&Owner>,
        name: &str,
        value: &AttributeValue,
    ) -> Result<(), AttributesError>;

    /// Validates `values` as `owner`'s whole set.
    async fn validate_set(
        &self,
        owner: &Owner,
        values: &IndexMap<String, AttributeValue>,
    ) -> Result<(), AttributesError>;

    /// Refuses `value` when another owner holds it under a unique definition of `name`.
    async fn assert_unique(&self, owner: &Owner, name: &str, value: &AttributeValue) -> Result<(), AttributesError>;

    /// Whether strict mode is on.
    fn is_strict(&self) -> bool;

    /// Refuses `name` in strict mode when no definition knows it.
    fn assert_known(&self, name: &str, owner: Option<&Owner>) -> Result<(), AttributesError>;
}
