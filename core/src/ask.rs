//! What an AI is asked about a passage, whichever way the question goes out.

use crate::page::{Bit, Page, Row};

pub const MODES: &[(&str, &str)] = &[
    ("Q&A", "Answer concisely, in a short paragraph or two."),
    ("Study", "Explain for a student: accessible, with the background needed, quoting key words of the original with a translation."),
    ("Research", "Answer as a philologist: grammar, word choice, textual and interpretive questions, quoting the original."),
    ("Conversation", "Answer in the voice of the passage's author or speaker, staying within what the passage says."),
];

fn tagged(row: &Row) -> String {
    let side = |bits: &[Bit]| {
        bits.iter()
            .map(|b| match b {
                Bit::Marker(m) => format!("[{m}] "),
                Bit::Text(t) => t.clone(),
                Bit::Note(_) => String::new(),
            })
            .collect::<String>()
    };
    format!("{}\n  = {}\n", side(&row.source).trim(), side(&row.translation).trim())
}

/// The instructions and the input for a question about `page`. `earlier` are
/// the questions and answers before it.
pub fn prompt(page: &Page, mode: usize, earlier: &[(String, String)], question: &str) -> (String, String) {
    let system = format!(
        "You help a reader of the Greek and Latin classics with the passage below, from {}, {}. \
         Each line of the original is followed by an AI translation, which may be wrong: trust the original. \
         Rest every claim about the text on the passage, and cite the place in square brackets right after it, \
         exactly as the passage numbers it, e.g. [{}]. Never cite a number that is not there. \
         If the passage does not answer the question, say so before drawing on general knowledge. \
         Put every Greek or Latin word or phrase of the original that you quote between backticks, e.g. `λόγος` or `arma virumque`, \
         and nothing else: no translations, terms or citations. \
         Answer in the language of the question, in light Markdown, without tables. \
         Only if the reader asks for notes or annotations on the text, end with them in a block that opens with {} on a line of its own \
         and closes with ```, holding a JSON array of objects: {{\"place\": the number of the line, \"quote\": the words it is about, copied \
         exactly from that one line, or \"\" for the whole line, \"note\": the note itself, short}}. Then do not repeat the notes \
         in the answer: say in a sentence what they cover. {}",
        page.author,
        page.title,
        page.rows.iter().flat_map(Row::markers).next().unwrap_or("1.1"),
        crate::notes::FENCE,
        MODES[mode.min(MODES.len() - 1)].1,
    );
    let mut input = String::from("<passage>\n");
    page.rows.iter().for_each(|r| input.push_str(&tagged(r)));
    input.push_str("</passage>\n\n");
    for (q, a) in earlier {
        input.push_str(&format!("Reader: {q}\n\nYou: {a}\n\n"));
    }
    input.push_str(&format!("Reader: {question}"));
    (system, input)
}

#[cfg(all(test, feature = "html"))]
mod tests {
    use super::*;

    #[test]
    fn the_prompt_numbers_the_passage() {
        let page = Page::parse(include_str!("../tests/fixtures/iliad-7.html")).unwrap();
        let (system, input) = prompt(&page, 0, &[("a".into(), "b".into())], "Who?");
        assert!(system.contains("Homer, Iliad") && system.contains("[7.140]"));
        assert!(input.contains("[7.141] ἀλλὰ σιδηρείῃ"));
        assert!(input.ends_with("Reader: a\n\nYou: b\n\nReader: Who?"));
    }
}
