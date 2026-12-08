//! The embedded UD English-EWT averaged-perceptron POS tagger.
//!
//! The model is a compact binary file produced by `training/train_tagger.py`.
//! It stores FNV-1a hashes of feature names and sparse f32 class weights.  The
//! feature extractor below intentionally mirrors the trainer; it consumes the
//! caller's tokens directly and never joins or re-splits them.

use std::collections::HashMap;

const MODEL: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../vendor/ewt-tagger/model.bin"
));
const MAGIC: &[u8] = b"SLOPPOS1";
const FNV_OFFSET: u64 = 14695981039346656037;
const FNV_PRIME: u64 = 1099511628211;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CoarseTag {
    Noun,
    Verb,
    Adj,
    Adv,
    Other,
}

pub(crate) fn coarse_tag(tag: &str) -> CoarseTag {
    match tag {
        "NN" | "NNS" | "NNP" | "NNPS" => CoarseTag::Noun,
        "VB" | "VBD" | "VBG" | "VBN" | "VBP" | "VBZ" => CoarseTag::Verb,
        "JJ" | "JJR" | "JJS" => CoarseTag::Adj,
        "RB" | "RBR" | "RBS" | "WRB" => CoarseTag::Adv,
        _ => CoarseTag::Other,
    }
}

#[derive(Clone, Debug)]
pub(crate) struct PosInputToken {
    pub(crate) text: String,
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) word: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct PosToken {
    pub(crate) tag: String,
    pub(crate) coarse: CoarseTag,
}

struct Model {
    classes: Vec<String>,
    weights: HashMap<u64, Vec<(u16, f32)>>,
}

impl Model {
    fn load() -> Self {
        let mut reader = Reader {
            bytes: MODEL,
            offset: 0,
        };
        assert_eq!(reader.take(MAGIC.len()), MAGIC, "invalid POS model magic");
        let class_count = reader.u16() as usize;
        let mut classes = Vec::with_capacity(class_count);
        for _ in 0..class_count {
            let length = reader.u8() as usize;
            classes.push(reader.string(length));
        }
        let feature_count = reader.u32() as usize;
        let mut weights = HashMap::with_capacity(feature_count);
        for _ in 0..feature_count {
            let feature = reader.u64();
            let weight_count = reader.u16() as usize;
            let mut values = Vec::with_capacity(weight_count);
            for _ in 0..weight_count {
                let class = reader.u16();
                let weight = reader.f32();
                assert!(
                    (class as usize) < classes.len(),
                    "POS model class id out of range"
                );
                values.push((class, weight));
            }
            assert!(
                weights.insert(feature, values).is_none(),
                "duplicate POS feature"
            );
        }
        assert_eq!(reader.offset, MODEL.len(), "trailing bytes in POS model");
        Self { classes, weights }
    }

    fn predict(&self, features: &[String]) -> String {
        let mut scores = vec![0.0f32; self.classes.len()];
        for feature in features {
            let hash = fnv1a(feature);
            if let Some(values) = self.weights.get(&hash) {
                for &(class, weight) in values {
                    scores[class as usize] += weight;
                }
            }
        }
        let mut best = 0;
        for class in 1..scores.len() {
            // Keep the first class on ties, matching Python's stable max over
            // the sorted class list used by the trainer.
            if scores[class] > scores[best] {
                best = class;
            }
        }
        self.classes[best].clone()
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, length: usize) -> &'a [u8] {
        let end = self.offset + length;
        let value = self
            .bytes
            .get(self.offset..end)
            .expect("truncated POS model");
        self.offset = end;
        value
    }

    fn u8(&mut self) -> u8 {
        self.take(1)[0]
    }

    fn u16(&mut self) -> u16 {
        u16::from_le_bytes(self.take(2).try_into().unwrap())
    }

    fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.take(4).try_into().unwrap())
    }

    fn u64(&mut self) -> u64 {
        u64::from_le_bytes(self.take(8).try_into().unwrap())
    }

    fn f32(&mut self) -> f32 {
        f32::from_le_bytes(self.take(4).try_into().unwrap())
    }

    fn string(&mut self, length: usize) -> String {
        String::from_utf8(self.take(length).to_vec()).expect("invalid UTF-8 in POS model")
    }
}

fn fnv1a(value: &str) -> u64 {
    value.as_bytes().iter().fold(FNV_OFFSET, |hash, &byte| {
        (hash ^ byte as u64).wrapping_mul(FNV_PRIME)
    })
}

fn word_shape(word: &str) -> String {
    let mut shape = String::new();
    let mut last = None;
    for character in word.chars() {
        let current = if character.is_uppercase() {
            'X'
        } else if character.is_lowercase() {
            'x'
        } else if character.is_numeric() {
            'd'
        } else {
            character
        };
        if Some(current) != last {
            shape.push(current);
            last = Some(current);
        }
    }
    shape
}

fn shape_short(word: &str) -> String {
    word.chars()
        .map(|character| {
            if character.is_uppercase() {
                'X'
            } else if character.is_lowercase() {
                'x'
            } else if character.is_numeric() {
                'd'
            } else {
                character
            }
        })
        .take(12)
        .collect()
}

fn lower(word: &str) -> String {
    word.to_lowercase()
}

fn suffix(word: &str, length: usize) -> String {
    let chars: Vec<char> = word.chars().collect();
    chars[chars.len().saturating_sub(length)..].iter().collect()
}

fn prefix(word: &str, length: usize) -> String {
    word.chars().take(length).collect()
}

fn token_features(tokens: &[PosInputToken], tags: &[String], index: usize) -> Vec<String> {
    let word = &tokens[index].text;
    let lower_word = lower(word);
    let prev = tags
        .get(index.wrapping_sub(1))
        .map(String::as_str)
        .filter(|_| index > 0)
        .unwrap_or("-BOS-");
    let prev2 = tags
        .get(index.wrapping_sub(2))
        .map(String::as_str)
        .filter(|_| index > 1)
        .unwrap_or("-BOS2-");
    let prev_word = index
        .checked_sub(1)
        .and_then(|i| tokens.get(i))
        .map(|token| lower(&token.text))
        .unwrap_or_else(|| "-BOS-".to_string());
    let prev2_word = index
        .checked_sub(2)
        .and_then(|i| tokens.get(i))
        .map(|token| lower(&token.text))
        .unwrap_or_else(|| "-BOS2-".to_string());
    let next_word = tokens
        .get(index + 1)
        .map(|token| lower(&token.text))
        .unwrap_or_else(|| "-EOS-".to_string());
    let next2_word = tokens
        .get(index + 2)
        .map(|token| lower(&token.text))
        .unwrap_or_else(|| "-EOS2-".to_string());

    let mut features = vec![
        "bias".to_string(),
        format!("w={word}"),
        format!("l={lower_word}"),
        format!("p1={}", prefix(&lower_word, 1)),
        format!("p2={}", prefix(&lower_word, 2)),
        format!("p3={}", prefix(&lower_word, 3)),
        format!("s1={}", suffix(&lower_word, 1)),
        format!("s2={}", suffix(&lower_word, 2)),
        format!("s3={}", suffix(&lower_word, 3)),
        format!("shape={}", word_shape(word)),
        format!("shape-short={}", shape_short(word)),
        format!("prev={prev}"),
        format!("prev2={prev2}"),
        format!("prevword={prev_word}"),
        format!("prev2word={prev2_word}"),
        format!("nextword={next_word}"),
        format!("next2word={next2_word}"),
        format!("nextsuffix2={}", suffix(&next_word, 2)),
        format!("nextsuffix3={}", suffix(&next_word, 3)),
        format!("prevtag-word={prev}:{lower_word}"),
        format!("prev2tag-prevtag={prev2}:{prev}"),
        format!("prevtag-suffix3={prev}:{}", suffix(&lower_word, 3)),
    ];
    if word.chars().all(|c| c.is_numeric()) {
        features.push("isdigit".to_string());
    }
    if word.chars().any(|c| c.is_numeric()) {
        features.push("has-digit".to_string());
    }
    if word.contains(['-', '–', '—']) {
        features.push("hyphen".to_string());
    }
    if word.chars().next().is_some_and(char::is_uppercase) {
        features.push("initial-upper".to_string());
    }
    if word.chars().any(char::is_uppercase)
        && word.chars().any(char::is_alphabetic)
        && word.chars().all(|c| !c.is_alphabetic() || c.is_uppercase())
    {
        features.push("all-upper".to_string());
    }
    if !word.is_empty() && word.chars().all(char::is_alphabetic) {
        features.push("alpha".to_string());
    }
    if word
        .chars()
        .any(|c| !c.is_alphanumeric() && !"'-–—".contains(c))
    {
        features.push("punct".to_string());
    }
    features
}

pub(crate) struct PosTagger {
    model: Model,
}

impl PosTagger {
    pub(crate) fn new() -> Self {
        Self {
            model: Model::load(),
        }
    }

    pub(crate) fn tag(&self, tokens: &[PosInputToken]) -> Vec<PosToken> {
        let mut tags = Vec::with_capacity(tokens.len());
        for index in 0..tokens.len() {
            let tag = self.model.predict(&token_features(tokens, &tags, index));
            tags.push(tag);
        }
        tags.into_iter()
            .map(|tag| PosToken {
                coarse: coarse_tag(&tag),
                tag,
            })
            .collect()
    }
}
