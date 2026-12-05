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
    /// The action (it reads the settings when it runs).
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Prunes; returns how many rows went.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn execute(&self, days: Option<i64>) -> Result<u64, AttributesError> {
        let days = days
            .unwrap_or_else(|| AttributesConfig::current().prune_after_days.get())
            .max(0);
        let Some(cutoff) = cutoff(laravel::now().timestamp(), days) else {
            return Ok(0);
        };
        Ok(Attribute::query()
            .filter(Attribute::only_trashed() & Attribute::deleted_at.lt(Some(cutoff)))
            .delete()
            .await?)
    }
}

/// `days` before `now`; `None` when that reaches before year one, where no stored row can be (and
/// which PostgreSQL can't bind).
pub(crate) fn cutoff(now: Timestamp, days: i64) -> Option<Timestamp> {
    let earliest: Timestamp = "0001-01-01T00:00:00Z".parse().ok()?;
    days.checked_mul(86_400)
        .and_then(|seconds| now.checked_sub(SignedDuration::from_secs(seconds)).ok())
        .filter(|cutoff| *cutoff >= earliest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_age_reaching_before_year_one_prunes_nothing() {
        let now: Timestamp = "2026-03-01T00:00:00Z".parse().unwrap_or(Timestamp::UNIX_EPOCH);
        assert_eq!(cutoff(now, 30), "2026-01-30T00:00:00Z".parse().ok());
        // PostgreSQL can't bind an instant before 4713 BC; no stored row predates year one.
        assert_eq!(cutoff(now, 3_000_000), None);
        assert_eq!(cutoff(now, i64::MAX), None);
    }
}
