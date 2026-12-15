//! Writes one attribute row: find (or insert) the owner's row for the name, then store the value.

use std::sync::Arc;

use laravel::model::{create, update};
use serde_json::Value;

use crate::actions::RecordAttributeRevision;
use crate::casting::{self, Stored};
use crate::data::{AttributeData, RevisionData};
use crate::definition::UniqueScope;
use crate::error::AttributesError;
use crate::events::AttributeAttached;
use crate::models::{Attribute, RevisionType};
use crate::owner::Owner;
use crate::registry::{AttributeRegistry, owner_scope_key};
use crate::storage::transaction;
use crate::unique::unique_hash;
use crate::value::AttributeValue;

/// The columns a value write sets.
struct Columns {
    stored: Stored,
    unique_hash: Option<String>,
}

/// Writes one row per owner + name (PHP: `WriteAttributeAction`). A detached row comes back
/// fresh: its old meta isn't revived. Runs inside the caller's transaction.
#[derive(Debug, Clone)]
pub(crate) struct WriteAttribute {
    registry: Arc<AttributeRegistry>,
    record: RecordAttributeRevision,
}

impl WriteAttribute {
    pub(crate) const fn new(registry: Arc<AttributeRegistry>, record: RecordAttributeRevision) -> Self {
        Self { registry, record }
    }

    pub(crate) async fn execute(
        &self,
        owner: &Owner,
        data: &AttributeData,
        meta_only: bool,
    ) -> Result<Attribute, AttributesError> {
        // PHP refuses an owner that doesn't exist (`! $owner->exists`); a stale copy of a deleted
        // owner would otherwise leave an orphan row holding a unique value for good.
        if !owner.is_saved() || !owner.exists().await? {
            return Err(AttributesError::UnsavedOwner {
                name: data.name.clone(),
                owner: owner.morph().to_owned(),
            });
        }
        let mut attribute = match self.find_and_lock(owner, &data.name).await? {
            Some(attribute) => attribute,
            None => match self.insert_or_find_winner(owner, data, meta_only).await? {
                Inserted::Created(attribute) => return self.announce(owner, attribute, None).await,
                Inserted::Winner(attribute) => attribute,
            },
        };
        let before = if attribute.trashed() {
            None
        } else {
            Some(attribute.clone())
        };
        let result = if before.is_none() {
            // New, or a detached row coming back: it starts over.
            let value = if meta_only {
                AttributeValue::Null
            } else {
                data.value.clone()
            };
            let columns = self.columns(owner, &data.name, &value)?;
            update!(attribute {
                value: columns.stored.value,
                value_type: Some(columns.stored.kind.as_str().to_owned()),
                is_encrypted: columns.stored.encrypted,
                unique_hash: columns.unique_hash,
                meta: data.meta.clone(),
                deleted_at: None,
            })
            .await
        } else if meta_only {
            update!(attribute {
                meta: data.meta.clone()
            })
            .await
        } else {
            let columns = self.columns(owner, &data.name, &data.value)?;
            // A value write keeps the stored meta unless new meta is given.
            let meta: Option<Value> = data.meta.clone().or_else(|| attribute.meta.clone());
            update!(attribute {
                value: columns.stored.value,
                value_type: Some(columns.stored.kind.as_str().to_owned()),
                is_encrypted: columns.stored.encrypted,
                unique_hash: columns.unique_hash,
                meta: meta,
            })
            .await
        };
        // Owner + name never change on an update, so a violation is the unique value index.
        result.map_err(|error| self.duplicate_or(owner, &data.name, error))?;
        self.announce(owner, attribute, before).await
    }

    /// The owner's row for `name`, trashed or not: found with a plain read, then locked by key.
    async fn find_and_lock(&self, owner: &Owner, name: &str) -> Result<Option<Attribute>, AttributesError> {
        let found = Attribute::query()
            .filter(Attribute::for_owner(&owner.reference()) & Attribute::name.eq(name.to_owned()))
            .first()
            .await?;
        let Some(found) = found else {
            return Ok(None);
        };
        Ok(Attribute::query()
            .filter(Attribute::id.eq(found.id))
            .lock_for_update()
            .first()
            .await?)
    }

    /// Inserts the row under a savepoint; losing the race for owner + name gives the winner's
    /// row, locked.
    async fn insert_or_find_winner(
        &self,
        owner: &Owner,
        data: &AttributeData,
        meta_only: bool,
    ) -> Result<Inserted, AttributesError> {
        let value = if meta_only {
            AttributeValue::Null
        } else {
            data.value.clone()
        };
        let columns = self.columns(owner, &data.name, &value)?;
        let inserted = transaction(async || {
            Ok(create!(Attribute {
                owner_type: Some(owner.morph().to_owned()),
                owner_id: Some(owner.key()),
                name: data.name.clone(),
                value: columns.stored.value.clone(),
                value_type: Some(columns.stored.kind.as_str().to_owned()),
                is_encrypted: columns.stored.encrypted,
                unique_hash: columns.unique_hash.clone(),
                meta: data.meta.clone(),
                deleted_at: None,
            })
            .await?)
        })
        .await;
        match inserted {
            Ok(attribute) => Ok(Inserted::Created(attribute)),
            Err(error) if error.is_unique_violation() => {
                let winner = Attribute::query()
                    .filter(Attribute::for_owner(&owner.reference()) & Attribute::name.eq(data.name.clone()))
                    .lock_for_update()
                    .first()
                    .await?;
                // No row for this owner + name: the unique value index fired instead.
                winner
                    .map(Inserted::Winner)
                    .ok_or_else(|| self.duplicate(owner, &data.name))
            }
            Err(error) => Err(error),
        }
    }

    /// The value's columns under the name's definition: stored type, (encrypted) text, hash.
    fn columns(&self, owner: &Owner, name: &str, value: &AttributeValue) -> Result<Columns, AttributesError> {
        let definition = self.registry.resolve_for(Some(owner), name);
        let plain = casting::plain_for(name, value, definition.as_ref().map(|definition| definition.kind))?;
        let Some(definition) = definition else {
            return Ok(Columns {
                stored: plain,
                unique_hash: None,
            });
        };
        let scope = if definition.unique == UniqueScope::Scope && plain.value.is_some() {
            Some(owner_scope_key(&definition, owner)?)
        } else {
            None
        };
        let unique_hash = unique_hash(&definition, owner.morph(), plain.value.as_deref(), scope.as_deref())?;
        Ok(Columns {
            stored: casting::seal(plain, definition.encrypted)?,
            unique_hash,
        })
    }

    async fn announce(
        &self,
        owner: &Owner,
        attribute: Attribute,
        before: Option<Attribute>,
    ) -> Result<Attribute, AttributesError> {
        if RecordAttributeRevision::enabled() {
            self.record
                .execute(
                    owner,
                    RevisionData {
                        name: attribute.name.clone(),
                        kind: if before.is_none() {
                            RevisionType::Attached
                        } else {
                            RevisionType::Updated
                        },
                        old_value: before.as_ref().and_then(|before| before.value.clone()),
                        new_value: attribute.value.clone(),
                        old_value_type: before.as_ref().map(Attribute::attribute_type),
                        new_value_type: Some(attribute.attribute_type()),
                        old_meta: before.as_ref().and_then(|before| before.meta.clone()),
                        new_meta: attribute.meta.clone(),
                    },
                )
                .await?;
        }
        AttributeAttached {
            owner: owner.reference(),
            attribute: attribute.clone(),
        }
        .dispatch()
        .await?;
        Ok(attribute)
    }

    fn duplicate(&self, owner: &Owner, name: &str) -> AttributesError {
        AttributesError::Duplicate {
            name: name.to_owned(),
            scope: self
                .registry
                .resolve_for(Some(owner), name)
                .map_or(UniqueScope::Global, |definition| definition.unique),
        }
    }

    fn duplicate_or(&self, owner: &Owner, name: &str, error: laravel::Error) -> AttributesError {
        if laravel::db::is_unique_violation(&error) {
            self.duplicate(owner, name)
        } else {
            AttributesError::lift(error)
        }
    }
}

enum Inserted {
    Created(Attribute),
    Winner(Attribute),
}
