//! Permanently removes old detached attributes.

use laravel::time::{SignedDuration, Timestamp};

use crate::config::AttributesConfig;
use crate::error::AttributesError;
use crate::models::Attribute;

/// Force-deletes attributes detached more than `days` ago (default `ATTRIBUTES_PRUNE_AFTER_DAYS`)
/// (PHP: `PruneAttributesAction`).
#[derive(Debug, Clone, Copy, Default)]
pub struct PruneAttributes;

impl PruneAttributes {
    /// Prunes; returns how many rows went.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn execute(&self, days: Option<i64>) -> Result<u64, AttributesError> {
        let days = days
            .unwrap_or_else(|| AttributesConfig::current().prune_after_days.get())
            .max(0);
        let cutoff = cutoff(laravel::now().timestamp(), days);
        Ok(Attribute::query()
            .filter(Attribute::only_trashed() & Attribute::deleted_at.lt(Some(cutoff)))
            .delete()
            .await?)
    }
}

/// `days` before `now`, or the earliest instant when that is out of range.
pub(crate) fn cutoff(now: Timestamp, days: i64) -> Timestamp {
    days.checked_mul(86_400)
        .and_then(|seconds| now.checked_sub(SignedDuration::from_secs(seconds)).ok())
        .unwrap_or(Timestamp::MIN)
}
