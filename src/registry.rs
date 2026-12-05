//! The known definitions and the checks a write runs: strict mode, validation and uniqueness
//! (the PHP twin's `AttributeRegistry`).

use std::fmt;
use std::sync::RwLock;

use indexmap::IndexMap;
use laravel::db::Condition;

use crate::casting;
use crate::config::AttributesConfig;
use crate::definition::{AttributeDefinition, UniqueScope};
use crate::error::AttributesError;
use crate::models::Attribute;
use crate::owner::Owner;
use crate::unique::{scope_key, unique_hash};
use crate::validation;
use crate::value::AttributeValue;

/// The application's global definitions, a container singleton.
#[derive(Default)]
pub struct AttributeRegistry {
    definitions: RwLock<IndexMap<String, AttributeDefinition>>,
}

impl fmt::Debug for AttributeRegistry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AttributeRegistry")
            .field("definitions", &self.all().len())
            .finish()
    }
}

impl AttributeRegistry {
    /// A registry holding `definitions`.
    pub(crate) fn with(definitions: impl IntoIterator<Item = AttributeDefinition>) -> Self {
        let registry = Self::default();
        for definition in definitions {
            registry.define(definition);
        }
        registry
    }

    /// Registers (or replaces) a definition.
    pub(crate) fn define(&self, definition: AttributeDefinition) {
        if let Ok(mut definitions) = self.definitions.write() {
            definitions.insert(definition.name.clone(), definition);
        }
    }

    /// Whether a global definition of `name` exists.
    pub(crate) fn has(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    /// The global definition of `name`.
    pub(crate) fn get(&self, name: &str) -> Option<AttributeDefinition> {
        self.definitions.read().ok()?.get(name).cloned()
    }

    /// Every global definition, in registration order.
    pub(crate) fn all(&self) -> Vec<AttributeDefinition> {
        self.definitions
            .read()
            .map_or_else(|_| Vec::new(), |definitions| definitions.values().cloned().collect())
    }

    /// Removes the global definition of `name`.
    pub(crate) fn forget(&self, name: &str) {
        if let Ok(mut definitions) = self.definitions.write() {
            definitions.shift_remove(name);
        }
    }

    /// Removes every global definition.
    pub(crate) fn flush(&self) {
        if let Ok(mut definitions) = self.definitions.write() {
            definitions.clear();
        }
    }

    /// The definition of `name` for `owner`: the owner model's own, else the global one.
    pub(crate) fn resolve_for(&self, owner: Option<&Owner>, name: &str) -> Option<AttributeDefinition> {
        owner
            .and_then(|owner| {
                owner
                    .definitions()
                    .into_iter()
                    .find(|definition| definition.name == name)
            })
            .or_else(|| self.get(name))
    }

    /// Every definition that applies to `owner`: the global ones, overridden in place by the
    /// model's own, then the model's others.
    pub(crate) fn definitions_for(&self, owner: &Owner) -> Vec<AttributeDefinition> {
        let mut merged: IndexMap<String, AttributeDefinition> = self
            .all()
            .into_iter()
            .map(|definition| (definition.name.clone(), definition))
            .collect();
        for definition in owner.definitions() {
            merged.insert(definition.name.clone(), definition);
        }
        merged.into_values().collect()
    }

    /// The default value of `name` for `owner`.
    pub(crate) fn default_for(&self, name: &str, owner: Option<&Owner>) -> AttributeValue {
        self.resolve_for(owner, name)
            .map_or_else(AttributeValue::default, |definition| definition.default)
    }

    /// The names of the required global definitions.
    pub(crate) fn required_names(&self) -> Vec<String> {
        self.all()
            .into_iter()
            .filter(|definition| definition.required)
            .map(|definition| definition.name)
            .collect()
    }

    /// Whether strict mode is on.
    pub(crate) fn is_strict() -> bool {
        AttributesConfig::current().strict.0
    }

    /// Whether every value write validates the whole set.
    pub(crate) fn validates_whole_set() -> bool {
        AttributesConfig::current().validate_whole_set.0
    }

    /// Refuses `name` in strict mode when no definition knows it.
    pub(crate) fn assert_known(&self, name: &str, owner: Option<&Owner>) -> Result<(), AttributesError> {
        if Self::is_strict() && self.resolve_for(owner, name).is_none() {
            return Err(AttributesError::Unknown { name: name.to_owned() });
        }
        Ok(())
    }

    /// Validates one value against its definition for `owner` (none: nothing to check).
    pub(crate) async fn validate_for(
        &self,
        owner: Option<&Owner>,
        name: &str,
        value: &AttributeValue,
    ) -> Result<(), AttributesError> {
        match self.resolve_for(owner, name) {
            Some(definition) => validation::validate_one(&definition, value).await,
            None => Ok(()),
        }
    }

    /// Validates `values` as `owner`'s whole set against every definition that applies.
    pub(crate) async fn validate_set(
        &self,
        owner: &Owner,
        values: &IndexMap<String, AttributeValue>,
    ) -> Result<(), AttributesError> {
        validation::validate_set(&self.definitions_for(owner), values).await
    }

    /// The single-value checks before a write: known, valid, unique.
    pub(crate) async fn assert_writable(
        &self,
        owner: &Owner,
        name: &str,
        value: &AttributeValue,
    ) -> Result<(), AttributesError> {
        self.assert_known(name, Some(owner))?;
        self.validate_for(Some(owner), name, value).await?;
        self.assert_unique(owner, name, value).await
    }

    /// The whole-set checks before writing `values`: each known, the set after the change valid
    /// (`replace`: the set is `values` alone, as a sync leaves it), each unique.
    pub(crate) async fn assert_writable_set(
        &self,
        owner: &Owner,
        values: &IndexMap<String, AttributeValue>,
        replace: bool,
    ) -> Result<(), AttributesError> {
        for name in values.keys() {
            self.assert_known(name, Some(owner))?;
        }
        let set = if replace {
            values.clone()
        } else {
            let mut stored = stored_values(owner).await?;
            for (name, value) in values {
                stored.insert(name.clone(), value.clone());
            }
            stored
        };
        self.validate_set(owner, &set).await?;
        for (name, value) in values {
            self.assert_unique(owner, name, value).await?;
        }
        Ok(())
    }

    /// Refuses a unique definition's value another owner (in the definition's scope) holds.
    pub(crate) async fn assert_unique(
        &self,
        owner: &Owner,
        name: &str,
        value: &AttributeValue,
    ) -> Result<(), AttributesError> {
        let Some(definition) = self.resolve_for(Some(owner), name) else {
            return Ok(());
        };
        if !definition.unique.enforces() || value.is_null() {
            return Ok(());
        }
        let plain = casting::plain_for(name, value, Some(definition.kind))?.value;
        let scope = if definition.unique == UniqueScope::Scope {
            Some(owner_scope_key(&definition, owner)?)
        } else {
            None
        };
        let hash = unique_hash(&definition, owner.morph(), plain.as_deref(), scope.as_deref())?;
        let others = || {
            let mut condition = Attribute::kept() & Attribute::name.eq(name.to_owned());
            if definition.unique != UniqueScope::Global {
                condition &= Attribute::owner_type.eq(Some(owner.morph().to_owned()));
            }
            condition
                & (Attribute::owner_type.ne(Some(owner.morph().to_owned())) | Attribute::owner_id.ne(Some(owner.key())))
        };
        let taken = match &hash {
            Some(hash) => {
                Attribute::query()
                    .filter(others() & Attribute::unique_hash.eq(Some(hash.clone())))
                    .exists()
                    .await?
            }
            None => false,
        };
        if taken || holds_legacy_value(others(), &definition, owner, plain.as_deref(), scope.as_deref()).await? {
            return Err(AttributesError::Duplicate {
                name: name.to_owned(),
                scope: definition.unique,
            });
        }
        Ok(())
    }
}

/// The encoded scope key `owner` resolves for a `scope` definition.
pub(crate) fn owner_scope_key(definition: &AttributeDefinition, owner: &Owner) -> Result<String, AttributesError> {
    let resolved = match &definition.unique_scope {
        Some(resolver) => resolver.resolve(owner),
        None => match AttributesConfig::current().unique_scope_column() {
            Some(column) => owner.column(column),
            None => {
                return Err(AttributesError::NoScope {
                    name: definition.name.clone(),
                });
            }
        },
    };
    let blank = matches!(&resolved, Some(crate::ScopeValue::String(_)));
    resolved
        .as_ref()
        .and_then(scope_key)
        .ok_or(AttributesError::UnresolvedScope {
            name: definition.name.clone(),
            resolved: if blank { "string" } else { "null" },
        })
}

/// Whether another owner holds the value in a row written before the unique index (no hash).
/// Encrypted values can't be compared (the ciphertext is random).
async fn holds_legacy_value(
    others: Condition,
    definition: &AttributeDefinition,
    owner: &Owner,
    plain: Option<&str>,
    scope: Option<&str>,
) -> Result<bool, AttributesError> {
    let Some(plain) = plain else {
        return Ok(false);
    };
    if definition.encrypted {
        return Ok(false);
    }
    let legacy = others
        & Attribute::unique_hash.is_null()
        & Attribute::is_encrypted.eq(false)
        & Attribute::value.eq(Some(plain.to_owned()));
    let Some(scope) = scope else {
        return Ok(Attribute::query().filter(legacy).exists().await?);
    };
    let rows = Attribute::query()
        .filter(legacy)
        .order_by(Attribute::id.asc())
        .get()
        .await?;
    for row in rows {
        let Some(id) = row.owner_id else { continue };
        let Some(other) = owner.load(id).await? else { continue };
        if owner_scope_key(definition, &other).ok().as_deref() == Some(scope) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `owner`'s attached values (live rows), by name in row order.
pub(crate) async fn stored_values(owner: &Owner) -> Result<IndexMap<String, AttributeValue>, AttributesError> {
    let rows = Attribute::query()
        .filter(Attribute::kept() & Attribute::for_owner(&owner.reference()))
        .order_by(Attribute::id.asc())
        .get()
        .await?;
    let mut values = IndexMap::new();
    for row in rows {
        let value = row.read()?;
        values.insert(row.name, value);
    }
    Ok(values)
}
