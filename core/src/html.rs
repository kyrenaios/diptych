//! Reading the Reader's pages: texts, works and authors.

use crate::page::{Author, Bit, Note, Page, Row, Work, plain};
use scraper::{ElementRef, Html, Node, Selector};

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

impl Page {
    pub fn parse(html: &str) -> Option<Page> {
        let doc = Html::parse_document(html);
        let main = doc.select(&select("main")).next()?;
        let mut page = Page::default();

        let heading = first(main, "div.font-hero").unwrap_or_default();
        let (author, title) = heading.split_once("――").unwrap_or(("", &heading));
        page.author = author.trim().into();
        page.title = crate::page::clean_title(title.trim());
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
                    title: crate::page::clean_title(&first(a, "h3")?),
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
