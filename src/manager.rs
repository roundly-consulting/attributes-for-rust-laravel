//! The API's implementation: thin methods, each running an action or the registry.

use std::fmt;
use std::sync::Arc;

use indexmap::IndexMap;
use package_toolkit_for_rust_laravel::async_trait;
use serde_json::Value;

use crate::actions::{
    AttachAttribute, AttachAttributes, AttachValidatedAttributes, DetachAttributes, DetachAttributesExcept,
    PruneAttributes, RecordAttributeRevision, SyncAttributeMeta, SyncAttributes, WriteAttribute, WriteAttributeSet,
};
use crate::actor::{ActorResolver, RevisionActor};
use crate::config::AttributesConfig;
use crate::contract::AttributesApi;
use crate::data::AttributeData;
use crate::definition::AttributeDefinition;
use crate::error::AttributesError;
use crate::models::{Attribute, AttributeRevision};
use crate::owner::Owner;
use crate::registry::{AttributeRegistry, stored_values};
use crate::value::AttributeValue;

/// The package's API: per-owner reads and writes, definitions and validation (PHP:
/// `AttributesManager`). Resolve it as `dyn AttributesApi` ([`attributes()`](crate::attributes)).
#[derive(Clone)]
pub struct AttributesManager {
    registry: Arc<AttributeRegistry>,
    actor: Arc<RevisionActor>,
    pub(crate) attach: AttachAttribute,
    pub(crate) attach_many: AttachAttributes,
    pub(crate) attach_validated: AttachValidatedAttributes,
    pub(crate) detach: DetachAttributes,
    pub(crate) detach_except: DetachAttributesExcept,
    prune: PruneAttributes,
    pub(crate) meta: SyncAttributeMeta,
    pub(crate) sync: SyncAttributes,
}

impl fmt::Debug for AttributesManager {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AttributesManager")
            .field("registry", &self.registry)
            .finish_non_exhaustive()
    }
}

impl AttributesManager {
    /// A manager over `registry`, recording revisions' actors with `actor`.
    pub(crate) fn new(registry: Arc<AttributeRegistry>, actor: Arc<RevisionActor>) -> Self {
        let record = RecordAttributeRevision::new(Arc::clone(&actor));
        let write = WriteAttribute::new(Arc::clone(&registry), record.clone());
        let detach = DetachAttributes::new(record);
        let detach_except = DetachAttributesExcept::new(detach.clone());
        let write_set = WriteAttributeSet::new(Arc::clone(&registry), write.clone(), detach_except.clone());
        Self {
            attach: AttachAttribute::new(Arc::clone(&registry), write.clone(), write_set.clone()),
            attach_many: AttachAttributes::new(Arc::clone(&registry), write.clone(), write_set.clone()),
            attach_validated: AttachValidatedAttributes::new(write_set.clone()),
            meta: SyncAttributeMeta::new(Arc::clone(&registry), write.clone()),
            sync: SyncAttributes::new(Arc::clone(&registry), write, detach_except.clone(), write_set),
            detach,
            detach_except,
            prune: PruneAttributes,
            registry,
            actor,
        }
    }

    /// A manager holding `definitions`, with no actor resolver: for dependency injection outside
    /// the provider (the provider registers its own).
    #[must_use]
    pub fn with_definitions(definitions: impl IntoIterator<Item = AttributeDefinition>) -> Self {
        Self::new(
            Arc::new(AttributeRegistry::with(definitions)),
            Arc::new(RevisionActor::default()),
        )
    }

    /// The application's manager (the provider registers it next to `dyn AttributesApi`), so the
    /// actions a host builds share its definitions and actor resolver.
    pub(crate) async fn resolved() -> laravel::Result<laravel::container::Inject<Self>> {
        package_toolkit_for_rust_laravel::app::resolve::<Self>().await
    }

    async fn row(owner: &Owner, name: &str) -> Result<Option<Attribute>, AttributesError> {
        Ok(Attribute::query()
            .filter(Attribute::kept() & Attribute::for_owner(&owner.reference()) & Attribute::name.eq(name.to_owned()))
            .first()
            .await?)
    }
}

#[async_trait]
impl AttributesApi for AttributesManager {
    async fn all(&self, owner: &Owner) -> Result<IndexMap<String, AttributeValue>, AttributesError> {
        stored_values(owner).await
    }

    async fn rows(&self, owner: &Owner) -> Result<Vec<Attribute>, AttributesError> {
        Ok(Attribute::query()
            .filter(Attribute::kept() & Attribute::for_owner(&owner.reference()))
            .order_by(Attribute::id.asc())
            .get()
            .await?)
    }

    async fn get(&self, owner: &Owner, name: &str) -> Result<AttributeValue, AttributesError> {
        match Self::row(owner, name).await? {
            Some(attribute) => attribute.read(),
            None => Ok(self.registry.default_for(name, Some(owner))),
        }
    }

    async fn find(&self, owner: &Owner, name: &str) -> Result<Option<Attribute>, AttributesError> {
        Self::row(owner, name).await
    }

    async fn has(&self, owner: &Owner, name: &str) -> Result<bool, AttributesError> {
        Ok(Attribute::query()
            .filter(Attribute::kept() & Attribute::for_owner(&owner.reference()) & Attribute::name.eq(name.to_owned()))
            .exists()
            .await?)
    }

    async fn history(&self, owner: &Owner, name: Option<&str>) -> Result<Vec<AttributeRevision>, AttributesError> {
        let mut condition = AttributeRevision::deleted_at.is_null()
            & AttributeRevision::owner_type.eq(Some(owner.morph().to_owned()))
            & AttributeRevision::owner_id.eq(Some(owner.key()));
        if let Some(name) = name {
            condition &= AttributeRevision::name.eq(name.to_owned());
        }
        Ok(AttributeRevision::query()
            .filter(condition)
            .order_by(AttributeRevision::id.desc())
            .get()
            .await?)
    }

    async fn validate_owner(&self, owner: &Owner) -> Result<(), AttributesError> {
        let whole_set = AttributeRegistry::validates_whole_set();
        let attached = stored_values(owner).await?;
        for definition in self.registry.definitions_for(owner) {
            let value = attached.get(&definition.name);
            if definition.required && value.is_none() {
                return Err(AttributesError::MissingRequired { name: definition.name });
            }
            if let Some(value) = value
                && !whole_set
            {
                self.registry.validate_for(Some(owner), &definition.name, value).await?;
            }
        }
        if whole_set {
            self.registry.validate_set(owner, &attached).await?;
        }
        Ok(())
    }

    async fn set(&self, owner: &Owner, data: AttributeData) -> Result<Attribute, AttributesError> {
        self.attach.execute(owner, data).await
    }

    async fn set_many(&self, owner: &Owner, data: Vec<AttributeData>) -> Result<Vec<Attribute>, AttributesError> {
        self.attach_many.execute(owner, data).await
    }

    async fn set_validated(&self, owner: &Owner, data: Vec<AttributeData>) -> Result<Vec<Attribute>, AttributesError> {
        self.attach_validated.execute(owner, data).await
    }

    async fn sync(
        &self,
        owner: &Owner,
        data: Vec<AttributeData>,
        force: bool,
    ) -> Result<Vec<Attribute>, AttributesError> {
        self.sync.execute(owner, data, force).await
    }

    async fn forget(&self, owner: &Owner, names: Vec<String>, force: bool) -> Result<u64, AttributesError> {
        self.detach.execute(owner, &names, force).await
    }

    async fn forget_except(
        &self,
        owner: &Owner,
        keep: Vec<String>,
        force: bool,
    ) -> Result<Vec<String>, AttributesError> {
        self.detach_except.execute(owner, &keep, force).await
    }

    async fn set_meta(&self, owner: &Owner, name: &str, meta: Option<Value>) -> Result<Attribute, AttributesError> {
        self.meta.execute(owner, name, meta).await
    }

    async fn purge(&self, owner: &Owner) -> Result<u64, AttributesError> {
        if !AttributesConfig::current().delete_with_owner.0 {
            return Ok(0);
        }
        let names: Vec<String> = Attribute::query()
            .filter(Attribute::for_owner(&owner.reference()))
            .order_by(Attribute::id.asc())
            .pluck(Attribute::name)
            .await?;
        self.detach.execute(owner, &names, true).await
    }

    async fn prune(&self, days: Option<i64>) -> Result<u64, AttributesError> {
        self.prune.execute(days).await
    }

    fn resolve_actor_using(&self, resolver: Option<ActorResolver>) {
        self.actor.resolve_using(resolver);
    }

    fn define(&self, definition: AttributeDefinition) {
        self.registry.define(definition);
    }

    fn has_definition(&self, name: &str) -> bool {
        self.registry.has(name)
    }

    fn definition(&self, name: &str) -> Option<AttributeDefinition> {
        self.registry.get(name)
    }

    fn definitions(&self) -> Vec<AttributeDefinition> {
        self.registry.all()
    }

    fn forget_definition(&self, name: &str) {
        self.registry.forget(name);
    }

    fn flush_definitions(&self) {
        self.registry.flush();
    }

    fn resolve_for(&self, owner: Option<&Owner>, name: &str) -> Option<AttributeDefinition> {
        self.registry.resolve_for(owner, name)
    }

    fn definitions_for(&self, owner: &Owner) -> Vec<AttributeDefinition> {
        self.registry.definitions_for(owner)
    }

    fn default_for(&self, name: &str, owner: Option<&Owner>) -> AttributeValue {
        self.registry.default_for(name, owner)
    }

    fn required_names(&self) -> Vec<String> {
        self.registry.required_names()
    }

    async fn validate(&self, name: &str, value: &AttributeValue) -> Result<(), AttributesError> {
        self.registry.validate_for(None, name, value).await
    }

    async fn validate_for(
        &self,
        owner: Option<&Owner>,
        name: &str,
        value: &AttributeValue,
    ) -> Result<(), AttributesError> {
        self.registry.validate_for(owner, name, value).await
    }

    async fn validate_set(
        &self,
        owner: &Owner,
        values: &IndexMap<String, AttributeValue>,
    ) -> Result<(), AttributesError> {
        self.registry.validate_set(owner, values).await
    }

    async fn assert_unique(&self, owner: &Owner, name: &str, value: &AttributeValue) -> Result<(), AttributesError> {
        self.registry.assert_unique(owner, name, value).await
    }

    fn is_strict(&self) -> bool {
        AttributeRegistry::is_strict()
    }

    fn assert_known(&self, name: &str, owner: Option<&Owner>) -> Result<(), AttributesError> {
        self.registry.assert_known(name, owner)
    }
}
