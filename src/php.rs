//! The PHP behaviours the stored format depends on, reproduced exactly: float strings
//! (`(string) $float`, `sprintf('%.15H')`, `json_encode`), the numeric and boolean parsers
//! (`is_numeric`, `FILTER_VALIDATE_INT`, `FILTER_VALIDATE_BOOLEAN`), the scalar casts a read
//! applies, PHP's array semantics and `json_encode` with `JSON_PRESERVE_ZERO_FRACTION`. Each is
//! pinned by `casts.json` from the PHP twin.

use std::fmt::Write as _;

use serde_json::{Map, Value};

/// The whitespace PHP's filters and numeric strings skip.
const WHITESPACE: [char; 6] = [' ', '\t', '\n', '\r', '\u{0b}', '\u{0c}'];

/// `(string) $float`: 14 significant digits (`precision = 14`), PHP's `E` notation outside
/// `1e-4 ..= 1e15`.
pub(crate) fn float_to_string(value: f64) -> String {
    if value.is_nan() {
        return "NAN".to_owned();
    }
    if value.is_infinite() {
        return if value > 0.0 { "INF" } else { "-INF" }.to_owned();
    }
    significant(value, 14, 'E')
}

/// `sprintf('%.{precision}H', $value)` for a finite value: `precision` significant digits, the
/// decimal point always `.`.
pub(crate) fn sprintf_h(value: f64, precision: usize) -> String {
    significant(value, precision, 'E')
}

/// `value` rounded to `precision` significant digits, written as `php_gcvt` writes it.
fn significant(value: f64, precision: usize, exponent_char: char) -> String {
    let (digits, decpt) = decimal_digits(&format!("{:.*e}", precision.saturating_sub(1), value.abs()));
    gcvt(
        value.is_sign_negative(),
        &digits,
        decpt,
        i32::try_from(precision).unwrap_or(17),
        exponent_char,
    )
}

/// A float as `json_encode` writes it (`serialize_precision = -1`): the shortest digits that
/// read back the same, PHP's `e` notation outside `1e-4 ..= 1e17`.
pub(crate) fn json_float(value: f64) -> String {
    let (digits, decpt) = decimal_digits(&format!("{:e}", value.abs()));
    gcvt(value.is_sign_negative(), &digits, decpt, 17, 'e')
}

/// The significant digits of a `{:e}`-formatted float, trailing zeros removed, and the position
/// of the decimal point (`0.d1d2… × 10^decpt`).
fn decimal_digits(formatted: &str) -> (String, i32) {
    let (mantissa, exponent) = formatted.split_once('e').unwrap_or((formatted, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let digits = digits.trim_end_matches('0');
    if digits.is_empty() {
        return ("0".to_owned(), 1);
    }
    (digits.to_owned(), exponent + 1)
}

/// `php_gcvt`: the digits in fixed notation, or exponential when the point is too far out.
fn gcvt(negative: bool, digits: &str, decpt: i32, ndigit: i32, exponent_char: char) -> String {
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    if digits == "0" {
        out.push('0');
        return out;
    }
    if decpt < -3 || (decpt >= 0 && decpt > ndigit) {
        let exponent = decpt - 1;
        let mut chars = digits.chars();
        if let Some(first) = chars.next() {
            out.push(first);
        }
        out.push('.');
        let rest: String = chars.collect();
        out.push_str(if rest.is_empty() { "0" } else { &rest });
        out.push(exponent_char);
        out.push(if exponent < 0 { '-' } else { '+' });
        out.push_str(&exponent.unsigned_abs().to_string());
    } else if decpt < 0 {
        out.push_str("0.");
        for _ in decpt..0 {
            out.push('0');
        }
        out.push_str(digits);
    } else {
        let point = usize::try_from(decpt).unwrap_or(0);
        let integer: String = digits.chars().take(point).collect();
        if integer.is_empty() {
            out.push('0');
        } else {
            out.push_str(&integer);
            for _ in integer.len()..point {
                out.push('0');
            }
        }
        let fraction: String = digits.chars().skip(point).collect();
        if !fraction.is_empty() {
            out.push('.');
            out.push_str(&fraction);
        }
    }
    out
}

/// The length of the number at the start of `text` (sign, digits, fraction, exponent) and
/// whether it is an integer. `None` when no digit leads.
fn number_prefix(text: &str) -> Option<(usize, bool)> {
    let bytes = text.as_bytes();
    let mut end = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        end = 1;
    }
    let digits_start = end;
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    let mut integer = true;
    let mut seen_digit = end > digits_start;
    if bytes.get(end) == Some(&b'.') {
        let mut fraction_end = end + 1;
        while bytes.get(fraction_end).is_some_and(u8::is_ascii_digit) {
            fraction_end += 1;
        }
        if fraction_end > end + 1 || seen_digit {
            seen_digit |= fraction_end > end + 1;
            integer = false;
            end = fraction_end;
        }
    }
    if !seen_digit {
        return None;
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let mut exponent_end = end + 1;
        if matches!(bytes.get(exponent_end), Some(b'+' | b'-')) {
            exponent_end += 1;
        }
        let exponent_digits = exponent_end;
        while bytes.get(exponent_end).is_some_and(u8::is_ascii_digit) {
            exponent_end += 1;
        }
        if exponent_end > exponent_digits {
            integer = false;
            end = exponent_end;
        }
    }
    Some((end, integer))
}

/// `is_numeric($string)`: optional surrounding whitespace around one whole number.
pub(crate) fn is_numeric(text: &str) -> bool {
    let trimmed = text.trim_start_matches(WHITESPACE);
    number_prefix(trimmed).is_some_and(|(end, _)| trimmed[end..].trim_end_matches(WHITESPACE).is_empty())
}

/// `(int) $string`: the leading number, truncated; `0` when none leads. Out-of-range values
/// saturate.
pub(crate) fn int_cast(raw: &str) -> i64 {
    let trimmed = raw.trim_start_matches(WHITESPACE);
    match number_prefix(trimmed) {
        None => 0,
        Some((end, true)) => {
            let prefix = &trimmed[..end];
            prefix
                .parse::<i64>()
                .unwrap_or_else(|_| if prefix.starts_with('-') { i64::MIN } else { i64::MAX })
        }
        Some((end, false)) => {
            let value = trimmed[..end].parse::<f64>().unwrap_or(0.0);
            // Saturating, as PHP caps a numeric string's out-of-range value.
            #[allow(clippy::cast_possible_truncation)]
            let truncated = if value.is_nan() { 0 } else { value.trunc() as i64 };
            truncated
        }
    }
}

/// `(float) $string`: the leading number, `0` when none leads.
pub(crate) fn float_cast(raw: &str) -> f64 {
    let trimmed = raw.trim_start_matches(WHITESPACE);
    number_prefix(trimmed)
        .and_then(|(end, _)| trimmed[..end].parse::<f64>().ok())
        .unwrap_or(0.0)
}

/// `filter_var($text, FILTER_VALIDATE_INT)`: surrounding whitespace, a sign, then `0` or digits
/// without a leading zero, in range.
pub(crate) fn filter_int(text: &str) -> Option<i64> {
    let trimmed = text.trim_matches([' ', '\t', '\n', '\r', '\u{0b}']);
    let unsigned = trimmed.strip_prefix(['+', '-']).unwrap_or(trimmed);
    let well_formed = !unsigned.is_empty()
        && unsigned.bytes().all(|byte| byte.is_ascii_digit())
        && (unsigned == "0" || !unsigned.starts_with('0'));
    if !well_formed {
        return None;
    }
    trimmed.strip_prefix('+').unwrap_or(trimmed).parse().ok()
}

/// `filter_var($text, FILTER_VALIDATE_BOOLEAN, FILTER_NULL_ON_FAILURE)`.
pub(crate) fn filter_bool(text: &str) -> Option<bool> {
    let trimmed = text
        .trim_matches([' ', '\t', '\n', '\r', '\u{0b}'])
        .to_ascii_lowercase();
    match trimmed.as_str() {
        "1" | "true" | "on" | "yes" => Some(true),
        "0" | "false" | "off" | "no" | "" => Some(false),
        _ => None,
    }
}

/// A JSON value as a PHP array holds it: an object whose keys are exactly `0..n` in order is a
/// list, an empty object is an empty list (`json_decode($text, true)` then `json_encode`).
pub(crate) fn php_array(value: Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.into_iter().map(php_array).collect()),
        Value::Object(map) => {
            let is_list = map.keys().enumerate().all(|(index, key)| key == &index.to_string());
            if is_list {
                Value::Array(map.into_iter().map(|(_, item)| php_array(item)).collect())
            } else {
                Value::Object(
                    map.into_iter()
                        .map(|(key, item)| (key, php_array(item)))
                        .collect::<Map<String, Value>>(),
                )
            }
        }
        other => other,
    }
}

/// `json_encode($value, JSON_PRESERVE_ZERO_FRACTION)`: slashes and non-ASCII escaped, an
/// integral float keeps its `.0`.
pub(crate) fn json_encode(value: &Value) -> String {
    let mut out = String::new();
    write_json(value, true, &mut out);
    out
}

/// `json_encode($value)` with the default flags: as [`json_encode`], but an integral float loses
/// its `.0`.
pub(crate) fn json_encode_plain(value: &Value) -> String {
    let mut out = String::new();
    write_json(value, false, &mut out);
    out
}

fn write_json(value: &Value, zero_fraction: bool, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Number(number) => match number.as_f64() {
            Some(float) if number.is_f64() => {
                let written = json_float(float);
                out.push_str(&written);
                if zero_fraction && float.is_finite() && !written.contains(['.', 'e', 'E']) {
                    out.push_str(".0");
                }
            }
            _ => out.push_str(&number.to_string()),
        },
        Value::String(text) => write_json_string(text, out),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_json(item, zero_fraction, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            out.push('{');
            for (index, (key, item)) in map.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_json_string(key, out);
                out.push(':');
                write_json(item, zero_fraction, out);
            }
            out.push('}');
        }
    }
}

fn write_json_string(text: &str, out: &mut String) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '/' => out.push_str("\\/"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            character if u32::from(character) < 0x20 || u32::from(character) > 0x7f => {
                let mut units = [0_u16; 2];
                for unit in character.encode_utf16(&mut units) {
                    let _ = write!(out, "\\u{unit:04x}");
                }
            }
            character => out.push(character),
        }
    }
    out.push('"');
}

/// A length-prefixed join (`strlen($part).':'.$part` for each part), so no part can forge a
/// separator.
pub(crate) fn length_prefixed<'a>(parts: impl IntoIterator<Item = &'a str>) -> String {
    let mut out = String::new();
    for part in parts {
        let _ = write!(out, "{}:{part}", part.len());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floats_follow_php() {
        assert_eq!(float_to_string(1.0), "1");
        assert_eq!(float_to_string(0.1 + 0.2), "0.3");
        assert_eq!(float_to_string(1e20), "1.0E+20");
        assert_eq!(float_to_string(f64::NAN), "NAN");
        assert_eq!(float_to_string(f64::INFINITY), "INF");
        assert_eq!(float_to_string(f64::NEG_INFINITY), "-INF");
        assert_eq!(sprintf_h(0.1 + 0.2, 15), "0.3");
        assert_eq!(sprintf_h(-0.0, 15), "-0");
        assert_eq!(json_float(1e20), "1.0e+20");
    }

    #[test]
    fn parsers_follow_php() {
        assert!(is_numeric(" 5 "));
        assert!(is_numeric("5."));
        assert!(!is_numeric("."));
        assert!(!is_numeric("1e"));
        assert!(!is_numeric(""));
        assert_eq!(filter_int("-0"), Some(0));
        assert_eq!(filter_int("05"), None);
        assert_eq!(filter_int("99999999999999999999"), None);
        assert_eq!(filter_bool("Off"), Some(false));
        assert_eq!(filter_bool("maybe"), None);
        assert_eq!(int_cast("-99999999999999999999"), i64::MIN);
        assert_eq!(int_cast("99999999999999999999"), i64::MAX);
        assert_eq!(int_cast("NaN"), 0);
        assert!((float_cast("x") - 0.0).abs() < f64::EPSILON);
    }

    #[test]
    fn json_escapes_like_php() {
        let value = serde_json::json!({"a": "\u{1}\u{8}\u{c}\n\r\t\\\"", "b": [1.5, -2, null, false, 2.0], "c": "😀"});
        assert_eq!(
            json_encode(&value),
            r#"{"a":"\u0001\b\f\n\r\t\\\"","b":[1.5,-2,null,false,2.0],"c":"\ud83d\ude00"}"#
        );
        assert_eq!(json_encode_plain(&serde_json::json!([2.0])), "[2]");
        assert_eq!(length_prefixed(["ab", "", "ü"]), "2:ab0:2:ü");
    }
}
