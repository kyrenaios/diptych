//! Styled text as Pango markup.

use diptych_core::dictionary::Lemma;
use diptych_core::spans::{Cite, Span, runs};

pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// `text` escaped, with its Greek runs set in the family `face`.
pub fn greek(text: &str, face: &str) -> String {
    let face = escape(face);
    let show = |(run, greek): (String, bool)| {
        if greek { format!("<span face=\"{face}\">{}</span>", escape(&run)) } else { escape(&run) }
    };
    runs(text).into_iter().map(show).collect()
}

/// The typeface of Greek, and the colour of the words of the original in an
/// answer.
pub struct Look<'a> {
    pub face: &'a str,
    pub colour: &'a str,
}

pub fn spans(spans: &[Span], look: &Look) -> String {
    spans.iter().map(|s| span(s, look)).collect()
}

fn span(Span { text, style }: &Span, look: &Look) -> String {
    let mut out = escape(text);
    match &style.cites {
        Some(Cite::Found(r)) => return format!("<a href=\"cite:{}\"><small>{out}</small></a>", escape(r)),
        Some(Cite::Unknown(_)) => return format!("<small><s>{out}</s> ⚠</small>"),
        None => {}
    }
    let mut attributes = String::new();
    if style.greek {
        attributes.push_str(&format!(" face=\"{}\"", escape(look.face)));
    }
    if style.original {
        attributes.push_str(&format!(" foreground=\"{}\"", escape(look.colour)));
    }
    if style.aside {
        attributes.push_str(" size=\"90%\" alpha=\"62%\"");
    }
    if !attributes.is_empty() {
        out = format!("<span{attributes}>{out}</span>");
    }
    for (on, tag) in [(style.italic, "i"), (style.bold, "b")] {
        if on {
            out = format!("<{tag}>{out}</{tag}>");
        }
    }
    out
}

/// The markup of a headword and its gloss.
pub fn title(lemma: &Lemma, face: &str) -> String {
    let head = greek(&lemma.head, face);
    if lemma.gloss.is_empty() { head } else { format!("{head}  <i>{}</i>", escape(&lemma.gloss)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use diptych_core::spans::answer;

    #[test]
    fn answers_become_markup() {
        let look = Look { face: "X", colour: "#123456" };
        let one = |text: &str| spans(&answer(text, |r| r == "7.1").blocks[0].spans, &look);
        assert_eq!(one("**`arma`** & μῆνιν"), "<b><i><span foreground=\"#123456\">arma</span></i></b> &amp; <span face=\"X\" foreground=\"#123456\">μῆνιν</span>");
        assert_eq!(one("[7.1; 9.9]"), "<a href=\"cite:7.1\"><small>[7.1]</small></a><small><s>[9.9]</s> ⚠</small>");
        assert_eq!(greek("ὅς & more", "GFS Didot"), "<span face=\"GFS Didot\">ὅς</span> &amp; more");
    }
}
