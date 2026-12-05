//! A recording fake of the API (PHP: `Attributes::fake()`).

use std::fmt;
use std::sync::Mutex;

use indexmap::IndexMap;
use laravel::container::Inject;
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde_json::Value;

use crate::actor::ActorResolver;
use crate::contract::AttributesApi;
use crate::data::AttributeData;
use crate::definition::AttributeDefinition;
use crate::error::AttributesError;
use crate::models::{Attribute, AttributeRevision};
use crate::owner::Owner;
use crate::value::AttributeValue;

/// What a recorded write did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    /// A value was written (`set`, `set_many`, `set_validated`, a staged save).
    Set,
    /// An attached name was detached.
    Forget,
    /// The owner's attributes were synced.
    Sync,
    /// An attribute's meta was set.
    Meta,
    /// Trashed attributes were pruned.
    Prune,
}

/// One write the fake saw. `Debug` never prints a value: it may be a secret.
#[derive(Clone, PartialEq)]
pub struct RecordedWrite {
    /// What it did.
    pub verb: Verb,
    /// The owner (none for a prune).
    pub owner: Option<ModelRef>,
    /// The attribute name (a set, forget or meta).
    pub name: Option<String>,
    /// The value written (a set).
    pub value: AttributeValue,
    /// The meta written.
    pub meta: Option<Value>,
    /// The set synced to (a sync).
    pub attributes: Vec<AttributeData>,
    /// Whether the rows were purged rather than trashed.
    pub force: bool,
}

impl RecordedWrite {
    fn new(verb: Verb, owner: Option<ModelRef>) -> Self {
        Self {
            verb,
            owner,
            name: None,
            value: AttributeValue::Null,
            meta: None,
            attributes: Vec::new(),
            force: false,
        }
    }

    fn matches(&self, verb: Verb, owner: &ModelRef, name: Option<&str>) -> bool {
        self.verb == verb
            && self.owner.as_ref() == Some(owner)
            && name.is_none_or(|name| self.name.as_deref() == Some(name))
    }
}

impl fmt::Debug for RecordedWrite {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RecordedWrite")
            .field("verb", &self.verb)
            .field("owner", &self.owner)
            .field("name", &self.name)
            .field(
                "attributes",
                &self
                    .attributes
                    .iter()
                    .map(|data| data.name.as_str())
                    .collect::<Vec<_>>(),
            )
            .field("force", &self.force)
            .finish_non_exhaustive()
    }
}

/// A test double: runs every call on the API it wraps (the real writes happen, as in the PHP
/// twin's fake) and records each write for the `assert_*` methods.
///
/// ```ignore
/// let fake = Arc::new(AttributesFake::new(attributes().await?));
/// app.swap_as(fake.clone() as Arc<dyn AttributesApi>);
/// // … run the code under test …
/// fake.assert_set(&ModelRef::of(&product), "rating", Some(&5.into()));
/// ```
pub struct AttributesFake {
    inner: Inject<dyn AttributesApi>,
    recorded: Mutex<Vec<RecordedWrite>>,
}

impl fmt::Debug for AttributesFake {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AttributesFake")
            .field("recorded", &self.recorded())
            .finish_non_exhaustive()
    }
}

impl AttributesFake {
    /// A fake running its calls on `inner` (the application's API).
    #[must_use]
    pub fn new(inner: Inject<dyn AttributesApi>) -> Self {
        Self {
            inner,
            recorded: Mutex::new(Vec::new()),
        }
    }

    fn record(&self, write: RecordedWrite) {
        if let Ok(mut recorded) = self.recorded.lock() {
            recorded.push(write);
        }
    }

    /// Every write recorded so far.
    pub fn recorded(&self) -> Vec<RecordedWrite> {
        self.recorded
            .lock()
            .map_or_else(|_| Vec::new(), |recorded| recorded.clone())
    }

    fn any(&self, predicate: impl Fn(&RecordedWrite) -> bool) -> bool {
        self.recorded().iter().any(predicate)
    }

    fn count(&self, verb: Verb) -> usize {
        self.recorded().iter().filter(|write| write.verb == verb).count()
    }

    #[track_caller]
    fn assert_none(&self, verb: Verb, what: &str) {
        let count = self.count(verb);
        assert!(count == 0, "Failed asserting that {what}; recorded {count}.");
    }

    /// Asserts nothing was written.
    ///
    /// # Panics
    ///
    /// When something was.
    #[track_caller]
    pub fn assert_nothing_written(&self) {
        let verbs: Vec<Verb> = self.recorded().iter().map(|write| write.verb).collect();
        assert!(
            verbs.is_empty(),
            "Failed asserting that no attribute write was recorded; recorded {verbs:?}."
        );
    }

    /// Asserts `name` was set on `owner` (to `value`, when given).
    ///
    /// # Panics
    ///
    /// When it wasn't.
    #[track_caller]
    pub fn assert_set(&self, owner: &ModelRef, name: &str, value: Option<&AttributeValue>) {
        let found = self.any(|write| {
            write.matches(Verb::Set, owner, Some(name)) && value.is_none_or(|value| &write.value == value)
        });
        assert!(
            found,
            "{}",
            if value.is_some() {
                format!("Failed asserting that attribute [{name}] was set to the given value.")
            } else {
                format!("Failed asserting that attribute [{name}] was set.")
            }
        );
    }

    /// Asserts nothing was set.
    ///
    /// # Panics
    ///
    /// When something was.
    #[track_caller]
    pub fn assert_nothing_set(&self) {
        self.assert_none(Verb::Set, "no attribute was set");
    }

    /// Asserts `name` was detached from `owner`.
    ///
    /// # Panics
    ///
    /// When it wasn't.
    #[track_caller]
    pub fn assert_forgotten(&self, owner: &ModelRef, name: &str) {
        assert!(
            self.any(|write| write.matches(Verb::Forget, owner, Some(name))),
            "Failed asserting that attribute [{name}] was forgotten."
        );
    }

    /// Asserts nothing was detached.
    ///
    /// # Panics
    ///
    /// When something was.
    #[track_caller]
    pub fn assert_nothing_forgotten(&self) {
        self.assert_none(Verb::Forget, "no attribute was forgotten");
    }

    /// Asserts `owner` was synced (to exactly `attributes`, in any order, when given).
    ///
    /// # Panics
    ///
    /// When it wasn't.
    #[track_caller]
    pub fn assert_synced(&self, owner: &ModelRef, attributes: Option<&[(&str, AttributeValue)]>) {
        let sorted = |mut pairs: Vec<(String, AttributeValue)>| {
            pairs.sort_by(|left, right| left.0.cmp(&right.0));
            pairs
        };
        let expected = attributes.map(|pairs| {
            sorted(
                pairs
                    .iter()
                    .map(|(name, value)| ((*name).to_owned(), value.clone()))
                    .collect(),
            )
        });
        let found = self.any(|write| {
            write.matches(Verb::Sync, owner, None)
                && expected.as_ref().is_none_or(|expected| {
                    let actual: Vec<(String, AttributeValue)> = write
                        .attributes
                        .iter()
                        .map(|data| (data.name.clone(), data.value.clone()))
                        .collect();
                    &sorted(actual) == expected
                })
        });
        assert!(
            found,
            "{}",
            if attributes.is_some() {
                "Failed asserting that the owner's attributes were synced to the given set."
            } else {
                "Failed asserting that the owner's attributes were synced."
            }
        );
    }

    /// Asserts nothing was synced.
    ///
    /// # Panics
    ///
    /// When something was.
    #[track_caller]
    pub fn assert_nothing_synced(&self) {
        self.assert_none(Verb::Sync, "no attributes were synced");
    }

    /// Asserts `name`'s meta was set on `owner` (to `meta`, when given).
    ///
    /// # Panics
    ///
    /// When it wasn't.
    #[track_caller]
    pub fn assert_meta_set(&self, owner: &ModelRef, name: &str, meta: Option<&Value>) {
        let found = self.any(|write| {
            write.matches(Verb::Meta, owner, Some(name)) && meta.is_none_or(|meta| write.meta.as_ref() == Some(meta))
        });
        assert!(
            found,
            "Failed asserting that the meta of attribute [{name}] was set{}",
            if meta.is_some() { " to the given value." } else { "." }
        );
    }

    /// Asserts no meta was set.
    ///
    /// # Panics
    ///
    /// When some was.
    #[track_caller]
    pub fn assert_nothing_meta_set(&self) {
        self.assert_none(Verb::Meta, "no attribute meta was set");
    }

    /// Asserts attributes were pruned.
    ///
    /// # Panics
    ///
    /// When they weren't.
    #[track_caller]
    pub fn assert_pruned(&self) {
        assert!(
            self.count(Verb::Prune) > 0,
            "Failed asserting that attributes were pruned."
        );
    }

    /// Asserts nothing was pruned.
    ///
    /// # Panics
    ///
    /// When something was.
    #[track_caller]
    pub fn assert_nothing_pruned(&self) {
        self.assert_none(Verb::Prune, "no attributes were pruned");
    }

    fn record_sets(&self, owner: &Owner, data: &[AttributeData]) {
        for item in data {
            self.record(RecordedWrite {
                name: Some(item.name.clone()),
                value: item.value.clone(),
                meta: item.meta.clone(),
                ..RecordedWrite::new(Verb::Set, Some(owner.reference()))
            });
        }
    }

    fn record_forgets(&self, owner: &Owner, names: &[String], force: bool) {
        for name in names {
            self.record(RecordedWrite {
                name: Some(name.clone()),
                force,
                ..RecordedWrite::new(Verb::Forget, Some(owner.reference()))
            });
        }
    }

    /// The names in `names` that are attached, each once.
    async fn attached(&self, owner: &Owner, names: &[String]) -> Result<Vec<String>, AttributesError> {
        let rows = self.inner.rows(owner).await?;
        let mut attached: Vec<String> = Vec::new();
        for name in names {
            if !attached.contains(name) && rows.iter().any(|row| &row.name == name) {
                attached.push(name.clone());
            }
        }
        Ok(attached)
    }
}

#[async_trait]
impl AttributesApi for AttributesFake {
    async fn all(&self, owner: &Owner) -> Result<IndexMap<String, AttributeValue>, AttributesError> {
        self.inner.all(owner).await
    }

    async fn rows(&self, owner: &Owner) -> Result<Vec<Attribute>, AttributesError> {
        self.inner.rows(owner).await
    }

    async fn get(&self, owner: &Owner, name: &str) -> Result<AttributeValue, AttributesError> {
        self.inner.get(owner, name).await
    }

    async fn find(&self, owner: &Owner, name: &str) -> Result<Option<Attribute>, AttributesError> {
        self.inner.find(owner, name).await
    }

    async fn has(&self, owner: &Owner, name: &str) -> Result<bool, AttributesError> {
        self.inner.has(owner, name).await
    }

    async fn history(&self, owner: &Owner, name: Option<&str>) -> Result<Vec<AttributeRevision>, AttributesError> {
        self.inner.history(owner, name).await
    }

    async fn validate_owner(&self, owner: &Owner) -> Result<(), AttributesError> {
        self.inner.validate_owner(owner).await
    }

    async fn set(&self, owner: &Owner, data: AttributeData) -> Result<Attribute, AttributesError> {
        let attribute = self.inner.set(owner, data.clone()).await?;
        self.record_sets(owner, std::slice::from_ref(&data));
        Ok(attribute)
    }

    async fn set_many(&self, owner: &Owner, data: Vec<AttributeData>) -> Result<Vec<Attribute>, AttributesError> {
        let attributes = self.inner.set_many(owner, data.clone()).await?;
        self.record_sets(owner, &data);
        Ok(attributes)
    }

    async fn set_validated(&self, owner: &Owner, data: Vec<AttributeData>) -> Result<Vec<Attribute>, AttributesError> {
        let attributes = self.inner.set_validated(owner, data.clone()).await?;
        self.record_sets(owner, &data);
        Ok(attributes)
    }

    async fn sync(
        &self,
        owner: &Owner,
        data: Vec<AttributeData>,
        force: bool,
    ) -> Result<Vec<Attribute>, AttributesError> {
        let attributes = self.inner.sync(owner, data.clone(), force).await?;
        self.record(RecordedWrite {
            attributes: data,
            force,
            ..RecordedWrite::new(Verb::Sync, Some(owner.reference()))
        });
        Ok(attributes)
    }

    async fn forget(&self, owner: &Owner, names: Vec<String>, force: bool) -> Result<u64, AttributesError> {
        // Only attached names are removed (and announced) by the real forget.
        let attached = self.attached(owner, &names).await?;
        let count = self.inner.forget(owner, names, force).await?;
        self.record_forgets(owner, &attached, force);
        Ok(count)
    }

    async fn forget_except(
        &self,
        owner: &Owner,
        keep: Vec<String>,
        force: bool,
    ) -> Result<Vec<String>, AttributesError> {
        let names = self.inner.forget_except(owner, keep, force).await?;
        self.record_forgets(owner, &names, force);
        Ok(names)
    }

    async fn set_meta(&self, owner: &Owner, name: &str, meta: Option<Value>) -> Result<Attribute, AttributesError> {
        let attribute = self.inner.set_meta(owner, name, meta.clone()).await?;
        self.record(RecordedWrite {
            name: Some(name.to_owned()),
            meta,
            ..RecordedWrite::new(Verb::Meta, Some(owner.reference()))
        });
        Ok(attribute)
    }

    async fn purge(&self, owner: &Owner) -> Result<u64, AttributesError> {
        let names: Vec<String> = self.inner.rows(owner).await?.into_iter().map(|row| row.name).collect();
        let count = self.inner.purge(owner).await?;
        if count > 0 {
            self.record_forgets(owner, &names, true);
        }
        Ok(count)
    }

    async fn prune(&self, days: Option<i64>) -> Result<u64, AttributesError> {
        let count = self.inner.prune(days).await?;
        self.record(RecordedWrite::new(Verb::Prune, None));
        Ok(count)
    }

    fn resolve_actor_using(&self, resolver: Option<ActorResolver>) {
        self.inner.resolve_actor_using(resolver);
    }

    fn define(&self, definition: AttributeDefinition) {
        self.inner.define(definition);
    }

    fn has_definition(&self, name: &str) -> bool {
        self.inner.has_definition(name)
    }

    fn definition(&self, name: &str) -> Option<AttributeDefinition> {
        self.inner.definition(name)
    }

    fn definitions(&self) -> Vec<AttributeDefinition> {
        self.inner.definitions()
    }

    fn forget_definition(&self, name: &str) {
        self.inner.forget_definition(name);
    }

    fn flush_definitions(&self) {
        self.inner.flush_definitions();
    }

    fn resolve_for(&self, owner: Option<&Owner>, name: &str) -> Option<AttributeDefinition> {
        self.inner.resolve_for(owner, name)
    }

    fn definitions_for(&self, owner: &Owner) -> Vec<AttributeDefinition> {
        self.inner.definitions_for(owner)
    }

    fn default_for(&self, name: &str, owner: Option<&Owner>) -> AttributeValue {
        self.inner.default_for(name, owner)
    }

    fn required_names(&self) -> Vec<String> {
        self.inner.required_names()
    }

    async fn validate(&self, name: &str, value: &AttributeValue) -> Result<(), AttributesError> {
        self.inner.validate(name, value).await
    }

    async fn validate_for(
        &self,
        owner: Option<&Owner>,
        name: &str,
        value: &AttributeValue,
    ) -> Result<(), AttributesError> {
        self.inner.validate_for(owner, name, value).await
    }

    async fn validate_set(
        &self,
        owner: &Owner,
        values: &IndexMap<String, AttributeValue>,
    ) -> Result<(), AttributesError> {
        self.inner.validate_set(owner, values).await
    }

    async fn assert_unique(&self, owner: &Owner, name: &str, value: &AttributeValue) -> Result<(), AttributesError> {
        self.inner.assert_unique(owner, name, value).await
    }

    fn is_strict(&self) -> bool {
        self.inner.is_strict()
    }

    fn assert_known(&self, name: &str, owner: Option<&Owner>) -> Result<(), AttributesError> {
        self.inner.assert_known(name, owner)
    }
}
