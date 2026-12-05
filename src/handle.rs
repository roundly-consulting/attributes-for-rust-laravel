//! One owner's attributes: the handle every read and write goes through (PHP:
//! `OwnerAttributes`).

use indexmap::IndexMap;
use laravel::container::Inject;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde_json::Value;

use crate::actor;
use crate::contract::AttributesApi;
use crate::data::AttributeData;
use crate::error::AttributesError;
use crate::models::{Attribute, AttributeRevision};
use crate::owner::Owner;
use crate::value::AttributeValue;
use crate::writer::AttributeWriter;

/// Whether a write names its actor.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Actor {
    /// The resolver's (`resolve_actor_using`).
    Resolved,
    /// This one (or nobody).
    Named(Option<ModelRef>),
}

/// One owner's attributes, over the API registered in the container (or a fake). Get it from
/// [`HasAttributes::attrs`](crate::HasAttributes::attrs) or [`OwnerAttributes::new`].
#[derive(Clone)]
pub struct OwnerAttributes {
    api: Inject<dyn AttributesApi>,
    owner: Owner,
    actor: Actor,
}

impl std::fmt::Debug for OwnerAttributes {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("OwnerAttributes")
            .field("owner", &self.owner)
            .field("actor", &self.actor)
            .finish_non_exhaustive()
    }
}

impl OwnerAttributes {
    /// `owner`'s handle over `api`.
    #[must_use]
    pub const fn new(api: Inject<dyn AttributesApi>, owner: Owner) -> Self {
        Self {
            api,
            owner,
            actor: Actor::Resolved,
        }
    }

    /// `owner`'s handle over the application's API.
    ///
    /// # Errors
    ///
    /// When the provider isn't registered.
    pub async fn resolve(owner: Owner) -> Result<Self, AttributesError> {
        Ok(Self::new(crate::helper::api().await?, owner))
    }

    /// The owner.
    #[must_use]
    pub const fn owner(&self) -> &Owner {
        &self.owner
    }

    /// The same handle, recording `actor` (or, with `None`, nobody) as the author of its writes'
    /// revisions instead of the resolver's actor.
    ///
    /// # Errors
    ///
    /// [`AttributesError::InvalidActor`] for an actor without a positive integer key.
    pub fn by(&self, actor: Option<ModelRef>) -> Result<Self, AttributesError> {
        let actor = actor.map(actor::checked).transpose()?;
        Ok(Self {
            actor: Actor::Named(actor),
            ..self.clone()
        })
    }

    async fn as_actor<T>(&self, write: impl Future<Output = T>) -> T {
        match &self.actor {
            Actor::Resolved => write.await,
            Actor::Named(actor) => actor::named(actor.clone(), write).await,
        }
    }

    /// The attached values, by name in row order.
    ///
    /// # Errors
    ///
    /// A database error, or an encrypted value that can't be decrypted.
    pub async fn all(&self) -> Result<IndexMap<String, AttributeValue>, AttributesError> {
        self.api.all(&self.owner).await
    }

    /// The attached names, in row order.
    ///
    /// # Errors
    ///
    /// As [`all`](Self::all).
    pub async fn keys(&self) -> Result<Vec<String>, AttributesError> {
        Ok(self.all().await?.into_keys().collect())
    }

    /// The attached rows, in row order.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn rows(&self) -> Result<Vec<Attribute>, AttributesError> {
        self.api.rows(&self.owner).await
    }

    /// The value of `name` (its definition's default while it isn't attached).
    ///
    /// # Errors
    ///
    /// A database error, or an encrypted value that can't be decrypted.
    pub async fn get(&self, name: &str) -> Result<AttributeValue, AttributesError> {
        self.api.get(&self.owner, name).await
    }

    /// The attached row of `name`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn find(&self, name: &str) -> Result<Option<Attribute>, AttributesError> {
        self.api.find(&self.owner, name).await
    }

    /// The meta of `name`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn meta_of(&self, name: &str) -> Result<Option<Value>, AttributesError> {
        Ok(self.find(name).await?.and_then(|attribute| attribute.meta))
    }

    /// Whether `name` is attached.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn has(&self, name: &str) -> Result<bool, AttributesError> {
        self.api.has(&self.owner, name).await
    }

    /// The revisions (of `name` only, when given), newest first.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn history(&self, name: Option<&str>) -> Result<Vec<AttributeRevision>, AttributesError> {
        self.api.history(&self.owner, name).await
    }

    /// Checks the attached attributes against their definitions.
    ///
    /// # Errors
    ///
    /// A missing required attribute, the first failing value, or a database error.
    pub async fn validate(&self) -> Result<(), AttributesError> {
        self.api.validate_owner(&self.owner).await
    }

    /// Writes `name`.
    ///
    /// # Errors
    ///
    /// An unknown name in strict mode, a value its definition refuses, a duplicate unique value,
    /// an unsaved owner, or a database error.
    pub async fn set(&self, name: &str, value: impl Into<AttributeValue>) -> Result<Attribute, AttributesError> {
        self.write(AttributeData::new(name, value)).await
    }

    /// Writes one prepared item (value and meta).
    ///
    /// # Errors
    ///
    /// As [`set`](Self::set).
    pub async fn write(&self, data: AttributeData) -> Result<Attribute, AttributesError> {
        self.as_actor(self.api.set(&self.owner, data)).await
    }

    /// Writes several attributes in one transaction.
    ///
    /// # Errors
    ///
    /// As [`set`](Self::set), for any item; nothing is written then.
    pub async fn set_many(
        &self,
        data: impl IntoIterator<Item = AttributeData>,
    ) -> Result<Vec<Attribute>, AttributesError> {
        let data = data.into_iter().collect();
        self.as_actor(self.api.set_many(&self.owner, data)).await
    }

    /// Writes several attributes after validating the owner's whole set, so rules may refer to
    /// other attributes.
    ///
    /// # Errors
    ///
    /// As [`set_many`](Self::set_many).
    pub async fn set_validated(
        &self,
        data: impl IntoIterator<Item = AttributeData>,
    ) -> Result<Vec<Attribute>, AttributesError> {
        let data = data.into_iter().collect();
        self.as_actor(self.api.set_validated(&self.owner, data)).await
    }

    /// Makes the attributes exactly `data`: the others are detached (purged with `force`).
    ///
    /// # Errors
    ///
    /// As [`set_many`](Self::set_many).
    pub async fn sync(
        &self,
        data: impl IntoIterator<Item = AttributeData>,
        force: bool,
    ) -> Result<Vec<Attribute>, AttributesError> {
        let data = data.into_iter().collect();
        self.as_actor(self.api.sync(&self.owner, data, force)).await
    }

    /// Detaches `names`; returns how many rows went.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn forget<N: Into<String>>(&self, names: impl IntoIterator<Item = N>) -> Result<u64, AttributesError> {
        self.forget_with(names, false).await
    }

    /// Detaches `names`, purged with `force`; returns how many rows went.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn forget_with<N: Into<String>>(
        &self,
        names: impl IntoIterator<Item = N>,
        force: bool,
    ) -> Result<u64, AttributesError> {
        let names = names.into_iter().map(Into::into).collect();
        self.as_actor(self.api.forget(&self.owner, names, force)).await
    }

    /// Detaches every name outside `keep` (purged with `force`); returns the detached names.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn forget_except<N: Into<String>>(
        &self,
        keep: impl IntoIterator<Item = N>,
        force: bool,
    ) -> Result<Vec<String>, AttributesError> {
        let keep = keep.into_iter().map(Into::into).collect();
        self.as_actor(self.api.forget_except(&self.owner, keep, force)).await
    }

    /// Replaces `name`'s meta (`None` clears it); an unattached name is attached with a null
    /// value.
    ///
    /// # Errors
    ///
    /// An unknown name in strict mode, an unsaved owner, or a database error.
    pub async fn meta(&self, name: &str, meta: Option<Value>) -> Result<Attribute, AttributesError> {
        self.as_actor(self.api.set_meta(&self.owner, name, meta)).await
    }

    /// Removes every attribute row of the owner when `ATTRIBUTES_DELETE_WITH_OWNER` is on.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn purge(&self) -> Result<u64, AttributesError> {
        self.as_actor(self.api.purge(&self.owner)).await
    }

    /// Stages writes to save together.
    pub fn stage(&self) -> AttributeWriter {
        AttributeWriter::for_handle(self.clone())
    }
}
