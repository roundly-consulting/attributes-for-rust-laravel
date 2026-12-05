//! Attribute values, their types and the stored format: the PHP twin's `AttributeType` enum
//! (`toStorage`/`fromStorage`) and `StoredAttributeValue` reader, pinned by `casts.json`.

use std::fmt;

use enums_for_rust_laravel::Helpers;
use laravel::time::tz::TimeZone;
use laravel::time::{Timestamp, ZonedDateTime, civil};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::php;

/// The type an attribute's value is validated against and stored in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize, Helpers)]
#[serde(rename_all = "lowercase")]
pub enum AttributeType {
    /// Text (the default).
    #[default]
    String,
    /// A whole number.
    Integer,
    /// A floating-point number.
    Float,
    /// `true` or `false`.
    Boolean,
    /// A JSON array or object.
    Array,
    /// An instant, stored in UTC.
    #[serde(rename = "datetime")]
    DateTime,
}

impl AttributeType {
    /// Every type, in declaration order.
    pub const ALL: [Self; 6] = [
        Self::String,
        Self::Integer,
        Self::Float,
        Self::Boolean,
        Self::Array,
        Self::DateTime,
    ];

    /// The stored name (`string`, `integer`, `float`, `boolean`, `array`, `datetime`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Integer => "integer",
            Self::Float => "float",
            Self::Boolean => "boolean",
            Self::Array => "array",
            Self::DateTime => "datetime",
        }
    }

    /// The type stored as `name`, if any.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == name)
    }

    /// The type a stored `value_type` column reads as: an unknown or missing one is `string`.
    #[must_use]
    pub fn from_column(name: Option<&str>) -> Self {
        name.and_then(Self::from_name).unwrap_or_default()
    }

    /// The type a value has when no definition names one (PHP's `AttributeType::forValue`).
    #[must_use]
    pub const fn for_value(value: &AttributeValue) -> Self {
        match value {
            AttributeValue::Bool(_) => Self::Boolean,
            AttributeValue::Int(_) => Self::Integer,
            AttributeValue::Float(_) => Self::Float,
            AttributeValue::Array(_) => Self::Array,
            AttributeValue::DateTime(_) => Self::DateTime,
            AttributeValue::Null | AttributeValue::String(_) => Self::String,
        }
    }

    /// Whether values of this type compare as numbers (integer and float).
    #[must_use]
    pub const fn is_numeric(self) -> bool {
        matches!(self, Self::Integer | Self::Float)
    }

    /// The type family a query matches: integer and float are one family.
    pub(crate) fn family(self) -> Vec<&'static str> {
        if self.is_numeric() {
            vec![Self::Integer.as_str(), Self::Float.as_str()]
        } else {
            vec![self.as_str()]
        }
    }

    /// The stored text of a non-null `value` in this type, or why it can't be stored.
    pub(crate) fn to_storage(self, value: &AttributeValue) -> Result<String, &'static str> {
        match self {
            Self::Boolean => Ok(if value.truthy() { "1" } else { "0" }.to_owned()),
            Self::Integer => integer(value).map(|int| int.to_string()),
            Self::Float => float(value).map(shortest_float),
            Self::Array => match value {
                AttributeValue::Array(array) => Ok(php::json_encode(&php::php_array(array.clone()))),
                _ => Err("expected an array value"),
            },
            Self::DateTime => match value {
                AttributeValue::DateTime(date) => Ok(iso8601(&date.timestamp().to_zoned_datetime(TimeZone::UTC))),
                AttributeValue::String(text) if !text.trim().is_empty() => parse_datetime(text)
                    .map(|instant| iso8601(&instant.to_zoned_datetime(TimeZone::UTC)))
                    .ok_or("expected a date value"),
                _ => Err("expected a date value"),
            },
            Self::String => match value {
                AttributeValue::Array(_) => Err("cannot store an array as a string"),
                other => Ok(other.php_string()),
            },
        }
    }

    /// The value a stored text reads as.
    pub(crate) fn read_storage(self, stored: &str) -> AttributeValue {
        match self {
            Self::Boolean => AttributeValue::Bool(stored == "1"),
            Self::Integer => AttributeValue::Int(php::int_cast(stored)),
            Self::Float => AttributeValue::Float(php::float_cast(stored)),
            Self::Array => AttributeValue::Array(match serde_json::from_str::<Value>(stored) {
                Ok(decoded @ (Value::Array(_) | Value::Object(_))) => php::php_array(decoded),
                _ => Value::Array(Vec::new()),
            }),
            // Stored in UTC; an unreadable value is handed back as the text it is.
            Self::DateTime => parse_datetime(stored).map_or_else(
                || AttributeValue::String(stored.to_owned()),
                |instant| AttributeValue::DateTime(instant.to_zoned_datetime(TimeZone::UTC)),
            ),
            Self::String => AttributeValue::String(stored.to_owned()),
        }
    }
}

impl fmt::Display for AttributeType {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// `requireScalarInt`: what Laravel's `integer` rule accepts.
fn integer(value: &AttributeValue) -> Result<i64, &'static str> {
    const LIMIT: f64 = 9_223_372_036_854_775_808.0;
    match value {
        AttributeValue::Int(int) => Ok(*int),
        AttributeValue::Bool(flag) => Ok(i64::from(*flag)),
        // In range and whole, so the cast is exact.
        #[allow(clippy::cast_possible_truncation)]
        AttributeValue::Float(float)
            if float.is_finite() && float.fract() == 0.0 && (-LIMIT..LIMIT).contains(float) =>
        {
            Ok(*float as i64)
        }
        AttributeValue::String(text) => php::filter_int(text).ok_or("expected an integer value"),
        _ => Err("expected an integer value"),
    }
}

/// A finite number from an int, a float or a numeric string.
fn float(value: &AttributeValue) -> Result<f64, &'static str> {
    #[allow(clippy::cast_precision_loss)]
    let float = match value {
        AttributeValue::Int(int) => Some(*int as f64),
        AttributeValue::Float(float) => Some(*float),
        AttributeValue::String(text) if php::is_numeric(text) => Some(php::float_cast(text)),
        _ => None,
    };
    float
        .filter(|float| float.is_finite())
        .ok_or("expected a finite numeric value")
}

/// The shortest of `%.15H` and `%.16H` that reads back the same, else `%.17H`.
fn shortest_float(value: f64) -> String {
    for precision in [15, 16] {
        let candidate = php::sprintf_h(value, precision);
        if candidate
            .parse::<f64>()
            .is_ok_and(|parsed| parsed.to_bits() == value.to_bits() || (parsed - value).abs() == 0.0)
        {
            return candidate;
        }
    }
    php::sprintf_h(value, 17)
}

/// Carbon's `toIso8601String()`: `2026-03-04T05:06:07+00:00`.
pub(crate) fn iso8601(date: &ZonedDateTime) -> String {
    date.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

/// A date string as the PHP twin reads one: a numeric string that isn't plain digits is a Unix
/// timestamp (Carbon's rule, exponent forms included: see [`exponent_timestamp`]); otherwise an
/// ISO 8601 / RFC 3339 instant, or a `Y-m-d` date with an optional `H:i:s` time (UTC, Laravel
/// Rust's only time zone). `strtotime`'s relative forms (`next monday`) aren't read.
pub(crate) fn parse_datetime(text: &str) -> Option<Timestamp> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let plain_digits = trimmed.len() <= 14 && trimmed.bytes().all(|byte| byte.is_ascii_digit()) && trimmed == text;
    if php::is_numeric(text) && !plain_digits {
        if trimmed.contains(['e', 'E']) {
            return exponent_timestamp(trimmed);
        }
        let seconds = php::float_cast(text);
        // Whole microseconds, as Carbon keeps them.
        #[allow(clippy::cast_possible_truncation)]
        let micros = (seconds * 1_000_000.0).round() as i64;
        return Timestamp::from_microsecond(micros).ok();
    }
    if plain_digits {
        return compact_date(trimmed);
    }
    if let Ok(instant) = trimmed.parse::<Timestamp>() {
        return Some(instant);
    }
    if let Ok(datetime) = trimmed.parse::<civil::DateTime>() {
        return datetime
            .to_zoned_datetime(TimeZone::UTC)
            .ok()
            .map(|zoned| zoned.timestamp());
    }
    trimmed
        .parse::<civil::Date>()
        .ok()
        .and_then(|date| date.to_zoned_datetime(TimeZone::UTC).ok())
        .map(|zoned| zoned.timestamp())
}

/// Compact digits as `strtotime` reads them: `Ymd` (`20260304`) or `YmdHis` (`20260304050607`),
/// in UTC. Other digit runs (`2026`, a 10-digit timestamp without `@`) are no date here.
fn compact_date(digits: &str) -> Option<Timestamp> {
    let datetime = match digits.len() {
        8 => civil::Date::strptime("%Y%m%d", digits)
            .ok()?
            .to_datetime(civil::Time::midnight()),
        14 => civil::DateTime::strptime("%Y%m%d%H%M%S", digits).ok()?,
        _ => return None,
    };
    datetime
        .to_zoned_datetime(TimeZone::UTC)
        .ok()
        .map(|zoned| zoned.timestamp())
}

/// Laravel's `date` rule on text: `strtotime` reads it and `date_parse` finds a whole calendar
/// date. A numeric string passes only as compact `Ymd` / `YmdHis` digits: a timestamp or an
/// exponent number (`-5.5`, `1e3`) fails the rule although Carbon would store it.
pub(crate) fn passes_date_rule(text: &str) -> bool {
    if php::is_numeric(text) {
        return compact_date(text.trim()).is_some();
    }
    parse_datetime(text).is_some()
}

/// `Carbon::parse` of a numeric string with an exponent (`1e3`): Carbon reads a numeric string as
/// `@<string>`, and PHP's parser takes `@<mantissa>` as the timestamp and the exponent's digits as
/// seconds added in the mantissa's direction, the exponent's own sign ignored. So `1e3` and
/// `1e-3` are `00:00:04`, `-1e3` is `23:59:56` the day before. An exponent past `u32` is refused.
fn exponent_timestamp(number: &str) -> Option<Timestamp> {
    let (mantissa, exponent) = number.split_once(['e', 'E'])?;
    let seconds: f64 = mantissa.parse().ok()?;
    let added: f64 = exponent.trim_start_matches(['+', '-']).parse::<u32>().ok()?.into();
    let total = if mantissa.starts_with('-') {
        seconds - added
    } else {
        seconds + added
    };
    let micros = (total * 1_000_000.0).round();
    if !micros.is_finite() || micros.abs() > 9.0e18 {
        return None;
    }
    // Finite and in range, so the cast is exact to the microsecond.
    #[allow(clippy::cast_possible_truncation)]
    let micros = micros as i64;
    Timestamp::from_microsecond(micros).ok()
}

/// An attribute's value: what a write takes and a read returns.
///
/// Build one with `From` (`5`, `2.5`, `true`, `"text"`, a `serde_json::Value`, a date) or
/// [`AttributeValue::array`]. A read returns the value in its stored type; the typed accessors
/// ([`int`](Self::int), [`bool`](Self::bool), [`date`](Self::date), …) coerce it the PHP twin's
/// way.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum AttributeValue {
    /// No value.
    #[default]
    Null,
    /// A boolean.
    Bool(bool),
    /// An integer.
    Int(i64),
    /// A float.
    Float(f64),
    /// Text.
    String(String),
    /// A JSON array or object (PHP's array).
    Array(Value),
    /// An instant with its offset.
    DateTime(ZonedDateTime),
}

impl AttributeValue {
    /// An array value from any JSON (a non-array JSON value is wrapped in a one-item list).
    #[must_use]
    pub fn array(value: impl Into<Value>) -> Self {
        match value.into() {
            array @ (Value::Array(_) | Value::Object(_)) => Self::Array(array),
            other => Self::Array(Value::Array(vec![other])),
        }
    }

    /// Whether there is no value.
    #[must_use]
    pub const fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    /// The value as an integer (PHP's `(int)` cast), `None` when null.
    #[must_use]
    pub fn int(&self) -> Option<i64> {
        match self {
            Self::Null => None,
            Self::Bool(flag) => Some(i64::from(*flag)),
            Self::Int(int) => Some(*int),
            // PHP's cast truncates toward zero and saturates.
            #[allow(clippy::cast_possible_truncation)]
            Self::Float(float) => Some(if float.is_nan() { 0 } else { float.trunc() as i64 }),
            Self::String(text) => Some(php::int_cast(text)),
            Self::Array(_) | Self::DateTime(_) => Some(0),
        }
    }

    /// The value as a float (PHP's `(float)` cast), `None` when null.
    #[must_use]
    pub fn float(&self) -> Option<f64> {
        #[allow(clippy::cast_precision_loss)]
        match self {
            Self::Null => None,
            Self::Bool(flag) => Some(if *flag { 1.0 } else { 0.0 }),
            Self::Int(int) => Some(*int as f64),
            Self::Float(float) => Some(*float),
            Self::String(text) => Some(php::float_cast(text)),
            Self::Array(_) | Self::DateTime(_) => Some(0.0),
        }
    }

    /// The value as a boolean, `None` when null: text reads `true`/`false`, `1`/`0`, `on`/`off`,
    /// `yes`/`no` as it says, any other non-empty text is `true`.
    #[must_use]
    pub fn bool(&self) -> Option<bool> {
        match self {
            Self::Null => None,
            other => Some(other.truthy()),
        }
    }

    /// The value as text, `None` when null: a date in ISO 8601, an array as JSON.
    #[must_use]
    pub fn string(&self) -> Option<String> {
        match self {
            Self::Null => None,
            Self::Bool(flag) => Some(if *flag { "1" } else { "" }.to_owned()),
            Self::Array(array) => Some(php::json_encode_plain(array)),
            other => Some(other.php_string()),
        }
    }

    /// The value as a list, `None` when null: an array as it is, anything else wrapped.
    #[must_use]
    pub fn to_array(&self) -> Option<Value> {
        match self {
            Self::Null => None,
            Self::Array(array) => Some(array.clone()),
            other => Some(Value::Array(vec![other.to_json()])),
        }
    }

    /// The value as a date, `None` when null or not a date.
    #[must_use]
    pub fn date(&self) -> Option<ZonedDateTime> {
        match self {
            Self::DateTime(date) => Some(date.clone()),
            Self::String(text) => parse_datetime(text).map(|instant| instant.to_zoned_datetime(TimeZone::UTC)),
            Self::Int(_) | Self::Float(_) => self
                .string()
                .and_then(|text| parse_datetime(&text))
                .map(|instant| instant.to_zoned_datetime(TimeZone::UTC)),
            Self::Null | Self::Bool(_) | Self::Array(_) => None,
        }
    }

    /// The value as JSON: a date as its ISO 8601 text, a non-finite float as `null`.
    #[must_use]
    pub fn to_json(&self) -> Value {
        match self {
            Self::Null => Value::Null,
            Self::Bool(flag) => Value::Bool(*flag),
            Self::Int(int) => Value::from(*int),
            Self::Float(float) => serde_json::Number::from_f64(*float).map_or(Value::Null, Value::Number),
            Self::String(text) => Value::String(text.clone()),
            Self::Array(array) => array.clone(),
            Self::DateTime(date) => Value::String(iso8601(date)),
        }
    }

    /// PHP truthiness, with text read by `FILTER_VALIDATE_BOOLEAN` first.
    fn truthy(&self) -> bool {
        match self {
            Self::Null => false,
            Self::Bool(flag) => *flag,
            Self::Int(int) => *int != 0,
            Self::Float(float) => *float != 0.0,
            Self::String(text) => php::filter_bool(text).unwrap_or(!text.is_empty()),
            Self::Array(array) => match array {
                Value::Array(items) => !items.is_empty(),
                Value::Object(map) => !map.is_empty(),
                _ => true,
            },
            Self::DateTime(_) => true,
        }
    }

    /// `(string) $value` for a scalar, a bool as `1`/`0`, a date in its own offset.
    pub(crate) fn php_string(&self) -> String {
        match self {
            Self::Null => String::new(),
            Self::Bool(flag) => if *flag { "1" } else { "0" }.to_owned(),
            Self::Int(int) => int.to_string(),
            Self::Float(float) => php::float_to_string(*float),
            Self::String(text) => text.clone(),
            Self::Array(array) => php::json_encode_plain(array),
            Self::DateTime(date) => iso8601(date),
        }
    }
}

impl fmt::Display for AttributeValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.string().unwrap_or_default())
    }
}

impl From<Value> for AttributeValue {
    fn from(value: Value) -> Self {
        match value {
            Value::Null => Self::Null,
            Value::Bool(flag) => Self::Bool(flag),
            Value::Number(number) => number.as_i64().map_or_else(
                || Self::Float(number.as_f64().unwrap_or_default()),
                |int| {
                    if number.is_f64() {
                        Self::Float(number.as_f64().unwrap_or_default())
                    } else {
                        Self::Int(int)
                    }
                },
            ),
            Value::String(text) => Self::String(text),
            array @ (Value::Array(_) | Value::Object(_)) => Self::Array(array),
        }
    }
}

impl From<&Value> for AttributeValue {
    fn from(value: &Value) -> Self {
        Self::from(value.clone())
    }
}

impl From<bool> for AttributeValue {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

macro_rules! from_int {
    ($($type:ty),*) => {$(
        impl From<$type> for AttributeValue {
            fn from(value: $type) -> Self {
                Self::Int(i64::from(value))
            }
        }
    )*};
}

from_int!(i8, i16, i32, i64, u8, u16, u32);

impl From<f64> for AttributeValue {
    fn from(value: f64) -> Self {
        Self::Float(value)
    }
}

impl From<f32> for AttributeValue {
    fn from(value: f32) -> Self {
        Self::Float(f64::from(value))
    }
}

impl From<&str> for AttributeValue {
    fn from(value: &str) -> Self {
        Self::String(value.to_owned())
    }
}

impl From<String> for AttributeValue {
    fn from(value: String) -> Self {
        Self::String(value)
    }
}

impl From<&String> for AttributeValue {
    fn from(value: &String) -> Self {
        Self::String(value.clone())
    }
}

impl From<ZonedDateTime> for AttributeValue {
    fn from(value: ZonedDateTime) -> Self {
        Self::DateTime(value)
    }
}

impl From<Timestamp> for AttributeValue {
    fn from(value: Timestamp) -> Self {
        Self::DateTime(value.to_zoned_datetime(TimeZone::UTC))
    }
}

impl<T: Into<Self>> From<Option<T>> for AttributeValue {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Null, Into::into)
    }
}

impl<T: Into<Value>> From<Vec<T>> for AttributeValue {
    fn from(value: Vec<T>) -> Self {
        Self::Array(Value::Array(value.into_iter().map(Into::into).collect()))
    }
}

impl Serialize for AttributeValue {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.to_json().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for AttributeValue {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Value::deserialize(deserializer).map(Self::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_convert_from_rust_types() {
        assert_eq!(AttributeValue::from(Some(5_u8)), AttributeValue::Int(5));
        assert_eq!(AttributeValue::from(None::<i32>), AttributeValue::Null);
        assert_eq!(
            AttributeValue::from(vec!["a"]),
            AttributeValue::Array(serde_json::json!(["a"]))
        );
        assert_eq!(AttributeValue::array(5), AttributeValue::Array(serde_json::json!([5])));
        assert_eq!(AttributeValue::from(serde_json::json!(1.0)), AttributeValue::Float(1.0));
        assert_eq!(
            AttributeValue::from(&serde_json::json!(u64::MAX)),
            AttributeValue::Float(18_446_744_073_709_551_615.0)
        );
        assert_eq!(AttributeValue::from(1.5_f32), AttributeValue::Float(1.5));
        assert_eq!(
            AttributeValue::from(String::from("a")),
            AttributeValue::from(&String::from("a"))
        );
        assert_eq!(AttributeType::from_column(Some("nope")), AttributeType::String);
        assert_eq!(AttributeType::DateTime.to_string(), "datetime");
    }

    #[test]
    fn accessors_coerce_like_php() {
        let text = AttributeValue::from("12abc");
        assert_eq!(text.int(), Some(12));
        assert_eq!(text.float(), Some(12.0));
        assert_eq!(text.bool(), Some(true));
        assert_eq!(AttributeValue::from("off").bool(), Some(false));
        assert_eq!(AttributeValue::Null.int(), None);
        assert_eq!(AttributeValue::Null.string(), None);
        assert_eq!(AttributeValue::from(false).string().as_deref(), Some(""));
        assert_eq!(AttributeValue::from(2.5).int(), Some(2));
        assert_eq!(AttributeValue::from(f64::NAN).int(), Some(0));
        assert_eq!(AttributeValue::from(true).float(), Some(1.0));
        assert_eq!(AttributeValue::from(vec![1]).int(), Some(0));
        assert_eq!(AttributeValue::from(vec![1]).float(), Some(0.0));
        assert_eq!(AttributeValue::from(vec![1]).to_string(), "[1]");
        assert_eq!(AttributeValue::from(5).to_array(), Some(serde_json::json!([5])));
        assert_eq!(
            AttributeValue::from(5).date().map(|date| date.timestamp().as_second()),
            None
        );
        assert_eq!(
            AttributeValue::from(5.5)
                .date()
                .map(|date| date.timestamp().as_second()),
            Some(5)
        );
        assert_eq!(AttributeValue::from(true).date(), None);
        assert_eq!(AttributeValue::from(f64::INFINITY).to_json(), Value::Null);
        assert_eq!(AttributeValue::array(serde_json::json!({})).bool(), Some(false));
        assert_eq!(AttributeValue::array(serde_json::json!({"a": 1})).bool(), Some(true));
        let date = AttributeValue::from(Timestamp::UNIX_EPOCH);
        assert_eq!(date.bool(), Some(true));
        assert_eq!(date.int(), Some(0));
        assert_eq!(
            serde_json::to_value(&date).ok(),
            Some(Value::from("1970-01-01T00:00:00+00:00"))
        );
        let read: AttributeValue = serde_json::from_value(serde_json::json!([1])).unwrap_or_default();
        assert_eq!(read, AttributeValue::from(vec![1]));
    }

    #[test]
    fn dates_parse_like_carbon() {
        assert_eq!(parse_datetime(" ").map(Timestamp::as_second), None);
        assert_eq!(parse_datetime("-5.5").map(Timestamp::as_second), Some(-5));
        // Carbon reads an exponent number as `@<mantissa>` plus the exponent's digits in seconds.
        let micros = |text: &str| parse_datetime(text).map(Timestamp::as_microsecond);
        assert_eq!(micros("1e3"), Some(4_000_000));
        assert_eq!(micros("1E3 "), Some(4_000_000));
        assert_eq!(micros("1e-3"), Some(4_000_000));
        assert_eq!(micros("+1e3"), Some(4_000_000));
        assert_eq!(micros("-1e3"), Some(-4_000_000));
        assert_eq!(micros("-1.5e3"), Some(-4_500_000));
        assert_eq!(micros("1.5e3"), Some(4_500_000));
        assert_eq!(micros(".5e1"), Some(1_500_000));
        assert_eq!(micros(" 0e5"), Some(5_000_000));
        assert_eq!(micros("-0e1"), Some(-1_000_000));
        assert_eq!(micros("1e100"), Some(101_000_000));
        assert_eq!(micros("1e3x"), None);
        // Compact `Ymd` / `YmdHis` digits are dates; other plain digits aren't.
        assert_eq!(micros("20260304"), Some(1_772_582_400_000_000));
        assert_eq!(micros("20260304050607"), Some(1_772_600_767_000_000));
        assert_eq!(micros("20261304"), None);
        assert_eq!(micros("1700000000"), None);
    }

    #[test]
    fn the_date_rule_follows_laravel() {
        for text in [
            "2026-03-04",
            " 2026-03-04",
            "2026-03-04T05:06:07Z",
            "20260304",
            "20260304 ",
            "20260304050607",
        ] {
            assert!(passes_date_rule(text), "{text:?} should pass");
        }
        for text in [
            "1e3",
            " 1e3",
            "-5.5",
            "1.5",
            "1700000000",
            "2026",
            "2026-13-01",
            "nope",
            "",
        ] {
            assert!(!passes_date_rule(text), "{text:?} should fail");
        }
        assert_eq!(
            parse_datetime("2026-03-04T05:06:07").map(Timestamp::as_second),
            Some(1_772_600_767)
        );
        assert_eq!(parse_datetime("nope"), None);
    }
}
