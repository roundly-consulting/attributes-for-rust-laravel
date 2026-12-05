//! Detaches every attribute but the given ones.

use crate::actions::DetachAttributes;
use crate::error::AttributesError;
use crate::models::Attribute;
use crate::owner::Owner;
use crate::storage::transaction;

/// Detaches every attached name not in `keep`, in row order; with `force` it also purges the
/// trashed rows outside `keep` (PHP: `DetachAttributesExceptAction`).
#[derive(Debug, Clone)]
pub struct DetachAttributesExcept {
    detach: DetachAttributes,
}

impl DetachAttributesExcept {
    /// The action wired to the application's definitions and revision actor (what
    /// [`AttributesManager`](crate::AttributesManager) runs).
    ///
    /// # Errors
    ///
    /// When the [`AttributesServiceProvider`](crate::AttributesServiceProvider) isn't registered.
    pub async fn from_container() -> laravel::Result<Self> {
        Ok(crate::manager::AttributesManager::resolved()
            .await?
            .detach_except
            .clone())
    }

    pub(crate) const fn new(detach: DetachAttributes) -> Self {
        Self { detach }
    }

    /// Detaches `owner`'s names outside `keep`; returns them.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn execute(&self, owner: &Owner, keep: &[String], force: bool) -> Result<Vec<String>, AttributesError> {
        let mine = Attribute::for_owner(&owner.reference());
        let outside = || {
            if keep.is_empty() {
                mine.clone()
            } else {
                mine.clone() & Attribute::name.is_not_in(keep.to_vec())
            }
        };
        transaction(async || {
            let names: Vec<String> = Attribute::query()
                .filter(Attribute::kept() & outside())
                .order_by(Attribute::id.asc())
                .pluck(Attribute::name)
                .await?;
            self.detach.execute(owner, &names, force).await?;
            if force {
                Attribute::query()
                    .filter(Attribute::only_trashed() & outside())
                    .delete()
                    .await?;
            }
            Ok(names)
        })
        .await
    }
}
