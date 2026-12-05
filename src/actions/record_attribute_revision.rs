//! Records one revision in the audit trail.

use std::sync::Arc;

use laravel::model::create;

use crate::actor::{self, RevisionActor};
use crate::config::AttributesConfig;
use crate::data::RevisionData;
use crate::error::AttributesError;
use crate::models::AttributeRevision;
use crate::owner::Owner;

/// Records a revision when `ATTRIBUTES_HISTORY` is on, with its actor when
/// `ATTRIBUTES_HISTORY_ACTOR` is (PHP: `RecordAttributeRevisionAction`).
#[derive(Debug, Clone)]
pub(crate) struct RecordAttributeRevision {
    actor: Arc<RevisionActor>,
}

impl RecordAttributeRevision {
    pub(crate) const fn new(actor: Arc<RevisionActor>) -> Self {
        Self { actor }
    }

    /// Whether revisions are recorded.
    pub(crate) fn enabled() -> bool {
        AttributesConfig::current().history.0
    }

    pub(crate) async fn execute(
        &self,
        owner: &Owner,
        data: RevisionData,
    ) -> Result<Option<AttributeRevision>, AttributesError> {
        let config = AttributesConfig::current();
        if !config.history.0 {
            return Ok(None);
        }
        let actor = if config.history_actor.0 {
            self.actor.current()?
        } else {
            None
        };
        let revision = create!(AttributeRevision {
            owner_type: Some(owner.morph().to_owned()),
            owner_id: Some(owner.key()),
            name: data.name,
            r#type: data.kind,
            old_value: data.old_value,
            new_value: data.new_value,
            old_value_type: data.old_value_type.map(|kind| kind.as_str().to_owned()),
            new_value_type: data.new_value_type.map(|kind| kind.as_str().to_owned()),
            old_meta: data.old_meta,
            new_meta: data.new_meta,
            deleted_at: None,
            actor_type: actor.as_ref().map(|actor| actor.kind.clone()),
            actor_id: actor.as_ref().and_then(actor::key),
        })
        .await?;
        Ok(Some(revision))
    }
}
