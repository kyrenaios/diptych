//! The reader's notes, and questions to an AI.

use crate::{Choice, Library, Passage, Problem, Span, Stretch, lock, said, spans};
use diptych_core::notes::{self, Note, Notes, Place, Saved};
use diptych_core::{ask, spans as core};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// A note of the reader's, or one that an AI wrote for them.
#[derive(uniffi::Record, Debug, Clone)]
pub struct Entry {
    pub id: i64,
    /// Where it stands; empty if it is about all of the passage.
    pub place: String,
    pub quote: String,
    /// Empty for a mere underline.
    pub body: String,
    pub model: String,
    /// What it marks. None, if it is about all of the passage or is lost.
    pub marks: Vec<Stretch>,
    /// Its words are not in the text any more.
    pub lost: bool,
}

#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct Exchange {
    pub question: String,
    pub answer: String,
    pub model: String,
    pub mode: String,
}

impl From<Saved> for Exchange {
    fn from(s: Saved) -> Exchange {
        Exchange { question: s.question, answer: s.answer, model: s.model, mode: s.mode }
    }
}

#[derive(uniffi::Object)]
pub struct Notebook {
    notes: Mutex<Notes>,
}

impl Notebook {
    fn all(&self, passage: &Passage, library: &Library) -> Result<Vec<(Note, Place)>, Problem> {
        let work = passage.work();
        lock(&self.notes).on(&passage.page, |name| lock(&library.texts).has(&work, name)).map_err(said)
    }
}

#[uniffi::export]
impl Notebook {
    #[uniffi::constructor]
    pub fn open(path: &str) -> Result<Arc<Self>, Problem> {
        Ok(Arc::new(Notebook { notes: Mutex::new(Notes::open(Path::new(path)).map_err(said)?) }))
    }

    pub fn on(&self, passage: &Passage, library: &Library) -> Result<Vec<Entry>, Problem> {
        let entry = |(note, place): (Note, Place)| {
            let (number, marks) = match &place {
                Place::At(spot) => (notes::number(&passage.page, spot), passage.stretches(spot)),
                Place::Lost => (note.place.clone(), Vec::new()),
                Place::Passage => (String::new(), Vec::new()),
            };
            Entry { id: note.id, place: number, quote: note.quote, body: note.body, model: note.model, marks, lost: place == Place::Lost }
        };
        Ok(self.all(passage, library)?.into_iter().map(entry).collect())
    }

    /// Keep a new note on these words, or on all of the passage. Without a body
    /// it is an underline.
    pub fn add(&self, passage: &Passage, on: Option<Choice>, body: &str, model: &str) -> Result<i64, Problem> {
        let spot = match &on {
            Some(choice) => Some(passage.spot(choice).ok_or_else(|| said("There are no words there."))?),
            None => None,
        };
        lock(&self.notes).keep(&Note::on(&passage.page, spot.as_ref(), body, model)).map_err(said)
    }

    /// Write another body for a note of this passage.
    pub fn rewrite(&self, passage: &Passage, library: &Library, id: i64, body: &str) -> Result<(), Problem> {
        let (mut note, _) = self.all(passage, library)?.into_iter().find(|(n, _)| n.id == id).ok_or_else(|| said("The note is gone."))?;
        note.body = body.into();
        lock(&self.notes).keep(&note).map_err(said)?;
        Ok(())
    }

    pub fn delete(&self, id: i64) -> Result<(), Problem> {
        lock(&self.notes).delete(id).map_err(said)
    }

    pub fn saved(&self, passage: &Passage) -> Result<Vec<Exchange>, Problem> {
        Ok(lock(&self.notes).saved(&passage.page).map_err(said)?.into_iter().map(Exchange::from).collect())
    }

    pub fn save(&self, passage: &Passage, e: Exchange) -> Result<(), Problem> {
        let saved = Saved { question: e.question, answer: e.answer, model: e.model, mode: e.mode };
        lock(&self.notes).save(&passage.page, &saved).map_err(said)
    }

    pub fn forget(&self, passage: &Passage, question: &str) -> Result<(), Problem> {
        lock(&self.notes).forget(&passage.page, question).map_err(said)
    }
}

/// What goes to the AI.
#[derive(uniffi::Record, Debug, Clone)]
pub struct Prompt {
    pub system: String,
    pub input: String,
}

#[derive(uniffi::Enum, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Heading,
    Item,
    Quote,
    Text,
}

#[derive(uniffi::Record, Debug, Clone)]
pub struct Block {
    pub kind: Kind,
    pub spans: Vec<Span>,
}

/// A note that the AI proposes.
#[derive(uniffi::Record, Debug, Clone)]
pub struct Proposal {
    pub place: String,
    pub body: String,
    /// What it is about, if that is in the passage.
    pub on: Option<Choice>,
}

#[derive(uniffi::Record, Debug, Clone)]
pub struct Answer {
    pub blocks: Vec<Block>,
    /// How many places of the passage it cites.
    pub cited: u32,
    /// Those that are not there.
    pub unknown: Vec<String>,
    pub proposals: Vec<Proposal>,
    /// There were notes in it that could not be read.
    pub garbled: bool,
}

/// The names of the ways to answer.
#[uniffi::export]
pub fn modes() -> Vec<String> {
    ask::MODES.iter().map(|(name, _)| name.to_string()).collect()
}

#[uniffi::export]
impl Passage {
    pub fn prompt(&self, mode: u32, earlier: Vec<Exchange>, question: &str) -> Prompt {
        let earlier: Vec<(String, String)> = earlier.into_iter().map(|e| (e.question, e.answer)).collect();
        let (system, input) = ask::prompt(&self.page, mode as usize, &earlier, question);
        Prompt { system, input }
    }

    /// An answer as it came, for the screen.
    pub fn answer(&self, markdown: &str) -> Answer {
        let (text, proposals) = notes::proposals(markdown);
        let answer = core::answer(&text, |place| self.page.find(place).is_some());
        let kind = |k| match k {
            core::Kind::Heading => Kind::Heading,
            core::Kind::Item => Kind::Item,
            core::Kind::Quote => Kind::Quote,
            core::Kind::Text => Kind::Text,
        };
        let garbled = proposals.is_err();
        let proposals = proposals.unwrap_or_default().into_iter().map(|p| {
            let on = p.spot(&self.page).and_then(|spot| self.choice(&spot));
            Proposal { place: p.place, body: p.body, on }
        });
        Answer {
            proposals: proposals.collect(),
            blocks: answer.blocks.into_iter().map(|b| Block { kind: kind(b.kind), spans: spans(b.spans) }).collect(),
            cited: answer.cited as u32,
            unknown: answer.unknown,
            garbled,
        }
    }
}
