//! Detaches attributes.

use laravel::time::Timestamp;

use crate::actions::RecordAttributeRevision;
use crate::data::RevisionData;
use crate::error::AttributesError;
use crate::events::AttributeDetached;
use crate::models::{Attribute, RevisionType};
use crate::owner::Owner;
use crate::storage::transaction;

/// Detaches names from an owner: a soft delete that frees a unique value, or with `force` a
/// permanent one that purges already-trashed rows of the names too (PHP:
/// `DetachAttributesAction`). Announces only names that were attached.
#[derive(Debug, Clone)]
pub struct DetachAttributes {
    record: RecordAttributeRevision,
}

impl DetachAttributes {
    /// The action wired to the application's definitions and revision actor (what
    /// [`AttributesManager`](crate::AttributesManager) runs).
    ///
    /// # Errors
    ///
    /// When the [`AttributesServiceProvider`](crate::AttributesServiceProvider) isn't registered.
    pub async fn from_container() -> laravel::Result<Self> {
        Ok(crate::manager::AttributesManager::resolved().await?.detach.clone())
    }

    pub(crate) const fn new(record: RecordAttributeRevision) -> Self {
        Self { record }
    }

    /// Detaches `names` from `owner`; returns how many rows went.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn execute(&self, owner: &Owner, names: &[String], force: bool) -> Result<u64, AttributesError> {
        if names.is_empty() {
            return Ok(0);
        }
        let mine = Attribute::for_owner(&owner.reference()) & Attribute::name.is_in(names.to_vec());
        transaction(async || {
            let attached = Attribute::query()
                .filter(Attribute::kept() & mine.clone())
                .order_by(Attribute::id.asc())
                .lock_for_update()
                .get()
                .await?;
            let deleted = if force {
                Attribute::query().filter(mine.clone()).delete().await?
            } else if attached.is_empty() {
                return Ok(0);
            } else {
                let ids: Vec<i64> = attached.iter().map(|attribute| attribute.id).collect();
                // A trashed value gives up its unique slot.
                Attribute::query()
                    .filter(Attribute::id.is_in(ids))
                    .update()
                    .unique_hash(None::<String>)
                    .deleted_at(Some(now()))
                    .await?
            };
            if RecordAttributeRevision::enabled() {
                for attribute in &attached {
                    self.record
                        .execute(
                            owner,
                            RevisionData {
                                name: attribute.name.clone(),
                                kind: RevisionType::Detached,
                                old_value: attribute.value.clone(),
                                new_value: None,
                                old_value_type: Some(attribute.attribute_type()),
                                new_value_type: None,
                                old_meta: attribute.meta.clone(),
                                new_meta: None,
                            },
                        )
                        .await?;
                }
            }
            let mut announced: Vec<&str> = Vec::new();
            for name in names {
                if announced.contains(&name.as_str()) || !attached.iter().any(|attribute| &attribute.name == name) {
                    continue;
                }
                announced.push(name);
                AttributeDetached {
                    owner: owner.reference(),
                    name: name.clone(),
                }
                .dispatch()
                .await?;
            }
            Ok(deleted)
        })
        .await
    }
}

fn now() -> Timestamp {
    laravel::now().timestamp()
}
