//! Syncs an owner's attributes to a set.

use std::sync::Arc;

use crate::actions::{DetachAttributesExcept, WriteAttribute, WriteAttributeSet};
use crate::data::AttributeData;
use crate::error::AttributesError;
use crate::events::AttributesSynced;
use crate::models::Attribute;
use crate::owner::Owner;
use crate::registry::AttributeRegistry;
use crate::storage::transaction;

/// Makes the owner's attributes exactly the given set: detaches the others (purged with `force`),
/// writes the set, then announces the sync (PHP: `SyncAttributesAction`).
#[derive(Debug, Clone)]
pub struct SyncAttributes {
    registry: Arc<AttributeRegistry>,
    write: WriteAttribute,
    detach_except: DetachAttributesExcept,
    write_set: WriteAttributeSet,
}

impl SyncAttributes {
    /// The action wired to the application's definitions and revision actor (what
    /// [`AttributesManager`](crate::AttributesManager) runs).
    ///
    /// # Errors
    ///
    /// When the [`AttributesServiceProvider`](crate::AttributesServiceProvider) isn't registered.
    pub async fn from_container() -> laravel::Result<Self> {
        Ok(crate::manager::AttributesManager::resolved().await?.sync.clone())
    }

    pub(crate) const fn new(
        registry: Arc<AttributeRegistry>,
        write: WriteAttribute,
        detach_except: DetachAttributesExcept,
        write_set: WriteAttributeSet,
    ) -> Self {
        Self {
            registry,
            write,
            detach_except,
            write_set,
        }
    }

    /// Syncs `owner` to `data`.
    ///
    /// # Errors
    ///
    /// As [`AttachAttribute::execute`](crate::actions::AttachAttribute::execute), for any item;
    /// nothing changes then.
    pub async fn execute(
        &self,
        owner: &Owner,
        data: Vec<AttributeData>,
        force: bool,
    ) -> Result<Vec<Attribute>, AttributesError> {
        if AttributeRegistry::validates_whole_set() {
            let attributes = self.write_set.execute(owner, &data, Some(force)).await?;
            AttributesSynced {
                owner: owner.reference(),
                attributes: data,
            }
            .dispatch()
            .await?;
            return Ok(attributes);
        }
        for item in &data {
            self.registry.assert_writable(owner, &item.name, &item.value).await?;
        }
        let names: Vec<String> = data.iter().map(|item| item.name.clone()).collect();
        transaction(async || {
            self.detach_except.execute(owner, &names, force).await?;
            let mut attributes = Vec::with_capacity(data.len());
            for item in &data {
                attributes.push(self.write.execute(owner, item, false).await?);
            }
            AttributesSynced {
                owner: owner.reference(),
                attributes: data.clone(),
            }
            .dispatch()
            .await?;
            Ok(attributes)
        })
        .await
    }
}
