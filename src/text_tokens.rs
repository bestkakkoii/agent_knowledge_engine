//! Lexical analyzer `ake-lex-1`.
//! The stored body is unchanged. The index uses an NFC copy, Latin case
//! folding, CJK unigrams and overlapping bigrams, and identifier splits.
//! Simplified/Traditional conversion and NFKC are intentionally absent.

use unicode_normalization::UnicodeNormalization;

pub fn index_text(original: &str) -> String {
    original.nfc().collect()
}

/// A rough token count for budgeting output: four ASCII characters or one
/// wider character per token. It is an estimate, not a tokenizer.
pub fn estimate_tokens(text: &str) -> usize {
    let (mut narrow, mut wide) = (0_usize, 0_usize);
    for ch in text.chars() {
        if ch.is_ascii() {
            narrow += 1;
        } else {
            wide += 1;
        }
    }
    narrow.div_ceil(4) + wide
}

pub fn is_cjk_term(term: &str) -> bool {
    term.chars().next().is_some_and(is_cjk)
}

pub fn tokens(original: &str) -> Vec<String> {
    let text = index_text(original);
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if is_cjk(chars[index]) {
            let start = index;
            while index < chars.len() && is_cjk(chars[index]) {
                index += 1;
            }
            for position in start..index {
                out.push(chars[position].to_string());
                if position + 1 < index {
                    out.push(format!("{}{}", chars[position], chars[position + 1]));
                }
            }
            continue;
        }
        if is_ident_char(chars[index]) {
            let start = index;
            while index < chars.len() && is_ident_char(chars[index]) {
                index += 1;
            }
            let raw: String = chars[start..index].iter().collect();
            push_identifier(&mut out, &raw);
            continue;
        }
        index += 1;
    }
    // A word is indexed as its stem, so `tests` finds `testing`.
    for token in &mut out {
        if let Some(stemmed) = crate::stem::stem(token) {
            *token = stemmed;
        }
    }
    out
}

fn push_identifier(out: &mut Vec<String>, raw: &str) {
    let folded = fold_latin(raw);
    if folded.is_empty() {
        return;
    }
    out.push(folded.clone());
    for segment in raw.split(['_', ':', '.']) {
        if segment.is_empty() {
            continue;
        }
        let mut piece = String::new();
        let mut previous_lower_or_digit = false;
        for ch in segment.chars() {
            if ch.is_uppercase() && previous_lower_or_digit && !piece.is_empty() {
                let part = fold_latin(&piece);
                if part != folded {
                    out.push(part);
                }
                piece.clear();
            }
            piece.push(ch);
            previous_lower_or_digit = ch.is_lowercase() || ch.is_ascii_digit();
        }
        if !piece.is_empty() {
            let part = fold_latin(&piece);
            if part != folded {
                out.push(part);
            }
        }
    }
}

fn fold_latin(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            if is_latin(ch) {
                let mut lower = ch.to_lowercase();
                match (lower.next(), lower.next()) {
                    (Some(folded), None) => folded,
                    _ => ch,
                }
            } else {
                ch
            }
        })
        .collect()
}

fn is_latin(ch: char) -> bool {
    ch.is_ascii() || ('\u{00C0}'..='\u{024F}').contains(&ch)
}

fn is_ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '_' | ':' | '.' | '+' | '#')
}

fn is_cjk(ch: char) -> bool {
    matches!(
        ch,
        '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{20000}'..='\u{2A6DF}'
            | '\u{2A700}'..='\u{2B73F}'
            | '\u{2B740}'..='\u{2B81F}'
            | '\u{2B820}'..='\u{2CEAF}'
    )
}

/// The largest level such that giving every page `min(need, level)` tokens
/// stays within `budget`.
pub fn fill_level(needs: &[usize], budget: usize) -> usize {
    let mut sorted = needs.to_vec();
    sorted.sort_unstable();
    let mut left = budget;
    for (position, need) in sorted.iter().enumerate() {
        let sharers = sorted.len() - position;
        if need * sharers > left {
            return left / sharers;
        }
        left -= need;
    }
    usize::MAX
}

#[cfg(test)]
mod tests {
    use super::tokens;

    fn has(values: &[String], needle: &str) -> bool {
        values.iter().any(|item| item == needle)
    }

    #[test]
    fn cjk_unigram_and_bigram_and_no_s2t() {
        let indexed = tokens("機器");
        assert!(has(&indexed, "機"));
        assert!(has(&indexed, "器"));
        assert!(has(&indexed, "機器"));
        assert!(!has(&tokens("裡"), "裏"));
    }

    #[test]
    fn identifiers_and_nfc() {
        let camel = tokens("camelCase");
        assert!(has(&camel, &tokens("camelcase")[0]));
        assert!(has(&camel, &tokens("camel")[0]));
        assert!(has(&camel, &tokens("case")[0]));
        assert!(has(&tokens("C++"), "c++"));
        assert!(has(&tokens("pkg::Name"), &tokens("name")[0]));
        let decomposed = tokens("e\u{0301}");
        let composed = tokens("\u{00e9}");
        assert_eq!(decomposed, composed);
    }
}
