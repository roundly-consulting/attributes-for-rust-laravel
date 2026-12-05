//! Writes one attribute.

use std::sync::Arc;

use crate::actions::{WriteAttribute, WriteAttributeSet};
use crate::data::AttributeData;
use crate::error::AttributesError;
use crate::models::Attribute;
use crate::owner::Owner;
use crate::registry::AttributeRegistry;
use crate::storage::transaction;

/// Writes one attribute: known in strict mode, valid against its definition (or, with whole-set
/// validation, the owner's whole set), unique (PHP: `AttachAttributeAction`).
#[derive(Debug, Clone)]
pub struct AttachAttribute {
    registry: Arc<AttributeRegistry>,
    write: WriteAttribute,
    write_set: WriteAttributeSet,
}

impl AttachAttribute {
    /// The action wired to the application's definitions and revision actor (what
    /// [`AttributesManager`](crate::AttributesManager) runs).
    ///
    /// # Errors
    ///
    /// When the [`AttributesServiceProvider`](crate::AttributesServiceProvider) isn't registered.
    pub async fn from_container() -> laravel::Result<Self> {
        Ok(crate::manager::AttributesManager::resolved().await?.attach.clone())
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

    /// Writes `data` to `owner`.
    ///
    /// # Errors
    ///
    /// An unknown name in strict mode, a value its definition refuses, a duplicate unique value,
    /// an unsaved owner, or a database error.
    pub async fn execute(&self, owner: &Owner, data: AttributeData) -> Result<Attribute, AttributesError> {
        if AttributeRegistry::validates_whole_set() {
            let mut written = self.write_set.execute(owner, std::slice::from_ref(&data), None).await?;
            return written.pop().ok_or(AttributesError::Unknown { name: data.name });
        }
        self.registry.assert_writable(owner, &data.name, &data.value).await?;
        transaction(async || self.write.execute(owner, &data, false).await).await
    }
}
