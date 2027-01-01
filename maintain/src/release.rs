//! Makes the files that readers download: that of the texts, from the pages that
//! `diptych-sync` has fetched, and that of the dictionaries for the phone.
//!
//!     diptych-release texts PAGES FOLDER [AUTHOR]
//!     diptych-release dictionaries DICTIONARY FOLDER
//!
//! It holds the extracted texts, not the pages. Each passage is read back and
//! compared with its page before the file is given its name.

mod lexicon;

use diptych_core::fetch::{self, Release};
use diptych_core::page::{Author, Bit, Page};
use diptych_core::texts::{self, FORMAT, KIND, SCHEMA, Texts};
use diptych_core::{html, packed, store};
use rusqlite::{Connection, OpenFlags, params};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use zstd::bulk::Compressor;

/// So much text in a block, at least.
const BLOCK: usize = 128 << 10;
const DICTIONARY: usize = 256 << 10;
const LEVEL: i32 = 19;
/// So much of the texts of each language to make its dictionary from.
const SAMPLE: usize = 48 << 20;

const LICENCE: &str = "CC BY-SA 4.0, https://creativecommons.org/licenses/by-sa/4.0/";
const CREDITS: &str = "English translations, summaries and notes: Humanitext Reader, https://reader.humanitext.ai/, AI translation, \
    CC BY 4.0, https://creativecommons.org/licenses/by/4.0/. Greek and Latin texts: the editions and licences named with each work. \
    Changes: the text was extracted from the pages of the Humanitext Reader and put into one file, and quotation marks that closed where they should open were turned. \
    Diptych is not connected to Humanitext, nor endorsed by it.";

type Any<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Critical editions that appeared only outside the United States, and too late
/// to be surely free there or in their own countries.
const HELD: [&str; 4] = [
    "urn:cts:greekLit:tlg0086.tlg034.humanitext-grc2", // Poetics, Kassel, Oxford 1965
    "urn:cts:greekLit:tlg0086.tlg035.humanitext-grc2", // Politics, Ross, Oxford 1957
    "urn:cts:greekLit:tlg0086.tlg038.humanitext-grc2", // Rhetoric, Ross, Oxford 1959
    "urn:cts:greekLit:tlg0552.tlg009.humanitext-grc1", // Ostomachion, Mugler, Paris 1971
];

/// A quotation that opens with a closing mark, as most in Humanitext's
/// translations do, gets an opening one: where the mark has a space or nothing
/// before it and a letter behind it, it can be no other.
fn open_quotes(page: &mut Page) -> usize {
    let mut changed = 0;
    for row in &mut page.rows {
        let mut before = ' ';
        let bits = &mut row.translation;
        for i in 0..bits.len() {
            // Behind the last letter of this piece comes the next piece
            let next = bits[i + 1..].iter().find_map(|b| if let Bit::Text(t) = b { t.chars().next() } else { None });
            let Bit::Text(text) = &mut bits[i] else { continue };
            let letters: Vec<char> = text.chars().collect();
            let mut out = String::with_capacity(text.len());
            for (k, &c) in letters.iter().enumerate() {
                let behind = letters.get(k + 1).copied().or(next);
                let opens = c == '”' && before.is_whitespace() && behind.is_some_and(|b| b.is_alphabetic() || b == '‘');
                changed += opens as usize;
                out.push(if opens { '“' } else { c });
                before = c;
            }
            *text = out;
        }
    }
    changed
}

/// A passage on its way into the file.
struct Passage {
    name: String,
    translator: String,
    accessed: String,
    kept: String,
}

struct Work {
    urn: String,
    greek: bool,
    /// What its passages share: author, title, edition.
    shared: [String; 3],
    licence: String,
    passages: Vec<Passage>,
    /// So many quotation marks were put right.
    quotes: usize,
}

fn main() -> Any<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match &args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["texts", pages, folder] => run(Path::new(pages), Path::new(folder), ""),
        ["texts", pages, folder, author] => run(Path::new(pages), Path::new(folder), author),
        ["dictionaries", file, folder] => lexicon::run(Path::new(file), Path::new(folder)),
        _ => Err("usage: diptych-release texts PAGES FOLDER [AUTHOR], or diptych-release dictionaries DICTIONARY FOLDER".into()),
    }
}

/// Say in `file` which file the apps are to fetch.
fn announce(to: &Path, format: i64, made: &str, file: &str) -> Any<()> {
    let name = to.file_name().and_then(|n| n.to_str()).ok_or("no name")?;
    let release = Release {
        format,
        made: made.into(),
        url: format!("{}/download/{made}/{name}", fetch::RELEASES),
        size: std::fs::metadata(to)?.len(),
        sha256: fetch::sum(to, &AtomicBool::new(false)).map_err(|e| e.to_string())?,
    };
    Ok(std::fs::write(to.with_file_name(file), release.to_json())?)
}

fn open(path: &Path) -> rusqlite::Result<Connection> {
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
}

fn html(db: &Connection, id: i64) -> Any<String> {
    let (encoding, body): (String, Vec<u8>) =
        db.prepare_cached("SELECT encoding, body FROM bodies WHERE id = ?1")?.query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    store::decode(&encoding, &body).ok_or_else(|| format!("page {id}: cannot be unpacked").into())
}

/// Do something with each of a list, on all processors but one.
fn each<T: Sync, R: Send>(list: &[T], make: impl Fn() -> Any<Connection> + Sync, run: impl Fn(&Connection, &T) -> Any<R> + Sync) -> Any<Vec<R>> {
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::with_capacity(list.len()));
    thread::scope(|s| {
        let workers: Vec<_> = (0..thread::available_parallelism().map_or(1, |n| n.get().max(2) - 1))
            .map(|_| {
                s.spawn(|| -> Any<()> {
                    let db = make()?;
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(one) = list.get(i) else { return Ok(()) };
                        let result = run(&db, one)?;
                        done.lock().unwrap().push((i, result));
                    }
                })
            })
            .collect();
        workers.into_iter().try_for_each(|w| w.join().map_err(|_| "a thread failed")?)
    })?;
    let mut done = done.into_inner().map_err(|_| "a thread failed")?;
    done.sort_by_key(|(i, _)| *i);
    Ok(done.into_iter().map(|(_, r)| r).collect())
}

fn read_work(db: &Connection, urn: &str) -> Any<Work> {
    let list: Vec<(i64, String, String)> = db
        .prepare_cached("SELECT id, passage, date(fetched_at, 'unixepoch') FROM pages WHERE kind = 'read' AND status = 1 AND work = ?1 ORDER BY id")?
        .query_map([urn], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    let short = urn.rsplit(':').next().unwrap_or_default();
    let about: i64 = db
        .query_row("SELECT id FROM pages WHERE kind = 'work' AND status = 1 AND work = ?1", [short], |r| r.get(0))
        .map_err(|e| format!("{urn}: no page about it: {e}"))?;
    let licence = html::licence(&html(db, about)?).ok_or_else(|| format!("{urn}: no licence"))?;
    let mut work = Work { urn: urn.into(), greek: false, shared: Default::default(), licence, passages: Vec::new(), quotes: 0 };
    for (id, name, accessed) in list {
        let mut page = Page::parse(&html(db, id)?).ok_or_else(|| format!("{urn}:{name}: cannot be read"))?;
        if page.urn != format!("{urn}:{name}") {
            return Err(format!("{urn}:{name}: says it is {}", page.urn).into());
        }
        work.quotes += open_quotes(&mut page);
        let shared = [page.author.clone(), page.title.clone(), page.edition.clone()];
        if work.passages.is_empty() {
            work.shared = shared;
            work.greek = page.greek;
        } else if work.shared != shared {
            return Err(format!("{urn}:{name}: {shared:?}, but the work has {:?}", work.shared).into());
        }
        let kept = texts::write(&page).ok_or_else(|| format!("{urn}:{name}: has a control character"))?;
        let [author, title, edition] = work.shared.clone();
        let again = texts::read(&kept).map(|p| Page { author, title, edition, translator: page.translator.clone(), urn: page.urn.clone(), ..p });
        if again.as_ref() != Some(&page) {
            return Err(format!("{urn}:{name}: does not read back").into());
        }
        work.passages.push(Passage { name, translator: page.translator, accessed, kept });
    }
    Ok(work)
}

/// The passages of a work, in runs that make a block.
fn blocks(work: &Work) -> Vec<&[Passage]> {
    let (mut out, mut from, mut size) = (Vec::new(), 0, 0);
    for (i, p) in work.passages.iter().enumerate() {
        size += p.kept.len();
        if size >= BLOCK {
            out.push(&work.passages[from..=i]);
            (from, size) = (i + 1, 0);
        }
    }
    if from < work.passages.len() {
        out.push(&work.passages[from..]);
    }
    out
}

/// A dictionary from passages spread over all the works of a language.
fn dictionary(works: &[Work], greek: bool) -> Any<Vec<u8>> {
    // Works of one language only still need two
    let any = works.iter().any(|w| w.greek == greek);
    let all: Vec<&str> = works.iter().filter(|w| !any || w.greek == greek).flat_map(|w| &w.passages).map(|p| p.kept.as_str()).collect();
    let size: usize = all.iter().map(|t| t.len()).sum();
    let step = (size / SAMPLE).max(1);
    let samples: Vec<&str> = all.into_iter().step_by(step).collect();
    Ok(zstd::dict::from_samples(&samples, DICTIONARY.min(size / 100))?)
}

/// `author` is the number of one whose works alone are wanted, such as tlg0012.
fn run(pages: &Path, folder: &Path, author: &str) -> Any<()> {
    let db = open(pages)?;
    let left: i64 = db.query_row("SELECT count(*) FROM pages WHERE status IN (0, 3)", [], |r| r.get(0))?;
    if left > 0 {
        return Err(format!("{left} pages are still to be fetched, or failed").into());
    }
    let urns: Vec<String> =
        db.prepare("SELECT work FROM pages WHERE kind = 'read' AND status = 1 GROUP BY work ORDER BY min(id)")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let of = |work: &str| author.is_empty() || work.split(':').next_back().is_some_and(|w| w.split('.').next() == Some(author));
    let urns: Vec<String> = urns.into_iter().filter(|u| of(u) && !HELD.contains(&u.as_str())).collect();
    println!("Reading {} works…", urns.len());
    let works = each(&urns, || Ok(open(pages)?), |db, urn| read_work(db, urn))?;
    let authors: Vec<i64> = db.prepare("SELECT id FROM pages WHERE kind = 'author' AND status = 1")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let mut authors = each(&authors, || Ok(open(pages)?), |db, id| Author::parse(&html(db, *id)?).ok_or_else(|| format!("author {id}: cannot be read").into()))?;
    authors.iter_mut().for_each(|a| a.works.retain(|w| of(&w.id)));
    authors.retain(|a| !a.works.is_empty());
    authors.sort_by_key(|a| a.name.to_lowercase());

    println!("{} quotation marks turned to open", works.iter().map(|w| w.quotes).sum::<usize>());
    println!("Making the dictionaries…");
    let dictionaries = thread::scope(|s| {
        let works = &works;
        let both = [false, true].map(|greek| s.spawn(move || dictionary(works, greek)));
        both.into_iter().map(|d| d.join().map_err(|_| "a thread failed")?).collect::<Any<Vec<_>>>()
    })?;

    println!("Compressing…");
    let date: String = db.query_row("SELECT date('now')", [], |r| r.get(0))?;
    let to = folder.join(if author.is_empty() { format!("diptych-texts-{date}.sqlite") } else { format!("{author}.sqlite") });
    let part = to.with_extension("part");
    std::fs::create_dir_all(folder)?;
    let _ = std::fs::remove_file(&part);
    let all: Vec<(usize, &[Passage])> = works.iter().enumerate().flat_map(|(w, work)| blocks(work).into_iter().map(move |b| (w, b))).collect();
    let packed = each(&all, || Ok(Connection::open_in_memory()?), |_, (w, passages)| {
        let whole = packed::block(passages.iter().map(|p| p.kept.as_str()));
        let bytes = Compressor::with_dictionary(LEVEL, &dictionaries[works[*w].greek as usize])?.compress(whole.as_bytes())?;
        Ok((whole.len(), bytes))
    })?;

    let mut out = Connection::open(&part)?;
    out.execute_batch(&format!("PRAGMA page_size = 4096; PRAGMA journal_mode = OFF; PRAGMA application_id = {KIND}; PRAGMA user_version = {FORMAT}; {}{SCHEMA}", packed::SCHEMA))?;
    let tx = out.transaction()?;
    for (key, value) in [("made", date.as_str()), ("licence", LICENCE), ("credits", CREDITS), ("source", "https://reader.humanitext.ai/")] {
        tx.execute("INSERT INTO about VALUES (?1, ?2)", [key, value])?;
    }
    for (i, bytes) in dictionaries.iter().enumerate() {
        tx.execute("INSERT INTO dictionaries VALUES (?1, ?2)", params![i as i64, bytes])?;
    }
    let there: BTreeSet<&str> = works.iter().filter_map(|w| w.urn.rsplit(':').next()).collect();
    let mut missing = 0;
    for (i, a) in authors.iter().enumerate() {
        tx.execute("INSERT INTO authors VALUES (?1, ?2, ?3)", params![i as i64, a.name, a.about])?;
        for (place, w) in a.works.iter().enumerate() {
            missing += !there.contains(w.id.as_str()) as usize;
            tx.execute("INSERT INTO shelf VALUES (?1, ?2, ?3, ?4, ?5)", params![i as i64, place as i64, w.id, w.title, w.summary])?;
        }
    }
    for (i, w) in works.iter().enumerate() {
        let [author, title, edition] = &w.shared;
        tx.execute("INSERT INTO works VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![i as i64, w.urn, author, title, edition, w.licence])?;
    }
    let translators: BTreeSet<&str> = works.iter().flat_map(|w| &w.passages).map(|p| p.translator.as_str()).collect();
    let translators: BTreeMap<&str, i64> = translators.into_iter().zip(0..).collect();
    for (name, id) in &translators {
        tx.execute("INSERT INTO translators VALUES (?1, ?2)", params![id, name])?;
    }
    for (b, ((w, passages), (size, bytes))) in all.iter().zip(&packed).enumerate() {
        tx.execute("INSERT INTO blocks VALUES (?1, ?2, ?3, ?4)", params![b as i64, works[*w].greek as i64, *size as i64, bytes])?;
        for (place, p) in passages.iter().enumerate() {
            tx.execute("INSERT INTO passages (work, passage, block, place, translator, accessed) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![*w as i64, p.name, b as i64, place as i64, translators[p.translator.as_str()], p.accessed])?;
        }
    }
    tx.commit()?;
    out.execute_batch("ANALYZE; VACUUM")?;
    drop(out);

    println!("Reading it back…");
    // As the apps do, and against the pages themselves
    let wrong = check(&part, &works)?;
    if wrong > 0 {
        return Err(format!("{wrong} passages do not read back").into());
    }
    std::fs::rename(&part, &to)?;
    if author.is_empty() {
        announce(&to, FORMAT, &date, "texts.json")?;
    }
    let kept: usize = works.iter().flat_map(|w| &w.passages).map(|p| p.kept.len()).sum();
    println!(
        "{}: {:.1} MB, from {:.1} MB of text; {} passages in {} blocks, {} works, {} authors; {missing} works on the shelves have no English text",
        to.display(),
        std::fs::metadata(&to)?.len() as f64 / 1e6,
        kept as f64 / 1e6,
        works.iter().map(|w| w.passages.len()).sum::<usize>(),
        all.len(),
        works.len(),
        authors.len(),
    );
    Ok(())
}

fn check(file: &Path, works: &[Work]) -> Any<usize> {
    let wrong = each(works, || Ok(Connection::open_in_memory()?), |_, w| {
        let texts = Texts::open(file)?;
        let names = texts.passages(&w.urn)?;
        let mut wrong = !names.iter().eq(w.passages.iter().map(|p| &p.name)) as usize;
        for p in &w.passages {
            let page = texts.page(&w.urn, &p.name)?;
            let same = page.is_some_and(|page| {
                texts::write(&page).as_deref() == Some(&p.kept) && [&page.author, &page.title, &page.edition].into_iter().eq(&w.shared) && page.translator == p.translator
            });
            wrong += !same as usize;
        }
        Ok(wrong)
    })?;
    Ok(wrong.into_iter().sum())
}

#[cfg(test)]
mod tests {
    use super::*;
    use diptych_core::page::Row;

    #[test]
    fn quotations_open_with_an_opening_mark() {
        let text = |t: &str| Bit::Text(t.into());
        let marked = |bits: Vec<Bit>| {
            let mut page = Page { rows: vec![Row { translation: bits, ..Row::default() }], ..Page::default() };
            let n = open_quotes(&mut page);
            (n, page.rows.remove(0).translation)
        };
        assert_eq!(marked(vec![text("”Old man,” he said, ”go.” ”")]), (2, vec![text("“Old man,” he said, “go.” ”")]));
        let split = vec![text("He said: ”"), Bit::Marker("5".into()), text("Go” away")];
        assert_eq!(marked(split), (1, vec![text("He said: “"), Bit::Marker("5".into()), text("Go” away")]));
        assert_eq!(marked(vec![text("He went”"), text("and")]).0, 0);
    }
}
