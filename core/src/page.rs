//! A page of a text, with its translation and notes; authors and works.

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
    /// The number in the margin of a row, and whether it is always to be seen:
    /// of verse, every fifth is.
    pub fn margin(&self, row: usize) -> (String, bool) {
        let Some(marker) = self.rows[row].markers().next() else { return ("·".into(), false) };
        if !self.verse {
            return (marker.into(), true);
        }
        let line = marker.rsplit('.').next().unwrap_or(marker);
        let fifth = line.parse::<u32>().is_ok_and(|n| n % 5 == 0);
        if row == 0 { (marker.into(), true) } else { (line.into(), fifth) }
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

/// A title without the quoting of a spreadsheet, which a few came with.
pub fn clean_title(title: &str) -> String {
    match title.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
        Some(inner) if inner.contains("\"\"") => inner.replace("\"\"", "\""),
        _ => title.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_lose_their_spreadsheet_quotes() {
        assert_eq!(clean_title(r#""Apology for ""On Salaried Posts in Great Houses""""#), r#"Apology for "On Salaried Posts in Great Houses""#);
        assert_eq!(clean_title(r#""Nigrinus""#), r#""Nigrinus""#);
        assert_eq!(clean_title("Iliad"), "Iliad");
    }
}
