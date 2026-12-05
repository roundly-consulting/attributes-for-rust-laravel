//! The package's models.

mod attribute;
mod attribute_revision;

pub use attribute::{Attribute, AttributeFactory};
pub use attribute_revision::{AttributeRevision, AttributeRevisionFactory, RevisionType};
