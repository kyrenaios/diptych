//! The local copy of the Humanitext Reader's pages, as they were served.

use rusqlite::{Connection, OptionalExtension, params};
use std::path::{Path, PathBuf};

pub const PENDING: i64 = 0;
pub const DONE: i64 = 1;
pub const GONE: i64 = 2;
pub const FAILED: i64 = 3;

/// The priority of a page someone is waiting for.
pub const WANTED: i64 = 1000;

pub struct Store {
    pub db: Connection,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub kind: &'static str,
    /// The CTS URN of the work (or of the author), without the passage.
    pub work: String,
    pub passage: String,
}

/// What a page of the Reader's sitemap is, if it is one we keep.
pub fn address(url: &str) -> Option<Address> {
    let path = url.strip_prefix("https://reader.humanitext.ai/en/")?;
    let path = path.trim_end_matches('/');
    let (kind, rest) = path.split_once('/')?;
    let rest = rest.replace("%23", "#").replace("%3A", ":");
    match kind {
        "read" => {
            let (work, passage) = rest.rsplit_once(':')?;
            Some(Address {
                kind: "read",
                work: work.into(),
                passage: passage.into(),
            })
        }
        "library" | "author" if !rest.contains('/') => Some(Address {
            kind: if kind == "library" { "work" } else { "author" },
            work: rest,
            passage: String::new(),
        }),
        _ => None,
    }
}

pub fn default_path() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"));
    base.join("diptych/pages.sqlite")
}

impl Store {
    pub fn open(path: &Path) -> rusqlite::Result<Store> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let db = Connection::open(path)?;
        db.busy_timeout(std::time::Duration::from_secs(20))?;
        db.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             CREATE TABLE IF NOT EXISTS pages (
                 id INTEGER PRIMARY KEY,
                 url TEXT NOT NULL UNIQUE,
                 kind TEXT NOT NULL,
                 work TEXT NOT NULL,
                 passage TEXT NOT NULL,
                 lastmod TEXT NOT NULL,
                 priority INTEGER NOT NULL DEFAULT 0,
                 status INTEGER NOT NULL DEFAULT 0,
                 attempts INTEGER NOT NULL DEFAULT 0,
                 fetched_at INTEGER
             );
             CREATE INDEX IF NOT EXISTS queue ON pages (status, priority DESC, id);
             CREATE INDEX IF NOT EXISTS by_work ON pages (work, kind, id);
             CREATE TABLE IF NOT EXISTS bodies (
                 id INTEGER PRIMARY KEY REFERENCES pages (id),
                 encoding TEXT NOT NULL,
                 body BLOB NOT NULL
             );",
        )?;
        Ok(Store { db })
    }

    /// Queue a page of the sitemap; again if it changed since it was fetched.
    pub fn enqueue(&self, url: &str, at: &Address, lastmod: &str, priority: i64) -> rusqlite::Result<()> {
        self.db
            .prepare_cached(
                "INSERT INTO pages (url, kind, work, passage, lastmod, priority)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (url) DO UPDATE SET
                     status = CASE WHEN lastmod <> excluded.lastmod THEN 0 ELSE status END,
                     attempts = CASE WHEN lastmod <> excluded.lastmod THEN 0 ELSE attempts END,
                     priority = max(priority, excluded.priority),
                     lastmod = excluded.lastmod",
            )?
            .execute(params![url, at.kind, at.work, at.passage, lastmod, priority])?;
        Ok(())
    }

    /// The next pages to fetch, the most wanted first.
    pub fn next(&self, count: usize) -> rusqlite::Result<Vec<(i64, String)>> {
        self.db
            .prepare_cached(
                "SELECT id, url FROM pages WHERE status = 0
                 ORDER BY priority DESC, id LIMIT ?1",
            )?
            .query_map([count as i64], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
    }

    pub fn save(&mut self, id: i64, encoding: &str, body: &[u8]) -> rusqlite::Result<()> {
        let tx = self.db.transaction()?;
        tx.execute(
            "INSERT OR REPLACE INTO bodies (id, encoding, body) VALUES (?1, ?2, ?3)",
            params![id, encoding, body],
        )?;
        tx.execute(
            "UPDATE pages SET status = 1, fetched_at = unixepoch() WHERE id = ?1",
            [id],
        )?;
        tx.commit()
    }

    pub fn gone(&self, id: i64) -> rusqlite::Result<()> {
        self.db.execute("UPDATE pages SET status = 2 WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Note a failure: the page goes to the end of the queue, and is given
    /// up after three.
    pub fn failed(&self, id: i64) -> rusqlite::Result<()> {
        self.db.execute(
            "UPDATE pages SET attempts = attempts + 1, priority = -1,
                 status = CASE WHEN attempts >= 2 THEN 3 ELSE 0 END WHERE id = ?1",
            [id],
        )?;
        Ok(())
    }

    /// Have the downloader fetch this page next.
    pub fn want(&self, id: i64) -> rusqlite::Result<()> {
        self.db.execute(
            "UPDATE pages SET priority = ?2 WHERE id = ?1 AND status = 0",
            params![id, WANTED],
        )?;
        Ok(())
    }

    /// How many pages are there, and how many are to come.
    pub fn progress(&self) -> rusqlite::Result<(i64, i64)> {
        let count = |status: i64| {
            self.db
                .query_row("SELECT count(*) FROM pages WHERE status = ?1", [status], |r| r.get(0))
        };
        Ok((count(DONE)?, count(PENDING)?))
    }

    pub fn html(&self, id: i64) -> rusqlite::Result<Option<String>> {
        let row: Option<(String, Vec<u8>)> = self
            .db
            .query_row("SELECT encoding, body FROM bodies WHERE id = ?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        Ok(row.and_then(|(encoding, body)| decode(&encoding, &body)))
    }
}

pub fn decode(encoding: &str, body: &[u8]) -> Option<String> {
    match encoding {
        "" | "identity" => Some(String::from_utf8_lossy(body).into_owned()),
        "br" => {
            let mut out = Vec::new();
            brotli::BrotliDecompress(&mut &body[..], &mut out).ok()?;
            Some(String::from_utf8_lossy(&out).into_owned())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOMER: &str = "https://reader.humanitext.ai/en/read/urn:cts:greekLit:tlg0012.tlg001.humanitext-grc2:7.140-7.205";

    fn store() -> Store {
        Store::open(Path::new(":memory:")).unwrap()
    }

    #[test]
    fn addresses_split_the_work_from_the_passage() {
        let at = address(HOMER).unwrap();
        assert_eq!(at.kind, "read");
        assert_eq!(at.work, "urn:cts:greekLit:tlg0012.tlg001.humanitext-grc2");
        assert_eq!(at.passage, "7.140-7.205");
        let at = address("https://reader.humanitext.ai/en/read/urn:cts:latinLit:x.y.z:praef.2%231").unwrap();
        assert_eq!(at.passage, "praef.2#1");
        let at = address("https://reader.humanitext.ai/en/library/urn:cts:greekLit:tlg0012.tlg001.humanitext-grc2/").unwrap();
        assert_eq!((at.kind, at.work.as_str()), ("work", "urn:cts:greekLit:tlg0012.tlg001.humanitext-grc2"));
        assert_eq!(address("https://reader.humanitext.ai/en/search/"), None);
        assert_eq!(address("https://reader.humanitext.ai/ja/read/a:b"), None);
    }

    #[test]
    fn the_queue_goes_by_priority_and_a_changed_page_returns_to_it() {
        let mut s = store();
        let at = address(HOMER).unwrap();
        s.enqueue("a", &at, "1", 0).unwrap();
        s.enqueue("b", &at, "1", 5).unwrap();
        let next = s.next(2).unwrap();
        assert_eq!(next[0].1, "b");
        s.want(next[1].0).unwrap();
        assert_eq!(s.next(1).unwrap()[0].1, "a");
        s.save(next[0].0, "", b"text").unwrap();
        s.enqueue("b", &at, "1", 5).unwrap();
        assert_eq!(s.progress().unwrap(), (1, 1));
        s.enqueue("b", &at, "2", 5).unwrap();
        assert_eq!(s.progress().unwrap(), (0, 2));
    }

    #[test]
    fn a_page_is_given_up_after_three_failures() {
        let s = store();
        s.enqueue("a", &address(HOMER).unwrap(), "1", 0).unwrap();
        for _ in 0..3 {
            let id = s.next(1).unwrap()[0].0;
            s.failed(id).unwrap();
        }
        assert!(s.next(1).unwrap().is_empty());
    }

    #[test]
    fn a_brotli_page_reads_back() {
        let mut s = store();
        s.enqueue("a", &address(HOMER).unwrap(), "1", 0).unwrap();
        let mut packed = Vec::new();
        brotli::BrotliCompress(&mut "μῆνιν".as_bytes(), &mut packed, &Default::default()).unwrap();
        s.save(1, "br", &packed).unwrap();
        assert_eq!(s.html(1).unwrap().as_deref(), Some("μῆνιν"));
    }
}
