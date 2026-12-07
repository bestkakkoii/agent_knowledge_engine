//! The Porter stemmer (M. F. Porter, 1980) for English words. Related forms
//! such as `automate` and `automation` reduce to one string, which is all
//! the index needs. The result is often not a word.

/// The stem of `word`, or `None` when the word is not lowercase ASCII
/// letters or is too short to stem.
pub fn stem(word: &str) -> Option<String> {
    if word.len() < 3 || !word.bytes().all(|byte| byte.is_ascii_lowercase()) {
        return None;
    }
    let mut text = word.as_bytes().to_vec();
    step_1(&mut text);
    for rules in [STEP_2, STEP_3] {
        if let Some((suffix, replacement)) = rules.iter().find(|(suffix, _)| ends(&text, suffix))
            && measure(&text[..text.len() - suffix.len()]) > 0
        {
            replace(&mut text, suffix, replacement);
        }
    }
    step_4(&mut text);
    step_5(&mut text);
    String::from_utf8(text).ok()
}

const STEP_2: &[(&str, &str)] = &[
    ("ational", "ate"),
    ("ization", "ize"),
    ("iveness", "ive"),
    ("fulness", "ful"),
    ("ousness", "ous"),
    ("tional", "tion"),
    ("biliti", "ble"),
    ("entli", "ent"),
    ("ousli", "ous"),
    ("ation", "ate"),
    ("alism", "al"),
    ("aliti", "al"),
    ("iviti", "ive"),
    ("enci", "ence"),
    ("anci", "ance"),
    ("izer", "ize"),
    ("abli", "able"),
    ("alli", "al"),
    ("ator", "ate"),
    ("eli", "e"),
];

const STEP_3: &[(&str, &str)] = &[
    ("icate", "ic"),
    ("ative", ""),
    ("alize", "al"),
    ("iciti", "ic"),
    ("ical", "ic"),
    ("ness", ""),
    ("ful", ""),
];

const STEP_4: &[&str] = &[
    "ement", "ance", "ence", "able", "ible", "ment", "ant", "ent", "ion", "ism", "ate", "iti",
    "ous", "ive", "ize", "al", "er", "ic", "ou",
];

fn ends(text: &[u8], suffix: &str) -> bool {
    text.ends_with(suffix.as_bytes())
}

fn replace(text: &mut Vec<u8>, suffix: &str, replacement: &str) {
    text.truncate(text.len() - suffix.len());
    text.extend_from_slice(replacement.as_bytes());
}

/// `y` is a consonant at the start of a word and after a vowel.
fn consonant(text: &[u8], index: usize) -> bool {
    match text[index] {
        b'a' | b'e' | b'i' | b'o' | b'u' => false,
        b'y' => index == 0 || !consonant(text, index - 1),
        _ => true,
    }
}

/// The number of vowel-consonant sequences.
fn measure(text: &[u8]) -> usize {
    let mut count = 0;
    let mut after_vowel = false;
    for index in 0..text.len() {
        if consonant(text, index) {
            if after_vowel {
                count += 1;
            }
            after_vowel = false;
        } else {
            after_vowel = true;
        }
    }
    count
}

fn has_vowel(text: &[u8]) -> bool {
    (0..text.len()).any(|index| !consonant(text, index))
}

fn double_consonant(text: &[u8]) -> bool {
    text.len() >= 2
        && text[text.len() - 1] == text[text.len() - 2]
        && consonant(text, text.len() - 1)
}

/// Consonant, vowel, consonant, where the last is not `w`, `x` or `y`.
fn short_ending(text: &[u8]) -> bool {
    let length = text.len();
    length >= 3
        && consonant(text, length - 3)
        && !consonant(text, length - 2)
        && consonant(text, length - 1)
        && !matches!(text[length - 1], b'w'..=b'y')
}

fn step_1(text: &mut Vec<u8>) {
    if ends(text, "sses") || ends(text, "ies") {
        text.truncate(text.len() - 2);
    } else if ends(text, "s") && !ends(text, "ss") {
        text.pop();
    }
    if ends(text, "eed") {
        if measure(&text[..text.len() - 3]) > 0 {
            text.pop();
        }
    } else if let Some(suffix) = ["ed", "ing"].into_iter().find(|suffix| ends(text, suffix))
        && has_vowel(&text[..text.len() - suffix.len()])
    {
        text.truncate(text.len() - suffix.len());
        if ends(text, "at") || ends(text, "bl") || ends(text, "iz") {
            text.push(b'e');
        } else if double_consonant(text) && !matches!(text[text.len() - 1], b'l' | b's' | b'z') {
            text.pop();
        } else if measure(text) == 1 && short_ending(text) {
            text.push(b'e');
        }
    }
    // Porter's later rule: only after a consonant that is not the first
    // letter, so `deploy` and `deployment` keep the same stem.
    let last = text.len() - 1;
    if text[last] == b'y' && last >= 2 && consonant(text, last - 1) {
        text[last] = b'i';
    }
}

fn step_4(text: &mut Vec<u8>) {
    let Some(suffix) = STEP_4.iter().find(|suffix| ends(text, suffix)) else {
        return;
    };
    let stem = &text[..text.len() - suffix.len()];
    if measure(stem) > 1 && (*suffix != "ion" || matches!(stem.last(), Some(b's' | b't'))) {
        text.truncate(text.len() - suffix.len());
    }
}

fn step_5(text: &mut Vec<u8>) {
    if ends(text, "e") {
        let stem = &text[..text.len() - 1];
        let size = measure(stem);
        if size > 1 || (size == 1 && !short_ending(stem)) {
            text.pop();
        }
    }
    if ends(text, "ll") && measure(text) > 1 {
        text.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::stem;

    #[test]
    fn published_examples() {
        for (word, expected) in [
            ("caresses", "caress"),
            ("ponies", "poni"),
            ("cats", "cat"),
            ("agreed", "agre"),
            ("plastered", "plaster"),
            ("motoring", "motor"),
            ("hopping", "hop"),
            ("filing", "file"),
            ("happy", "happi"),
            ("relational", "relat"),
            ("conditional", "condit"),
            ("hopefulness", "hope"),
            ("formalize", "formal"),
            ("electrical", "electr"),
            ("adjustment", "adjust"),
            ("adoption", "adopt"),
            ("effective", "effect"),
            ("probate", "probat"),
            ("controll", "control"),
            ("say", "say"),
        ] {
            assert_eq!(stem(word).as_deref(), Some(expected), "{word}");
        }
    }

    #[test]
    fn related_forms_meet() {
        for group in [
            &["automate", "automation", "automated", "automating"][..],
            &["test", "tests", "testing", "tested"],
            &["merge", "merges", "merging", "merged"],
            &["query", "queries"],
            &["deploy", "deployment", "deploying"],
        ] {
            let stems = group.iter().map(|word| stem(word)).collect::<Vec<_>>();
            assert!(stems.iter().all(|item| item == &stems[0]), "{stems:?}");
        }
        assert_eq!(stem("C++"), None);
        assert_eq!(stem("機器"), None);
    }
}
