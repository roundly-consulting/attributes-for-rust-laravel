//! Attribute definitions: the PHP twin's `AttributeDefinitionData`.

use std::fmt;
use std::sync::Arc;

use enums_for_rust_laravel::Helpers;
use laravel::validation::Rule;
use serde::{Deserialize, Serialize};

use crate::owner::Owner;
use crate::unique::ScopeValue;
use crate::value::{AttributeType, AttributeValue};

/// What a `unique` definition's value must be unique within.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize, Helpers)]
#[serde(rename_all = "lowercase")]
pub enum UniqueScope {
    /// Not unique (the default).
    #[default]
    None,
    /// Unique per owner type, across every owner of that type.
    Owner,
    /// Unique across every owner.
    Global,
    /// Unique per owner type within the scope (a team, a tenant) the owner resolves.
    Scope,
}

impl UniqueScope {
    /// The name the hash and the error message use (`none`, `owner`, `global`, `scope`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Owner => "owner",
            Self::Global => "global",
            Self::Scope => "scope",
        }
    }

    /// Whether the scope enforces anything.
    #[must_use]
    pub const fn enforces(self) -> bool {
        !matches!(self, Self::None)
    }
}

impl From<bool> for UniqueScope {
    /// `true` is [`UniqueScope::Owner`], `false` [`UniqueScope::None`], as in the PHP twin.
    fn from(unique: bool) -> Self {
        if unique { Self::Owner } else { Self::None }
    }
}

impl fmt::Display for UniqueScope {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

type Resolver = Arc<dyn Fn(&Owner) -> Option<ScopeValue> + Send + Sync>;

/// How a `scope`-unique definition finds the owner's scope.
#[derive(Clone)]
pub enum ScopeResolver {
    /// A column of the owner model (`team_id`): its integer, text, UUID or ULID value.
    Column(String),
    /// A function of the owner.
    Using(Resolver),
}

impl ScopeResolver {
    /// A resolver that reads the owner's scope with `resolve`.
    pub fn using(resolve: impl Fn(&Owner) -> Option<ScopeValue> + Send + Sync + 'static) -> Self {
        Self::Using(Arc::new(resolve))
    }

    pub(crate) fn resolve(&self, owner: &Owner) -> Option<ScopeValue> {
        match self {
            Self::Column(column) => owner.column(column),
            Self::Using(resolve) => resolve(owner),
        }
    }
}

impl fmt::Debug for ScopeResolver {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Column(column) => formatter.debug_tuple("Column").field(column).finish(),
            Self::Using(_) => formatter.write_str("Using(..)"),
        }
    }
}

impl From<&str> for ScopeResolver {
    fn from(column: &str) -> Self {
        Self::Column(column.to_owned())
    }
}

impl From<String> for ScopeResolver {
    fn from(column: String) -> Self {
        Self::Column(column)
    }
}

/// A known attribute: its type, validation rules, default, and whether it is required, unique or
/// encrypted.
///
/// ```
/// use attributes_for_rust_laravel::{AttributeDefinition, AttributeType, UniqueScope};
/// use laravel::validation::Rule;
///
/// let rating = AttributeDefinition::new("rating", AttributeType::Integer)
///     .rules([Rule::min_value(1), Rule::max_value(5)])
///     .default_value(3);
/// let sku = AttributeDefinition::new("sku", AttributeType::String).unique(UniqueScope::Global);
/// let token = AttributeDefinition::new("token", AttributeType::String).encrypted();
/// assert_eq!(rating.name, "rating");
/// assert!(sku.unique.enforces());
/// assert!(token.encrypted);
/// ```
#[derive(Clone, Debug)]
pub struct AttributeDefinition {
    /// The attribute name.
    pub name: String,
    /// The type values are validated against and stored in.
    pub kind: AttributeType,
    /// Validation rules on top of the type's own.
    pub rules: Vec<Rule>,
    /// What reads return while the attribute isn't attached.
    pub default: AttributeValue,
    /// Whether [`validate_attributes`](crate::OwnerAttributes::validate) requires it.
    pub required: bool,
    /// What the value is unique within.
    pub unique: UniqueScope,
    /// Whether the value is stored encrypted.
    pub encrypted: bool,
    /// For [`UniqueScope::Scope`]: how the owner's scope is found (else `ATTRIBUTES_UNIQUE_SCOPE`).
    pub unique_scope: Option<ScopeResolver>,
}

impl AttributeDefinition {
    /// A definition of `name` in `kind`, with no rules, default or constraints.
    pub fn new(name: impl Into<String>, kind: AttributeType) -> Self {
        Self {
            name: name.into(),
            kind,
            rules: Vec::new(),
            default: AttributeValue::Null,
            required: false,
            unique: UniqueScope::None,
            encrypted: false,
            unique_scope: None,
        }
    }

    /// Adds validation rules.
    #[must_use]
    pub fn rules(mut self, rules: impl IntoIterator<Item = Rule>) -> Self {
        self.rules.extend(rules);
        self
    }

    /// Sets what reads return while the attribute isn't attached.
    #[must_use]
    pub fn default_value(mut self, value: impl Into<AttributeValue>) -> Self {
        self.default = value.into();
        self
    }

    /// Marks it required.
    #[must_use]
    pub const fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// Makes the value unique within `scope` (`true` is [`UniqueScope::Owner`]).
    #[must_use]
    pub fn unique(mut self, scope: impl Into<UniqueScope>) -> Self {
        self.unique = scope.into();
        self
    }

    /// Makes the value unique within the scope `resolver` finds: an owner column name or
    /// [`ScopeResolver::using`].
    #[must_use]
    pub fn unique_within(mut self, resolver: impl Into<ScopeResolver>) -> Self {
        self.unique = UniqueScope::Scope;
        self.unique_scope = Some(resolver.into());
        self
    }

    /// Stores the value encrypted.
    #[must_use]
    pub const fn encrypted(mut self) -> Self {
        self.encrypted = true;
        self
    }
}
