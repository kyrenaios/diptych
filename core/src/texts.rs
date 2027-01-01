//! The file of all the texts, that readers download and the apps read.
//!
//! An SQLite database. The passages of a work lie in blocks of a few that
//! follow each other, each compressed with Zstandard and a dictionary for its
//! language: so they find more that repeats, and only a block is unpacked to
//! read a passage. The file is never written to once it is made.

use crate::page::{Author, Bit, Note, Page, Row, Work};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use zstd::bulk::Decompressor;

/// In the header of the file: what it is, and the version of what follows.
pub const KIND: i64 = 0x4469_5478;
pub const FORMAT: i64 = 1;

pub const SCHEMA: &str = "
    CREATE TABLE about (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
    CREATE TABLE dictionaries (id INTEGER PRIMARY KEY, bytes BLOB NOT NULL);
    CREATE TABLE authors (id INTEGER PRIMARY KEY, name TEXT NOT NULL, about TEXT NOT NULL);
    CREATE TABLE shelf (author INTEGER NOT NULL, place INTEGER NOT NULL, work TEXT NOT NULL,
        title TEXT NOT NULL, summary TEXT NOT NULL, PRIMARY KEY (author, place)) WITHOUT ROWID;
    CREATE TABLE works (id INTEGER PRIMARY KEY, urn TEXT NOT NULL UNIQUE, author TEXT NOT NULL,
        title TEXT NOT NULL, edition TEXT NOT NULL, licence TEXT NOT NULL);
    CREATE TABLE translators (id INTEGER PRIMARY KEY, name TEXT NOT NULL);
    CREATE TABLE blocks (id INTEGER PRIMARY KEY, dictionary INTEGER NOT NULL, size INTEGER NOT NULL, bytes BLOB NOT NULL);
    CREATE TABLE passages (id INTEGER PRIMARY KEY, work INTEGER NOT NULL, passage TEXT NOT NULL,
        block INTEGER NOT NULL, place INTEGER NOT NULL, translator INTEGER NOT NULL, accessed TEXT NOT NULL, UNIQUE (work, passage));
";

// What divides a passage as it is kept: no text has these characters
const PART: char = '\u{1d}';
const ROW: char = '\u{1e}';
const FIELD: char = '\u{1f}';
/// Between the passages of a block.
const PASSAGE: char = '\u{1c}';
const MARKER: char = '\u{1}';
const NOTE: char = '\u{2}';
const END: char = '\u{3}';

/// A passage as it is kept: without what it shares with its work. None if it
/// has a character that divides.
pub fn write(page: &Page) -> Option<String> {
    let mut out = String::new();
    let mut fine = true;
    let mut put = |out: &mut String, text: &str| {
        fine &= !text.contains(|c: char| matches!(c, '\u{1}'..='\u{3}' | '\u{1c}'..='\u{1f}'));
        out.push_str(text);
    };
    out.extend([if page.greek { 'g' } else { 'l' }, if page.verse { 'v' } else { 'p' }]);
    put(&mut out, &page.summary);
    out.push(PART);
    for (i, row) in page.rows.iter().enumerate() {
        if i > 0 {
            out.push(ROW);
        }
        out.push(if row.indent { '>' } else { '-' });
        for (side, bits) in [&row.source, &row.translation].into_iter().enumerate() {
            if side > 0 {
                out.push(FIELD);
            }
            for bit in bits {
                match bit {
                    Bit::Text(t) => put(&mut out, t),
                    Bit::Marker(m) => {
                        out.push(MARKER);
                        put(&mut out, m);
                        out.push(END);
                    }
                    Bit::Note(n) => {
                        out.push(NOTE);
                        put(&mut out, n);
                        out.push(END);
                    }
                }
            }
        }
    }
    out.push(PART);
    for (i, note) in page.notes.iter().enumerate() {
        if i > 0 {
            out.push(ROW);
        }
        for (i, text) in [&note.place, &note.lemma, &note.body].into_iter().enumerate() {
            if i > 0 {
                out.push(FIELD);
            }
            put(&mut out, text);
        }
    }
    fine.then_some(out)
}

fn bits(mut text: &str) -> Option<Vec<Bit>> {
    let mut out = Vec::new();
    while let Some(c) = text.chars().next() {
        if matches!(c, MARKER | NOTE) {
            let (id, rest) = text[1..].split_once(END)?;
            out.push(if c == MARKER { Bit::Marker(id.into()) } else { Bit::Note(id.into()) });
            text = rest;
        } else {
            let end = text.find([MARKER, NOTE]).unwrap_or(text.len());
            out.push(Bit::Text(text[..end].into()));
            text = &text[end..];
        }
    }
    Some(out)
}

/// A passage that was written so.
pub fn read(kept: &str) -> Option<Page> {
    let mut parts = kept.split(PART);
    let (head, rows, notes) = (parts.next()?, parts.next()?, parts.next()?);
    let mut page = Page { greek: head.starts_with('g'), verse: head.get(1..2)? == "v", summary: head.get(2..)?.into(), ..Page::default() };
    for row in rows.split(ROW) {
        let (source, translation) = row.get(1..)?.split_once(FIELD)?;
        page.rows.push(Row { source: bits(source)?, translation: bits(translation)?, indent: row.starts_with('>') });
    }
    for note in notes.split(ROW).filter(|n| !n.is_empty()) {
        let mut fields = note.split(FIELD).map(String::from);
        page.notes.push(Note { place: fields.next()?, lemma: fields.next()?, body: fields.next()? });
    }
    Some(page)
}

/// Put passages in a block, to be compressed.
pub fn block<'a>(passages: impl IntoIterator<Item = &'a str>) -> String {
    passages.into_iter().collect::<Vec<_>>().join(PASSAGE.encode_utf8(&mut [0; 4]))
}

/// A work, and where its text is from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Source {
    pub edition: String,
    pub translator: String,
    pub licence: String,
    /// When the passage was fetched, e.g. 2026-12-31.
    pub accessed: String,
}

pub struct Texts {
    db: Connection,
    /// The dictionaries, each ready to unpack.
    ready: RefCell<HashMap<i64, Decompressor<'static>>>,
}

impl Texts {
    /// Open the file. An error says why it cannot be read, for the reader.
    pub fn open(path: &Path) -> Result<Texts, String> {
        // Nobody writes to it: so no locks, and no files beside it
        let text = path.to_str().ok_or("the name of the file cannot be read")?;
        let name: String = text.chars().map(|c| match c { '?' => "%3f".into(), '#' => "%23".into(), '%' => "%25".into(), c => c.to_string() }).collect();
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let db = Connection::open_with_flags(format!("file:{name}?immutable=1"), flags).map_err(|e| e.to_string())?;
        let pragma = |name: &str| db.query_row(&format!("PRAGMA {name}"), [], |r| r.get::<_, i64>(0));
        if pragma("application_id").map_err(|_| "This is not a file of Diptych's texts.")? != KIND {
            return Err("This is not a file of Diptych's texts.".into());
        }
        if pragma("user_version").map_err(|e| e.to_string())? != FORMAT {
            return Err("This file is for another version of Diptych.".into());
        }
        Ok(Texts { db, ready: RefCell::default() })
    }

    /// The day the file was made, and other things said about it.
    pub fn about(&self, key: &str) -> Option<String> {
        self.db.query_row("SELECT value FROM about WHERE key = ?1", [key], |r| r.get(0)).ok()
    }

    /// Whether the file is whole, as far as can be told without its sum.
    pub fn check(&self) -> Result<(), String> {
        let found: String = self.db.query_row("PRAGMA quick_check(1)", [], |r| r.get(0)).map_err(|e| e.to_string())?;
        if found == "ok" { Ok(()) } else { Err("The file is damaged. Please download it again.".into()) }
    }

    /// From the first to the last day a passage was fetched.
    pub fn accessed(&self) -> Option<(String, String)> {
        self.db.query_row("SELECT min(accessed), max(accessed) FROM passages", [], |r| Ok((r.get(0)?, r.get(1)?))).ok()
    }

    /// The URN of a work's first passage, from the short name on the shelf.
    pub fn first(&self, work: &str) -> Option<String> {
        self.db
            .query_row(
                "SELECT urn || ':' || passage FROM passages JOIN works ON works.id = passages.work
                 WHERE urn IN ('urn:cts:greekLit:' || ?1, 'urn:cts:latinLit:' || ?1) ORDER BY passages.id LIMIT 1",
                [work],
                |r| r.get(0),
            )
            .ok()
    }

    /// How many passages there are.
    pub fn count(&self) -> i64 {
        self.db.query_row("SELECT count(*) FROM passages", [], |r| r.get(0)).unwrap_or_default()
    }

    pub fn authors(&self) -> rusqlite::Result<Vec<Author>> {
        let mut works = self.db.prepare_cached("SELECT work, title, summary FROM shelf WHERE author = ?1 ORDER BY place")?;
        let mut authors = self.db.prepare_cached("SELECT id, name, about FROM authors ORDER BY id")?;
        authors
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get(1)?, r.get(2)?)))?
            .map(|author| {
                let (id, name, about) = author?;
                let works = works.query_map([id], |r| Ok(Work { id: r.get(0)?, title: r.get(1)?, summary: r.get(2)? }))?.collect::<Result<_, _>>()?;
                Ok(Author { name, about, works })
            })
            .collect()
    }

    /// The passages of a work, in order.
    pub fn passages(&self, work: &str) -> rusqlite::Result<Vec<String>> {
        self.db
            .prepare_cached("SELECT passage FROM passages WHERE work = (SELECT id FROM works WHERE urn = ?1) ORDER BY id")?
            .query_map([work], |r| r.get(0))?
            .collect()
    }

    pub fn has(&self, work: &str, passage: &str) -> bool {
        let found = self.db.prepare_cached("SELECT 1 FROM passages WHERE work = (SELECT id FROM works WHERE urn = ?1) AND passage = ?2");
        found.and_then(|mut q| q.exists([work, passage])).unwrap_or(false)
    }

    /// A passage of a work, if it is there. An error if it cannot be read.
    pub fn page(&self, work: &str, passage: &str) -> Result<Option<Page>, String> {
        let found = self
            .db
            .prepare_cached(
                "SELECT author, title, edition, translators.name, block, place FROM passages
                 JOIN works ON works.id = passages.work JOIN translators ON translators.id = passages.translator WHERE urn = ?1 AND passage = ?2",
            )
            .and_then(|mut q| {
                q.query_row([work, passage], |r| {
                    let text = |i| r.get::<_, String>(i);
                    Ok((text(0)?, text(1)?, text(2)?, text(3)?, r.get::<_, i64>(4)?, r.get::<_, i64>(5)?))
                })
                .optional()
            })
            .map_err(|e| e.to_string())?;
        let Some((author, title, edition, translator, block, place)) = found else { return Ok(None) };
        let block = self.unpack(block)?;
        let page = block.split(PASSAGE).nth(place as usize).and_then(read).ok_or("the passage is damaged")?;
        Ok(Some(Page { author, title, edition, translator, urn: format!("{work}:{passage}"), ..page }))
    }

    fn unpack(&self, block: i64) -> Result<String, String> {
        let (dictionary, size, bytes): (i64, i64, Vec<u8>) = self
            .db
            .prepare_cached("SELECT dictionary, size, bytes FROM blocks WHERE id = ?1")
            .and_then(|mut q| q.query_row([block], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))))
            .map_err(|e| e.to_string())?;
        let mut ready = self.ready.borrow_mut();
        if !ready.contains_key(&dictionary) {
            let all: Vec<u8> =
                self.db.query_row("SELECT bytes FROM dictionaries WHERE id = ?1", [dictionary], |r| r.get(0)).map_err(|e| e.to_string())?;
            ready.insert(dictionary, Decompressor::with_dictionary(&all).map_err(|e| e.to_string())?);
        }
        let unpacker = ready.get_mut(&dictionary).ok_or("no dictionary")?;
        // No more than a block ever has, whatever the file says
        let text = unpacker.decompress(&bytes, size.clamp(0, 64 << 20) as usize).map_err(|e| e.to_string())?;
        String::from_utf8(text).map_err(|e| e.to_string())
    }

    /// Where a passage is from.
    pub fn source(&self, work: &str, passage: &str) -> Option<Source> {
        self.db
            .query_row(
                "SELECT edition, translators.name, licence, accessed FROM passages
                 JOIN works ON works.id = passages.work JOIN translators ON translators.id = passages.translator WHERE urn = ?1 AND passage = ?2",
                params![work, passage],
                |r| Ok(Source { edition: r.get(0)?, translator: r.get(1)?, licence: r.get(2)?, accessed: r.get(3)? }),
            )
            .ok()
    }
}

#[cfg(all(test, feature = "html"))]
mod tests {
    use super::*;

    fn page() -> Page {
        Page::parse(include_str!("../tests/fixtures/iliad-7.html")).unwrap()
    }

    #[test]
    fn a_passage_reads_as_it_was_written() {
        let page = page();
        let kept = write(&page).unwrap();
        let shared = |p: Page| Page { author: String::new(), title: String::new(), edition: String::new(), translator: String::new(), urn: String::new(), ..p };
        assert_eq!(read(&kept).unwrap(), shared(page.clone()));
        let mut odd = page;
        odd.rows[0].source.push(Bit::Text("\u{1e}".into()));
        assert_eq!(write(&odd), None);
        assert_eq!(read("g"), None);
    }

    #[test]
    fn a_file_is_opened_only_if_it_is_ours() {
        let path = std::env::temp_dir().join(format!("diptych texts #{}?.sqlite", std::process::id()));
        let page = page();
        let (work, passage) = page.urn.rsplit_once(':').unwrap();
        let db = Connection::open(&path).unwrap();
        db.execute_batch(SCHEMA).unwrap();
        let kept = write(&page).unwrap();
        let whole = block([kept.as_str(), kept.as_str()]);
        let bytes = zstd::bulk::Compressor::with_dictionary(3, b"").unwrap().compress(whole.as_bytes()).unwrap();
        db.execute("INSERT INTO dictionaries VALUES (0, x'')", []).unwrap();
        db.execute("INSERT INTO blocks VALUES (1, 0, ?1, ?2)", params![whole.len() as i64, bytes]).unwrap();
        db.execute("INSERT INTO works VALUES (1, ?1, ?2, ?3, ?4, 'CC')", [work, &page.author, &page.title, &page.edition]).unwrap();
        db.execute("INSERT INTO passages VALUES (1, 1, ?1, 1, 1, 7, '2026-12-31')", [passage]).unwrap();
        db.execute("INSERT INTO translators VALUES (7, ?1)", [&page.translator]).unwrap();
        db.execute_batch("INSERT INTO authors VALUES (1, 'Homer', 'Greek'); INSERT INTO shelf VALUES (1, 0, 'a.b', 'Iliad', '')").unwrap();
        assert!(Texts::open(&path).err().unwrap().contains("not a file"));
        db.execute_batch(&format!("PRAGMA application_id = {KIND}; PRAGMA user_version = 99")).unwrap();
        assert!(Texts::open(&path).err().unwrap().contains("another version"));
        db.execute_batch(&format!("PRAGMA user_version = {FORMAT}")).unwrap();
        drop(db);
        let texts = Texts::open(&path).unwrap();
        assert_eq!(texts.page(work, passage).unwrap().unwrap(), page);
        assert_eq!(texts.page(work, "1.1").unwrap(), None);
        assert_eq!(texts.passages(work).unwrap(), [passage]);
        assert!(texts.has(work, passage) && !texts.has("x", passage));
        assert_eq!(texts.source(work, passage).unwrap().licence, "CC");
        assert_eq!(texts.authors().unwrap()[0].works[0].title, "Iliad");
        drop(texts);
        std::fs::write(&path, "no database").unwrap();
        assert!(Texts::open(&path).err().unwrap().contains("not a file"));
        std::fs::remove_file(&path).unwrap();
    }
}
