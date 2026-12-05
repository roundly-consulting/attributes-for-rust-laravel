//! Staged writes, saved together (PHP: `AttributeWriter`).

use indexmap::IndexMap;
use serde_json::Value;

use crate::data::AttributeData;
use crate::error::AttributesError;
use crate::handle::OwnerAttributes;
use crate::models::Attribute;
use crate::owner::Owner;
use crate::value::AttributeValue;

/// Values (and meta) staged for one owner, written by [`save`](Self::save) or
/// [`sync`](Self::sync) in one go.
///
/// ```ignore
/// product.stage_attributes().set("rating", 5).set("sku", "ABC-1").save().await?;
/// ```
///
/// `Debug` lists the staged names only: the values may be secrets.
#[derive(Clone)]
#[must_use]
pub struct AttributeWriter {
    target: Target,
    values: IndexMap<String, AttributeValue>,
    meta: IndexMap<String, Value>,
}

impl std::fmt::Debug for AttributeWriter {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AttributeWriter")
            .field("target", &self.target)
            .field("staged", &self.values.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
enum Target {
    Owner(Owner),
    Handle(Box<OwnerAttributes>),
}

impl AttributeWriter {
    pub(crate) fn new(owner: Owner) -> Self {
        Self {
            target: Target::Owner(owner),
            values: IndexMap::new(),
            meta: IndexMap::new(),
        }
    }

    pub(crate) fn for_handle(handle: OwnerAttributes) -> Self {
        Self {
            target: Target::Handle(Box::new(handle)),
            values: IndexMap::new(),
            meta: IndexMap::new(),
        }
    }

    /// Stages `name` = `value`.
    pub fn set(mut self, name: &str, value: impl Into<AttributeValue>) -> Self {
        self.values.insert(name.to_owned(), value.into());
        self
    }

    /// Stages `name`'s meta (written with its value).
    pub fn meta(mut self, name: &str, meta: Value) -> Self {
        self.meta.insert(name.to_owned(), meta);
        self
    }

    /// Unstages `names`.
    pub fn forget<N: AsRef<str>>(mut self, names: impl IntoIterator<Item = N>) -> Self {
        for name in names {
            self.values.shift_remove(name.as_ref());
            self.meta.shift_remove(name.as_ref());
        }
        self
    }

    /// Keeps only `names` staged.
    pub fn only<N: AsRef<str>>(mut self, names: impl IntoIterator<Item = N>) -> Self {
        let names: Vec<String> = names.into_iter().map(|name| name.as_ref().to_owned()).collect();
        self.values.retain(|name, _| names.contains(name));
        self.meta.retain(|name, _| names.contains(name));
        self
    }

    /// Unstages `names` ([`forget`](Self::forget)).
    pub fn except<N: AsRef<str>>(self, names: impl IntoIterator<Item = N>) -> Self {
        self.forget(names)
    }

    /// The staged values.
    #[must_use]
    pub const fn staged(&self) -> &IndexMap<String, AttributeValue> {
        &self.values
    }

    fn data(&self) -> Vec<AttributeData> {
        self.values
            .iter()
            .map(|(name, value)| AttributeData {
                name: name.clone(),
                value: value.clone(),
                meta: self.meta.get(name).cloned(),
            })
            .collect()
    }

    async fn handle(&self) -> Result<OwnerAttributes, AttributesError> {
        match &self.target {
            Target::Owner(owner) => OwnerAttributes::resolve(owner.clone()).await,
            Target::Handle(handle) => Ok((**handle).clone()),
        }
    }

    /// Writes the staged values (nothing when none are staged).
    ///
    /// # Errors
    ///
    /// As [`OwnerAttributes::set_many`].
    pub async fn save(self) -> Result<Vec<Attribute>, AttributesError> {
        if self.values.is_empty() {
            return Ok(Vec::new());
        }
        self.handle().await?.set_many(self.data()).await
    }

    /// Makes the owner's attributes exactly the staged values (purged with `force`).
    ///
    /// # Errors
    ///
    /// As [`OwnerAttributes::sync`].
    pub async fn sync(self, force: bool) -> Result<Vec<Attribute>, AttributesError> {
        self.handle().await?.sync(self.data(), force).await
    }
}
