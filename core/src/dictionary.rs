//! The dictionaries, offline: Liddell-Scott-Jones and Lewis & Short, and
//! what every inflected form is a form of. The data are Perseus's, as P. J.
//! Heslin prepared them for Diogenes.

use crate::packed::{PART, Packed};
use crate::spans::{Span, Style, push};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

/// For each language, its file of forms and its lexicon.
pub const FILES: [(&str, &str, &str); 2] = [
    ("grc", "greek-analyses.txt", "grc.lsj.xml"),
    ("la", "latin-analyses.txt", "lat.ls.perseus-eng1.xml"),
];

/// A word of the dictionary that a form may come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lemma {
    pub entry: i64,
    pub head: String,
    pub gloss: String,
    /// E.g. "fem acc sg".
    pub parses: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub lemmas: Vec<Lemma>,
    /// Found only without regard to the accents.
    pub loosely: bool,
}

/// A paragraph of an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sense {
    pub level: usize,
    pub label: String,
    pub spans: Vec<Span>,
}

/// The same data in two files: a plain one that the desktop makes for itself,
/// and a packed one to download, a tenth of its size.
enum Data {
    Plain(Connection),
    Packed(Packed),
}

pub struct Dictionary {
    data: Data,
}

/// In the header of the packed file.
pub const KIND: i64 = 0x4469_4478;
pub const FORMAT: i64 = 1;

/// With that of [`packed`](crate::packed). The forms lie in the order of their
/// letters, whatever the accents; `first` is the first of a block, and those of
/// the same letters are all in the same.
pub const SCHEMA: &str = "
    CREATE TABLE entries (lang TEXT NOT NULL, id INTEGER NOT NULL, head TEXT NOT NULL, bare TEXT NOT NULL,
        brief INTEGER NOT NULL, block INTEGER NOT NULL, place INTEGER NOT NULL, PRIMARY KEY (lang, id)) WITHOUT ROWID;
    CREATE INDEX by_head ON entries (bare, lang);
    CREATE TABLE forms (lang TEXT NOT NULL, first TEXT NOT NULL, block INTEGER NOT NULL, PRIMARY KEY (lang, first)) WITHOUT ROWID;
";

/// Between the analyses of a form, and between their fields.
const ANALYSIS: char = '\u{1e}';
const FIELD: char = '\u{1f}';

/// A form and its analyses, as the packed file has them.
pub fn write_form(key: &str, line: &str) -> String {
    let mut out = String::from(key);
    for (entry, gloss, parse) in analyses(line) {
        out.extend([ANALYSIS.to_string(), entry.to_string(), FIELD.to_string(), gloss.into(), FIELD.to_string(), parse.into()]);
    }
    out
}

/// (entry, gloss, parse)
type Analysis = (i64, String, String);

fn read_form(form: &str) -> Option<(&str, Vec<Analysis>)> {
    let (key, rest) = form.split_once(ANALYSIS).unwrap_or((form, ""));
    let one = |a: &str| {
        let mut fields = a.split(FIELD);
        Some((fields.next()?.parse().ok()?, fields.next()?.into(), fields.next()?.into()))
    };
    Some((key, rest.split(ANALYSIS).filter_map(one).collect()))
}

/// The Beta Code of a word: small letters, each followed by its breathing,
/// accent and iota subscript. No diaeresis: the analyses have none.
pub fn beta(word: &str) -> String {
    let mut out = String::new();
    let mut marks: [Option<char>; 3] = [None; 3];
    let flush = |out: &mut String, marks: &mut [Option<char>; 3]| {
        marks.iter_mut().for_each(|m| out.extend(m.take()));
    };
    for c in word.nfd() {
        match c {
            '\u{313}' | '\u{343}' => marks[0] = Some(')'),
            '\u{314}' => marks[0] = Some('('),
            // A grave is an acute before another word
            '\u{301}' | '\u{300}' => marks[1] = Some('/'),
            '\u{342}' | '\u{303}' => marks[1] = Some('='),
            '\u{345}' => marks[2] = Some('|'),
            c => {
                flush(&mut out, &mut marks);
                let c = c.to_lowercase().next().unwrap_or(c);
                const GREEK: &str = "αβγδεζηθικλμνξοπρσςτυφχψωϝ";
                const BETA: &[u8] = b"abgdezhqiklmncoprsstufxywv";
                if let Some(i) = GREEK.chars().position(|g| g == c) {
                    out.push(BETA[i] as char);
                } else if matches!(c, '\'' | '’' | 'ʼ' | '᾽' | '᾿') {
                    out.push('\'');
                }
            }
        }
    }
    flush(&mut out, &mut marks);
    out
}

/// The same for a word already in Beta Code, with its capitals (*)a) and
/// the odd marks of the file.
fn plain_beta(code: &str) -> String {
    let mut out = String::new();
    let mut held = String::new();
    let mut capital = false;
    for c in code.chars() {
        match c {
            '*' => capital = true,
            ')' | '(' | '/' | '=' | '\\' if capital => held.push(if c == '\\' { '/' } else { c }),
            '\\' => out.push('/'),
            '!' | '+' | '_' | '^' | ',' => {}
            c => {
                out.extend(c.to_lowercase());
                if capital && c.is_alphabetic() {
                    out.push_str(&held);
                    held.clear();
                    capital = false;
                }
            }
        }
    }
    out
}

pub fn letters(key: &str) -> String {
    key.chars().filter(|c| c.is_alphabetic()).collect()
}

/// A Latin word without its macrons, in small letters, with u for v and i
/// for j: editions differ.
pub fn latin(word: &str) -> String {
    word.nfd()
        .filter(|c| c.is_ascii_alphabetic())
        .map(|c| match c.to_ascii_lowercase() {
            'v' => 'u',
            'j' => 'i',
            c => c,
        })
        .collect()
}

/// The word in a selection, if it is one.
pub fn word(selection: &str) -> Option<String> {
    // Numbers of notes and markers are not of the text
    let kept = |c: char| c.is_alphabetic() || matches!(c, '\u{300}'..='\u{36f}' | '\'' | '’' | 'ʼ' | '᾽' | '᾿');
    let mut words = selection.split(|c: char| !kept(c)).filter(|w| w.chars().any(char::is_alphabetic));
    let word = words.next()?;
    let quotes: &[char] = &['\'', '’', 'ʼ', '᾽', '᾿'];
    // An apostrophe before a word is a quotation mark; after, an elision
    words.next().is_none().then(|| word.trim_start_matches(quotes).to_string())
}

impl Dictionary {
    pub fn open(path: &Path) -> Option<Dictionary> {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
        Some(Dictionary { data: Data::Plain(db) })
    }

    /// Open the file to download. An error says why it cannot be read.
    pub fn open_packed(path: &Path) -> Result<Dictionary, String> {
        Ok(Dictionary { data: Data::Packed(Packed::open(path, KIND, FORMAT, "dictionaries")?) })
    }

    /// Whether the file is whole.
    pub fn check(&self) -> Result<(), String> {
        if let Data::Packed(file) = &self.data { file.check() } else { Ok(()) }
    }

    /// What is said about the file, such as the day it was made.
    pub fn about(&self, key: &str) -> Option<String> {
        if let Data::Packed(file) = &self.data { file.about(key) } else { None }
    }

    pub fn find(&self, word: &str, is_greek: bool) -> Result<Found, String> {
        if !is_greek {
            let key = latin(word);
            let found = self.forms("la", true, &key)?;
            if !found.is_empty() {
                return Ok(Found { lemmas: found, loosely: false });
            }
            for ending in ["que", "ue", "ne"] {
                if let Some(stem) = key.strip_suffix(ending) {
                    let lemmas = self.forms("la", true, stem)?;
                    if !lemmas.is_empty() {
                        return Ok(Found { lemmas, loosely: false });
                    }
                }
            }
            return Ok(Found { lemmas: self.heads("la", &key)?, loosely: false });
        }
        let key = beta(word);
        let mut keys = vec![key.clone()];
        // Before an enclitic a word has a second accent
        if key.matches(['/', '=']).count() > 1
            && let Some(at) = key.rfind('/')
        {
            keys.push(format!("{}{}", &key[..at], &key[at + 1..]));
        }
        for key in &keys {
            let lemmas = self.forms("grc", true, key)?;
            if !lemmas.is_empty() {
                return Ok(Found { lemmas, loosely: false });
            }
        }
        let bare = letters(&key);
        let mut lemmas = self.forms("grc", false, &bare)?;
        if lemmas.is_empty() {
            lemmas = self.heads("grc", &bare)?;
        }
        Ok(Found { lemmas, loosely: true })
    }

    /// The analyses of the forms with this key, or else with these letters.
    fn rows(&self, lang: &str, exact: bool, key: &str) -> Result<Vec<Analysis>, String> {
        let text = |e: rusqlite::Error| e.to_string();
        match &self.data {
            Data::Plain(db) => {
                let column = if exact { "key" } else { "bare" };
                let mut query =
                    db.prepare_cached(&format!("SELECT analyses FROM forms WHERE lang = ?1 AND {column} = ?2 LIMIT 12")).map_err(text)?;
                let rows = query.query_map([lang, key], |r| r.get::<_, String>(0)).map_err(text)?;
                let mut out = Vec::new();
                for row in rows {
                    out.extend(analyses(&row.map_err(text)?).map(|(entry, gloss, parse)| (entry, gloss.to_string(), parse.to_string())));
                }
                Ok(out)
            }
            Data::Packed(file) => {
                let bare = if exact && lang == "grc" { letters(key) } else { key.into() };
                let mut query =
                    file.db.prepare_cached("SELECT block FROM forms WHERE lang = ?1 AND first <= ?2 ORDER BY first DESC LIMIT 1").map_err(text)?;
                let block = query.query_row([lang, &bare], |r| r.get(0)).optional().map_err(text)?;
                let Some(block) = block else { return Ok(Vec::new()) };
                let forms = file.unpack(block)?;
                let wanted = |form: &&str| {
                    let end = form.find(ANALYSIS).unwrap_or(form.len());
                    if exact { form[..end] == *key } else { letters(&form[..end]) == bare }
                };
                Ok(forms.split(PART).filter(wanted).take(12).filter_map(read_form).flat_map(|(_, all)| all).collect())
            }
        }
    }

    /// The words that the form with this very key may come from.
    pub fn keyed(&self, lang: &str, key: &str) -> Result<Vec<Lemma>, String> {
        self.forms(lang, true, key)
    }

    fn forms(&self, lang: &str, exact: bool, key: &str) -> Result<Vec<Lemma>, String> {
        if key.is_empty() {
            return Ok(Vec::new());
        }
        let mut lemmas: Vec<(bool, Lemma)> = Vec::new();
        for (entry, gloss, parse) in self.rows(lang, exact, key)? {
            let at = match lemmas.iter().position(|(_, l)| l.entry == entry) {
                Some(at) => at,
                None => {
                    let Some((head, brief)) = self.head(lang, entry)? else { continue };
                    lemmas.push((brief, Lemma { entry, head, gloss: unmarked(&gloss), parses: Vec::new() }));
                    lemmas.len() - 1
                }
            };
            let parses = &mut lemmas[at].1.parses;
            if !parse.is_empty() && !parses.contains(&parse) {
                parses.push(parse);
            }
        }
        // Entries that only refer to another ("v. divitiae init.") go last
        lemmas.sort_by_key(|(brief, _)| *brief);
        Ok(lemmas.into_iter().map(|(_, lemma)| lemma).collect())
    }

    /// The headword of an entry, and whether the entry is brief.
    fn head(&self, lang: &str, entry: i64) -> Result<Option<(String, bool)>, String> {
        let (db, brief) = match &self.data {
            Data::Plain(db) => (db, "length(xml) < 350"),
            Data::Packed(file) => (&file.db, "brief"),
        };
        db.prepare_cached(&format!("SELECT head, {brief} FROM entries WHERE lang = ?1 AND id = ?2"))
            .and_then(|mut q| q.query_row(params![lang, entry], |r| Ok((r.get(0)?, r.get(1)?))).optional())
            .map_err(|e| e.to_string())
    }

    /// The entries under this very word.
    fn heads(&self, lang: &str, bare: &str) -> Result<Vec<Lemma>, String> {
        let db = match &self.data {
            Data::Plain(db) => db,
            Data::Packed(file) => &file.db,
        };
        db.prepare_cached("SELECT id, head FROM entries WHERE lang = ?1 AND bare = ?2 AND bare <> '' ORDER BY id LIMIT 6")
            .and_then(|mut q| {
                q.query_map([lang, bare], |r| Ok(Lemma { entry: r.get(0)?, head: r.get(1)?, gloss: String::new(), parses: Vec::new() }))?.collect()
            })
            .map_err(|e| e.to_string())
    }

    fn xml(&self, lang: &str, entry: i64) -> Result<String, String> {
        match &self.data {
            Data::Plain(db) => {
                db.query_row("SELECT xml FROM entries WHERE lang = ?1 AND id = ?2", params![lang, entry], |r| r.get(0)).map_err(|e| e.to_string())
            }
            Data::Packed(file) => {
                let (block, place) = file
                    .db
                    .query_row("SELECT block, place FROM entries WHERE lang = ?1 AND id = ?2", params![lang, entry], |r| Ok((r.get(0)?, r.get(1)?)))
                    .map_err(|e| e.to_string())?;
                file.part(block, place)
            }
        }
    }

    /// The text of an entry.
    pub fn entry(&self, is_greek: bool, entry: i64) -> Vec<Sense> {
        let lang = if is_greek { "grc" } else { "la" };
        self.xml(lang, entry).map(|xml| senses(&xml)).unwrap_or_default()
    }
}

/// A gloss without the tags that some have from Perseus; a tag can be cut off at the end.
fn unmarked(gloss: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in gloss.chars() {
        match c {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&").trim().to_string()
}

/// The (entry, gloss, parse) of "{64864101 9 mh=nis<TAB>wrath<TAB>fem acc sg}{...".
fn analyses(line: &str) -> impl Iterator<Item = (i64, &str, &str)> {
    line.split('{').filter_map(|a| {
        let mut parts = a.trim_end().trim_end_matches('}').split('\t');
        let entry = parts.next()?.split(' ').next()?.parse().ok()?;
        Some((entry, parts.next()?.trim(), parts.next()?.trim()))
    })
}

pub fn senses(xml: &str) -> Vec<Sense> {
    let Ok(doc) = roxmltree::Document::parse(xml) else { return Vec::new() };
    let mut out = vec![Sense { level: 0, label: String::new(), spans: Vec::new() }];
    for node in doc.root_element().children() {
        walk(node, &Style::default(), &mut out);
    }
    for sense in &mut out {
        tidy(&mut sense.spans);
    }
    out.retain(|s| !s.spans.is_empty() || !s.label.is_empty());
    out
}

/// No space at either end, and no comma at the start: what follows the
/// headword has one.
fn tidy(spans: &mut Vec<Span>) {
    while let Some(first) = spans.first_mut().filter(|s| s.style == Style::default()) {
        first.text = first.text.trim_start_matches(|c: char| c == ',' || c.is_whitespace()).into();
        if !first.text.is_empty() {
            break;
        }
        spans.remove(0);
    }
    while let Some(last) = spans.last_mut().filter(|s| s.style == Style::default()) {
        last.text.truncate(last.text.trim_end().len());
        if !last.text.is_empty() {
            break;
        }
        spans.pop();
    }
}

fn walk(node: roxmltree::Node, style: &Style, out: &mut Vec<Sense>) {
    if let Some(text) = node.text().filter(|_| node.is_text()) {
        if let Some(sense) = out.last_mut() {
            push(&mut sense.spans, text, style);
        }
        return;
    }
    let mut style = style.clone();
    match node.tag_name().name() {
        "" | "head" | "figure" => return,
        "sense" => out.push(Sense {
            level: node.attribute("level").and_then(|l| l.parse().ok()).unwrap_or(1),
            label: node.attribute("n").unwrap_or_default().into(),
            spans: Vec::new(),
        }),
        "i" | "title" => style.italic = true,
        "bibl" => style.aside = true,
        _ => {}
    }
    for child in node.children() {
        walk(child, &style, out);
    }
}

/// Make the database at `to` from the files in `work`. `say` is told how it
/// goes.
pub fn build(work: &Path, to: &Path, say: impl Fn(&str)) -> Result<(), String> {
    say("Preparing the dictionaries…");
    let part = to.with_extension("part");
    let _ = std::fs::remove_file(&part);
    let sql = |e: rusqlite::Error| e.to_string();
    let mut db = Connection::open(&part).map_err(sql)?;
    db.execute_batch(
        "PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF;
         CREATE TABLE entries (lang TEXT, id INTEGER, head TEXT, bare TEXT, xml TEXT, PRIMARY KEY (lang, id));
         CREATE TABLE forms (lang TEXT, key TEXT, bare TEXT, analyses TEXT);",
    )
    .map_err(sql)?;
    let tx = db.transaction().map_err(sql)?;
    for (lang, forms, lexicon) in FILES {
        let open = |name: &str| {
            let path = work.join(name);
            std::fs::File::open(&path).map(BufReader::new).map_err(|e| format!("{}: {e}", path.display()))
        };
        let is_greek = lang == "grc";
        // An entry a line; the analyses know them by where they start
        let mut file = open(lexicon)?;
        let mut insert = tx.prepare("INSERT INTO entries VALUES (?1, ?2, ?3, ?4, ?5)").map_err(sql)?;
        let (mut at, mut line) = (0, String::new());
        loop {
            line.clear();
            let n = file.read_line(&mut line).map_err(|e| format!("{lexicon}: {e}"))?;
            if n == 0 {
                break;
            }
            let head = head(&line);
            let bare = if is_greek { letters(&beta(&head)) } else { latin(&head) };
            insert.execute(params![lang, at as i64, head, bare, line.trim_end()]).map_err(sql)?;
            at += n;
        }
        let mut insert = tx.prepare("INSERT INTO forms VALUES (?1, ?2, ?3, ?4)").map_err(sql)?;
        let mut keys: HashMap<String, String> = HashMap::new();
        for line in open(forms)?.lines() {
            let line = line.map_err(|e| format!("{forms}: {e}"))?;
            let Some((form, analyses)) = line.split_once('\t') else { continue };
            let key = if is_greek { plain_beta(form) } else { latin(form) };
            keys.entry(key).or_default().push_str(analyses);
        }
        for (key, analyses) in keys {
            let bare = is_greek.then(|| letters(&key));
            insert.execute(params![lang, key, bare, analyses]).map_err(sql)?;
        }
    }
    tx.commit().map_err(sql)?;
    db.execute_batch(
        "CREATE INDEX by_key ON forms (key, lang);
         CREATE INDEX by_bare ON forms (bare) WHERE bare IS NOT NULL;
         CREATE INDEX by_head ON entries (bare, lang);",
    )
    .map_err(sql)?;
    db.close().map_err(|(_, e)| e.to_string())?;
    std::fs::rename(&part, to).map_err(|e| format!("{}: {e}", to.display()))
}

/// The headword of an entry's line.
fn head(line: &str) -> String {
    let Some(start) = line.find("<head") else { return String::new() };
    let rest = &line[start..];
    let Some(end) = rest.find("</head>") else { return String::new() };
    let mut out = String::new();
    let mut tag = false;
    for c in rest[..end].chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            c if !tag => out.push(c),
            _ => {}
        }
    }
    out.trim().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MENIS: &str = r#"<div2 key="mh=nis"><head lang="greek">μῆνις</head>, <gen>ἡ</gen>, gen. <cit><quote>μήνιος</quote> <bibl n="x"><author>Pl.</author> <title>R.</title> 390e</bibl></cit>:—<sense n="A" level="1"><i>wrath</i> &amp; more</sense><sense n="2" level="3">of <i>Achilles</i></sense></div2>"#;

    #[test]
    fn greek_words_become_the_keys_of_the_file() {
        assert_eq!(beta("μῆνιν"), "mh=nin");
        assert_eq!(beta("ἄειδε"), "a)/eide");
        assert_eq!(beta("Πηληϊάδεω"), "phlhia/dew");
        assert_eq!(beta("θεὰ"), "qea/");
        assert_eq!(beta("ᾧ"), "w(=|");
        assert_eq!(beta("μυρίʼ"), "muri/'");
        assert_eq!(plain_beta("*)axilleu/s"), beta("Ἀχιλλεύς"));
        assert_eq!(plain_beta("*!ri/on"), "ri/on");
    }

    #[test]
    fn latin_words_lose_what_editions_differ_in() {
        assert_eq!(latin("Verbīs"), "uerbis");
        assert_eq!(latin("jam"), latin("iam"));
    }

    #[test]
    fn a_selection_is_a_word_or_nothing() {
        assert_eq!(word(" μῆνιν, ").as_deref(), Some("μῆνιν"));
        assert_eq!(word("litora,1").as_deref(), Some("litora"));
        assert_eq!(word("ἄλγεʼ").as_deref(), Some("ἄλγεʼ"));
        assert_eq!(word("‘arma").as_deref(), Some("arma"));
        assert_eq!(word("μῆνιν ἄειδε"), None);
        assert_eq!(word(" 12, "), None);
    }

    #[test]
    fn an_entry_becomes_paragraphs() {
        let s = senses(MENIS);
        let text = |i: usize| crate::spans::plain(&s[i].spans);
        assert_eq!(s.len(), 3);
        assert!(text(0).starts_with("ἡ, gen.") && s[0].spans[0].style.greek);
        assert_eq!((s[1].label.as_str(), text(1).as_str(), s[1].spans[0].style.italic), ("A", "wrath & more", true));
        assert_eq!((s[2].level, text(2).as_str()), (3, "of Achilles"));
        assert_eq!(head(MENIS), "μῆνις");
    }

    #[test]
    fn a_gloss_has_no_tags() {
        assert_eq!(unmarked("to be <foreign lang=\"greek\">ὁμόλογος</foreign>"), "to be ὁμόλογος");
        assert_eq!(unmarked("wrath"), "wrath");
        assert_eq!(unmarked("like <foreign lang=\"gre"), "like");
    }

    #[test]
    fn builds_and_finds() {
        let dir = std::env::temp_dir().join(format!("diptych-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
        write("grc.lsj.xml", &format!("<div2><head>ἀ</head></div2>\n{MENIS}\n"));
        let at = "<div2><head>ἀ</head></div2>\n".len();
        write("greek-analyses.txt", &format!("mh=nin\t{{{at} 9 mh=nis\twrath\tfem acc sg}}\n"));
        write("lat.ls.perseus-eng1.xml", "<div1><head>vir</head>, man</div1>\n");
        write("latin-analyses.txt", "virum\t{0 9 vir\t \tmasc acc sg}\n");
        let to = dir.join("d.sqlite");
        build(&dir, &to, |_| {}).unwrap();
        let d = Dictionary::open(&to).unwrap();
        let found = d.find("μῆνιν", true).unwrap();
        assert!(!found.loosely);
        assert_eq!(found.lemmas[0].head, "μῆνις");
        assert_eq!((found.lemmas[0].gloss.as_str(), &found.lemmas[0].parses[..]), ("wrath", &["fem acc sg".to_string()][..]));
        assert!(d.find("μηνιν", true).unwrap().loosely);
        assert_eq!(d.find("uirumque", false).unwrap().lemmas[0].head, "vir");
        assert_eq!(d.find("vir", false).unwrap().lemmas[0].head, "vir");
        assert!(d.find("zzz", false).unwrap().lemmas.is_empty());
        assert_eq!(d.entry(true, at as i64).len(), 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
