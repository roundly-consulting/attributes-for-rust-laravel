//! # Attributes for Laravel Rust
//!
//! Typed custom fields on any model: attach a `rating`, a `sku` or a `launched` date to a product
//! without a migration per field. Values keep their type (string, integer, float, boolean, array,
//! datetime), definitions add validation rules, defaults, required names, encryption at rest and
//! unique values (per owner type, global, or within a scope such as a team), and every change can
//! land in a revision history with its actor. The Rust twin of `attributes-for-laravel`: same
//! tables, same stored format, same messages.
//!
//! The public API comes in three layers that run the same code:
//!
//! - [`attributes()`]: the facade stand-in, resolving the [`AttributesApi`] contract from the
//!   container (a test can swap in [`AttributesFake`]);
//! - [`AttributesManager`]: the contract's implementation, for dependency injection;
//! - [`actions`]: the use cases themselves.
//!
//! Owner models opt in with one line, [`HasAttributes`]:
//!
//! ```ignore
//! impl HasAttributes for Product {}
//! impl SoftDeletable for Product {}
//!
//! product.attach_attribute("rating", 5).await?;
//! let attrs = product.attrs().await?;
//! attrs.set_many([AttributeData::new("sku", "ABC-1"), AttributeData::new("price", 9.9)]).await?;
//! let rating = attrs.get("rating").await?.int();
//! ```

// 0.3's database futures nest the manager's `Send` check past rustc's default query depth.
#![recursion_limit = "256"]

pub mod actions;
mod actor;
mod casting;
/// The `attributes:list` and `attributes:prune` console commands.
pub mod commands;
mod config;
mod contract;
mod data;
mod definition;
mod error;
pub mod events;
mod fake;
mod handle;
mod helper;
mod keys;
mod manager;
mod models;
mod owner;
mod php;
mod provider;
mod query;
mod registry;
mod resources;
mod storage;
mod unique;
mod validation;
mod value;
mod writer;

#[cfg(test)]
mod contract_tests;

pub use actor::ActorResolver;
pub use config::{AttributesConfig, Flag};
pub use contract::AttributesApi;
pub use data::AttributeData;
pub use definition::{AttributeDefinition, ScopeResolver, UniqueScope};
pub use error::AttributesError;
pub use fake::{AttributesFake, RecordedWrite, Verb};
pub use handle::OwnerAttributes;
pub use helper::attributes;
pub use keys::{ActorKey, HostKey, actor_key_type, host_key_type};
pub use manager::AttributesManager;
pub use models::{Attribute, AttributeFactory, AttributeRevision, AttributeRevisionFactory, RevisionType};
pub use owner::{HasAttributes, Owner};
pub use provider::AttributesServiceProvider;
pub use resources::{AttributeRevisionResource, REVISION_ACTOR_ROLE};
pub use unique::ScopeValue;
pub use value::{AttributeType, AttributeValue};
pub use writer::AttributeWriter;

// Hosts pass host models (`ModelRef`), implement the contract (`async_trait`) and read the enums'
// labels (`Helpers`) without adding the toolkit or the enums crate themselves.
pub use enums_for_rust_laravel::Helpers;
pub use package_toolkit_for_rust_laravel::async_trait;
/// The host-model soft-delete hook every [`HasAttributes`] owner implements (`impl SoftDeletable for Product {}`).
pub use package_toolkit_for_rust_laravel::database::SoftDeletable;
pub use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};
