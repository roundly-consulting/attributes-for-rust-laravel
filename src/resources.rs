//! The JSON shape of a revision (PHP: `AttributeRevisionResource`). Nothing in it carries a type
//! path: the actor renders through the `attributes.revision_actor` reference role.

use laravel::time::Timestamp;
use laravel::time::tz::TimeZone;
use package_toolkit_for_rust_laravel::reference;
use serde::Serialize;
use serde_json::Value;

use crate::models::{AttributeRevision, RevisionType};

/// The reference role the actor renders under: `{id, type}` by default, where `type` is the
/// actor's morph name; register a `RenderReference` to add a name or an avatar.
pub const REVISION_ACTOR_ROLE: &str = "attributes.revision_actor";

/// One revision, as the API renders it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AttributeRevisionResource {
    /// The key.
    pub id: i64,
    /// The attribute name.
    pub name: String,
    /// What changed.
    #[serde(rename = "type")]
    pub kind: RevisionType,
    /// The raw value before (ciphertext for an encrypted attribute).
    pub old_value: Option<String>,
    /// The raw value after (ciphertext for an encrypted attribute).
    pub new_value: Option<String>,
    /// The type before.
    pub old_value_type: Option<String>,
    /// The type after.
    pub new_value_type: Option<String>,
    /// The meta before.
    pub old_meta: Option<Value>,
    /// The meta after.
    pub new_meta: Option<Value>,
    /// Who made it, rendered by the `attributes.revision_actor` role; `None` when not recorded.
    pub actor: Option<Value>,
    /// When it was recorded (`2026-10-01T12:00:00.000000Z`).
    pub created_at: Option<String>,
}

impl AttributeRevisionResource {
    /// Renders `revision`.
    ///
    /// # Errors
    ///
    /// When the application's reference renderer fails.
    pub async fn make(revision: &AttributeRevision) -> laravel::Result<Self> {
        let actor = match revision.actor() {
            Some(actor) => Some(reference::render_one(REVISION_ACTOR_ROLE, &actor).await?),
            None => None,
        };
        Ok(Self {
            id: revision.id,
            name: revision.name.clone(),
            kind: revision.r#type,
            old_value: revision.old_value.clone(),
            new_value: revision.new_value.clone(),
            old_value_type: revision.old_value_type.clone(),
            new_value_type: revision.new_value_type.clone(),
            old_meta: revision.old_meta.clone(),
            new_meta: revision.new_meta.clone(),
            actor,
            created_at: revision.created_at.map(to_json),
        })
    }

    /// Renders each of `revisions`, in order.
    ///
    /// # Errors
    ///
    /// When the application's reference renderer fails.
    pub async fn collection(revisions: &[AttributeRevision]) -> laravel::Result<Vec<Self>> {
        let mut rendered = Vec::with_capacity(revisions.len());
        for revision in revisions {
            rendered.push(Self::make(revision).await?);
        }
        Ok(rendered)
    }
}

/// Carbon's `toJSON()`: UTC with microseconds.
pub(crate) fn to_json(at: Timestamp) -> String {
    at.to_zoned_datetime(TimeZone::UTC)
        .strftime("%Y-%m-%dT%H:%M:%S.%6fZ")
        .to_string()
}
