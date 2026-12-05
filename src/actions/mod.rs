//! The use cases: one struct per action, each with one `execute`.

mod attach_attribute;
mod attach_attributes;
mod attach_validated_attributes;
mod detach_attributes;
mod detach_attributes_except;
mod prune_attributes;
mod record_attribute_revision;
mod sync_attribute_meta;
mod sync_attributes;
mod write_attribute;
mod write_attribute_set;

pub use attach_attribute::AttachAttribute;
pub use attach_attributes::AttachAttributes;
pub use attach_validated_attributes::AttachValidatedAttributes;
pub use detach_attributes::DetachAttributes;
pub use detach_attributes_except::DetachAttributesExcept;
pub use prune_attributes::PruneAttributes;
pub(crate) use prune_attributes::cutoff;
pub(crate) use record_attribute_revision::RecordAttributeRevision;
pub use sync_attribute_meta::SyncAttributeMeta;
pub use sync_attributes::SyncAttributes;
pub(crate) use write_attribute::WriteAttribute;
pub(crate) use write_attribute_set::WriteAttributeSet;
