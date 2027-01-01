//! The file of the dictionaries for the phone, from the one that the desktop
//! makes for itself.

use crate::{Any, LEVEL, announce, each, open};
use diptych_core::dictionary::{self, Dictionary, FORMAT, KIND, SCHEMA, letters};
use diptych_core::packed;
use rusqlite::{Connection, params};
use std::path::Path;
use zstd::bulk::Compressor;

/// So much text in a block, at least: each look-up unpacks one or two.
const BLOCK: usize = 64 << 10;
const DICTIONARY: usize = 128 << 10;
const SAMPLE: usize = 24 << 20;
const LANGS: [&str; 2] = ["grc", "la"];

const LICENCE: &str = "CC BY-SA 4.0, https://creativecommons.org/licenses/by-sa/4.0/";
const CREDITS: &str = "Liddell, Scott, Jones, A Greek-English Lexicon, and Lewis and Short, A Latin Dictionary: Perseus Digital Library, \
    Tufts University, corrected by Helma Dik and Logeion, CC BY-SA 4.0. Forms of words: Morpheus, by the Perseus Digital Library, \
    CC BY-SA 3.0 US. All prepared by P. J. Heslin for Diogenes. Changes: spellings that differ in accents, or in u and v, i and j, \
    were merged, and the data put into one file.";

struct Entry {
    id: i64,
    head: String,
    bare: String,
    xml: String,
}

/// Pieces that follow each other, in runs that make a block. `alike` ones stay
/// together.
fn runs<T>(all: &[T], size: impl Fn(&T) -> usize, alike: impl Fn(&T, &T) -> bool) -> Vec<&[T]> {
    let (mut out, mut from, mut sum) = (Vec::new(), 0, 0);
    for (i, one) in all.iter().enumerate() {
        sum += size(one);
        if sum >= BLOCK && all.get(i + 1).is_none_or(|next| !alike(one, next)) {
            out.push(&all[from..=i]);
            (from, sum) = (i + 1, 0);
        }
    }
    if from < all.len() {
        out.push(&all[from..]);
    }
    out
}

/// Compress blocks with a dictionary made from some of them.
fn pack(blocks: &[String]) -> Any<(Vec<u8>, Vec<Vec<u8>>)> {
    let size: usize = blocks.iter().map(String::len).sum();
    let samples: Vec<&str> = blocks.iter().step_by((size / SAMPLE).max(1)).flat_map(|b| b.split(packed::PART)).filter(|s| s.len() > 8).collect();
    let dictionary = zstd::dict::from_samples(&samples, DICTIONARY)?;
    let bytes = each(blocks, || Ok(Connection::open_in_memory()?), |_, b| Ok(Compressor::with_dictionary(LEVEL, &dictionary)?.compress(b.as_bytes())?))?;
    Ok((dictionary, bytes))
}

pub fn run(from: &Path, folder: &Path) -> Any<()> {
    let db = open(from)?;
    let date: String = db.query_row("SELECT date('now')", [], |r| r.get(0))?;
    let to = folder.join(format!("diptych-dictionaries-{date}.sqlite"));
    let part = to.with_extension("part");
    std::fs::create_dir_all(folder)?;
    let _ = std::fs::remove_file(&part);
    let mut out = Connection::open(&part)?;
    out.execute_batch(&format!("PRAGMA journal_mode = OFF; PRAGMA application_id = {KIND}; PRAGMA user_version = {FORMAT}; {}{SCHEMA}", packed::SCHEMA))?;
    let tx = out.transaction()?;
    for (key, value) in [("made", date.as_str()), ("licence", LICENCE), ("credits", CREDITS), ("source", "https://d.iogen.es/")] {
        tx.execute("INSERT INTO about VALUES (?1, ?2)", [key, value])?;
    }
    let mut next = 0;
    let mut keep = |kind: i64, blocks: &[String]| -> Any<i64> {
        let (dictionary, bytes) = pack(blocks)?;
        tx.execute("INSERT INTO dictionaries VALUES (?1, ?2)", params![kind, dictionary])?;
        let first = next;
        for (text, bytes) in blocks.iter().zip(&bytes) {
            tx.execute("INSERT INTO blocks VALUES (?1, ?2, ?3, ?4)", params![next, kind, text.len() as i64, bytes])?;
            next += 1;
        }
        println!("  {:.1} MB, from {:.1}", bytes.iter().map(Vec::len).sum::<usize>() as f64 / 1e6, blocks.iter().map(String::len).sum::<usize>() as f64 / 1e6);
        Ok(first)
    };
    for (l, lang) in LANGS.into_iter().enumerate() {
        println!("The entries of {lang}…");
        let entries: Vec<Entry> = db
            .prepare("SELECT id, head, bare, xml FROM entries WHERE lang = ?1 ORDER BY id")?
            .query_map([lang], |r| Ok(Entry { id: r.get(0)?, head: r.get(1)?, bare: r.get(2)?, xml: r.get(3)? }))?
            .collect::<Result<_, _>>()?;
        let groups = runs(&entries, |e| e.xml.len(), |_, _| false);
        let blocks: Vec<String> = groups.iter().map(|g| packed::block(g.iter().map(|e| e.xml.as_str()))).collect();
        let first = keep(2 * l as i64, &blocks)?;
        for (b, group) in groups.iter().enumerate() {
            for (place, e) in group.iter().enumerate() {
                let brief = e.xml.chars().count() < 350;
                tx.execute("INSERT INTO entries VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)", params![lang, e.id, e.head, e.bare, brief, first + b as i64, place as i64])?;
            }
        }
        println!("The forms of {lang}…");
        let mut forms: Vec<(String, String)> = db
            .prepare("SELECT key, analyses FROM forms WHERE lang = ?1")?
            .query_map([lang], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .map(|r| r.map(|(key, all)| (letters(&key), dictionary::write_form(&key, &all))))
            .collect::<Result<_, _>>()?;
        forms.sort_unstable();
        let groups = runs(&forms, |f| f.1.len(), |a, b| a.0 == b.0);
        let blocks: Vec<String> = groups.iter().map(|g| packed::block(g.iter().map(|f| f.1.as_str()))).collect();
        let first = keep(2 * l as i64 + 1, &blocks)?;
        for (b, group) in groups.iter().enumerate() {
            tx.execute("INSERT INTO forms VALUES (?1, ?2, ?3)", params![lang, group[0].0, first + b as i64])?;
        }
    }
    tx.commit()?;
    out.execute_batch("ANALYZE; VACUUM")?;
    drop(out);

    println!("Comparing…");
    let wrong = compare(from, &part)?;
    if wrong > 0 {
        return Err(format!("{wrong} words or entries differ").into());
    }
    std::fs::rename(&part, &to)?;
    announce(&to, FORMAT, &date, "dictionaries.json")?;
    println!("{}: {:.1} MB", to.display(), std::fs::metadata(&to)?.len() as f64 / 1e6);
    Ok(())
}

/// Look up every form and read every entry in both files.
fn compare(plain: &Path, packed: &Path) -> Any<usize> {
    let db = open(plain)?;
    let count: i64 = db.query_row("SELECT max(rowid) FROM forms", [], |r| r.get(0))?;
    let steps: Vec<(i64, bool)> = (0..=count / 5000).flat_map(|i| [(i * 5000, true), (i * 5000, false)]).collect();
    let wrong = each(&steps, || Ok(open(plain)?), |db, &(from, forms)| {
        let (a, b) = (Dictionary::open(plain).ok_or("the dictionary cannot be opened")?, Dictionary::open_packed(packed)?);
        let mut wrong = 0;
        if forms {
            let keys: Vec<(String, String)> = db
                .prepare_cached("SELECT lang, key FROM forms WHERE rowid > ?1 AND rowid <= ?1 + 5000")?
                .query_map([from], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<_, _>>()?;
            for (lang, key) in keys {
                wrong += (a.keyed(&lang, &key)? != b.keyed(&lang, &key)?) as usize;
            }
        } else {
            let ids: Vec<(String, i64)> = db
                .prepare_cached("SELECT lang, id FROM entries WHERE rowid > ?1 AND rowid <= ?1 + 5000")?
                .query_map([from], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<_, _>>()?;
            for (lang, id) in ids {
                wrong += (a.entry(lang == "grc", id) != b.entry(lang == "grc", id)) as usize;
            }
        }
        Ok(wrong)
    })?;
    Ok(wrong.into_iter().sum())
}
