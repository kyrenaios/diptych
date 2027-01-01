//! The reader's own: notes on the text, and questions kept with their
//! answers. In a file apart from the pages, which can be fetched again.

use crate::page::{Bit, Page};
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::ops::Range;
use std::path::Path;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Source,
    Translation,
}

/// A part of the page on the screen: words in a side of a row, or from one row
/// to another, or whole rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spot {
    pub row: usize,
    /// How many rows; none for words.
    pub lines: usize,
    pub side: Side,
    /// How many rows after the first the words go on for.
    pub across: usize,
    /// The characters in the text of the side: they start in the first row, and
    /// end in the last.
    pub words: Range<usize>,
}

impl Spot {
    pub fn lines(from: usize, to: usize) -> Spot {
        Spot { row: from.min(to), lines: from.abs_diff(to) + 1, side: Side::Source, across: 0, words: 0..0 }
    }

    pub fn has_row(&self, row: usize) -> bool {
        (self.row..=self.last()).contains(&row)
    }

    /// Its last row.
    pub fn last(&self) -> usize {
        self.row + self.across.max(self.lines.saturating_sub(1))
    }

    /// Which characters of this row are of its words: to the end of the row
    /// where they go on in the next.
    pub fn part(&self, row: usize) -> Option<Range<usize>> {
        if self.lines > 0 || !self.has_row(row) {
            return None;
        }
        let from = if row == self.row { self.words.start } else { 0 };
        let to = if row == self.last() { self.words.end } else { usize::MAX };
        Some(from..to)
    }

    /// What its words are, a line for each row.
    pub fn quote(&self, page: &Page) -> String {
        let part = |row: usize| {
            let Range { start, end } = self.part(row)?;
            Some(side(page, row, self.side).chars().skip(start).take(end.saturating_sub(start)).collect::<String>().trim().to_string())
        };
        (self.row..=self.last()).filter_map(part).collect::<Vec<_>>().join("\n")
    }
}

/// Where a note stands in the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// It is about all of the passage.
    Passage,
    At(Spot),
    /// Its words are not in the text any more.
    Lost,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// 0 before it is kept.
    pub id: i64,
    pub work: String,
    pub passage: String,
    /// The last number at or before its row, and how many rows after it.
    pub place: String,
    pub after: usize,
    /// For words, none; or how many rows they are in, if in more than one.
    pub lines: usize,
    pub side: Side,
    /// Where its words were in the first row, and what they are: a line for each
    /// row.
    pub at: usize,
    pub quote: String,
    /// Empty for a mere underline.
    pub body: String,
    /// The model that wrote it; empty for the reader.
    pub model: String,
}

/// A question kept with its answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub question: String,
    pub answer: String,
    pub model: String,
    pub mode: String,
}

/// What a side of a row shows: its text, and the numbers in it.
pub enum Piece<'a> {
    Text(&'a str),
    Marker(&'a str),
    Note(&'a str),
}

/// The pieces of a side, without the number that goes in the margin.
pub fn pieces(bits: &[Bit]) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let mut started = false;
    for bit in bits {
        match bit {
            Bit::Text(t) => {
                out.push(Piece::Text(if started { t } else { t.trim_start() }));
                started = true;
            }
            Bit::Marker(m) if started => out.push(Piece::Marker(m)),
            Bit::Marker(_) => {}
            Bit::Note(n) => out.push(Piece::Note(n)),
        }
    }
    out
}

/// The text of a side, without the numbers in it.
pub fn text(bits: &[Bit]) -> String {
    let texts = pieces(bits).into_iter().map(|p| if let Piece::Text(t) = p { t } else { "" });
    texts.collect()
}

/// From a character of a side as it is shown, to that of its text.
pub fn in_text(bits: &[Bit], shown: usize) -> usize {
    let (mut left, mut at) = (shown, 0);
    for piece in pieces(bits) {
        let (width, counts) = match piece {
            Piece::Text(t) => (t.chars().count(), true),
            // With a space on each side
            Piece::Marker(m) => (m.chars().count() + 2, false),
            Piece::Note(n) => (n.chars().count(), false),
        };
        if left <= width {
            return if counts { at + left } else { at };
        }
        left -= width;
        at += if counts { width } else { 0 };
    }
    at
}

/// The other way: from a character of the text of a side to where it is shown.
/// With `end`, it is the end of something, which stays before a number.
pub fn in_shown(bits: &[Bit], at: usize, end: bool) -> usize {
    let (mut text, mut shown) = (0, 0);
    for piece in pieces(bits) {
        match piece {
            Piece::Text(t) => {
                let width = t.chars().count();
                if at < text + width || (end && at == text + width) {
                    return shown + at - text;
                }
                text += width;
                shown += width;
            }
            Piece::Marker(m) => shown += m.chars().count() + 2,
            Piece::Note(n) => shown += n.chars().count(),
        }
    }
    shown
}

fn side(page: &Page, row: usize, side: Side) -> String {
    page.rows.get(row).map_or(String::new(), |r| text(if side == Side::Source { &r.source } else { &r.translation }))
}

/// Its letters to compare, each with the character it comes from: whatever
/// the case, the spaces, the kind of apostrophe, and a grave or an acute.
fn fold(text: &str) -> Vec<(char, usize)> {
    let mut out: Vec<(char, usize)> = Vec::new();
    for (i, c) in text.chars().enumerate() {
        if c.is_whitespace() {
            if out.last().is_some_and(|l| l.0 != ' ') {
                out.push((' ', i));
            }
            continue;
        }
        for c in c.to_lowercase().nfd() {
            let c = match c {
                'ʼ' | '’' | '᾽' | '᾿' => '\'',
                '\u{300}' => '\u{301}',
                'ς' => 'σ',
                c => c,
            };
            out.push((c, i));
        }
    }
    while out.last().is_some_and(|l| l.0 == ' ') {
        out.pop();
    }
    out
}

/// Where `quote` stands in `text`, in characters.
fn places(text: &str, quote: &str) -> Vec<Range<usize>> {
    let (hay, needle) = (fold(text), fold(quote));
    if needle.is_empty() || needle.len() > hay.len() {
        return Vec::new();
    }
    (0..=hay.len() - needle.len())
        .filter(|&i| {
            let end = i + needle.len();
            hay[i..end].iter().map(|h| h.0).eq(needle.iter().map(|n| n.0))
                // No letter without its accents
                && !is_combining_mark(hay[i].0)
                && !hay.get(end).is_some_and(|h| is_combining_mark(h.0))
        })
        .map(|i| hay[i].1..hay[i + needle.len() - 1].1 + 1)
        .collect()
}

/// The words chosen in a side of a row, if there are any: `shown` counts the
/// characters on the screen.
pub fn words(page: &Page, row: usize, of: Side, shown: Range<usize>) -> Option<Spot> {
    let bits = &page.rows.get(row)?;
    let bits = if of == Side::Source { &bits.source } else { &bits.translation };
    let (mut start, mut end) = (in_text(bits, shown.start), in_text(bits, shown.end));
    let chars: Vec<char> = text(bits).chars().collect();
    while start < end && chars[start].is_whitespace() {
        start += 1;
    }
    while end > start && chars[end - 1].is_whitespace() {
        end -= 1;
    }
    // Whole words, wherever in them the pointer was
    let letter = |c: &char| c.is_alphabetic() || is_combining_mark(*c);
    if start < end && letter(&chars[start]) {
        while start > 0 && letter(&chars[start - 1]) {
            start -= 1;
        }
    }
    while end > start && letter(&chars[end - 1]) && chars.get(end).is_some_and(letter) {
        end += 1;
    }
    // The apostrophe of an elision may be left out of the selection
    if of == Side::Source && end > start && chars.get(end).is_some_and(|c| matches!(c, 'ʼ' | '’' | '᾽' | '᾿')) {
        end += 1;
    }
    let any = chars.get(start..end)?.iter().any(|c| c.is_alphabetic());
    any.then_some(Spot { row, lines: 0, side: of, across: 0, words: start..end })
}

/// The same for words from one row to another, whichever comes first: each end
/// is a row and a character shown there.
pub fn words_over(page: &Page, of: Side, one: (usize, usize), other: (usize, usize)) -> Option<Spot> {
    let (from, to) = (one.min(other), one.max(other));
    if from.0 == to.0 {
        return words(page, from.0, of, from.1..to.1);
    }
    let part = |row: usize| {
        let start = if row == from.0 { from.1 } else { 0 };
        let end = if row == to.0 { to.1 } else { usize::MAX };
        words(page, row, of, start..end)
    };
    // A row may have no words on its part, or on this side
    let first = (from.0..=to.0).find_map(part)?;
    let last = (from.0..=to.0).rev().find_map(part)?;
    let across = last.row - first.row;
    Some(Spot { across, words: first.words.start..last.words.end, ..first })
}

/// The number shown for a spot: 1.1, or 1.1–1.5.
pub fn number(page: &Page, spot: &Spot) -> String {
    let of = |row: usize| page.rows[..=row.min(page.rows.len() - 1)].iter().rev().find_map(|r| r.markers().next()).unwrap_or_default();
    let (from, to) = (of(spot.row), of(spot.last()));
    if from == to { from.into() } else { format!("{from}–{to}") }
}

pub fn address(page: &Page) -> (&str, &str) {
    page.urn.rsplit_once(':').unwrap_or((&page.urn, ""))
}

impl Note {
    /// A note on `spot`, or on all of the passage.
    pub fn on(page: &Page, spot: Option<&Spot>, body: &str, model: &str) -> Note {
        let (work, passage) = address(page);
        let mut note = Note {
            id: 0,
            work: work.into(),
            passage: passage.into(),
            place: String::new(),
            after: 0,
            lines: 0,
            side: Side::Source,
            at: 0,
            quote: String::new(),
            body: body.into(),
            model: model.into(),
        };
        let Some(spot) = spot else { return note };
        // A number may come twice: only its first place can be found again
        let near = (0..=spot.row).rev().find_map(|r| {
            let marker = page.rows.get(r)?.markers().find(|m| page.find(m) == Some(r))?;
            Some((marker.to_string(), spot.row - r))
        });
        (note.place, note.after) = near.unwrap_or((String::new(), spot.row));
        (note.lines, note.side) = (spot.lines, spot.side);
        let line = side(page, spot.row, spot.side);
        if spot.lines > 0 {
            note.quote = line.trim().into();
        } else {
            note.at = spot.words.start;
            note.quote = spot.quote(page);
            note.lines = if spot.across > 0 { spot.across + 1 } else { 0 };
        }
        note
    }

    /// Where it is in the page: at its number, or where its words have gone.
    pub fn place(&self, page: &Page) -> Place {
        if self.lines == 0 && self.quote.is_empty() {
            return Place::Passage;
        }
        let base = if self.place.is_empty() { Some(0) } else { page.find(&self.place) };
        let home = base.map(|b| b + self.after);
        let mut rows: Vec<usize> = (0..page.rows.len()).collect();
        rows.sort_by_key(|r| home.map_or(*r, |h| r.abs_diff(h)));
        let over: Vec<&str> = self.quote.split('\n').collect();
        for row in rows {
            let line = side(page, row, self.side);
            if over.len() > 1 {
                if let Some(words) = self.goes_on(page, row, &over) {
                    return Place::At(Spot { row, lines: 0, side: self.side, across: over.len() - 1, words });
                }
            } else if self.lines > 0 {
                // An untranslated or empty line has only its number
                if fold(&line).iter().map(|f| f.0).eq(fold(&self.quote).iter().map(|f| f.0)) {
                    let lines = self.lines.min(page.rows.len() - row);
                    return Place::At(Spot { row, lines, side: self.side, across: 0, words: 0..0 });
                }
            } else if let Some(words) = places(&line, &self.quote).into_iter().min_by_key(|w| w.start.abs_diff(self.at)) {
                return Place::At(Spot { row, lines: 0, side: self.side, across: 0, words });
            }
        }
        Place::Lost
    }

    /// Whether these are the words from the end of a row, over those between, to
    /// the start of another. Where they start and end.
    fn goes_on(&self, page: &Page, row: usize, over: &[&str]) -> Option<Range<usize>> {
        let last = row + over.len() - 1;
        if last >= page.rows.len() {
            return None;
        }
        let bare = |text: &str| fold(text).into_iter().map(|f| f.0).collect::<Vec<_>>();
        if !(1..over.len() - 1).all(|i| bare(&side(page, row + i, self.side)) == bare(over[i])) {
            return None;
        }
        let (first, end) = (side(page, row, self.side), side(page, last, self.side));
        let whole = first.trim_end().chars().count();
        let lead = end.chars().count() - end.trim_start().chars().count();
        let from = places(&first, over[0]).into_iter().find(|w| w.end == whole)?.start;
        let to = places(&end, over[over.len() - 1]).into_iter().find(|w| w.start == lead)?.end;
        Some(from..to)
    }
}

/// A note that the AI proposes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    pub place: String,
    pub quote: String,
    pub body: String,
}

/// What opens the block of notes in an answer.
pub const FENCE: &str = "```notes";

/// Take the notes out of an answer. An error if there is a block of them that
/// cannot be read.
pub fn proposals(answer: &str) -> (String, Result<Vec<Proposal>, ()>) {
    let Some((before, block)) = answer.split_once(FENCE) else { return (answer.into(), Ok(Vec::new())) };
    let (block, after) = block.split_once("\n```").unwrap_or((block, ""));
    let rest = format!("{}\n\n{}", before.trim_end(), after.trim_start_matches('`').trim_start());
    let read = serde_json::from_str::<Vec<serde_json::Value>>(block.trim()).map_err(|_| ()).map(|list| {
        let text = |v: &serde_json::Value, key: &str| v[key].as_str().unwrap_or_default().trim().to_string();
        list.iter()
            .map(|v| Proposal {
                place: text(v, "place").trim_matches(['[', ']', '§']).into(),
                quote: text(v, "quote").trim_matches('`').into(),
                body: text(v, "note"),
            })
            .filter(|p| !p.body.is_empty())
            .collect()
    });
    (rest.trim().into(), read)
}

impl Proposal {
    /// Where it belongs, if its words are in the passage.
    pub fn spot(&self, page: &Page) -> Option<Spot> {
        let home = page.find(&self.place);
        if self.quote.is_empty() {
            return home.map(|row| Spot::lines(row, row));
        }
        let mut rows: Vec<usize> = (0..page.rows.len()).collect();
        rows.sort_by_key(|r| home.map_or(*r, |h| r.abs_diff(h)));
        for of in [Side::Source, Side::Translation] {
            for &row in &rows {
                let line = side(page, row, of);
                let chars: Vec<char> = line.chars().collect();
                // Not τε in the middle of another word
                let letter = |i: Option<usize>| i.and_then(|i| chars.get(i)).is_some_and(|c| c.is_alphabetic());
                let whole = |w: &Range<usize>| !letter(w.start.checked_sub(1)) && !letter(Some(w.end));
                if let Some(words) = places(&line, &self.quote).into_iter().find(whole) {
                    return Some(Spot { row, lines: 0, side: of, across: 0, words });
                }
            }
        }
        None
    }
}

pub struct Notes {
    db: Connection,
}

fn read(r: &Row) -> rusqlite::Result<Note> {
    Ok(Note {
        id: r.get(0)?,
        work: r.get(1)?,
        passage: r.get(2)?,
        place: r.get(3)?,
        after: r.get::<_, i64>(4)? as usize,
        lines: r.get::<_, i64>(5)? as usize,
        side: if r.get::<_, bool>(6)? { Side::Translation } else { Side::Source },
        at: r.get::<_, i64>(7)? as usize,
        quote: r.get(8)?,
        body: r.get(9)?,
        model: r.get(10)?,
    })
}

impl Notes {
    pub fn open(path: &Path) -> rusqlite::Result<Notes> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let db = Connection::open(path)?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        db.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS notes (
                 id INTEGER PRIMARY KEY,
                 work TEXT NOT NULL,
                 passage TEXT NOT NULL,
                 place TEXT NOT NULL,
                 after INTEGER NOT NULL,
                 lines INTEGER NOT NULL,
                 translation INTEGER NOT NULL,
                 at INTEGER NOT NULL,
                 quote TEXT NOT NULL,
                 body TEXT NOT NULL,
                 model TEXT NOT NULL,
                 created INTEGER NOT NULL DEFAULT (unixepoch()),
                 changed INTEGER NOT NULL DEFAULT (unixepoch())
             );
             CREATE INDEX IF NOT EXISTS notes_by_work ON notes (work);
             CREATE TABLE IF NOT EXISTS answers (
                 id INTEGER PRIMARY KEY,
                 work TEXT NOT NULL,
                 passage TEXT NOT NULL,
                 question TEXT NOT NULL,
                 answer TEXT NOT NULL,
                 model TEXT NOT NULL,
                 mode TEXT NOT NULL,
                 created INTEGER NOT NULL DEFAULT (unixepoch()),
                 UNIQUE (work, passage, question)
             );",
        )?;
        Ok(Notes { db })
    }

    /// The notes on a page, in the order of the text. `exists` tells whether
    /// the work still has a passage: the notes of one that is gone are shown
    /// where their words are now.
    pub fn on(&self, page: &Page, exists: impl Fn(&str) -> bool) -> rusqlite::Result<Vec<(Note, Place)>> {
        let (work, passage) = address(page);
        let all: Vec<Note> = self
            .db
            .prepare_cached(
                "SELECT id, work, passage, place, after, lines, translation, at, quote, body, model
                 FROM notes WHERE work = ?1 ORDER BY id",
            )?
            .query_map([work], read)?
            .collect::<Result<_, _>>()?;
        let mut here: Vec<(Note, Place)> = all
            .into_iter()
            .filter_map(|note| {
                let place = note.place(page);
                let ours = note.passage == passage || (matches!(place, Place::At(_)) && !exists(&note.passage));
                ours.then_some((note, place))
            })
            .collect();
        here.sort_by_key(|(_, place)| match place {
            Place::Passage => (0, 0, 0),
            Place::At(s) => (1, s.row, s.words.start),
            Place::Lost => (2, 0, 0),
        });
        Ok(here)
    }

    /// Keep a new note, or the changes to one. Its number.
    pub fn keep(&self, n: &Note) -> rusqlite::Result<i64> {
        if n.id != 0 {
            self.db.execute(
                "UPDATE notes SET body = ?2, model = ?3, changed = unixepoch() WHERE id = ?1",
                params![n.id, n.body, n.model],
            )?;
            return Ok(n.id);
        }
        self.db.execute(
            "INSERT INTO notes (work, passage, place, after, lines, translation, at, quote, body, model)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                n.work, n.passage, n.place, n.after as i64, n.lines as i64, n.side == Side::Translation, n.at as i64, n.quote, n.body, n.model
            ],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    pub fn delete(&self, id: i64) -> rusqlite::Result<()> {
        self.db.execute("DELETE FROM notes WHERE id = ?1", [id])?;
        Ok(())
    }

    /// The questions kept on a passage, the latest first.
    pub fn saved(&self, page: &Page) -> rusqlite::Result<Vec<Saved>> {
        let (work, passage) = address(page);
        self.db
            .prepare_cached("SELECT question, answer, model, mode FROM answers WHERE work = ?1 AND passage = ?2 ORDER BY id DESC")?
            .query_map([work, passage], |r| Ok(Saved { question: r.get(0)?, answer: r.get(1)?, model: r.get(2)?, mode: r.get(3)? }))?
            .collect()
    }

    /// Whether this very answer is the one kept.
    pub fn is_saved(&self, page: &Page, question: &str, answer: &str) -> bool {
        let (work, passage) = address(page);
        let kept: rusqlite::Result<Option<String>> = self
            .db
            .query_row("SELECT answer FROM answers WHERE work = ?1 AND passage = ?2 AND question = ?3", [work, passage, question], |r| r.get(0))
            .optional();
        kept.is_ok_and(|k| k.as_deref() == Some(answer))
    }

    /// Keep an answer, in the place of an earlier one to the same question.
    pub fn save(&self, page: &Page, s: &Saved) -> rusqlite::Result<()> {
        let (work, passage) = address(page);
        self.db.execute(
            "INSERT OR REPLACE INTO answers (work, passage, question, answer, model, mode) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![work, passage, s.question, s.answer, s.model, s.mode],
        )?;
        Ok(())
    }

    pub fn forget(&self, page: &Page, question: &str) -> rusqlite::Result<()> {
        let (work, passage) = address(page);
        self.db.execute("DELETE FROM answers WHERE work = ?1 AND passage = ?2 AND question = ?3", [work, passage, question])?;
        Ok(())
    }
}

#[cfg(all(test, feature = "html"))]
mod tests {
    use super::*;

    fn page() -> Page {
        Page::parse(include_str!("../tests/fixtures/iliad-7.html")).unwrap()
    }

    fn db() -> Notes {
        Notes::open(Path::new(":memory:")).unwrap()
    }

    fn quoted(page: &Page, spot: &Spot) -> String {
        side(page, spot.row, spot.side).chars().skip(spot.words.start).take(spot.words.len()).collect()
    }

    #[test]
    fn a_selection_counts_past_the_numbers_in_the_text() {
        let bits = [
            Bit::Marker("1".into()),
            Bit::Text(" arma virum".into()),
            Bit::Note("12".into()),
            Bit::Text("que ".into()),
            Bit::Marker("2".into()),
            Bit::Text("cano".into()),
        ];
        // Shown as "arma virum12que  2 cano"
        assert_eq!(text(&bits), "arma virumque cano");
        assert_eq!(in_text(&bits, 5), 5);
        assert_eq!(in_text(&bits, 12), 10);
        assert_eq!(in_text(&bits, 15), 13);
        assert_eq!(in_text(&bits, 19), 14);
        assert_eq!(in_text(&bits, 23), 18);
        assert_eq!(in_text(&bits, 99), 18);
    }

    #[test]
    fn a_note_finds_its_words_again() {
        let page = page();
        let all = side(&page, 0, Side::Source).chars().count();
        let spot = words(&page, 0, Side::Source, 0..all).unwrap();
        let note = Note::on(&page, Some(&spot), "x", "");
        assert_eq!((note.place.as_str(), note.after), ("7.140", 0));
        assert_eq!(note.place(&page), Place::At(spot));
        // The page has lost its first line, and the number is gone
        let mut other = page.clone();
        let second = Note::on(&page, Some(&Spot { row: 1, lines: 0, side: Side::Source, across: 0, words: 0..4 }), "", "");
        other.rows.remove(0);
        assert_eq!(note.place(&other), Place::Lost);
        assert!(matches!(second.place(&other), Place::At(s) if s.row == 0));
        assert!(words(&page, 0, Side::Source, 0..0).is_none());
        // From the middle of a word to that of the next
        let spot = words(&page, 0, Side::Source, 2..12).unwrap();
        assert_eq!(quoted(&page, &spot), "οὕνεκʼ ἄρʼ οὐ");
    }

    #[test]
    fn words_may_go_on_over_several_lines() {
        let (db, page) = (db(), page());
        // From the middle of a word, either way
        let spot = words_over(&page, Side::Source, (2, 3), (0, 8)).unwrap();
        assert_eq!(spot, words_over(&page, Side::Source, (0, 8), (2, 3)).unwrap());
        assert_eq!((spot.row, spot.across, spot.last()), (0, 2, 2));
        let quote = spot.quote(&page);
        let lines: Vec<&str> = quote.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].starts_with("ἄρʼ οὐ τόξοισι") && lines[1] == side(&page, 1, Side::Source).trim());
        assert_eq!(number(&page, &spot), "7.140–7.142");
        assert_eq!(spot.part(0).unwrap().start, spot.words.start);
        assert_eq!(spot.part(1), Some(0..usize::MAX));
        assert_eq!(spot.part(2), Some(0..spot.words.end));
        assert_eq!(spot.part(3), None);
        db.keep(&Note::on(&page, Some(&spot), "x", "")).unwrap();
        let there = db.on(&page, |_| true).unwrap();
        assert_eq!((there[0].0.lines, &there[0].1), (3, &Place::At(spot)));
        // Elsewhere on the page, they are found; changed, they are not
        let mut other = page.clone();
        other.rows.insert(0, other.rows[5].clone());
        assert!(matches!(there[0].0.place(&other), Place::At(s) if s.row == 1 && s.across == 2));
        other.rows[2].source = vec![Bit::Text("ἄλλα".into())];
        assert_eq!(there[0].0.place(&other), Place::Lost);
        // Within a row it is as before
        assert_eq!(words_over(&page, Side::Source, (0, 2), (0, 12)), words(&page, 0, Side::Source, 2..12));
    }

    #[test]
    fn notes_on_lines_and_on_the_passage() {
        let page = page();
        let spot = Spot::lines(2, 0);
        assert_eq!((spot.row, spot.lines), (0, 3));
        assert_eq!(number(&page, &spot), "7.140–7.142");
        assert_eq!(Note::on(&page, Some(&spot), "x", "").place(&page), Place::At(spot));
        assert_eq!(Note::on(&page, None, "x", "").place(&page), Place::Passage);
    }

    #[test]
    fn notes_are_kept_changed_and_deleted() {
        let (db, page) = (db(), page());
        let spot = words(&page, 1, Side::Translation, 0..6).unwrap();
        let mut note = Note::on(&page, Some(&spot), "one", "");
        note.id = db.keep(&note).unwrap();
        note.body = "two".into();
        db.keep(&note).unwrap();
        db.keep(&Note::on(&page, None, "all", "M")).unwrap();
        let there = db.on(&page, |_| true).unwrap();
        assert_eq!(there.len(), 2);
        assert_eq!(there[1], (note.clone(), Place::At(spot)));
        // Another passage has them only if theirs is gone
        let mut other = page.clone();
        other.urn = page.urn.replace("7.140-7.205", "7.1-7.300");
        assert!(db.on(&other, |_| true).unwrap().is_empty());
        assert_eq!(db.on(&other, |_| false).unwrap().len(), 1);
        db.delete(note.id).unwrap();
        assert_eq!(db.on(&page, |_| true).unwrap().len(), 1);
    }

    #[test]
    fn a_question_is_kept_with_its_last_answer() {
        let (db, page) = (db(), page());
        let mut s = Saved { question: "Who?".into(), answer: "Ajax".into(), model: "M".into(), mode: "Q&A".into() };
        db.save(&page, &s).unwrap();
        assert!(db.is_saved(&page, "Who?", "Ajax"));
        s.answer = "Hector".into();
        db.save(&page, &s).unwrap();
        assert!(!db.is_saved(&page, "Who?", "Ajax"));
        assert_eq!(db.saved(&page).unwrap(), [s]);
        db.forget(&page, "Who?").unwrap();
        assert!(db.saved(&page).unwrap().is_empty());
    }

    #[test]
    fn proposed_notes_are_looked_for_in_the_passage() {
        let page = page();
        let answer = "Here.\n\n```notes\n[{\"place\": \"[7.140]\", \"quote\": \"τόξοισι μαχέσκετο\", \"note\": \"a\"},\n\
             {\"place\": \"7.141\", \"quote\": \"οὕνεκ’ ἄρ’\", \"note\": \"b\"},\n\
             {\"place\": \"7.140\", \"quote\": \"μῆνιν\", \"note\": \"c\"},\n\
             {\"place\": \"7.141\", \"quote\": \"\", \"note\": \"d\"}]\n```\nMore.";
        let (rest, list) = proposals(answer);
        assert_eq!(rest, "Here.\n\nMore.");
        let list = list.unwrap();
        let spots: Vec<_> = list.iter().map(|p| p.spot(&page)).collect();
        assert_eq!(quoted(&page, spots[0].as_ref().unwrap()), "τόξοισι μαχέσκετο");
        // Another apostrophe, and the wrong line
        assert_eq!(quoted(&page, spots[1].as_ref().unwrap()), "οὕνεκʼ ἄρʼ");
        assert_eq!(spots[1].as_ref().unwrap().row, 0);
        assert_eq!(spots[2], None);
        assert_eq!(spots[3], Some(Spot::lines(1, 1)));
        assert_eq!(proposals("No notes"), ("No notes".into(), Ok(vec![])));
        assert_eq!(proposals("a ```notes\n[oops\n```").1, Err(()));
    }

    #[test]
    fn words_match_whole_and_whatever_the_accent() {
        assert_eq!(places("ἄειδε θεὰ", "θεά"), [6..9]);
        assert_eq!(places("τε τε", "τε"), [0..2, 3..5]);
        assert!(places("θεὰ", "θε").len() == 1 && places("θεὰ", "θεα").is_empty());
        let mut page = page();
        page.rows[0].source = vec![Bit::Text("ὅτε τε".into())];
        page.rows.truncate(1);
        let p = Proposal { place: "x".into(), quote: "τε".into(), body: "x".into() };
        assert_eq!(p.spot(&page).unwrap().words, 4..6);
    }
}
