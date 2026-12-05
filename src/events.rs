//! The package's events, with the PHP twin's names and fields. Dispatched inside the write's
//! transaction, their listeners run after it commits (PHP's `ShouldDispatchAfterCommit`); a
//! rollback discards them.

use std::fmt;

use laravel::event::Event;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::data::AttributeData;
use crate::models::Attribute;

/// An attribute was written (attached, updated, or its meta changed).
#[derive(Debug, Clone, Event)]
pub struct AttributeAttached {
    /// The owner.
    pub owner: ModelRef,
    /// The stored row (ciphertext for an encrypted attribute).
    pub attribute: Attribute,
}

/// An attached attribute was detached.
#[derive(Debug, Clone, Event)]
pub struct AttributeDetached {
    /// The owner.
    pub owner: ModelRef,
    /// The attribute name.
    pub name: String,
}

/// An owner's attributes were synced to a set.
///
/// `Debug` lists the names only: the values may be secrets.
#[derive(Clone, Event)]
pub struct AttributesSynced {
    /// The owner.
    pub owner: ModelRef,
    /// The set it was synced to.
    pub attributes: Vec<AttributeData>,
}

impl fmt::Debug for AttributesSynced {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AttributesSynced")
            .field("owner", &self.owner)
            .field(
                "attributes",
                &self
                    .attributes
                    .iter()
                    .map(|data| data.name.as_str())
                    .collect::<Vec<_>>(),
            )
            .finish()
    }
}
