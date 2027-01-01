//! What the Android app asks of the core. Offsets go out and come in as Kotlin
//! counts them, in UTF-16; the core counts characters.

mod font;
mod lexicon;
mod load;
mod notebook;
mod passage;
mod service;

pub use font::*;
pub use lexicon::*;
pub use load::*;
pub use notebook::*;
pub use passage::*;
pub use service::*;

uniffi::setup_scaffolding!();

/// Something that did not work, said for the reader.
#[derive(Debug, uniffi::Error)]
#[uniffi(flat_error)]
pub enum Problem {
    Said(String),
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let Problem::Said(what) = self;
        f.write_str(what)
    }
}

impl std::error::Error for Problem {}

/// Any error of the core's, for the reader.
fn said(e: impl ToString) -> Problem {
    Problem::Said(e.to_string())
}

/// What a lock guards is only read, or kept by SQLite: a panic leaves it whole.
fn lock<T>(of: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    of.lock().unwrap_or_else(|e| e.into_inner())
}

/// How many characters come before this place in UTF-16.
fn to_chars(s: &str, utf16: u32) -> usize {
    let mut units = 0;
    s.chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= utf16 as usize
        })
        .count()
}

fn to_utf16(s: &str, chars: usize) -> u32 {
    s.chars().take(chars).map(|c| c.len_utf16() as u32).sum()
}

/// A run of text in one style.
#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct Span {
    pub text: String,
    /// In the typeface for Greek.
    pub greek: bool,
    /// Words of the original, in an answer.
    pub original: bool,
    pub bold: bool,
    pub italic: bool,
    /// Of less weight.
    pub aside: bool,
    /// The place in the passage that it refers to.
    pub cites: Option<String>,
    /// That place is not in the passage.
    pub unknown: bool,
}

impl From<diptych_core::spans::Span> for Span {
    fn from(s: diptych_core::spans::Span) -> Span {
        use diptych_core::spans::Cite;
        let unknown = matches!(s.style.cites, Some(Cite::Unknown(_)));
        let cites = s.style.cites.map(|c| match c {
            Cite::Found(place) | Cite::Unknown(place) => place,
        });
        let (greek, original, bold, italic, aside) = (s.style.greek, s.style.original, s.style.bold, s.style.italic, s.style.aside);
        Span { text: s.text, greek, original, bold, italic, aside, cites, unknown }
    }
}

fn spans(all: Vec<diptych_core::spans::Span>) -> Vec<Span> {
    all.into_iter().map(Span::from).collect()
}
