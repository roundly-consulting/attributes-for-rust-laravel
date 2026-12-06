//! The `attributes` row: one owner's value of one attribute.

use laravel::db::{Condition, col};
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde_json::Value;

use crate::error::AttributesError;
use crate::keys::{self, HostKey};
use crate::value::{AttributeType, AttributeValue};

/// One attached attribute: the owner, the name, the stored value in its column form (ciphertext
/// for an encrypted one), its type, the unique-index hash and the meta. Soft-deleted like the PHP
/// twin's: `Attribute::query()` sees every row, [`Attribute::kept`] is the live-rows filter.
#[model(table = "attributes")]
pub struct Attribute {
    /// The key.
    pub id: i64,
    /// The owner's morph name.
    pub owner_type: Option<String>,
    /// The owner's key: an integer, or a UUID / ULID with the `uuid-keys` / `ulid-keys` feature.
    pub owner_id: Option<HostKey>,
    /// The attribute name.
    pub name: String,
    /// The stored value (ciphertext when [`is_encrypted`](Self::is_encrypted)); `None` for null.
    pub value: Option<String>,
    /// The stored type's name (see [`Attribute::attribute_type`]).
    pub value_type: Option<String>,
    /// Whether [`value`](Self::value) is ciphertext.
    pub is_encrypted: bool,
    /// The unique-index hash, under a `unique` definition; never serialized.
    #[serde(skip_serializing, default)]
    pub unique_hash: Option<String>,
    /// Free-form metadata (a JSON object).
    pub meta: Option<Value>,
    /// When it was created.
    pub created_at: Option<Timestamp>,
    /// When it was last written.
    pub updated_at: Option<Timestamp>,
    /// When it was detached (soft-deleted).
    pub deleted_at: Option<Timestamp>,
}

impl Attribute {
    /// Rows not detached: `deleted_at IS NULL` (the PHP `SoftDeletes` scope).
    #[must_use]
    pub fn kept() -> Condition {
        col("attributes.deleted_at").is_null()
    }

    /// The detached rows only (the PHP `onlyTrashed()`).
    #[must_use]
    pub fn only_trashed() -> Condition {
        col("attributes.deleted_at").is_not_null()
    }

    /// The rows of `owner` (the PHP `forOwner` scope). A key this build doesn't store, or a
    /// non-canonical spelling of one (`"05"`), matches nothing.
    #[must_use]
    pub fn for_owner(owner: &ModelRef) -> Condition {
        let of_type = Self::owner_type.eq(owner.kind.clone());
        match keys::parse(&owner.id) {
            Some(id) => of_type & Self::owner_id.eq(Some(id)),
            None => of_type & Self::owner_id.is_null() & Self::owner_id.is_not_null(),
        }
    }

    /// The rows named `name` (the PHP `forName` scope).
    #[must_use]
    pub fn for_name(name: &str) -> Condition {
        Self::name.eq(name.to_owned())
    }

    /// The rows of `kind` (the PHP `ofType` scope).
    #[must_use]
    pub fn of_type(kind: AttributeType) -> Condition {
        Self::value_type.eq(Some(kind.as_str().to_owned()))
    }

    /// The stored type: an unknown or missing one reads as `string`.
    #[must_use]
    pub fn attribute_type(&self) -> AttributeType {
        AttributeType::from_column(self.value_type.as_deref())
    }

    /// The owner, when the row has one.
    #[must_use]
    pub fn owner(&self) -> Option<ModelRef> {
        match (&self.owner_type, self.owner_id) {
            (Some(kind), Some(id)) => Some(ModelRef::new(kind.clone(), id)),
            _ => None,
        }
    }

    /// Whether it was detached.
    #[must_use]
    pub const fn trashed(&self) -> bool {
        self.deleted_at.is_some()
    }

    /// The value in its type, decrypted when encrypted.
    ///
    /// # Errors
    ///
    /// [`AttributesError::Decryption`] when an encrypted value can't be decrypted (another
    /// application key); the message never holds the value.
    pub fn read(&self) -> Result<AttributeValue, AttributesError> {
        let Some(stored) = &self.value else {
            return Ok(AttributeValue::Null);
        };
        let kind = self.attribute_type();
        if !self.is_encrypted {
            return Ok(kind.read_storage(stored));
        }
        let plain = crate::casting::decrypt(&self.name, stored)?;
        Ok(kind.read_storage(&plain))
    }

    /// The value as stored text, decrypted when encrypted (PHP's
    /// `getAttachedAttributeValueAsString`).
    ///
    /// # Errors
    ///
    /// As [`read`](Self::read).
    pub fn plain(&self) -> Result<Option<String>, AttributesError> {
        match &self.value {
            None => Ok(None),
            Some(stored) if self.is_encrypted => crate::casting::decrypt(&self.name, stored).map(Some),
            Some(stored) => Ok(Some(stored.clone())),
        }
    }
}

/// Builds attribute rows for tests (the PHP `AttributeFactory`): a random name holding a random
/// word.
#[factory(Attribute)]
pub struct AttributeFactory;

impl AttributeFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Attribute> {
        create!(Attribute {
            owner_type: None,
            owner_id: None,
            name: format!("{}_{}", fake.word(), fake.number(1..1_000_000)),
            value: Some(fake.word()),
            value_type: Some(AttributeType::String.as_str().to_owned()),
            is_encrypted: false,
            unique_hash: None,
            meta: None,
            deleted_at: None,
        })
    }

    /// A row of `owner` (owner-less when its key isn't a canonical key of this build).
    #[must_use]
    pub fn for_owner(self, owner: &ModelRef) -> Self {
        let kind = owner.kind.clone();
        let id = keys::parse(&owner.id);
        self.state(move |row, _| row.owner_type(Some(kind.clone())).owner_id(id))
    }

    /// A row named `name`.
    #[must_use]
    pub fn named(self, name: &str) -> Self {
        let name = name.to_owned();
        self.state(move |row, _| row.name(name.clone()))
    }

    /// A row holding `value` stored as `kind` (a value `kind` can't store is kept null).
    #[must_use]
    pub fn of_type(self, kind: AttributeType, value: impl Into<AttributeValue>) -> Self {
        let value = value.into();
        let stored = if value.is_null() {
            None
        } else {
            kind.to_storage(&value).ok()
        };
        self.state(move |row, _| row.value(stored.clone()).value_type(Some(kind.as_str().to_owned())))
    }

    /// An integer row.
    #[must_use]
    pub fn integer_value(self, value: i64) -> Self {
        self.of_type(AttributeType::Integer, value)
    }

    /// A boolean row.
    #[must_use]
    pub fn boolean_value(self, value: bool) -> Self {
        self.of_type(AttributeType::Boolean, value)
    }

    /// An encrypted row holding `value` stored as `kind` (null when the application can't
    /// encrypt).
    #[must_use]
    pub fn encrypted(self, kind: AttributeType, value: impl Into<AttributeValue>) -> Self {
        let value = value.into();
        let sealed = if value.is_null() {
            None
        } else {
            kind.to_storage(&value)
                .ok()
                .and_then(|plain| crate::casting::encrypt(&plain).ok())
        };
        self.state(move |row, _| {
            row.value(sealed.clone())
                .value_type(Some(kind.as_str().to_owned()))
                .is_encrypted(true)
        })
    }

    /// A row with metadata.
    #[must_use]
    pub fn with_meta(self, meta: Value) -> Self {
        self.state(move |row, _| row.meta(Some(meta.clone())))
    }

    /// A detached (trashed) row.
    #[must_use]
    pub fn trashed(self, at: Timestamp) -> Self {
        self.state(move |row, _| row.deleted_at(Some(at)))
    }
}
