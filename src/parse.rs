//! Reading the Reader's pages: texts, works and authors.

use scraper::{ElementRef, Html, Node, Selector};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bit {
    Text(String),
    /// A line or section number standing before what follows.
    Marker(String),
    /// The number of a note on what precedes.
    Note(String),
}

/// A source passage and its translation, side by side.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Row {
    pub source: Vec<Bit>,
    pub translation: Vec<Bit>,
    pub indent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub place: String,
    pub lemma: String,
    pub body: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    pub author: String,
    pub title: String,
    pub edition: String,
    pub translator: String,
    pub urn: String,
    pub summary: String,
    pub greek: bool,
    pub verse: bool,
    pub rows: Vec<Row>,
    pub notes: Vec<Note>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Author {
    pub name: String,
    pub about: String,
    pub works: Vec<Work>,
}

impl Author {
    /// Tells the author from all others: several are "Anonymous", and Tibullus
    /// and Sulpicia have the same number.
    pub fn key(&self) -> String {
        let number = self.works.iter().filter_map(|w| w.id.split('.').next()).min().unwrap_or_default();
        format!("{number} {}", self.name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    /// E.g. tlg0012.tlg001.humanitext-grc2.
    pub id: String,
    pub title: String,
    pub summary: String,
}

fn select(css: &str) -> Selector {
    Selector::parse(css).expect("a valid selector")
}

fn text(e: ElementRef) -> String {
    let joined: String = e.text().collect();
    joined.replace('\u{200b}', "").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn first(e: ElementRef, css: &str) -> Option<String> {
    e.select(&select(css)).next().map(text)
}

/// The text of a paragraph, with its markers where they stand. The numbers
/// of the notes are kept apart.
fn bits(e: ElementRef) -> Vec<Bit> {
    fn walk(e: ElementRef, out: &mut Vec<Bit>) {
        if let Some(id) = e.attr("data-marker-id") {
            out.push(Bit::Marker(id.into()));
        }
        if let Some(n) = e.attr("id").and_then(|id| id.strip_prefix("noteref-")) {
            out.push(Bit::Note(n.into()));
            return;
        }
        if matches!(e.value().name(), "sup" | "button") {
            return;
        }
        for child in e.children() {
            match child.value() {
                Node::Text(t) => {
                    let t = t.replace('\u{200b}', "");
                    if t.is_empty() {
                    } else if let Some(Bit::Text(last)) = out.last_mut() {
                        last.push_str(&t);
                    } else {
                        out.push(Bit::Text(t));
                    }
                }
                Node::Element(_) => {
                    if let Some(e) = ElementRef::wrap(child) {
                        walk(e, out);
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(e, &mut out);
    out
}

pub fn plain(bits: &[Bit]) -> String {
    bits.iter()
        .filter_map(|b| match b {
            Bit::Text(t) => Some(t.as_str()),
            _ => None,
        })
        .collect::<String>()
        .trim()
        .into()
}

impl Row {
    pub fn markers(&self) -> impl Iterator<Item = &str> {
        self.source.iter().chain(&self.translation).filter_map(|b| match b {
            Bit::Marker(m) => Some(m.as_str()),
            _ => None,
        })
    }
}

impl Page {
    pub fn parse(html: &str) -> Option<Page> {
        let doc = Html::parse_document(html);
        let main = doc.select(&select("main")).next()?;
        let mut page = Page::default();

        let heading = first(main, "div.font-hero").unwrap_or_default();
        let (author, title) = heading.split_once("――").unwrap_or(("", &heading));
        page.author = author.trim().into();
        page.title = title.trim().into();
        for field in main.select(&select("dl > div")) {
            let value = first(field, "dd").unwrap_or_default();
            match first(field, "dt").as_deref() {
                Some("Source") => page.edition = value,
                Some("Translation") => page.translator = value,
                Some("CTS URN") => page.urn = value,
                _ => {}
            }
        }
        // Other paragraphs of the print view stand in its header
        page.summary = main
            .select(&select("p.italic"))
            .find(|p| p.attr("class").is_some_and(|c| c.contains("print:block")))
            .map(text)
            .unwrap_or_default();

        page.verse = main.select(&select(".verse-rows")).next().is_some();
        let (source, translation) = (select(".row-source p[lang]"), select(".row-trans p[lang]"));
        for row in main.select(&select(".aligned-row")) {
            let paragraph = row.select(&source).next();
            if let Some(p) = paragraph {
                page.greek |= p.attr("lang") == Some("grc");
            }
            let row = Row {
                source: paragraph.map(bits).unwrap_or_default(),
                translation: row.select(&translation).next().map(bits).unwrap_or_default(),
                indent: paragraph
                    .and_then(|p| p.attr("class"))
                    .is_some_and(|c| c.contains("para-indent")),
            };
            if !plain(&row.source).is_empty() || !plain(&row.translation).is_empty() {
                page.rows.push(row);
            }
        }
        for li in main.select(&select("li[id^=note-]")) {
            page.notes.push(Note {
                place: first(li, "span.font-hero").unwrap_or_default(),
                lemma: first(li, "span.greek-source").unwrap_or_default(),
                body: first(li, "p").unwrap_or_default(),
            });
        }
        (!page.rows.is_empty()).then_some(page)
    }

    /// The row a reference (7.143, §7.143, 7.143-7.145) points to.
    pub fn find(&self, reference: &str) -> Option<usize> {
        let wanted = reference.trim().trim_start_matches('§').trim();
        let at = |id: &str| {
            let id = id.trim();
            (!id.is_empty())
                .then(|| self.rows.iter().position(|r| r.markers().any(|m| m == id)))
                .flatten()
        };
        at(wanted).or_else(|| {
            let (from, to) = wanted.split_once(['-', '–'])?;
            // The end must be there too, maybe short for it: 7.143-145, 7.143-5
            let (from, to) = (from.trim(), to.trim());
            let from_row = at(from)?;
            let (book, line) = from.rsplit_once('.').map_or(("", from), |(b, l)| (b, l));
            let long = if to.contains('.') || book.is_empty() {
                to.to_string()
            } else if line.is_ascii() && to.len() < line.len() {
                format!("{book}.{}{to}", &line[..line.len() - to.len()])
            } else {
                format!("{book}.{to}")
            };
            at(&long).is_some_and(|end| end >= from_row).then_some(from_row)
        })
    }
}

impl Author {
    pub fn parse(html: &str) -> Option<Author> {
        let doc = Html::parse_document(html);
        let main = doc.select(&select("main")).next()?;
        let name = first(main, "h1")?;
        // The first paragraph after the name: "Greek · Poetry · Epic"
        let about = first(main, "h1 + div p").unwrap_or_default();
        let works = main
            .select(&select("li > a[href*='/library/']"))
            .filter_map(|a| {
                Some(Work {
                    id: a.attr("href")?.trim_end_matches('/').rsplit('/').next()?.into(),
                    title: first(a, "h3")?,
                    summary: first(a, "p").unwrap_or_default(),
                })
            })
            .collect();
        Some(Author { name, about, works })
    }
}

/// The licence of the source text, from the page of the work.
pub fn licence(html: &str) -> Option<String> {
    let doc = Html::parse_document(html);
    doc.select(&select("main section p"))
        .map(text)
        .find(|t| t.contains("CC BY") && t.len() < 300)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iliad() -> Page {
        Page::parse(include_str!("../tests/fixtures/iliad-7.html")).unwrap()
    }

    #[test]
    fn reads_a_page_of_verse() {
        let page = iliad();
        assert_eq!((page.author.as_str(), page.title.as_str()), ("Homer", "Iliad"));
        assert!(page.greek && page.verse);
        assert!(page.urn.ends_with(":7.140-7.205"));
        assert!(!page.summary.is_empty() && !page.edition.is_empty());
        assert_eq!(plain(&page.rows[0].source), "οὕνεκʼ ἄρʼ οὐ τόξοισι μαχέσκετο δουρί τε μακρῷ,");
        assert_eq!(
            plain(&page.rows[1].translation),
            "but with an iron mace he was wont to break the phalanxes."
        );
        assert_eq!(page.rows[1].markers().next(), Some("7.141"));
    }

    #[test]
    fn reads_the_notes() {
        let notes = iliad().notes;
        assert_eq!(notes.len(), 3);
        assert_eq!(notes[1].place, "7.153");
        assert_eq!(notes[1].lemma, "θάρσεϊ ᾧ");
        assert!(notes[1].body.starts_with("The possessive pronoun ὅς (his own)"));
    }

    #[test]
    fn note_numbers_are_not_part_of_the_text() {
        let html = "<main><div class='aligned-row'><div class='row-source'><p lang='la'>\
            <span>soluit</span><sup id='noteref-1'>1</sup><span>.</span></p></div></div></main>";
        let page = Page::parse(html).unwrap();
        assert_eq!(plain(&page.rows[0].source), "soluit.");
        assert_eq!(page.rows[0].source[1], Bit::Note("1".into()));
    }

    #[test]
    fn finds_the_row_of_a_reference() {
        let page = iliad();
        assert_eq!(page.find("7.141"), Some(1));
        assert_eq!(page.find("§7.140-7.142"), Some(0));
        assert_eq!(page.find("7.141–2"), Some(1));
        assert_eq!(page.find("7.999"), None);
        assert_eq!(page.find("7.141-7.999"), None);
        assert_eq!(page.find(""), None);
    }
}
