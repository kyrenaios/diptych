//! Installs the dictionaries, as the app does when asked to; or looks up
//! the words given.

use diptych::lexicon;
use diptych_core::dictionary::{self, Dictionary};

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    if words.is_empty() {
        if let Err(e) = lexicon::install(&lexicon::path(), |s| println!("{s}")) {
            eprintln!("diptych-dictionary: {e}");
            std::process::exit(1);
        }
        return;
    }
    let Some(d) = Dictionary::open(&lexicon::path()) else {
        eprintln!("diptych-dictionary: not installed: run it without a word");
        std::process::exit(1);
    };
    for word in words {
        let is_greek = word.chars().any(|c| !c.is_ascii() && !dictionary::beta(&c.to_string()).is_empty());
        let found = d.find(&word, is_greek).unwrap_or_default();
        println!("{word}{}", if found.loosely { " (without accents)" } else { "" });
        for l in found.lemmas {
            println!("  {} — {} — {} — {} senses", l.head, l.gloss, l.parses.join("; "), d.entry(is_greek, l.entry).len());
        }
    }
}
