//! What the files that readers download have in common: SQLite, never written
//! to once made, its texts in blocks that are compressed with Zstandard.

use rusqlite::{Connection, OpenFlags};
use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::path::Path;
use zstd::bulk::Decompressor;

pub const SCHEMA: &str = "
    CREATE TABLE about (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
    CREATE TABLE dictionaries (id INTEGER PRIMARY KEY, bytes BLOB NOT NULL);
    CREATE TABLE blocks (id INTEGER PRIMARY KEY, dictionary INTEGER NOT NULL, size INTEGER NOT NULL, bytes BLOB NOT NULL);
";

/// Between the parts of a block.
pub const PART: char = '\u{1c}';

/// Put texts in a block, to be compressed.
pub fn block<'a>(parts: impl IntoIterator<Item = &'a str>) -> String {
    parts.into_iter().collect::<Vec<_>>().join(PART.encode_utf8(&mut [0; 4]))
}

pub struct Packed {
    pub db: Connection,
    /// The dictionaries of Zstandard, each ready to unpack.
    ready: RefCell<HashMap<i64, Decompressor<'static>>>,
}

impl Packed {
    /// Open a file of this kind and format; `what` it should be, for the
    /// reader.
    pub fn open(path: &Path, kind: i64, format: i64, what: &str) -> Result<Packed, String> {
        // Nobody writes to it: so no locks, and no files beside it
        let text = path.to_str().ok_or("The name of the file cannot be read.")?;
        let mut name = String::new();
        for c in text.chars() {
            match c {
                '?' => name.push_str("%3f"),
                '#' => name.push_str("%23"),
                '%' => name.push_str("%25"),
                c => name.push(c),
            }
        }
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let db = Connection::open_with_flags(format!("file:{name}?immutable=1"), flags).map_err(|e| e.to_string())?;
        let other = || format!("This is not a file of Diptych's {what}.");
        let pragma = |name: &str| db.query_row(&format!("PRAGMA {name}"), [], |r| r.get::<_, i64>(0)).map_err(|_| other());
        if pragma("application_id")? != kind {
            return Err(other());
        }
        if pragma("user_version")? != format {
            return Err("This file is for another version of Diptych.".into());
        }
        Ok(Packed { db, ready: RefCell::default() })
    }

    pub fn about(&self, key: &str) -> Option<String> {
        self.db.query_row("SELECT value FROM about WHERE key = ?1", [key], |r| r.get(0)).ok()
    }

    /// Whether the file is whole, as far as can be told without its sum.
    pub fn check(&self) -> Result<(), String> {
        let found: String = self.db.query_row("PRAGMA quick_check(1)", [], |r| r.get(0)).map_err(|e| e.to_string())?;
        if found == "ok" { Ok(()) } else { Err("The file is damaged. Please download it again.".into()) }
    }

    /// The text of a block.
    pub fn unpack(&self, block: i64) -> Result<String, String> {
        let (dictionary, size, bytes): (i64, i64, Vec<u8>) = self
            .db
            .prepare_cached("SELECT dictionary, size, bytes FROM blocks WHERE id = ?1")
            .and_then(|mut q| q.query_row([block], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))))
            .map_err(|e| e.to_string())?;
        let mut ready = self.ready.borrow_mut();
        let unpacker = match ready.entry(dictionary) {
            Entry::Occupied(there) => there.into_mut(),
            Entry::Vacant(free) => {
                let all: Vec<u8> = self
                    .db
                    .query_row("SELECT bytes FROM dictionaries WHERE id = ?1", [dictionary], |r| r.get(0))
                    .map_err(|e| e.to_string())?;
                free.insert(Decompressor::with_dictionary(&all).map_err(|e| e.to_string())?)
            }
        };
        // No more than a block ever has, whatever the file says
        let text = unpacker.decompress(&bytes, size.clamp(0, 64 << 20) as usize).map_err(|e| e.to_string())?;
        String::from_utf8(text).map_err(|e| e.to_string())
    }

    /// One of the texts of a block.
    pub fn part(&self, block: i64, place: i64) -> Result<String, String> {
        let text = self.unpack(block)?;
        text.split(PART).nth(place as usize).map(String::from).ok_or_else(|| "The file is damaged.".into())
    }
}
