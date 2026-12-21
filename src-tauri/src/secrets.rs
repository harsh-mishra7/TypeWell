//! Local check for obvious secrets. Text that matches is never sent or stored.

use regex::Regex;
use std::sync::LazyLock;

static PATTERNS: LazyLock<Vec<(&'static str, Regex)>> = LazyLock::new(|| {
    [
        ("an API key", r"\bAIza[0-9A-Za-z_\-]{35}\b"),
        ("an API key", r"\bsk-[A-Za-z0-9_\-]{20,}"),
        ("an API key", r"\bAQ\.[A-Za-z0-9_\-]{30,}"),
        ("a GitHub token", r"\b(ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{36,}\b"),
        ("a GitHub token", r"\bgithub_pat_[A-Za-z0-9_]{40,}\b"),
        ("an AWS access key", r"\bAKIA[0-9A-Z]{16}\b"),
        ("a Slack token", r"\bxox[baprs]-[A-Za-z0-9\-]{10,}"),
        ("a private key", r"-----BEGIN [A-Z ]*PRIVATE KEY-----"),
    ]
    .into_iter()
    .map(|(name, re)| (name, Regex::new(re).unwrap()))
    .collect()
});

static CARD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b\d(?:[ \-]?\d){12,18}\b").unwrap());

fn luhn(digits: &[u32]) -> bool {
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(i, d)| if i % 2 == 1 { let x = d * 2; if x > 9 { x - 9 } else { x } } else { *d })
        .sum();
    sum % 10 == 0
}

/// A long unbroken run of mixed letters and digits is almost never part of a message.
fn looks_random(word: &str) -> bool {
    let word = word.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    word.len() >= 32
        && !word.contains("://")
        && !word.contains('/')
        && word.chars().all(|c| c.is_ascii_alphanumeric() || "._-+=".contains(c))
        && word.chars().any(|c| c.is_ascii_uppercase())
        && word.chars().any(|c| c.is_ascii_lowercase())
        && word.chars().any(|c| c.is_ascii_digit())
}

/// Returns a short description of the secret found in `text`, if any.
pub fn find(text: &str) -> Option<&'static str> {
    for (name, re) in PATTERNS.iter() {
        if re.is_match(text) {
            return Some(name);
        }
    }
    if text.split_whitespace().any(looks_random) {
        return Some("a key or token");
    }
    for m in CARD.find_iter(text) {
        let digits: Vec<u32> = m.as_str().chars().filter_map(|c| c.to_digit(10)).collect();
        if (13..=19).contains(&digits.len()) && luhn(&digits) {
            return Some("a card number");
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_secrets() {
        assert_eq!(find("my card is 4111 1111 1111 1111 ok"), Some("a card number"));
        assert_eq!(find("key AKIAIOSFODNN7EXAMPLE here"), Some("an AWS access key"));
        assert!(find("-----BEGIN RSA PRIVATE KEY-----").is_some());
        assert_eq!(find("AQ.Zz9yX8wV7uT6sR5qP4oN3mL2kJ1iH0gF9eD8cB7a"), Some("an API key"));
        assert_eq!(find("token: Zz9yX8wV7uT6sR5qP4oN3mL2kJ1iH0gF9eD8cB7a ok"), Some("a key or token"));
    }

    #[test]
    fn ignores_normal_text() {
        assert_eq!(find("I has went to the store on 2026-12-21 at 10:30."), None);
        assert_eq!(find("see https://example.com/Docs/Page1234567890abcdefABCDEF0123456789 now"), None);
        assert_eq!(find("Pneumonoultramicroscopicsilicovolcanoconiosis is a long word"), None);
        assert_eq!(find("Call me on 1234 5678 9012 3456"), None); // fails the Luhn check
    }
}
