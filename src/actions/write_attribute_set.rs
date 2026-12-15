//! Writes a set of attributes after validating the owner's whole set.

use indexmap::IndexMap;
use std::sync::Arc;

use crate::actions::{DetachAttributesExcept, WriteAttribute};
use crate::data::AttributeData;
use crate::error::AttributesError;
use crate::models::Attribute;
use crate::owner::Owner;
use crate::registry::AttributeRegistry;
use crate::storage::locked;

/// Validates the owner's whole set after the change in one pass, then writes each value, with the
/// owner's row locked so two writers can't each pass against the other's stale set (PHP:
/// `WriteAttributeSetAction`).
#[derive(Debug, Clone)]
pub(crate) struct WriteAttributeSet {
    registry: Arc<AttributeRegistry>,
    write: WriteAttribute,
    detach_except: DetachAttributesExcept,
}

impl WriteAttributeSet {
    pub(crate) const fn new(
        registry: Arc<AttributeRegistry>,
        write: WriteAttribute,
        detach_except: DetachAttributesExcept,
    ) -> Self {
        Self {
            registry,
            write,
            detach_except,
        }
    }

    /// Writes `data`. `sync`: the set replaces the owner's (detaching the others first, purged
    /// when `Some(true)`).
    pub(crate) async fn execute(
        &self,
        owner: &Owner,
        data: &[AttributeData],
        sync: Option<bool>,
    ) -> Result<Vec<Attribute>, AttributesError> {
        if let Some(first) = data.first()
            && !owner.is_saved()
        {
            return Err(AttributesError::UnsavedOwner {
                name: first.name.clone(),
                owner: owner.morph().to_owned(),
            });
        }
        let values: IndexMap<_, _> = data
            .iter()
            .map(|item| (item.name.clone(), item.value.clone()))
            .collect();
        Box::pin(locked(owner, data.first().map(|item| item.name.as_str()), async || {
            self.registry
                .assert_writable_set(owner, &values, sync.is_some())
                .await?;
            if let Some(force) = sync {
                let keep: Vec<String> = data.iter().map(|item| item.name.clone()).collect();
                self.detach_except.execute(owner, &keep, force).await?;
            }
            let mut attributes = Vec::with_capacity(data.len());
            for item in data {
                attributes.push(self.write.execute(owner, item, false).await?);
            }
            Ok(attributes)
        }))
        .await
    }
}
