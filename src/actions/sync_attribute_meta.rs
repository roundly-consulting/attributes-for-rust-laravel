//! Replaces an attribute's meta.

use std::sync::Arc;

use serde_json::Value;

use crate::actions::WriteAttribute;
use crate::data::AttributeData;
use crate::error::AttributesError;
use crate::models::Attribute;
use crate::owner::Owner;
use crate::registry::AttributeRegistry;
use crate::storage::transaction;
use crate::value::AttributeValue;

/// Replaces an attribute's meta, leaving its value; an unattached name is attached with a null
/// value (PHP: `SyncAttributeMetaAction`).
#[derive(Debug, Clone)]
pub struct SyncAttributeMeta {
    registry: Arc<AttributeRegistry>,
    write: WriteAttribute,
}

impl SyncAttributeMeta {
    /// The action wired to the application's definitions and revision actor (what
    /// [`AttributesManager`](crate::AttributesManager) runs).
    ///
    /// # Errors
    ///
    /// When the [`AttributesServiceProvider`](crate::AttributesServiceProvider) isn't registered.
    pub async fn from_container() -> laravel::Result<Self> {
        Ok(crate::manager::AttributesManager::resolved().await?.meta.clone())
    }

    pub(crate) const fn new(registry: Arc<AttributeRegistry>, write: WriteAttribute) -> Self {
        Self { registry, write }
    }

    /// Sets `name`'s meta on `owner` (`None` clears it).
    ///
    /// # Errors
    ///
    /// An unknown name in strict mode, an unsaved owner, or a database error.
    pub async fn execute(&self, owner: &Owner, name: &str, meta: Option<Value>) -> Result<Attribute, AttributesError> {
        self.registry.assert_known(name, Some(owner))?;
        let data = AttributeData {
            name: name.to_owned(),
            value: AttributeValue::Null,
            meta,
        };
        transaction(async || self.write.execute(owner, &data, true).await).await
    }
}
