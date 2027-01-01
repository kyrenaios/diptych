//! The bridge on the texts that come with the app.

use diptych_android::*;
use std::sync::Arc;

const HOMER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../app/src/main/assets/homer.sqlite");

fn iliad() -> (Arc<Library>, Arc<Passage>) {
    let library = Library::open(HOMER).unwrap();
    let work = library.authors().unwrap()[0].works.iter().find(|w| w.title == "Iliad").unwrap().id.clone();
    let first = library.passages(&work).unwrap()[0].clone();
    let passage = library.passage(&work, &first).unwrap().unwrap();
    assert_eq!((passage.work(), passage.name()), (work, first));
    (library, passage)
}

fn utf16(s: &str, from: u32, to: u32) -> String {
    String::from_utf16(&s.encode_utf16().skip(from as usize).take((to - from) as usize).collect::<Vec<_>>()).unwrap()
}

#[test]
fn homer_comes_with_the_app() {
    let (library, passage) = iliad();
    let authors = library.authors().unwrap();
    assert!(authors.len() == 1 && authors[0].greek && authors[0].name == "Homer");
    assert!(passage.greek() && passage.verse());
    let lines = passage.lines();
    assert!(lines[0].number == "1.1" && lines[0].always && lines[4].number == "5" && lines[4].always && !lines[1].always);
    assert!(lines[0].source.text.starts_with("μῆνιν"));
    let source = library.source(&passage.work(), &passage.name()).unwrap();
    assert!(source.url.contains("tlg0012") && source.licence.contains("CC"));
}

#[test]
fn every_word_of_homer_is_chosen_where_it_is_shown() {
    let library = Library::open(HOMER).unwrap();
    let mut words = 0;
    for work in &library.authors().unwrap()[0].works {
        for name in library.passages(&work.id).unwrap().iter().step_by(40) {
            let passage = library.passage(&work.id, name).unwrap().unwrap();
            for (row, line) in passage.lines().iter().enumerate() {
                for (side, shown) in [(Side::Source, &line.source), (Side::Translation, &line.translation)] {
                    let units: Vec<u16> = shown.text.encode_utf16().collect();
                    for at in (0..units.len() as u32).step_by(7) {
                        let Some(c) = passage.choose(side, row as u32, at, row as u32, at) else { continue };
                        if !shown.numbers.iter().any(|n| n.start < c.to && c.from < n.end) {
                            assert_eq!(utf16(&shown.text, c.from, c.to), c.text, "{name} {row}");
                        }
                        words += 1;
                    }
                }
            }
        }
    }
    assert!(words > 1000, "{words}");
}

#[test]
fn notes_go_over_lines_and_come_back() {
    let (library, passage) = iliad();
    let file = std::env::temp_dir().join(format!("diptych-bridge-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let notebook = Notebook::open(file.to_str().unwrap()).unwrap();
    // From the end to the beginning is the same
    let choice = passage.choose(Side::Source, 2, 3, 0, 8).unwrap();
    assert_eq!(Some(&choice), passage.choose(Side::Source, 0, 8, 2, 3).as_ref());
    assert_eq!((choice.from_row, choice.to_row, choice.text.lines().count()), (0, 2, 3));
    let id = notebook.add(&passage, Some(choice.clone()), "", "").unwrap();
    notebook.add(&passage, None, "On all of it", "").unwrap();
    notebook.rewrite(&passage, &library, id, "A note").unwrap();
    let all = notebook.on(&passage, &library).unwrap();
    assert_eq!(all.len(), 2);
    let note = all.iter().find(|n| n.id == id).unwrap();
    assert!(note.body == "A note" && note.quote == choice.text && !note.lost && note.marks.len() == 3);
    assert_eq!((note.marks[0].start, note.marks[2].end), (choice.from, choice.to));
    notebook.delete(id).unwrap();
    assert_eq!(notebook.on(&passage, &library).unwrap().len(), 1);
    drop(notebook);
    let _ = std::fs::remove_file(&file);
}

#[test]
fn an_answer_cites_and_proposes() {
    let (_, passage) = iliad();
    let prompt = passage.prompt(0, vec![], "Why?");
    assert!(prompt.system.contains("Homer") && prompt.input.ends_with("Reader: Why?"));
    let answer = passage.answer("It is `μῆνιν` [1.1], not [9.999].\n\n```notes\n[{\"place\": \"1.1\", \"quote\": \"μῆνιν\", \"note\": \"wrath\"}]\n```");
    assert_eq!((answer.cited, answer.unknown.len(), answer.garbled), (1, 1, false));
    assert!(answer.blocks[0].spans.iter().any(|s| s.original && s.greek && s.text == "μῆνιν"));
    assert_eq!(answer.proposals[0].on.as_ref().unwrap().text, "μῆνιν");
}

#[test]
fn a_file_of_something_else_is_refused() {
    assert!(Library::open(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).is_err());
    assert!(Lexicon::open(HOMER).is_err());
    let loader = Loader::new(Goods::Dictionaries, "/nonexistent/dictionaries.sqlite");
    assert!(matches!(loader.settle(HOMER), Err(Hitch::Failed(_))));
    assert!(std::path::Path::new(HOMER).exists());
}

/// On the whole file, if it is here: DIPTYCH_TEXTS_FILE=… cargo test -- --ignored
#[test]
#[ignore]
fn every_work_on_the_shelves_opens() {
    let library = Library::open(&std::env::var("DIPTYCH_TEXTS_FILE").unwrap()).unwrap();
    let start = std::time::Instant::now();
    let authors = library.authors().unwrap();
    println!("{} authors in {:?}", authors.len(), start.elapsed());
    for work in authors.iter().flat_map(|a| &a.works) {
        let names = library.passages(&work.id).unwrap();
        let passage = library.passage(&work.id, &names[0]).unwrap().unwrap_or_else(|| panic!("{}", work.id));
        assert!(passage.work() == work.id && !passage.lines().is_empty(), "{}", work.id);
    }
    println!("{} works opened in {:?}", authors.iter().map(|a| a.works.len()).sum::<usize>(), start.elapsed());
}
