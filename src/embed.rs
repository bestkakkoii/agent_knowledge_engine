//! Static text embeddings: a vector for a text is the mean of the vectors
//! of its tokens. There is no network to run, so a query costs microseconds
//! and the model is one table read from disk.
//!
//! The model is `bekko-static-embedding-v1` in the int8 layout its
//! publisher ships (`openvino/model_int8_dim<N>.bin`), with its
//! `tokenizer.json` beside it: an uncased WordPiece vocabulary, one `i8` row
//! per token and one `f32` scale per row. Queries and pages may be in
//! different languages.

use crate::config::Config;
use crate::error::{Error, Result, corrupt, invalid};
use crate::json::{self, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Bytes after the table and after the scales in the publisher's file.
const TABLE_TAIL: usize = 8;
const FILE_TAIL: usize = 20;
/// Body tokens that count toward the vector of a page, after its names.
const LEAD: usize = 80;
/// Tokens of one text that are read at most.
const LIMIT: usize = 512;
const LONGEST_WORD: usize = 100;
/// Pages that weigh as much as no page when the middle of a space is taken.
const FEW: f32 = 8.0;

pub struct Model {
    vocabulary: HashMap<Box<str>, u32>,
    table: Vec<u8>,
    scales: Vec<f32>,
    width: usize,
    unknown: u32,
}

impl Model {
    /// The model named by the configuration, when it asks for one.
    pub fn configured(config: &Config) -> Result<Option<Arc<Self>>> {
        match (&config.embedding_model, config.semantic_enabled) {
            (Some(path), true) => Ok(Some(Arc::new(Self::load(path)?))),
            _ => Ok(None),
        }
    }

    pub fn load(path: &Path) -> Result<Self> {
        let unreadable = |what: &'static str, error: std::io::Error| {
            Error::new(crate::error::Code::Unavailable, "embedding", what)
                .with_cause("io", error.to_string())
        };
        let tokenizer = path.with_file_name("tokenizer.json");
        let document = json::parse(&std::fs::read(&tokenizer).map_err(|error| {
            unreadable(
                "tokenizer.json beside the embedding model could not be read.",
                error,
            )
        })?)?;
        let entries = document
            .get("model")
            .and_then(|model| model.get("vocab"))
            .map(|vocab| json::expect_object(vocab, "embedding"))
            .transpose()?
            .ok_or_else(|| invalid("embedding", "tokenizer.json has no WordPiece vocabulary."))?;
        let mut vocabulary = HashMap::with_capacity(entries.len());
        for (token, id) in entries {
            let id = id
                .as_i64()
                .and_then(|id| u32::try_from(id).ok())
                .filter(|id| (*id as usize) < entries.len())
                .ok_or_else(|| {
                    invalid("embedding", "tokenizer.json has a token id out of range.")
                })?;
            vocabulary.insert(token.as_str().into(), id);
        }
        let unknown = *vocabulary
            .get("[UNK]")
            .ok_or_else(|| invalid("embedding", "tokenizer.json has no [UNK] token."))?;
        let mut file = std::fs::read(path)
            .map_err(|error| unreadable("The embedding model could not be read.", error))?;
        let rows = vocabulary.len();
        let width = file
            .len()
            .checked_sub(TABLE_TAIL + FILE_TAIL)
            .filter(|rest| rows > 0 && rest % rows == 0)
            .map(|rest| rest / rows)
            .and_then(|per_row| per_row.checked_sub(4))
            .filter(|width| *width > 0)
            .ok_or_else(|| {
                corrupt(
                    "embedding",
                    "The embedding model does not fit its tokenizer: expected one int8 row and one scale per token.",
                )
            })?;
        let scales = file[rows * width + TABLE_TAIL..][..rows * 4]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|bytes| f32::from_le_bytes(*bytes))
            .collect();
        file.truncate(rows * width);
        file.shrink_to_fit();
        Ok(Self {
            vocabulary,
            table: file,
            scales,
            width,
            unknown,
        })
    }

    /// Token ids of `text`, at most `limit` of them. Follows the BERT
    /// normalizer and pre-tokenizer the model was trained with; punctuation
    /// outside the common blocks is left attached to its word.
    fn ids(&self, text: &str, limit: usize, ids: &mut Vec<u32>) {
        let end = ids.len() + limit;
        let mut word = String::new();
        let spaced = text.chars().flat_map(|ch| {
            let around = is_ideograph(ch).then_some(' ');
            around.into_iter().chain([ch]).chain(around)
        });
        for ch in spaced
            .nfd()
            .filter(|ch| !is_combining_mark(*ch))
            .flat_map(char::to_lowercase)
            .chain([' '])
        {
            if ids.len() >= end {
                break;
            }
            if ch == '\0' || ch == '\u{FFFD}' || (ch.is_control() && !ch.is_whitespace()) {
                continue;
            }
            let alone = is_punctuation(ch);
            if (alone || ch.is_whitespace()) && !word.is_empty() {
                self.pieces(&word, ids);
                word.clear();
            }
            if alone {
                word.push(ch);
                self.pieces(&word, ids);
                word.clear();
            } else if !ch.is_whitespace() {
                word.push(ch);
            }
        }
        ids.truncate(end);
    }

    /// Greedy longest-match WordPiece of one word.
    fn pieces(&self, word: &str, ids: &mut Vec<u32>) {
        let bounds = word
            .char_indices()
            .map(|(at, _)| at)
            .chain([word.len()])
            .collect::<Vec<_>>();
        if bounds.len() > LONGEST_WORD + 1 {
            ids.push(self.unknown);
            return;
        }
        let before = ids.len();
        let mut probe = String::new();
        let mut start = 0;
        while start + 1 < bounds.len() {
            let mut end = bounds.len() - 1;
            let found = loop {
                probe.clear();
                if start > 0 {
                    probe.push_str("##");
                }
                probe.push_str(&word[bounds[start]..bounds[end]]);
                if let Some(id) = self.vocabulary.get(probe.as_str()) {
                    break Some(*id);
                }
                end -= 1;
                if end == start {
                    break None;
                }
            };
            let Some(id) = found else {
                ids.truncate(before);
                ids.push(self.unknown);
                return;
            };
            ids.push(id);
            start = end;
        }
    }

    fn mean(&self, ids: &[u32]) -> Vec<f32> {
        let mut sum = vec![0_f32; self.width];
        for id in ids {
            let id = *id as usize;
            let scale = self.scales[id];
            let row = &self.table[id * self.width..][..self.width];
            for (slot, value) in sum.iter_mut().zip(row) {
                *slot += f32::from(i8::from_le_bytes([*value])) * scale;
            }
        }
        let norm = sum.iter().map(|value| value * value).sum::<f32>().sqrt();
        if norm > 0.0 {
            sum.iter_mut().for_each(|value| *value /= norm);
        }
        sum
    }

    /// The unit vector of a query.
    pub fn query(&self, text: &str) -> Vec<f32> {
        let mut ids = Vec::new();
        self.ids(text, LIMIT, &mut ids);
        self.mean(&ids)
    }

    /// The stored vector of a page: its names and the start of its body.
    /// Names say what a page is about; the rest of a long body would only
    /// pull the mean toward everything it mentions.
    pub fn page<'a>(&self, names: impl Iterator<Item = &'a str>, body: &str) -> Vec<u8> {
        let mut ids = Vec::new();
        for name in names {
            // A key is words joined by separators, not a sentence.
            let words = name.replace(['.', '-', '_', '/'], " ");
            self.ids(&words, LIMIT, &mut ids);
        }
        self.ids(body, LEAD, &mut ids);
        pack(&self.mean(&ids))
    }
}

/// A vector as one signed byte per dimension, scaled to use the full range.
fn pack(vector: &[f32]) -> Vec<u8> {
    let peak = vector
        .iter()
        .fold(0_f32, |peak, value| peak.max(value.abs()));
    let scale = if peak > 0.0 { 127.0 / peak } else { 0.0 };
    vector
        .iter()
        .map(|value| ((value * scale).round() as i8).to_le_bytes()[0])
        .collect()
}

/// Cosine of a unit query vector and a packed page vector. A vector of
/// another width, written under another model, scores nothing.
pub fn similarity(query: &[f32], packed: &[u8]) -> f32 {
    if query.len() != packed.len() {
        return 0.0;
    }
    let (mut dot, mut norm) = (0_f32, 0_f32);
    for (left, right) in query.iter().zip(packed) {
        let right = f32::from(i8::from_le_bytes([*right]));
        dot += left * right;
        norm += right * right;
    }
    if norm > 0.0 { dot / norm.sqrt() } else { 0.0 }
}

/// What the pages of a space have in common: the mean of their unit
/// vectors. A text is the mean of its words, so every text leans toward
/// the same middle and a long one most, and two long texts on different
/// subjects look alike. With the middle taken out of both, what is left is
/// what each is about. The mean of a few pages is mostly their subjects, so
/// it counts in full only as the pages become many.
pub fn middle<'a>(pages: impl Iterator<Item = &'a [u8]>, width: usize) -> Vec<f32> {
    let mut sum = vec![0_f32; width];
    let mut count = 0_f32;
    for packed in pages.filter(|packed| packed.len() == width) {
        let norm = packed
            .iter()
            .map(|byte| f32::from(i8::from_le_bytes([*byte])).powi(2))
            .sum::<f32>()
            .sqrt();
        if norm > 0.0 {
            for (slot, byte) in sum.iter_mut().zip(packed) {
                *slot += f32::from(i8::from_le_bytes([*byte])) / norm;
            }
            count += 1.0;
        }
    }
    sum.iter_mut().for_each(|value| *value /= count + FEW);
    sum
}

/// A unit query vector set against the middle of a space.
pub struct Query<'a> {
    vector: &'a [f32],
    middle: &'a [f32],
    /// The query along the middle, and the middle along itself.
    along: f32,
    own: f32,
}

impl<'a> Query<'a> {
    pub fn new(vector: &'a [f32], middle: &'a [f32]) -> Self {
        let dot = |left: &[f32], right: &[f32]| {
            left.iter()
                .zip(right)
                .map(|(left, right)| left * right)
                .sum::<f32>()
        };
        Self {
            vector,
            middle,
            along: dot(vector, middle),
            own: dot(middle, middle),
        }
    }

    /// Cosine of the query and a packed page vector, each without the
    /// middle. A vector of another width, written under another model,
    /// and a query of no known word score nothing.
    pub fn similarity(&self, packed: &[u8]) -> f32 {
        if self.vector.len() != packed.len() || self.middle.len() != packed.len() {
            return 0.0;
        }
        let (mut query, mut middle, mut norm) = (0_f32, 0_f32, 0_f32);
        for ((left, among), right) in self.vector.iter().zip(self.middle).zip(packed) {
            let right = f32::from(i8::from_le_bytes([*right]));
            query += left * right;
            middle += among * right;
            norm += right * right;
        }
        if norm == 0.0 || self.vector.iter().all(|value| *value == 0.0) {
            return 0.0;
        }
        let (query, middle) = (query / norm.sqrt(), middle / norm.sqrt());
        let lengths = (1.0 - 2.0 * self.along + self.own) * (1.0 - 2.0 * middle + self.own);
        if lengths > 0.0 {
            (query - self.along - middle + self.own) / lengths.sqrt()
        } else {
            0.0
        }
    }
}

/// The ideograph blocks the BERT normalizer sets apart as single tokens.
fn is_ideograph(ch: char) -> bool {
    matches!(
        u32::from(ch),
        0x4E00..=0x9FFF
            | 0x3400..=0x4DBF
            | 0x20000..=0x2A6DF
            | 0x2A700..=0x2B73F
            | 0x2B740..=0x2B81F
            | 0x2B920..=0x2CEAF
            | 0xF900..=0xFAFF
            | 0x2F800..=0x2FA1F
    )
}

fn is_punctuation(ch: char) -> bool {
    ch.is_ascii_punctuation()
        || matches!(
            u32::from(ch),
            0x00A1 | 0x00A7 | 0x00AB | 0x00B6 | 0x00B7 | 0x00BB | 0x00BF
                | 0x2010..=0x2027
                | 0x2030..=0x205E
                | 0x3001..=0x3003
                | 0x3008..=0x3011
                | 0x3014..=0x301F
                | 0x30FB
                | 0xFF01..=0xFF0F
                | 0xFF1A..=0xFF20
                | 0xFF3B..=0xFF40
                | 0xFF5B..=0xFF65
        )
}

/// A tiny model in the publisher's layout, for tests: every word of
/// `subjects[n]` points along axis `n`.
pub fn write_fixture(path: &Path, subjects: &[&[&str]]) -> std::io::Result<()> {
    let mut tokens = vec!["[UNK]".to_string()];
    let mut axes = vec![None];
    for (axis, words) in subjects.iter().enumerate() {
        for word in *words {
            tokens.push((*word).to_string());
            axes.push(Some(axis));
        }
    }
    let vocab = Value::Object(
        tokens
            .iter()
            .enumerate()
            .map(|(id, token)| (token.clone(), Value::from(id as i64)))
            .collect(),
    );
    let tokenizer = Value::object([("model", Value::object([("vocab", vocab)]))]);
    std::fs::write(path.with_file_name("tokenizer.json"), tokenizer.canonical())?;
    let width = subjects.len();
    let mut file = Vec::new();
    for axis in &axes {
        file.extend((0..width).map(|at| if Some(at) == *axis { 127_u8 } else { 0 }));
    }
    file.extend([0; TABLE_TAIL]);
    for _ in &axes {
        file.extend((1.0_f32 / 127.0).to_le_bytes());
    }
    file.extend([0; FILE_TAIL]);
    std::fs::write(path, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> (std::path::PathBuf, Model) {
        let dir = std::env::temp_dir().join(format!("ake-embed-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("model.bin");
        write_fixture(
            &path,
            &[
                &["deploy", "##ment", "部", "署"],
                &["cache", "build"],
                &["."],
            ],
        )
        .expect("fixture");
        let model = Model::load(&path).expect("load");
        (dir, model)
    }

    #[test]
    fn words_split_into_known_pieces_and_ideographs_stand_alone() {
        let (dir, model) = fixture("pieces");
        let mut ids = Vec::new();
        model.ids("Deployment. 部署 nonsense", 16, &mut ids);
        assert_eq!(ids, [1, 2, 7, 3, 4, 0]);
        ids.clear();
        model.ids("deploy cache build", 2, &mut ids);
        assert_eq!(ids, [1, 5]);
        std::fs::remove_dir_all(dir).expect("cleanup");
    }

    #[test]
    fn a_page_is_nearest_to_a_query_on_its_subject_in_any_language() {
        let (dir, model) = fixture("nearest");
        let page = model.page(["ops.deploy", "Deployment"].into_iter(), "build cache");
        let same = similarity(&model.query("部署"), &page);
        let other = similarity(&model.query("cache"), &page);
        assert!(same > other && other > 0.0, "{same} {other}");
        assert_eq!(similarity(&model.query("unrelated"), &page), 0.0);
        assert_eq!(similarity(&[1.0], &page), 0.0);
        std::fs::remove_dir_all(dir).expect("cleanup");
    }

    #[test]
    fn what_all_pages_share_does_not_make_a_text_near_them() {
        // Two subjects on two axes and a third axis every text leans on.
        let page = |subject: [f32; 2]| pack(&[subject[0], subject[1], 1.0]);
        let pages = (0..40)
            .map(|at| page(if at % 2 == 0 { [1.0, 0.0] } else { [0.0, 1.0] }))
            .collect::<Vec<_>>();
        let unit = |vector: [f32; 3]| {
            let norm = vector.iter().map(|value| value * value).sum::<f32>().sqrt();
            vector.map(|value| value / norm)
        };
        let middle = middle(pages.iter().map(Vec::as_slice), 3);
        let none = vec![0.0; 3];

        // A text on neither subject is near every page only by what all share.
        let general = unit([0.0, 0.0, 1.0]);
        assert!(similarity(&general, &pages[0]) > 0.7);
        assert!(Query::new(&general, &middle).similarity(&pages[0]) < 0.2);
        // A text on a subject stays near its pages and leaves the others.
        let first = unit([1.0, 0.0, 1.0]);
        let about = Query::new(&first, &middle);
        assert!(
            about.similarity(&pages[0]) > 0.9,
            "{}",
            about.similarity(&pages[0])
        );
        assert!(about.similarity(&pages[1]) < 0.0);
        // With no middle it is the plain cosine.
        let plain = Query::new(&first, &none).similarity(&pages[1]);
        assert!((plain - similarity(&first, &pages[1])).abs() < 1e-6);
        // Few pages say little about what all share: one page is not
        // taken out of itself.
        let alone = super::middle(pages[..1].iter().map(Vec::as_slice), 3);
        assert!(Query::new(&first, &alone).similarity(&pages[0]) > 0.9);
        assert_eq!(Query::new(&[0.0; 3], &middle).similarity(&pages[0]), 0.0);
        assert_eq!(Query::new(&[1.0], &middle).similarity(&pages[0]), 0.0);
    }

    #[test]
    fn a_table_that_does_not_fit_the_vocabulary_is_refused() {
        let (dir, _) = fixture("misfit");
        let path = dir.join("model.bin");
        let mut bytes = std::fs::read(&path).expect("read");
        bytes.push(0);
        std::fs::write(&path, bytes).expect("write");
        assert!(Model::load(&path).is_err());
        std::fs::remove_dir_all(dir).expect("cleanup");
    }
}
