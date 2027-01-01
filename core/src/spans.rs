//! Text in runs of one style, for each app to show in its own way: what is
//! Greek, answers in Markdown, and their citations.

/// How a run of text differs from what is around it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Style {
    /// In the typeface for Greek.
    pub greek: bool,
    /// Words of the original, in an answer: in a colour of their own.
    pub original: bool,
    pub bold: bool,
    pub italic: bool,
    /// Of less weight, such as the references of a dictionary.
    pub aside: bool,
    pub cites: Option<Cite>,
}

/// A reference to a place in the passage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cite {
    Found(String),
    /// It is nowhere in the passage.
    Unknown(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub style: Style,
}

pub fn is_greek(c: char) -> bool {
    matches!(c, '\u{370}'..='\u{3ff}' | '\u{1f00}'..='\u{1fff}' | '\u{300}'..='\u{36f}')
}

/// The runs of `text` that are Greek, and those that are not.
pub fn runs(text: &str) -> Vec<(String, bool)> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let start = i;
        let greek = is_greek(chars[i]);
        if greek {
            // Go on over spaces and elisions between Greek words
            let mut end = i + 1;
            let mut j = end;
            while j < chars.len() && (is_greek(chars[j]) || matches!(chars[j], ' ' | 'ʼ' | '’' | ',' | '·')) {
                if is_greek(chars[j]) || matches!(chars[j], 'ʼ' | '’') {
                    end = j + 1;
                }
                j += 1;
            }
            i = end;
        } else {
            while i < chars.len() && !is_greek(chars[i]) {
                i += 1;
            }
        }
        out.push((chars[start..i].iter().collect(), greek));
    }
    out
}

/// Add `text` in this style, its Greek marked as such.
pub fn push(out: &mut Vec<Span>, text: &str, style: &Style) {
    for (text, greek) in runs(text) {
        let style = Style { greek, ..style.clone() };
        match out.last_mut() {
            Some(last) if last.style == style && style.cites.is_none() => last.text.push_str(&text),
            _ => out.push(Span { text, style }),
        }
    }
}

/// The text without its styles.
pub fn plain(spans: &[Span]) -> String {
    spans.iter().map(|s| s.text.as_str()).collect()
}

/// A paragraph, heading or item of an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub kind: Kind,
    pub spans: Vec<Span>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Heading,
    Item,
    Quote,
    Text,
}

pub struct Answer {
    pub blocks: Vec<Block>,
    pub cited: usize,
    /// References that are nowhere in the passage.
    pub unknown: Vec<String>,
}

/// Something that looks like a reference to a place: 7.143, 38a, praef.2.
fn reference(s: &str) -> bool {
    s.len() < 40
        && s.chars().any(|c| c.is_ascii_digit())
        && !s.contains(' ')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '–' | '§' | '#'))
}

/// An answer in Markdown. `exists` tells whether a reference is
/// in the text; others are flagged. The words between backticks are of the
/// original.
pub fn answer(markdown: &str, exists: impl Fn(&str) -> bool) -> Answer {
    let mut out = Answer { blocks: Vec::new(), cited: 0, unknown: Vec::new() };
    let mut paragraph = String::new();
    let mut raw: Vec<(Kind, String)> = Vec::new();
    let flush = |paragraph: &mut String, raw: &mut Vec<(Kind, String)>| {
        if !paragraph.is_empty() {
            raw.push((Kind::Text, std::mem::take(paragraph)));
        }
    };
    for line in markdown.lines() {
        let t = line.trim();
        let item = t
            .strip_prefix("- ")
            .or_else(|| t.strip_prefix("* "))
            .or_else(|| {
                let (n, rest) = t.split_once(". ")?;
                (n.len() < 3 && n.chars().all(|c| c.is_ascii_digit())).then_some(rest)
            });
        if t.starts_with("```") {
            // A fence says nothing; what is in it is text
            flush(&mut paragraph, &mut raw);
        } else if t.is_empty() || t.chars().all(|c| c == '-') {
            flush(&mut paragraph, &mut raw);
        } else if t.starts_with('#') {
            flush(&mut paragraph, &mut raw);
            raw.push((Kind::Heading, t.trim_start_matches('#').trim().into()));
        } else if let Some(item) = item {
            flush(&mut paragraph, &mut raw);
            raw.push((Kind::Item, item.into()));
        } else if let Some(quote) = t.strip_prefix('>') {
            flush(&mut paragraph, &mut raw);
            raw.push((Kind::Quote, quote.trim().into()));
        } else {
            if !paragraph.is_empty() {
                paragraph.push(' ');
            }
            paragraph.push_str(t);
        }
    }
    flush(&mut paragraph, &mut raw);
    for (kind, text) in raw {
        let (text, quoted) = take_quoted(&text);
        let mut line = Line { spans: Vec::new(), quoted };
        line.inline(&text, &exists, &mut out);
        out.blocks.push(Block { kind, spans: line.spans });
    }
    out
}

/// Stands for a quotation while the Markdown around it is read: a character
/// for private use.
fn held(i: usize) -> char {
    char::from_u32(0xf0000 + i as u32).unwrap_or(' ')
}

/// Take out what is between backticks, and drop the backticks: also those
/// around what is no word, and those without a partner.
fn take_quoted(text: &str) -> (String, Vec<String>) {
    let mut plain = String::new();
    for c in text.chars() {
        // Two or more backticks are as good as one
        if !matches!(c as u32, 0xf0000..=0xffffd) && !(c == '`' && plain.ends_with('`')) {
            plain.push(c);
        }
    }
    let mut quoted = Vec::new();
    let mut out = String::new();
    let mut rest = plain.as_str();
    while let Some((before, after)) = rest.split_once('`') {
        out.push_str(before);
        rest = after;
        // As in Markdown's emphasis, no space next to the marks inside
        let Some((inside, beyond)) = after.split_once('`') else { continue };
        if inside.starts_with(' ') || inside.ends_with(' ') {
            continue;
        }
        let words = inside.trim_matches('*');
        let citation = inside.starts_with('[') && inside.ends_with(']');
        if !citation && words.chars().any(char::is_alphabetic) {
            out.push(held(quoted.len()));
            quoted.push(words.to_string());
        } else {
            out.push_str(inside);
        }
        rest = beyond;
    }
    out.push_str(rest);
    (out, quoted)
}

/// A line of an answer as it is read, and the quotations taken out of it.
struct Line {
    spans: Vec<Span>,
    quoted: Vec<String>,
}

impl Line {
    fn inline(&mut self, text: &str, exists: &impl Fn(&str) -> bool, answer: &mut Answer) {
        let mut rest = text;
        while let Some(at) = rest.find('[') {
            let Some(len) = rest[at..].find(']') else { break };
            let inside = &rest[at + 1..at + len];
            let parts: Vec<&str> = inside.split([',', ';']).map(str::trim).collect();
            self.emphasis(&rest[..at], &Style::default());
            if parts.iter().all(|p| reference(p)) {
                for p in parts {
                    let shown = p.trim_start_matches('§').to_string();
                    let cites = if exists(p) {
                        answer.cited += 1;
                        Cite::Found(shown.clone())
                    } else {
                        answer.unknown.push(p.into());
                        Cite::Unknown(shown.clone())
                    };
                    self.spans.push(Span { text: format!("[{shown}]"), style: Style { cites: Some(cites), ..Style::default() } });
                }
            } else {
                self.emphasis(&rest[at..at + len + 1], &Style::default());
            }
            rest = &rest[at + len + 1..];
        }
        self.emphasis(rest, &Style::default());
    }

    /// **Bold** and *italics*; a lone star stays.
    fn emphasis(&mut self, text: &str, style: &Style) {
        for (mark, strong) in [("**", true), ("*", false)] {
            if let Some((before, rest)) = text.split_once(mark)
                && let Some((inside, after)) = rest.split_once(mark)
                && !inside.is_empty()
                && !inside.starts_with(' ')
            {
                self.emphasis(before, style);
                let within = Style { bold: style.bold || strong, italic: style.italic || !strong, ..style.clone() };
                self.emphasis(inside, &within);
                self.emphasis(after, style);
                return;
            }
        }
        // The quotations go back where they were
        let mut rest = text;
        while let Some((at, i)) = rest.char_indices().find_map(|(at, c)| Some((at, index(c).filter(|i| *i < self.quoted.len())?))) {
            self.words(&rest[..at], style);
            let words = std::mem::take(&mut self.quoted[i]);
            if words.chars().any(is_greek) {
                self.words(&words, style);
            } else {
                push(&mut self.spans, &words, &Style { original: true, italic: true, ..style.clone() });
            }
            rest = &rest[at + held(i).len_utf8()..];
        }
        self.words(rest, style);
    }

    /// Greek is always of the original.
    fn words(&mut self, text: &str, style: &Style) {
        for (run, greek) in runs(text) {
            push(&mut self.spans, &run, &Style { original: greek, ..style.clone() });
        }
    }
}

/// Which quotation this character stands for.
fn index(c: char) -> Option<usize> {
    (c as u32).checked_sub(0xf0000).filter(|i| *i <= 0xfffd).map(|i| i as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn latin() -> Style {
        Style { original: true, italic: true, ..Style::default() }
    }

    fn greek() -> Style {
        Style { original: true, greek: true, ..Style::default() }
    }

    /// The first block: its text, each run that has a style between bars.
    fn one(markdown: &str) -> String {
        let mut out = String::new();
        for s in &answer(markdown, |r| r == "7.1").blocks[0].spans {
            let style = &s.style;
            let mut name = String::new();
            for (on, letter) in [(style.greek, 'g'), (style.original, 'o'), (style.bold, 'b'), (style.italic, 'i')] {
                if on {
                    name.push(letter);
                }
            }
            match (&style.cites, name.is_empty()) {
                (Some(Cite::Found(r)), _) => out.push_str(&format!("<{r}>")),
                (Some(Cite::Unknown(r)), _) => out.push_str(&format!("<?{r}>")),
                (None, true) => out.push_str(&s.text),
                (None, false) => out.push_str(&format!("|{name}:{}|", s.text)),
            }
        }
        out
    }

    #[test]
    fn words_of_the_original_are_marked_without_their_backticks() {
        assert_eq!(one("See `arma virum` & `μῆνιν`."), "See |oi:arma virum| & |go:μῆνιν|.");
        assert_eq!(one("`μῆνιν`, or **`arma virum`**"), "|go:μῆνιν|, or |obi:arma virum|");
        assert_eq!(one("``arma virum`` and μῆνιν"), "|oi:arma virum| and |go:μῆνιν|");
        assert_eq!(one("`*arma virum*`"), "|oi:arma virum|");
        // Lone ones go, and a citation stays one
        assert_eq!(one("a lone ` here"), "a lone  here");
        assert_eq!(one("a lone ` before `arma virum`"), "a lone  before |oi:arma virum|");
        assert_eq!(one("wins `[7.1]`"), "wins <7.1>");
        assert_eq!(one("```\n`arma virum`\n```"), "|oi:arma virum|");
    }

    #[test]
    fn greek_runs_get_their_typeface() {
        assert_eq!(runs("the word ὅς τε & more"), [("the word ".into(), false), ("ὅς τε".into(), true), (" & more".into(), false)]);
    }

    #[test]
    fn citations_are_links_and_unknown_ones_are_flagged() {
        let a = answer("Ajax wins [7.1, 9.9]. See [sic].", |r| r == "7.1");
        assert_eq!((a.cited, a.unknown), (1, vec!["9.9".to_string()]));
        assert_eq!(one("Ajax wins [7.1, 9.9]. See [sic]."), "Ajax wins <7.1><?9.9>. See [sic].");
        assert_eq!(plain(&a.blocks[0].spans), "Ajax wins [7.1][9.9]. See [sic].");
    }

    #[test]
    fn markdown_blocks() {
        let a = answer("# One\ntwo **b**\nthree\n\n- *four*\n2. five * six", |_| false);
        let kinds: Vec<(Kind, String)> = a.blocks.iter().map(|b| (b.kind, plain(&b.spans))).collect();
        assert_eq!(
            kinds,
            [
                (Kind::Heading, "One".into()),
                (Kind::Text, "two b three".into()),
                (Kind::Item, "four".into()),
                (Kind::Item, "five * six".into()),
            ]
        );
        assert!(a.blocks[1].spans[1].style.bold && a.blocks[2].spans[0].style.italic);
        assert_ne!(latin(), greek());
    }
}
