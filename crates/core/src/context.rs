//! Context windows (M11): the size the admin declares per model, read from
//! an upstream's model list on import, and shown to people. Never guessed
//! from a model name; unknown stays `None`.

use serde_json::Value;

/// The largest window that fits the `integer` column.
pub const MAX: u32 = i32::MAX as u32;

/// The window an upstream's `/models` entry states, OpenRouter style:
/// a whole number in `context_length` at the top of the entry. Anything
/// else (missing, zero, negative, fractional, text, too large) is unknown.
pub fn from_entry(entry: &Value) -> Option<u32> {
    let n = entry.get("context_length")?.as_u64()?;
    (1..=u64::from(MAX)).contains(&n).then_some(n as u32)
}

/// The model row's "context" field: empty is unknown, otherwise a whole
/// number of tokens above zero.
pub fn parse_field(s: &str) -> Result<Option<u32>, &'static str> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    match s.parse::<u64>() {
        Ok(n) if (1..=u64::from(MAX)).contains(&n) => Ok(Some(n as u32)),
        _ => Err("the context must be a whole number of tokens above 0, or empty for unknown"),
    }
}

/// "32K", "128K", "200K", "1M": binary units when the number is a power of
/// two multiple, decimal when it is a round thousand, else the number.
pub fn label(n: u32) -> String {
    const KI: u32 = 1024;
    const MI: u32 = 1024 * 1024;
    if n >= MI && n.is_multiple_of(MI) {
        format!("{}M", n / MI)
    } else if n >= 1_000_000 && n.is_multiple_of(1_000_000) {
        format!("{}M", n / 1_000_000)
    } else if n >= KI && n.is_multiple_of(KI) {
        format!("{}K", n / KI)
    } else if n >= 1000 && n.is_multiple_of(1000) {
        format!("{}K", n / 1000)
    } else {
        n.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn entries() {
        assert_eq!(from_entry(&json!({"id": "a", "context_length": 32768})), Some(32768));
        assert_eq!(from_entry(&json!({"id": "a", "context_length": 2147483647})), Some(MAX));
        for bad in [
            json!({"id": "a"}),
            json!({"id": "a", "context_length": null}),
            json!({"id": "a", "context_length": 0}),
            json!({"id": "a", "context_length": -1}),
            json!({"id": "a", "context_length": 1.5}),
            json!({"id": "a", "context_length": "32768"}),
            json!({"id": "a", "context_length": 2147483648u64}),
            json!({"id": "a", "top_provider": {"context_length": 32768}}),
        ] {
            assert_eq!(from_entry(&bad), None, "{bad}");
        }
    }

    #[test]
    fn fields() {
        assert_eq!(parse_field(""), Ok(None));
        assert_eq!(parse_field("  "), Ok(None));
        assert_eq!(parse_field(" 32768 "), Ok(Some(32768)));
        for bad in ["0", "-5", "1.5", "32k", "abc", "2147483648"] {
            assert!(parse_field(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn labels() {
        assert_eq!(label(32768), "32K");
        assert_eq!(label(131072), "128K");
        assert_eq!(label(200000), "200K");
        assert_eq!(label(1048576), "1M");
        assert_eq!(label(1000000), "1M");
        assert_eq!(label(4096), "4K");
        assert_eq!(label(8000), "8K");
        assert_eq!(label(12345), "12345");
        assert_eq!(label(512), "512");
    }
}
