//! The dictionaries.

use crate::{Problem, Span, lock, said, spans};
use diptych_core::dictionary::{self, Dictionary};
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(uniffi::Record, Debug, Clone)]
pub struct Lemma {
    pub entry: i64,
    pub head: String,
    pub gloss: String,
    pub parses: Vec<String>,
}

#[derive(uniffi::Record, Debug, Clone)]
pub struct Found {
    pub lemmas: Vec<Lemma>,
    /// Only the letters are the same, not the accents.
    pub loosely: bool,
}

#[derive(uniffi::Record, Debug, Clone)]
pub struct Sense {
    pub level: u32,
    pub label: String,
    pub spans: Vec<Span>,
}

#[derive(uniffi::Object)]
pub struct Lexicon {
    dictionary: Mutex<Dictionary>,
}

#[uniffi::export]
impl Lexicon {
    #[uniffi::constructor]
    pub fn open(path: &str) -> Result<Arc<Self>, Problem> {
        Ok(Arc::new(Lexicon { dictionary: Mutex::new(Dictionary::open_packed(Path::new(path)).map_err(said)?) }))
    }

    pub fn about(&self, key: &str) -> Option<String> {
        lock(&self.dictionary).about(key)
    }

    /// What a word as it stands in the text may come from.
    pub fn find(&self, word: &str, greek: bool) -> Result<Found, Problem> {
        let Some(word) = dictionary::word(word) else { return Ok(Found { lemmas: Vec::new(), loosely: false }) };
        let found = lock(&self.dictionary).find(&word, greek).map_err(said)?;
        let lemma = |l: dictionary::Lemma| Lemma { entry: l.entry, head: l.head, gloss: l.gloss, parses: l.parses };
        Ok(Found { lemmas: found.lemmas.into_iter().map(lemma).collect(), loosely: found.loosely })
    }

    pub fn entry(&self, greek: bool, entry: i64) -> Vec<Sense> {
        let senses = lock(&self.dictionary).entry(greek, entry);
        senses.into_iter().map(|s| Sense { level: s.level as u32, label: s.label, spans: spans(s.spans) }).collect()
    }
}
