//! The texts on this computer: Diptych's own file of them, or the pages that
//! earlier versions fetched from the Humanitext Reader one by one.

use diptych_core::html;
use diptych_core::page::{Author, Page};
use diptych_core::store::{self, Store};
use diptych_core::texts::{Source, Texts};
use rusqlite::OptionalExtension;
use std::path::PathBuf;

pub enum Library {
    Texts(Texts),
    Pages(Store),
    Empty,
}

/// Where the file of the texts is kept.
pub fn path() -> PathBuf {
    store::default_path().with_file_name("texts.sqlite")
}

impl Library {
    /// What is there. With an error if there is a file that cannot be read.
    pub fn open() -> (Library, Option<String>) {
        let mut trouble = None;
        if path().exists() {
            match Texts::open(&path()) {
                Ok(texts) => return (Library::Texts(texts), None),
                Err(e) => trouble = Some(e),
            }
        }
        let old = store::default_path();
        if old.exists()
            && let Ok(store) = Store::open(&old)
            && store.progress().is_ok_and(|(done, _)| done > 0)
        {
            return (Library::Pages(store), trouble);
        }
        (Library::Empty, trouble)
    }

    /// The authors, by name.
    pub fn authors(&self) -> Vec<Author> {
        let mut authors = match self {
            Library::Texts(t) => t.authors(),
            Library::Pages(s) => pages_authors(s),
            Library::Empty => Ok(Vec::new()),
        }
        .unwrap_or_else(|e| {
            eprintln!("diptych: {e}");
            Vec::new()
        });
        authors.sort_by_key(|a| a.name.to_lowercase());
        authors
    }

    pub fn passages(&self, work: &str) -> Vec<String> {
        match self {
            Library::Texts(t) => t.passages(work),
            Library::Pages(s) => s
                .db
                .prepare_cached("SELECT passage FROM pages WHERE work = ?1 AND kind = 'read' ORDER BY id")
                .and_then(|mut q| q.query_map([work], |r| r.get(0))?.collect()),
            Library::Empty => Ok(Vec::new()),
        }
        .unwrap_or_default()
    }

    pub fn has(&self, work: &str, passage: &str) -> bool {
        match self {
            Library::Texts(t) => t.has(work, passage),
            Library::Pages(s) => page_id(s, work, passage).is_some(),
            Library::Empty => false,
        }
    }

    /// The URN of a work's first passage, from its short name.
    pub fn first(&self, work: &str) -> Option<String> {
        match self {
            Library::Texts(t) => t.first(work),
            Library::Pages(s) => ["greekLit", "latinLit"].iter().find_map(|corpus| {
                s.db.query_row(
                    "SELECT work || ':' || passage FROM pages WHERE work = ?1 AND kind = 'read' ORDER BY id LIMIT 1",
                    [format!("urn:cts:{corpus}:{work}")],
                    |r| r.get(0),
                )
                .ok()
            }),
            Library::Empty => None,
        }
    }

    pub fn page(&self, work: &str, passage: &str) -> Result<Option<Page>, String> {
        match self {
            Library::Texts(t) => t.page(work, passage),
            Library::Pages(s) => {
                let Some(id) = page_id(s, work, passage) else { return Ok(None) };
                let Some(html) = s.html(id).map_err(|e| e.to_string())? else { return Ok(None) };
                Page::parse(&html).map(Some).ok_or_else(|| "This page could not be read.".into())
            }
            Library::Empty => Ok(None),
        }
    }

    /// Where a page is from.
    pub fn source(&self, page: &Page) -> Source {
        let (work, passage) = page.urn.rsplit_once(':').unwrap_or((&page.urn, ""));
        let found = match self {
            Library::Texts(t) => t.source(work, passage),
            Library::Pages(s) => Some(pages_source(s, page, work, passage)),
            Library::Empty => None,
        };
        found.unwrap_or_default()
    }

    /// From the first to the last day a page was fetched from the Reader.
    pub fn accessed(&self) -> Option<(String, String)> {
        match self {
            Library::Texts(t) => t.accessed(),
            Library::Pages(s) => s
                .db
                .query_row(
                    "SELECT date(min(fetched_at), 'unixepoch', 'localtime'), date(max(fetched_at), 'unixepoch', 'localtime')
                     FROM pages WHERE status = 1 AND fetched_at > 0",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .ok(),
            Library::Empty => None,
        }
    }

    /// The day its file was made, if it is one of ours.
    pub fn made(&self) -> Option<String> {
        if let Library::Texts(t) = self { t.about("made") } else { None }
    }

    /// What to say of its size.
    pub fn summary(&self) -> String {
        match self {
            Library::Texts(t) => format!("{} passages, all offline", grouped(t.count())),
            Library::Pages(s) => match s.progress() {
                Ok((done, 0)) => format!("{} pages, all offline", grouped(done)),
                Ok((done, left)) => format!("{} of {} pages offline", grouped(done), grouped(done + left)),
                Err(e) => e.to_string(),
            },
            Library::Empty => "No texts yet".into(),
        }
    }
}

fn page_id(s: &Store, work: &str, passage: &str) -> Option<i64> {
    let mut query = s.db.prepare_cached("SELECT id FROM pages WHERE work = ?1 AND kind = 'read' AND passage = ?2").ok()?;
    query.query_row([work, passage], |r| r.get(0)).optional().ok()?
}

fn pages_authors(s: &Store) -> rusqlite::Result<Vec<Author>> {
    let ids: Vec<i64> =
        s.db.prepare("SELECT id FROM pages WHERE kind = 'author' AND status = 1")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok(ids.into_iter().filter_map(|id| Author::parse(&s.html(id).ok()??)).collect())
}

fn pages_source(s: &Store, page: &Page, work: &str, passage: &str) -> Source {
    let short = work.rsplit(':').next().unwrap_or_default();
    let licence = s
        .db
        .query_row("SELECT id FROM pages WHERE kind = 'work' AND work = ?1", [short], |r| r.get::<_, i64>(0))
        .ok()
        .and_then(|id| html::licence(&s.html(id).ok()??))
        .unwrap_or_else(|| "See the page of the work.".into());
    let accessed = s
        .db
        .query_row(
            "SELECT date(fetched_at, 'unixepoch', 'localtime') FROM pages WHERE kind = 'read' AND work = ?1 AND passage = ?2",
            [work, passage],
            |r| r.get(0),
        )
        .unwrap_or_default();
    Source { edition: page.edition.clone(), translator: page.translator.clone(), licence, accessed }
}

/// A number with its digits in threes.
pub fn grouped(n: i64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('\u{202f}');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_grouped() {
        assert_eq!(grouped(60571), "60\u{202f}571");
    }

    /// The pages of an earlier version are read as before.
    #[test]
    fn the_pages_of_before_still_open() {
        let mut s = Store::open(std::path::Path::new(":memory:")).unwrap();
        let url = "https://reader.humanitext.ai/en/read/urn:cts:greekLit:tlg0012.tlg001.humanitext-grc2:7.140-7.205";
        s.enqueue(url, &store::address(url).unwrap(), "1", 0).unwrap();
        s.save(1, "", include_bytes!("../../core/tests/fixtures/iliad-7.html")).unwrap();
        let library = Library::Pages(s);
        let work = "urn:cts:greekLit:tlg0012.tlg001.humanitext-grc2";
        assert_eq!(library.passages(work), ["7.140-7.205"]);
        assert_eq!(library.first("tlg0012.tlg001.humanitext-grc2").unwrap(), format!("{work}:7.140-7.205"));
        let page = library.page(work, "7.140-7.205").unwrap().unwrap();
        assert_eq!(page.title, "Iliad");
        assert_eq!(library.page(work, "1.1").unwrap(), None);
        assert_eq!(library.source(&page).edition, page.edition);
        assert!(library.has(work, "7.140-7.205") && !library.has(work, "1"));
    }
}
