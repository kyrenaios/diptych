//! The dictionaries, offline: Liddell-Scott-Jones and Lewis & Short, and
//! what every inflected form is a form of. The data are Perseus's, as P. J.
//! Heslin prepared them for Diogenes.

use crate::markup::{escape, greek};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use unicode_normalization::UnicodeNormalization;

const DATA: &str = "https://raw.githubusercontent.com/pjheslin/diogenes-prebuilt-data/master/prebuilt-data.tar.xz";
const FILES: [(&str, &str, &str); 2] = [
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

/// A paragraph of an entry, in Pango markup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sense {
    pub level: usize,
    pub label: String,
    pub markup: String,
}

pub struct Dictionary {
    db: Connection,
}

pub fn path() -> PathBuf {
    crate::store::default_path().with_file_name("dictionary.sqlite")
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

fn letters(key: &str) -> String {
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
        Some(Dictionary { db })
    }

    pub fn find(&self, word: &str, is_greek: bool) -> rusqlite::Result<Found> {
        if !is_greek {
            let key = latin(word);
            let found = self.forms("la", "key", &key)?;
            if !found.is_empty() {
                return Ok(Found { lemmas: found, loosely: false });
            }
            for ending in ["que", "ue", "ne"] {
                if let Some(stem) = key.strip_suffix(ending) {
                    let lemmas = self.forms("la", "key", stem)?;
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
            let lemmas = self.forms("grc", "key", key)?;
            if !lemmas.is_empty() {
                return Ok(Found { lemmas, loosely: false });
            }
        }
        let bare = letters(&key);
        let mut lemmas = self.forms("grc", "bare", &bare)?;
        if lemmas.is_empty() {
            lemmas = self.heads("grc", &bare)?;
        }
        Ok(Found { lemmas, loosely: true })
    }

    fn forms(&self, lang: &str, column: &str, key: &str) -> rusqlite::Result<Vec<Lemma>> {
        if key.is_empty() {
            return Ok(Vec::new());
        }
        let mut query = self
            .db
            .prepare_cached(&format!("SELECT analyses FROM forms WHERE lang = ?1 AND {column} = ?2 LIMIT 12"))?;
        let rows = query.query_map([lang, key], |r| r.get::<_, String>(0))?;
        let mut lemmas: Vec<Lemma> = Vec::new();
        for row in rows {
            for (entry, gloss, parse) in analyses(&row?) {
                let at = match lemmas.iter().position(|l| l.entry == entry) {
                    Some(at) => at,
                    None => {
                        let Some(head) = self.head(lang, entry)? else { continue };
                        lemmas.push(Lemma { entry, head, gloss: gloss.into(), parses: Vec::new() });
                        lemmas.len() - 1
                    }
                };
                if !parse.is_empty() && !lemmas[at].parses.iter().any(|p| p == parse) {
                    lemmas[at].parses.push(parse.into());
                }
            }
        }
        // Entries that only refer to another ("v. divitiae init.") go last
        let mut brief = self.db.prepare_cached("SELECT length(xml) < 350 FROM entries WHERE lang = ?1 AND id = ?2")?;
        let mut ranked = Vec::new();
        for lemma in lemmas {
            ranked.push((brief.query_row(params![lang, lemma.entry], |r| r.get::<_, bool>(0))?, lemma));
        }
        ranked.sort_by_key(|(brief, _)| *brief);
        Ok(ranked.into_iter().map(|(_, lemma)| lemma).collect())
    }

    fn head(&self, lang: &str, entry: i64) -> rusqlite::Result<Option<String>> {
        self.db
            .prepare_cached("SELECT head FROM entries WHERE lang = ?1 AND id = ?2")?
            .query_row(params![lang, entry], |r| r.get(0))
            .optional()
    }

    /// The entries under this very word.
    fn heads(&self, lang: &str, bare: &str) -> rusqlite::Result<Vec<Lemma>> {
        self.db
            .prepare_cached("SELECT id, head FROM entries WHERE lang = ?1 AND bare = ?2 AND bare <> '' LIMIT 6")?
            .query_map([lang, bare], |r| {
                Ok(Lemma { entry: r.get(0)?, head: r.get(1)?, gloss: String::new(), parses: Vec::new() })
            })?
            .collect()
    }

    /// The text of an entry, its Greek in the typeface `face`.
    pub fn entry(&self, is_greek: bool, entry: i64, face: &str) -> Vec<Sense> {
        let lang = if is_greek { "grc" } else { "la" };
        let xml: Result<String, _> =
            self.db.query_row("SELECT xml FROM entries WHERE lang = ?1 AND id = ?2", params![lang, entry], |r| r.get(0));
        xml.map(|xml| senses(&xml, face)).unwrap_or_default()
    }
}

/// The (entry, gloss, parse) of "{64864101 9 mh=nis<TAB>wrath<TAB>fem acc sg}{...".
fn analyses(line: &str) -> impl Iterator<Item = (i64, &str, &str)> {
    line.split('{').filter_map(|a| {
        let mut parts = a.trim_end().trim_end_matches('}').split('\t');
        let entry = parts.next()?.split(' ').next()?.parse().ok()?;
        Some((entry, parts.next()?.trim(), parts.next()?.trim()))
    })
}

pub fn senses(xml: &str, face: &str) -> Vec<Sense> {
    let Ok(doc) = roxmltree::Document::parse(xml) else { return Vec::new() };
    let mut out = vec![Sense { level: 0, label: String::new(), markup: String::new() }];
    for node in doc.root_element().children() {
        walk(node, face, &mut out);
    }
    for sense in &mut out {
        // What follows the headword starts with a comma
        sense.markup = sense.markup.trim().trim_start_matches([',', ' ']).to_string();
    }
    out.retain(|s| !s.markup.is_empty() || !s.label.is_empty());
    out
}

fn walk(node: roxmltree::Node, face: &str, out: &mut Vec<Sense>) {
    if let Some(text) = node.text().filter(|_| node.is_text()) {
        if let Some(sense) = out.last_mut() {
            sense.markup.push_str(&greek(text, face));
        }
        return;
    }
    let (open, close) = match node.tag_name().name() {
        "" | "head" | "figure" => return,
        "sense" => {
            out.push(Sense {
                level: node.attribute("level").and_then(|l| l.parse().ok()).unwrap_or(1),
                label: node.attribute("n").unwrap_or_default().into(),
                markup: String::new(),
            });
            ("", "")
        }
        "i" | "title" => ("<i>", "</i>"),
        "bibl" => ("<span size=\"90%\" alpha=\"62%\">", "</span>"),
        _ => ("", ""),
    };
    // A sense within others' markup would leave it unclosed: none is
    let at = out.len();
    if let Some(sense) = out.last_mut() {
        sense.markup.push_str(open);
    }
    for child in node.children() {
        walk(child, face, out);
    }
    if out.len() == at
        && let Some(sense) = out.last_mut()
    {
        sense.markup.push_str(close);
    }
}

/// Download the dictionaries and build the database at `to`. `say` is told
/// how it goes.
pub fn install(to: &Path, say: impl Fn(&str)) -> Result<(), String> {
    let work = to.with_extension("work");
    std::fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    let result = download(&work, &say).and_then(|()| build(&work, to, &say));
    // Only what was unpacked here
    for (_, forms, lexicon) in FILES {
        let _ = std::fs::remove_file(work.join(forms));
        let _ = std::fs::remove_file(work.join(lexicon));
    }
    let _ = std::fs::remove_dir(&work);
    result
}

fn download(work: &Path, say: &impl Fn(&str)) -> Result<(), String> {
    say("Downloading…");
    let mut response = ureq::get(DATA).header("User-Agent", "offline-text-reader/0.1").call().map_err(|e| e.to_string())?;
    let mut tar = Command::new("tar")
        .args(["-xJ", "--strip-components=2", "--no-same-owner", "--no-same-permissions", "-C"])
        .arg(work)
        .args(FILES.iter().flat_map(|f| [f.1, f.2]).map(|f| format!("dependencies/data/{f}")))
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot run tar: {e}"))?;
    let mut pipe = tar.stdin.take().ok_or("tar has no input")?;
    let mut body = response.body_mut().with_config().limit(300 << 20).reader();
    let mut chunk = vec![0; 1 << 16];
    let (mut sum, mut told) = (0, 0);
    loop {
        let n = body.read(&mut chunk).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        pipe.write_all(&chunk[..n]).map_err(|e| format!("tar: {e}"))?;
        sum += n;
        if sum >> 20 != told {
            told = sum >> 20;
            say(&format!("Downloading… {told} of 55 MB"));
        }
    }
    drop(pipe);
    let status = tar.wait().map_err(|e| e.to_string())?;
    status.success().then_some(()).ok_or_else(|| "the archive could not be unpacked".into())
}

fn build(work: &Path, to: &Path, say: &impl Fn(&str)) -> Result<(), String> {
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

/// The markup of a headword and its gloss.
pub fn title(lemma: &Lemma, face: &str) -> String {
    let head = greek(&lemma.head, face);
    if lemma.gloss.is_empty() { head } else { format!("{head}  <i>{}</i>", escape(&lemma.gloss)) }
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
        let s = senses(MENIS, "X");
        assert_eq!(s.len(), 3);
        assert!(s[0].markup.starts_with("<span face=\"X\">ἡ</span>, gen."));
        assert_eq!((s[1].label.as_str(), s[1].markup.as_str()), ("A", "<i>wrath</i> &amp; more"));
        assert_eq!((s[2].level, s[2].markup.as_str()), (3, "of <i>Achilles</i>"));
        assert_eq!(head(MENIS), "μῆνις");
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
        build(&dir, &to, &|_| {}).unwrap();
        let d = Dictionary::open(&to).unwrap();
        let found = d.find("μῆνιν", true).unwrap();
        assert!(!found.loosely);
        assert_eq!(found.lemmas[0].head, "μῆνις");
        assert_eq!((found.lemmas[0].gloss.as_str(), &found.lemmas[0].parses[..]), ("wrath", &["fem acc sg".to_string()][..]));
        assert!(d.find("μηνιν", true).unwrap().loosely);
        assert_eq!(d.find("uirumque", false).unwrap().lemmas[0].head, "vir");
        assert_eq!(d.find("vir", false).unwrap().lemmas[0].head, "vir");
        assert!(d.find("zzz", false).unwrap().lemmas.is_empty());
        assert_eq!(d.entry(true, at as i64, "X").len(), 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
