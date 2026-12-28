/// Whether `text` holds something shaped like a credential. The shapes are
/// narrow on purpose: prose such as `risk-assessment-…` must not match.
pub fn looks_like_secret(text: &str) -> bool {
    let word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-';
    text.to_ascii_lowercase().contains("private key-----")
        || has_token(text, "xoxb-", 20, word)
        || has_token(text, "xoxp-", 20, word)
        || has_token(text, "AKIA", 20, |byte| {
            byte.is_ascii_uppercase() || byte.is_ascii_digit()
        })
        || has_token(text, "ghp_", 36, |byte| byte.is_ascii_alphanumeric())
        || has_token(text, "sk-", 24, word)
}

/// A `prefix` that starts a word and is followed by allowed bytes, at least
/// one of them a digit, up to `length` bytes in all.
fn has_token(text: &str, prefix: &str, length: usize, allowed: impl Fn(u8) -> bool) -> bool {
    let bytes = text.as_bytes();
    text.match_indices(prefix).any(|(index, _)| {
        let starts_word = index == 0
            || !(bytes[index - 1].is_ascii_alphanumeric()
                || matches!(bytes[index - 1], b'_' | b'-'));
        starts_word
            && bytes
                .get(index + prefix.len()..index + length)
                .is_some_and(|rest| {
                    rest.iter().all(|byte| allowed(*byte)) && rest.iter().any(u8::is_ascii_digit)
                })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_found_and_prose_is_not() {
        assert!(looks_like_secret("key AKIAIOSFODNN7EXAMPLE here"));
        assert!(looks_like_secret("sk-abc123def456ghi789jkl012mno"));
        assert!(looks_like_secret(
            "ghp_0123456789abcdefghijklmnopqrstuvwxyz"
        ));
        assert!(looks_like_secret("-----BEGIN RSA PRIVATE KEY-----"));
        assert!(!looks_like_secret(
            "a risk-assessment-and-mitigation-plan-2026"
        ));
        assert!(!looks_like_secret("-----BEGIN CERTIFICATE-----"));
        // A prefix near the end of text in a multi-byte script must not panic.
        assert!(!looks_like_secret("sk-工作工作工作工作工作"));
        assert!(!looks_like_secret("做sk-"));
    }
}
