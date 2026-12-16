//! Host models attributes attach to: the [`HasAttributes`] trait and the type-erased [`Owner`]
//! the API takes.

use std::fmt;
use std::sync::Arc;

use laravel::db::{Builder, Condition, Value as Column};
use laravel::model::Model;
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::database::{SoftDeletable, query, query_without_trashed};
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::definition::AttributeDefinition;
use crate::error::AttributesError;
use crate::handle::OwnerAttributes;
use crate::keys::{self, HostKey};
use crate::models::{Attribute, AttributeRevision};
use crate::unique::ScopeValue;
use crate::value::AttributeValue;
use crate::writer::AttributeWriter;

/// A host model attributes attach to (the PHP `HasAttributes` concern). Every method goes through
/// [`attributes()`](crate::attributes), so a fake sees each call. It is [`SoftDeletable`]: a trashed
/// owner holds no legacy unique value for another owner, as PHP's `with('owner')` loads none.
///
/// ```ignore
/// #[model]
/// pub struct Product { pub id: i64, pub team_id: Option<i64> }
///
/// impl HasAttributes for Product {
///     fn attribute_definitions() -> Vec<AttributeDefinition> {
///         vec![AttributeDefinition::new("rating", AttributeType::Integer)]
///     }
/// }
///
/// impl SoftDeletable for Product {} // or `const DELETED_AT` for a soft-deleted model
///
/// product.attach_attribute("rating", 5).await?;
/// let rating = product.attribute("rating").await?.int();
/// ```
pub trait HasAttributes: Model<Key = HostKey> + SoftDeletable {
    /// This model type's own definitions; they override same-named global ones for it.
    fn attribute_definitions() -> Vec<AttributeDefinition> {
        Vec::new()
    }

    /// The model's attributes handle: every read and write.
    fn attrs(&self) -> impl Future<Output = Result<OwnerAttributes, AttributesError>> + Send {
        let owner = Owner::new(self);
        async move { OwnerAttributes::resolve(owner).await }
    }

    /// The value of `name` (its definition's default while it isn't attached).
    fn attribute(&self, name: &str) -> impl Future<Output = Result<AttributeValue, AttributesError>> + Send {
        let owner = Owner::new(self);
        let name = name.to_owned();
        async move { OwnerAttributes::resolve(owner).await?.get(&name).await }
    }

    /// Whether `name` is attached.
    fn has_attribute(&self, name: &str) -> impl Future<Output = Result<bool, AttributesError>> + Send {
        let owner = Owner::new(self);
        let name = name.to_owned();
        async move { OwnerAttributes::resolve(owner).await?.has(&name).await }
    }

    /// Writes `name`.
    fn attach_attribute(
        &self,
        name: &str,
        value: impl Into<AttributeValue>,
    ) -> impl Future<Output = Result<Attribute, AttributesError>> + Send {
        let owner = Owner::new(self);
        let name = name.to_owned();
        let value = value.into();
        async move { OwnerAttributes::resolve(owner).await?.set(&name, value).await }
    }

    /// Detaches `name` (soft delete).
    fn detach_attribute(&self, name: &str) -> impl Future<Output = Result<u64, AttributesError>> + Send {
        let owner = Owner::new(self);
        let name = name.to_owned();
        async move { OwnerAttributes::resolve(owner).await?.forget([name]).await }
    }

    /// The change history, newest first.
    fn attribute_history(
        &self,
        name: Option<&str>,
    ) -> impl Future<Output = Result<Vec<AttributeRevision>, AttributesError>> + Send {
        let owner = Owner::new(self);
        let name = name.map(str::to_owned);
        async move { OwnerAttributes::resolve(owner).await?.history(name.as_deref()).await }
    }

    /// Checks the attached attributes against their definitions (the PHP `validateAttributes`).
    fn validate_attributes(&self) -> impl Future<Output = Result<(), AttributesError>> + Send {
        let owner = Owner::new(self);
        async move { OwnerAttributes::resolve(owner).await?.validate().await }
    }

    /// Stages writes to save together ([`AttributeWriter::save`] / [`AttributeWriter::sync`]).
    fn stage_attributes(&self) -> AttributeWriter {
        AttributeWriter::new(Owner::new(self))
    }

    /// Removes the model's attribute rows, trashed ones included, when `ATTRIBUTES_DELETE_WITH_OWNER`
    /// is on: call it from the model's `deleting` hook (the PHP `deleted` listener). Revisions
    /// stay, as the audit trail.
    fn purge_attributes(&self) -> impl Future<Output = Result<u64, AttributesError>> + Send {
        let owner = Owner::new(self);
        async move { OwnerAttributes::resolve(owner).await?.purge().await }
    }

    /// Owners whose `name` equals `value`, a typed comparison: the value is taken in the name's
    /// defined type (else its own), integers and floats match each other, other types only
    /// themselves; a null value matches a stored null.
    ///
    /// ```ignore
    /// let rated = Product::query().filter(Product::where_attribute("rating", 5).await?).get().await?;
    /// ```
    fn where_attribute(
        name: &str,
        value: impl Into<AttributeValue>,
    ) -> impl Future<Output = Result<Condition, AttributesError>> + Send {
        crate::query::where_attribute::<Self>(name.to_owned(), value.into())
    }

    /// Owners whose `name` equals any of `values` (typed, as
    /// [`where_attribute`](Self::where_attribute)); an empty list matches nothing.
    fn where_attribute_in<V: Into<AttributeValue>>(
        name: &str,
        values: impl IntoIterator<Item = V>,
    ) -> impl Future<Output = Result<Condition, AttributesError>> + Send {
        let values = values.into_iter().map(Into::into).collect();
        crate::query::where_attribute_in::<Self>(name.to_owned(), values)
    }

    /// Owners whose `name` falls within the inclusive bounds: numeric bounds compare numerically
    /// against integer and float values; other bounds compare as storage text (chronological for
    /// datetimes) against values of the bounds' own types. Encrypted values never match.
    fn where_attribute_between(
        name: &str,
        min: impl Into<AttributeValue>,
        max: impl Into<AttributeValue>,
    ) -> impl Future<Output = Result<Condition, AttributesError>> + Send {
        crate::query::where_attribute_between::<Self>(name.to_owned(), min.into(), max.into())
    }

    /// Owners with `name` attached and its value null.
    fn where_attribute_null(name: &str) -> Condition {
        crate::query::where_attribute_null::<Self>(name)
    }

    /// Owners with `name` attached and its value not null.
    fn where_attribute_not_null(name: &str) -> Condition {
        crate::query::where_attribute_not_null::<Self>(name)
    }

    /// Owners with `name` attached.
    fn where_has_attribute(name: &str) -> Condition {
        crate::query::where_has_attribute::<Self>(name)
    }

    /// Owners without `name` attached.
    fn where_doesnt_have_attribute(name: &str) -> Condition {
        !crate::query::where_has_attribute::<Self>(name)
    }

    /// `query` ordered by `name`: integer and float values numerically, every other type by its
    /// storage text (chronological for datetimes); `direction` is `asc` or `desc` (anything else
    /// is `asc`). Encrypted values have no meaningful order.
    ///
    /// # Errors
    ///
    /// When no database connection is configured.
    fn order_by_attribute(query: Builder<Self>, name: &str, direction: &str) -> Result<Builder<Self>, AttributesError> {
        crate::query::order_by_attribute::<Self>(query, name, direction)
    }
}

/// What the API needs of an owner model, without its type.
#[async_trait]
trait OwnerModel: Send + Sync {
    fn morph(&self) -> &'static str;
    fn connection(&self) -> Option<&'static str>;
    fn key(&self) -> HostKey;
    fn definitions(&self) -> Vec<AttributeDefinition>;
    fn column(&self, name: &str) -> Option<ScopeValue>;
    async fn lock(&self) -> laravel::Result<bool>;
    async fn exists(&self) -> laravel::Result<bool>;
    async fn load(&self, key: HostKey) -> laravel::Result<Option<Owner>>;
}

struct Typed<M>(M);

#[async_trait]
impl<M: HasAttributes> OwnerModel for Typed<M> {
    fn morph(&self) -> &'static str {
        M::META.morph
    }

    fn connection(&self) -> Option<&'static str> {
        M::META.connection
    }

    fn key(&self) -> HostKey {
        *M::META.key.get(&self.0)
    }

    fn definitions(&self) -> Vec<AttributeDefinition> {
        M::attribute_definitions()
    }

    fn column(&self, name: &str) -> Option<ScopeValue> {
        let field = M::META.columns.iter().find(|field| field.name == name)?;
        match (field.value)(&self.0) {
            Column::BigInteger(value) => value.map(ScopeValue::Int),
            Column::Integer(value) => value.map(|value| ScopeValue::Int(i64::from(value))),
            Column::SmallInteger(value) => value.map(|value| ScopeValue::Int(i64::from(value))),
            Column::UnsignedInteger(value) => value.and_then(|value| i64::try_from(value).ok()).map(ScopeValue::Int),
            Column::Text(value) => value.map(|value| ScopeValue::String(value.into_owned())),
            Column::Uuid(value) => value.map(|value| ScopeValue::String(value.to_string())),
            // Lower case, as PHP's `HasUlids` stores (and reads back) a ULID, so scope hashes match.
            Column::Ulid(value) => value.map(|value| ScopeValue::String(value.to_string().to_lowercase())),
            _ => None,
        }
    }

    async fn lock(&self) -> laravel::Result<bool> {
        Ok(query::<M>()
            .filter(M::META.key.eq(self.key()))
            .lock_for_update()
            .first()
            .await?
            .is_some())
    }

    async fn exists(&self) -> laravel::Result<bool> {
        query::<M>().filter(M::META.key.eq(self.key())).exists().await
    }

    /// A trashed owner is none, as PHP's eager-loaded `owner` relation under `SoftDeletes`.
    async fn load(&self, key: HostKey) -> laravel::Result<Option<Owner>> {
        Ok(query_without_trashed::<M>()
            .filter(M::META.key.eq(key))
            .first()
            .await?
            .map(|model| Owner::new(&model)))
    }
}

/// An owner model, type-erased: what [`AttributesApi`](crate::AttributesApi) takes. Build one
/// with [`Owner::new`] (or [`HasAttributes::attrs`]); it holds a copy of the model.
#[derive(Clone)]
pub struct Owner {
    model: Arc<dyn OwnerModel>,
    definitions: Option<Arc<Vec<AttributeDefinition>>>,
}

impl Owner {
    /// The owner `model`.
    pub fn new<M: HasAttributes>(model: &M) -> Self {
        Self {
            model: Arc::new(Typed(model.clone())),
            definitions: None,
        }
    }

    /// This owner with its own `definitions`, used in place of the model type's
    /// [`HasAttributes::attribute_definitions`]: the PHP twin's per-instance
    /// `attributeDefinitions()`, for owners whose definitions depend on their own data.
    #[must_use]
    pub fn with_definitions(mut self, definitions: Vec<AttributeDefinition>) -> Self {
        self.definitions = Some(Arc::new(definitions));
        self
    }

    /// The owner's morph name.
    #[must_use]
    pub fn morph(&self) -> &'static str {
        self.model.morph()
    }

    /// The owner model's own connection (`None`: the default one).
    pub(crate) fn connection(&self) -> Option<&'static str> {
        self.model.connection()
    }

    /// The owner's key: an integer, or a UUID / ULID with the `uuid-keys` / `ulid-keys` feature.
    #[must_use]
    pub fn key(&self) -> HostKey {
        self.model.key()
    }

    /// The owner as a reference (`{type, id}`).
    #[must_use]
    pub fn reference(&self) -> ModelRef {
        ModelRef::new(self.morph(), self.key())
    }

    /// The value of one of the owner model's integer, text, UUID or ULID columns (`team_id`), for a
    /// unique scope (a UUID or ULID as lower-case text, as PHP reads it).
    #[must_use]
    pub fn column(&self, name: &str) -> Option<ScopeValue> {
        self.model.column(name)
    }

    /// Whether the owner has a key (a model built in memory has none).
    pub(crate) fn is_saved(&self) -> bool {
        keys::is_set(&self.key())
    }

    /// The model type's own definitions.
    pub(crate) fn definitions(&self) -> Vec<AttributeDefinition> {
        match &self.definitions {
            Some(definitions) => definitions.as_ref().clone(),
            None => self.model.definitions(),
        }
    }

    /// Locks the owner's row (`select … for update`); `false` when it doesn't exist.
    pub(crate) async fn lock(&self) -> laravel::Result<bool> {
        self.model.lock().await
    }

    /// Whether the owner's row exists (a stale copy of a deleted owner, or one built in memory
    /// with a made-up key, has none).
    pub(crate) async fn exists(&self) -> laravel::Result<bool> {
        self.model.exists().await
    }

    /// Another owner of the same model type, by key.
    pub(crate) async fn load(&self, key: HostKey) -> laravel::Result<Option<Self>> {
        self.model.load(key).await
    }
}

impl fmt::Debug for Owner {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Owner")
            .field("type", &self.morph())
            .field("id", &self.key())
            .finish()
    }
}

impl PartialEq for Owner {
    fn eq(&self, other: &Self) -> bool {
        self.morph() == other.morph() && self.key() == other.key()
    }
}
