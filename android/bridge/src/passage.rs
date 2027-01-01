//! The library, and a passage on the screen.

use crate::{Problem, lock, said, to_chars, to_utf16};
use diptych_core::notes::{self, Piece, Spot};
use diptych_core::page::{Bit, Page};
use diptych_core::texts::Texts;
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(uniffi::Enum, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Source,
    Translation,
}

impl From<Side> for notes::Side {
    fn from(side: Side) -> Self {
        match side {
            Side::Source => notes::Side::Source,
            Side::Translation => notes::Side::Translation,
        }
    }
}

impl From<notes::Side> for Side {
    fn from(side: notes::Side) -> Self {
        match side {
            notes::Side::Source => Side::Source,
            notes::Side::Translation => Side::Translation,
        }
    }
}

#[derive(uniffi::Record, Debug, Clone)]
pub struct Work {
    /// Its URN, by which its passages are asked for.
    pub id: String,
    pub title: String,
    pub summary: String,
}

#[derive(uniffi::Record, Debug, Clone)]
pub struct Author {
    /// Tells the author from all others.
    pub key: String,
    pub name: String,
    pub about: String,
    pub greek: bool,
    pub works: Vec<Work>,
}

/// Where a passage is from.
#[derive(uniffi::Record, Debug, Clone)]
pub struct Source {
    pub edition: String,
    pub translator: String,
    pub licence: String,
    pub accessed: String,
    pub url: String,
}

/// The file of the texts.
#[derive(uniffi::Object)]
pub struct Library {
    pub(crate) texts: Mutex<Texts>,
}

#[uniffi::export]
impl Library {
    #[uniffi::constructor]
    pub fn open(path: &str) -> Result<Arc<Self>, Problem> {
        Ok(Arc::new(Library { texts: Mutex::new(Texts::open(Path::new(path)).map_err(said)?) }))
    }

    /// The day the file was made, its licence, and so on.
    pub fn about(&self, key: &str) -> Option<String> {
        lock(&self.texts).about(key)
    }

    /// How many passages there are.
    pub fn count(&self) -> i64 {
        lock(&self.texts).count()
    }

    /// The authors with the works that there is something of to read.
    pub fn authors(&self) -> Result<Vec<Author>, Problem> {
        let texts = lock(&self.texts);
        // The shelves have short names, and some works with no translation
        let work = |w: diptych_core::page::Work| {
            let id = texts.first(&w.id)?.rsplit_once(':')?.0.to_string();
            Some(Work { id, title: w.title, summary: w.summary })
        };
        let authors = texts.authors().map_err(said)?.into_iter().map(|a| Author {
            key: a.key(),
            greek: a.works.iter().any(|w| w.id.starts_with("tlg")),
            name: a.name,
            about: a.about,
            works: a.works.into_iter().filter_map(work).collect(),
        });
        Ok(authors.filter(|a| !a.works.is_empty()).collect())
    }

    /// The names of the passages of a work, in their order.
    pub fn passages(&self, work: &str) -> Result<Vec<String>, Problem> {
        lock(&self.texts).passages(work).map_err(said)
    }

    pub fn passage(&self, work: &str, name: &str) -> Result<Option<Arc<Passage>>, Problem> {
        let page = lock(&self.texts).page(work, name).map_err(said)?;
        Ok(page.filter(|p| !p.rows.is_empty()).map(|page| Arc::new(Passage { page })))
    }

    pub fn source(&self, work: &str, name: &str) -> Option<Source> {
        let s = lock(&self.texts).source(work, name)?;
        let url = lock(&self.texts).page(work, name).ok()??.urn.replace('#', "%23");
        Some(Source {
            edition: s.edition,
            translator: s.translator,
            licence: s.licence,
            accessed: s.accessed,
            url: format!("https://reader.humanitext.ai/en/read/{url}"),
        })
    }
}

/// A number within a side: of a line or section, or of a note.
#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct Number {
    pub start: u32,
    pub end: u32,
    pub note: bool,
}

/// A side of a line, as it is shown.
#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct Shown {
    pub text: String,
    pub numbers: Vec<Number>,
}

#[derive(uniffi::Record, Debug, Clone)]
pub struct Line {
    pub number: String,
    /// The number is always to be seen, and not only when the line is chosen.
    pub always: bool,
    pub indent: bool,
    pub source: Shown,
    pub translation: Shown,
}

/// A note that came with the text.
#[derive(uniffi::Record, Debug, Clone)]
pub struct Remark {
    pub place: String,
    pub lemma: String,
    pub body: String,
}

/// Whole words of one side, from a line to the same or a later one.
#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct Choice {
    pub side: Side,
    pub from_row: u32,
    pub from: u32,
    pub to_row: u32,
    /// After the last character.
    pub to: u32,
    /// A line of the page to a line.
    pub text: String,
    pub count: u32,
    /// The number of its place: 1.1, or 1.1–1.5.
    pub place: String,
}

/// A part of one line that is marked.
#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct Stretch {
    pub row: u32,
    pub side: Side,
    pub start: u32,
    pub end: u32,
}

#[derive(uniffi::Object)]
pub struct Passage {
    pub(crate) page: Page,
}

fn shown(bits: &[Bit]) -> Shown {
    let (mut text, mut numbers, mut at) = (String::new(), Vec::new(), 0);
    for piece in notes::pieces(bits) {
        let (add, number) = match piece {
            Piece::Text(t) => (t.to_string(), None),
            Piece::Marker(m) => (format!(" {m} "), Some(false)),
            Piece::Note(n) => (n.to_string(), Some(true)),
        };
        let end = at + add.encode_utf16().count() as u32;
        if let Some(note) = number {
            numbers.push(Number { start: at, end, note });
        }
        text.push_str(&add);
        at = end;
    }
    Shown { text, numbers }
}

impl Passage {
    fn bits(&self, row: usize, side: notes::Side) -> Option<&[Bit]> {
        let row = self.page.rows.get(row)?;
        Some(if side == notes::Side::Source { &row.source } else { &row.translation })
    }

    /// The spot of words that were chosen.
    pub(crate) fn spot(&self, c: &Choice) -> Option<Spot> {
        let side = c.side.into();
        let at = |row: u32, at: u32| Some((row as usize, to_chars(&shown(self.bits(row as usize, side)?).text, at)));
        notes::words_over(&self.page, side, at(c.from_row, c.from)?, at(c.to_row, c.to)?)
    }

    /// Where a spot is on the screen.
    pub(crate) fn stretches(&self, spot: &Spot) -> Vec<Stretch> {
        let part = |row: usize| {
            let bits = self.bits(row, spot.side)?;
            let (all, length) = (shown(bits).text, notes::text(bits).chars().count());
            let words = if spot.lines > 0 { 0..length } else { spot.part(row)? };
            let (from, to) = (words.start.min(length), words.end.min(length));
            (from < to).then(|| Stretch {
                row: row as u32,
                side: spot.side.into(),
                start: to_utf16(&all, notes::in_shown(bits, from, false)),
                end: to_utf16(&all, notes::in_shown(bits, to, true)),
            })
        };
        (spot.row..=spot.last()).filter_map(part).collect()
    }

    pub(crate) fn choice(&self, spot: &Spot) -> Option<Choice> {
        let all = self.stretches(spot);
        let (first, last) = (all.first()?, all.last()?);
        let text = if spot.lines > 0 {
            let line = |row| Some(notes::text(self.bits(row, spot.side)?).trim().to_string());
            (spot.row..=spot.last()).filter_map(line).collect::<Vec<_>>().join("\n")
        } else {
            spot.quote(&self.page)
        };
        Some(Choice {
            side: spot.side.into(),
            from_row: first.row,
            from: first.start,
            to_row: last.row,
            to: last.end,
            count: text.split_whitespace().count() as u32,
            place: notes::number(&self.page, spot),
            text,
        })
    }
}

#[uniffi::export]
impl Passage {
    pub fn author(&self) -> String {
        self.page.author.clone()
    }

    pub fn title(&self) -> String {
        self.page.title.clone()
    }

    pub fn summary(&self) -> String {
        self.page.summary.clone()
    }

    /// The work, as the library knows it.
    pub fn work(&self) -> String {
        notes::address(&self.page).0.into()
    }

    /// Its name within the work: 1.1-1.69.
    pub fn name(&self) -> String {
        notes::address(&self.page).1.into()
    }

    pub fn greek(&self) -> bool {
        self.page.greek
    }

    pub fn verse(&self) -> bool {
        self.page.verse
    }

    pub fn lines(&self) -> Vec<Line> {
        let line = |(i, row): (usize, &diptych_core::page::Row)| {
            let (number, always) = self.page.margin(i);
            Line { number, always, indent: row.indent, source: shown(&row.source), translation: shown(&row.translation) }
        };
        self.page.rows.iter().enumerate().map(line).collect()
    }

    /// The notes that came with the text.
    pub fn remarks(&self) -> Vec<Remark> {
        self.page.notes.iter().map(|n| Remark { place: n.place.clone(), lemma: n.lemma.clone(), body: n.body.clone() }).collect()
    }

    /// The line that a reference points to.
    pub fn find(&self, reference: &str) -> Option<u32> {
        self.page.find(reference).map(|row| row as u32)
    }

    /// The whole words between two letters, in whichever order, both with.
    pub fn choose(&self, side: Side, row: u32, at: u32, other_row: u32, other_at: u32) -> Option<Choice> {
        let (a, b) = ((row, at).min((other_row, other_at)), (row, at).max((other_row, other_at)));
        let of = side.into();
        let letter = |(row, at): (u32, u32)| Some((row as usize, to_chars(&shown(self.bits(row as usize, of)?).text, at)));
        let (from, to) = (letter(a)?, letter(b)?);
        self.choice(&notes::words_over(&self.page, of, from, (to.0, to.1 + 1))?)
    }

    /// Whole lines of the original.
    pub fn choose_lines(&self, from: u32, to: u32) -> Option<Choice> {
        let last = self.page.rows.len().checked_sub(1)?;
        self.choice(&Spot::lines((from as usize).min(last), (to as usize).min(last)))
    }
}
