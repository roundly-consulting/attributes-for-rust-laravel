//! Writes several attributes after validating the owner's whole set.

use crate::actions::WriteAttributeSet;
use crate::data::AttributeData;
use crate::error::AttributesError;
use crate::models::Attribute;
use crate::owner::Owner;

/// Writes several attributes, validating the owner's whole set after the change, whatever
/// `ATTRIBUTES_VALIDATE_WHOLE_SET` says (PHP: `AttachValidatedAttributesAction`).
#[derive(Debug, Clone)]
pub struct AttachValidatedAttributes {
    write_set: WriteAttributeSet,
}

impl AttachValidatedAttributes {
    pub(crate) const fn new(write_set: WriteAttributeSet) -> Self {
        Self { write_set }
    }

    /// Writes `data` to `owner`.
    ///
    /// # Errors
    ///
    /// The first whole-set validation failure, an unknown name in strict mode, a duplicate
    /// unique value, an unsaved owner, or a database error.
    pub async fn execute(&self, owner: &Owner, data: Vec<AttributeData>) -> Result<Vec<Attribute>, AttributesError> {
        self.write_set.execute(owner, &data, None).await
    }
}
