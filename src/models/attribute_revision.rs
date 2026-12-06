//! The `attribute_revisions` row: one change in the audit trail.

use enums_for_rust_laravel::Helpers;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::keys::{ActorKey, HostKey};
use crate::value::AttributeType;

/// What a revision records.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize, Enum, Helpers)]
#[serde(rename_all = "lowercase")]
pub enum RevisionType {
    /// A first write (or a write after a detach).
    #[default]
    Attached,
    /// A change of value or meta.
    Updated,
    /// A detach.
    Detached,
}

impl RevisionType {
    /// The stored name (`attached`, `updated`, `detached`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Attached => "attached",
            Self::Updated => "updated",
            Self::Detached => "detached",
        }
    }
}

/// One change of an attribute: old → new raw value (ciphertext for an encrypted attribute, so
/// the trail never holds a secret), types, meta and, when recorded, who made it.
#[model(table = "attribute_revisions")]
pub struct AttributeRevision {
    /// The key.
    pub id: i64,
    /// The owner's morph name.
    pub owner_type: Option<String>,
    /// The owner's key: an integer, or a UUID / ULID with the `uuid-keys` / `ulid-keys` feature.
    pub owner_id: Option<HostKey>,
    /// The attribute name.
    pub name: String,
    /// What changed.
    pub r#type: RevisionType,
    /// The raw value before.
    pub old_value: Option<String>,
    /// The raw value after.
    pub new_value: Option<String>,
    /// The type before.
    pub old_value_type: Option<String>,
    /// The type after.
    pub new_value_type: Option<String>,
    /// The meta before.
    pub old_meta: Option<Value>,
    /// The meta after.
    pub new_meta: Option<Value>,
    /// When it was recorded.
    pub created_at: Option<Timestamp>,
    /// When it last changed.
    pub updated_at: Option<Timestamp>,
    /// When it was trashed.
    pub deleted_at: Option<Timestamp>,
    /// Who made it: the actor's morph name.
    pub actor_type: Option<String>,
    /// Who made it: the actor's key (an integer, or a UUID / ULID with the `uuid-actor-keys` /
    /// `ulid-actor-keys` feature).
    pub actor_id: Option<ActorKey>,
}

impl AttributeRevision {
    /// The actor, when one was recorded.
    #[must_use]
    pub fn actor(&self) -> Option<ModelRef> {
        match (&self.actor_type, self.actor_id) {
            (Some(kind), Some(id)) => Some(ModelRef::new(kind.clone(), id)),
            _ => None,
        }
    }

    /// The owner, when the row has one.
    #[must_use]
    pub fn owner(&self) -> Option<ModelRef> {
        match (&self.owner_type, self.owner_id) {
            (Some(kind), Some(id)) => Some(ModelRef::new(kind.clone(), id)),
            _ => None,
        }
    }
}

/// Builds revisions for tests (the PHP `AttributeRevisionFactory`): an attach of a random word.
#[factory(AttributeRevision)]
pub struct AttributeRevisionFactory;

impl AttributeRevisionFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<AttributeRevision> {
        create!(AttributeRevision {
            owner_type: None,
            owner_id: None,
            name: format!("{}_{}", fake.word(), fake.number(1..1_000_000)),
            r#type: RevisionType::Attached,
            old_value: None,
            new_value: Some(fake.word()),
            old_value_type: None,
            new_value_type: Some(AttributeType::String.as_str().to_owned()),
            old_meta: None,
            new_meta: None,
            deleted_at: None,
            actor_type: None,
            actor_id: None,
        })
    }

    /// A revision of `kind`.
    #[must_use]
    pub fn of_type(self, kind: RevisionType) -> Self {
        self.state(move |row, _| row.r#type(kind))
    }
}
