//! Lexical analyzer `ake-lex-1`.
//! The stored body is unchanged. The index uses an NFC copy, Latin case
//! folding, CJK unigrams and overlapping bigrams, and identifier splits.
//! Simplified/Traditional conversion and NFKC are intentionally absent.

use unicode_normalization::UnicodeNormalization;

pub fn index_text(original: &str) -> String {
    original.nfc().collect()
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
    out
}

fn push_identifier(out: &mut Vec<String>, raw: &str) {
    let folded = fold_latin(raw);
    if folded.is_empty() {
        return;
    }
    out.push(folded.clone());
    for segment in raw.split(|ch| matches!(ch, '_' | ':' | '.')) {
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

#[cfg(test)]
mod tests {
    use super::tokens;

    #[test]
    fn cjk_unigram_and_bigram_and_no_s2t() {
        let indexed = tokens("機器");
        assert!(indexed.contains(&"機".to_string()));
        assert!(indexed.contains(&"器".to_string()));
        assert!(indexed.contains(&"機器".to_string()));
        assert!(!tokens("裡").contains(&"裏".to_string()));
    }

    #[test]
    fn identifiers_and_nfc() {
        let camel = tokens("camelCase");
        assert!(camel.contains(&"camelcase".to_string()));
        assert!(camel.contains(&"camel".to_string()));
        assert!(camel.contains(&"case".to_string()));
        assert!(tokens("C++").contains(&"c++".to_string()));
        assert!(tokens("pkg::Name").contains(&"name".to_string()));
        let decomposed = tokens("e\u{0301}");
        let composed = tokens("\u{00e9}");
        assert_eq!(decomposed, composed);
    }
}
