//! The owner-side query scopes (PHP: the `HasAttributes` scopes and `TypedValueQuery`): typed
//! comparisons against the attributes table, correlated with the owner's table.
//!
//! A needle is stored the way a value would be: in the name's defined type when the owner model
//! (or the global registry) defines one, else in the value's own type. It compares together with
//! that type: integer and float form one numeric family, every other type matches only itself.
//! Numbers compare and sort as numbers through a guarded `CAST`; everything else compares as its
//! storage text, which for datetimes is UTC ISO-8601 and so chronological.

use laravel::db::{self, Builder, Condition, Driver, Order, Raw, col};

use crate::casting::{self, Stored};
use crate::error::AttributesError;
use crate::owner::HasAttributes;
use crate::value::{AttributeType, AttributeValue};

const TABLE: &str = "attributes";

/// The owner's live attribute rows named `name`.
fn rows_of<M: HasAttributes>(name: &str) -> Builder {
    db::table(TABLE).filter(
        col("attributes.owner_id").eq(col(format!("{}.{}", M::META.table, M::META.key.name())))
            & col("attributes.owner_type").eq(M::META.morph)
            & col("attributes.name").eq(name.to_owned())
            & col("attributes.deleted_at").is_null(),
    )
}

/// The defined type of `name` for `M`: the model's own definition, else the global one.
async fn defined_type<M: HasAttributes>(name: &str) -> Result<Option<AttributeType>, AttributesError> {
    if let Some(definition) = M::attribute_definitions()
        .into_iter()
        .find(|definition| definition.name == name)
    {
        return Ok(Some(definition.kind));
    }
    Ok(crate::helper::api()
        .await?
        .definition(name)
        .map(|definition| definition.kind))
}

/// The storage form of a needle. A needle the defined type can't take is compared as what it is,
/// and so matches no row of that type.
fn needle(kind: Option<AttributeType>, value: &AttributeValue) -> Result<Stored, AttributesError> {
    if let Some(kind) = kind
        && let Ok(stored) = casting::plain(value, Some(kind))
    {
        return Ok(stored);
    }
    casting::plain(value, None)
}

fn equals(needle: &Stored) -> Condition {
    match &needle.value {
        None => col("attributes.value").is_null(),
        Some(value) => {
            col("attributes.value_type").is_in(needle.kind.family()) & col("attributes.value").eq(value.clone())
        }
    }
}

fn driver() -> Result<Driver, AttributesError> {
    Ok(db::default_connection()?.driver())
}

/// The stored value as a number for a plain integer or float row, `NULL` for every other row; the
/// `CASE` guards the `CAST`, so no engine is asked to turn text or a ciphertext into a number.
fn numeric(driver: Driver) -> Raw {
    match driver {
        Driver::Postgres => db::raw!(
            "case when attributes.value_type in ('integer', 'float') and attributes.is_encrypted = false \
             then cast(attributes.value as double precision) end"
        ),
        Driver::MySql | Driver::MariaDb => db::raw!(
            "case when attributes.value_type in ('integer', 'float') and attributes.is_encrypted = 0 \
             then cast(attributes.value as decimal(65, 30)) end"
        ),
        Driver::Sqlite => db::raw!(
            "case when attributes.value_type in ('integer', 'float') and attributes.is_encrypted = 0 \
             then cast(attributes.value as real) end"
        ),
    }
}

/// Numeric values within the bounds (bound as their storage text and cast on the engine too:
/// SQLite would otherwise compare a number with text).
fn numeric_between(driver: Driver, low: &str, high: &str) -> Raw {
    match driver {
        Driver::Postgres => db::raw!(
            "case when attributes.value_type in ('integer', 'float') and attributes.is_encrypted = false \
             then cast(attributes.value as double precision) end \
             between cast({low} as double precision) and cast({high} as double precision)"
        ),
        Driver::MySql | Driver::MariaDb => db::raw!(
            "case when attributes.value_type in ('integer', 'float') and attributes.is_encrypted = 0 \
             then cast(attributes.value as decimal(65, 30)) end \
             between cast({low} as decimal(65, 30)) and cast({high} as decimal(65, 30))"
        ),
        Driver::Sqlite => db::raw!(
            "case when attributes.value_type in ('integer', 'float') and attributes.is_encrypted = 0 \
             then cast(attributes.value as real) end between cast({low} as real) and cast({high} as real)"
        ),
    }
}

/// See [`HasAttributes::where_attribute`].
pub(crate) async fn where_attribute<M: HasAttributes>(
    name: String,
    value: AttributeValue,
) -> Result<Condition, AttributesError> {
    let needle = needle(defined_type::<M>(&name).await?, &value)?;
    Ok(db::exists(rows_of::<M>(&name).filter(equals(&needle))))
}

/// See [`HasAttributes::where_attribute_in`].
pub(crate) async fn where_attribute_in<M: HasAttributes>(
    name: String,
    values: Vec<AttributeValue>,
) -> Result<Condition, AttributesError> {
    let kind = defined_type::<M>(&name).await?;
    let mut any: Option<Condition> = None;
    for value in &values {
        let condition = equals(&needle(kind, value)?);
        any = Some(match any {
            Some(any) => any | condition,
            None => condition,
        });
    }
    // An empty list matches nothing.
    let any = any.unwrap_or_else(|| col("attributes.value").is_in(Vec::<String>::new()));
    Ok(db::exists(rows_of::<M>(&name).filter(any)))
}

/// See [`HasAttributes::where_attribute_between`].
pub(crate) async fn where_attribute_between<M: HasAttributes>(
    name: String,
    min: AttributeValue,
    max: AttributeValue,
) -> Result<Condition, AttributesError> {
    let kind = defined_type::<M>(&name).await?;
    let low = needle(kind, &min)?;
    let high = needle(kind, &max)?;
    let rows = rows_of::<M>(&name);
    let condition = match (low.value, high.value) {
        (Some(low_value), Some(high_value)) if low.kind.is_numeric() && high.kind.is_numeric() => {
            Condition::from(numeric_between(driver()?, &low_value, &high_value))
        }
        (low_value, high_value) => {
            // Text comparison, by type as `where_attribute`: a bound matches only values of its
            // own type family, and never an encrypted ciphertext.
            let mut types = low.kind.family();
            for kind in high.kind.family() {
                if !types.contains(&kind) {
                    types.push(kind);
                }
            }
            col("attributes.value_type").is_in(types)
                & col("attributes.is_encrypted").eq(false)
                & col("attributes.value").between(low_value, high_value)
        }
    };
    Ok(db::exists(rows.filter(condition)))
}

/// See [`HasAttributes::where_attribute_null`].
pub(crate) fn where_attribute_null<M: HasAttributes>(name: &str) -> Condition {
    db::exists(rows_of::<M>(name).filter(col("attributes.value").is_null()))
}

/// See [`HasAttributes::where_attribute_not_null`].
pub(crate) fn where_attribute_not_null<M: HasAttributes>(name: &str) -> Condition {
    db::exists(rows_of::<M>(name).filter(col("attributes.value").is_not_null()))
}

/// See [`HasAttributes::where_has_attribute`].
pub(crate) fn where_has_attribute<M: HasAttributes>(name: &str) -> Condition {
    db::exists(rows_of::<M>(name))
}

/// See [`HasAttributes::order_by_attribute`].
pub(crate) fn order_by_attribute<M: HasAttributes>(
    query: Builder<M>,
    name: &str,
    direction: &str,
) -> Result<Builder<M>, AttributesError> {
    let descending = direction.eq_ignore_ascii_case("desc");
    let numeric = rows_of::<M>(name).select([numeric(driver()?)]).limit(1);
    let text = rows_of::<M>(name).select([col("attributes.value")]).limit(1);
    let order = |builder: Builder| -> Order { if descending { builder.desc() } else { builder.asc() } };
    Ok(query.order_by(order(numeric)).order_by(order(text)))
}
