//! Writes several attributes in one transaction.

use std::sync::Arc;

use crate::actions::{WriteAttribute, WriteAttributeSet};
use crate::data::AttributeData;
use crate::error::AttributesError;
use crate::models::Attribute;
use crate::owner::Owner;
use crate::registry::AttributeRegistry;
use crate::storage::transaction;

/// Writes several attributes, each checked first, all in one transaction (PHP:
/// `AttachAttributesAction`).
#[derive(Debug, Clone)]
pub struct AttachAttributes {
    registry: Arc<AttributeRegistry>,
    write: WriteAttribute,
    write_set: WriteAttributeSet,
}

impl AttachAttributes {
    /// The action wired to the application's definitions and revision actor (what
    /// [`AttributesManager`](crate::AttributesManager) runs).
    ///
    /// # Errors
    ///
    /// When the [`AttributesServiceProvider`](crate::AttributesServiceProvider) isn't registered.
    pub async fn from_container() -> laravel::Result<Self> {
        Ok(crate::manager::AttributesManager::resolved().await?.attach_many.clone())
    }

    pub(crate) const fn new(
        registry: Arc<AttributeRegistry>,
        write: WriteAttribute,
        write_set: WriteAttributeSet,
    ) -> Self {
        Self {
            registry,
            write,
            write_set,
        }
    }

    /// Writes `data` to `owner`, in order.
    ///
    /// # Errors
    ///
    /// As [`AttachAttribute::execute`](crate::actions::AttachAttribute::execute), for any item;
    /// nothing is written then.
    pub async fn execute(&self, owner: &Owner, data: Vec<AttributeData>) -> Result<Vec<Attribute>, AttributesError> {
        if AttributeRegistry::validates_whole_set() {
            return self.write_set.execute(owner, &data, None).await;
        }
        for item in &data {
            self.registry.assert_writable(owner, &item.name, &item.value).await?;
        }
        transaction(async || {
            let mut attributes = Vec::with_capacity(data.len());
            for item in &data {
                attributes.push(self.write.execute(owner, item, false).await?);
            }
            Ok(attributes)
        })
        .await
    }
}
