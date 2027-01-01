//! What Diptych is made of, and the credits that the licences ask for.

use super::Ui;
use adw::prelude::*;
use std::rc::Rc;

const LIBRARIES: &str = include_str!("../../../licenses/third-party.txt");

const BY: &str = "<a href=\"https://creativecommons.org/licenses/by/4.0/\">CC BY 4.0</a>";
const BY_SA: &str = "<a href=\"https://creativecommons.org/licenses/by-sa/4.0/\">CC BY-SA 4.0</a>";
const BY_SA_3: &str = "<a href=\"https://creativecommons.org/licenses/by-sa/3.0/us/\">CC BY-SA 3.0 US</a>";

/// The credits, each with its title, in markup. `accessed`: when the pages
/// were downloaded.
fn credits(accessed: &str) -> [(&'static str, String); 6] {
    [
        (
            "Translations and notes",
            format!(
                "Humanitext Reader, AI translation\n<a href=\"https://reader.humanitext.ai/\">reader.humanitext.ai</a>\n\
                 {BY}. Accessed {accessed}.\n\n\
                 Made by AI, and not always right. The wording is unchanged; the layout is Diptych’s own. \
                 The Source tab gives the page and the date for each passage."
            ),
        ),
        (
            "Greek and Latin texts",
            format!(
                "As the Humanitext Reader gives them, from:\n\n\
                 <a href=\"https://www.perseus.tufts.edu/\">Perseus Digital Library</a>, Tufts University. {BY_SA}, \
                 or CC BY-SA by Perseus’s terms\n\
                 Humanitext Project. {BY}\n\
                 <a href=\"https://opengreekandlatin.org/\">Open Greek and Latin</a>. {BY_SA}\n\
                 Institut für neutestamentliche Textforschung. {BY_SA}\n\n\
                 The Source tab names the edition, the source and the licence of each work. \
                 The wording is unchanged; the layout is Diptych’s own."
            ),
        ),
        (
            "Dictionaries",
            format!(
                "H. G. Liddell, R. Scott, H. S. Jones, <i>A Greek-English Lexicon</i>\n\
                 C. T. Lewis, C. Short, <i>A Latin Dictionary</i>\n\n\
                 Digitized by the <a href=\"https://www.perseus.tufts.edu/\">Perseus Digital Library</a>, Tufts University \
                 (<a href=\"https://github.com/PerseusDL/lexica\">lexica</a>); corrected by Helma Dik and \
                 <a href=\"https://logeion.uchicago.edu/\">Logeion</a>, University of Chicago \
                 (<a href=\"https://github.com/helmadik/LSJLogeion\">LSJ</a>, \
                 <a href=\"https://github.com/helmadik/LewisShortLogeion\">Lewis and Short</a>). {BY_SA}.\n\n\
                 Diptych stores the entries in a database and lays them out anew, without other changes."
            ),
        ),
        (
            "Forms of words",
            format!(
                "Made with <a href=\"https://github.com/PerseusDL/morpheus\">Morpheus</a>, the morphological parser of the \
                 Perseus Digital Library, Tufts University. {BY_SA_3}.\n\n\
                 Prepared, like the dictionaries, by P. J. Heslin for \
                 <a href=\"https://d.iogen.es/\">Diogenes</a> (GPL 3 or later), and downloaded from \
                 <a href=\"https://github.com/pjheslin/diogenes-prebuilt-data\">its data</a>. \
                 Diptych merges spellings that differ in accents, or in u and v, i and j."
            ),
        ),
        (
            "Typefaces",
            "Diptych comes with none, and uses those installed. Those it is designed for are under the \
             <a href=\"https://openfontlicense.org/\">SIL Open Font License</a>: the typefaces of the \
             <a href=\"https://www.greekfontsociety-gfs.gr/\">Greek Font Society</a>, EB Garamond by Georg Duffner \
             and Octavio Pardo, and Fira Sans by Carrois Apostrophe."
                .into(),
        ),
        (
            "Software",
            "<a href=\"https://www.gtk.org/\">GTK</a> and \
             <a href=\"https://gnome.pages.gitlab.gnome.org/libadwaita/\">libadwaita</a>, under the GNU Lesser General \
             Public License, 2.1 or later\n\
             <a href=\"https://sqlite.org/\">SQLite</a>, in the public domain\n\n\
             <a href=\"diptych:libraries\">The Rust libraries built in, with their licences</a>"
                .into(),
        ),
    ]
}

/// From the first to the last day a page was downloaded.
fn accessed(ui: &Ui) -> String {
    ui.store
        .db
        .query_row(
            "SELECT date(min(fetched_at), 'unixepoch', 'localtime'), date(max(fetched_at), 'unixepoch', 'localtime')
             FROM pages WHERE status = 1 AND fetched_at > 0",
            [],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )
        .map(|(first, last)| if first == last { first } else { format!("{first} to {last}") })
        .unwrap_or_else(|_| "on the dates given in the Source tab".into())
}

pub fn show(ui: &Rc<Ui>) {
    let about = adw::AboutDialog::builder()
        .application_name("Diptych")
        .application_icon("diptych")
        .version(env!("CARGO_PKG_VERSION"))
        .developer_name("Philopsos Kyrenaios")
        .copyright("© 2026 Philopsos Kyrenaios")
        .license_type(gtk::License::MitX11)
        .website("https://github.com/kyrenaios/diptych")
        .issue_url("https://github.com/kyrenaios/diptych/issues")
        .comments(
            "The Greek and Latin classics, facing their translations, with dictionaries and an AI to ask.\n\n\
             A diptych, δίπτυχον, was a writing tablet of two leaves.\n\n\
             Diptych is an independent program. Humanitext, Perseus, Logeion and the others credited here \
             have no part in it and do not endorse it.",
        )
        .build();
    for (title, text) in credits(&accessed(ui)) {
        about.add_legal_section(title, None, gtk::License::Custom, Some(&text));
    }
    let weak = Rc::downgrade(ui);
    about.connect_activate_link(move |_, link| {
        if link != "diptych:libraries" {
            return false;
        }
        if let Some(ui) = weak.upgrade() {
            libraries(&ui);
        }
        true
    });
    about.present(Some(&ui.window));
}

fn libraries(ui: &Ui) {
    let text = gtk::TextView::builder()
        .editable(false)
        .cursor_visible(false)
        .monospace(true)
        .wrap_mode(gtk::WrapMode::WordChar)
        .left_margin(16)
        .right_margin(16)
        .top_margin(8)
        .bottom_margin(16)
        .build();
    text.buffer().set_text(LIBRARIES);
    let bars = adw::ToolbarView::new();
    bars.add_top_bar(&adw::HeaderBar::new());
    bars.set_content(Some(&gtk::ScrolledWindow::builder().child(&text).build()));
    adw::Dialog::builder()
        .title("Libraries")
        .content_width((ui.window.width() * 4 / 5).min(860))
        .content_height((ui.window.height() * 9 / 10).min(1200))
        .child(&bars)
        .build()
        .present(Some(&ui.window));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_credits_are_whole() {
        let all = credits("2026-12-30");
        for (title, text) in &all {
            // Links are GTK's own, unknown to Pango
            let mut plain = text.replace("</a>", "");
            assert_eq!(text.matches("<a href=\"").count(), text.matches("</a>").count(), "{title}");
            while let Some(at) = plain.find("<a href=\"") {
                let end = at + plain[at..].find("\">").expect("a whole link") + 2;
                plain.replace_range(at..end, "");
            }
            let parsed = gtk::pango::parse_markup(&plain, '\0');
            assert!(parsed.is_ok(), "{title}: {parsed:?}");
        }
        let all: String = all.into_iter().map(|c| c.1).collect();
        for needed in ["Humanitext Reader, AI translation", "Accessed 2026-12-30", "Perseus", "Logeion", "Morpheus", "Heslin"] {
            assert!(all.contains(needed), "{needed}");
        }
        assert!(LIBRARIES.contains("Mozilla Public License") && LIBRARIES.contains("gtk4 "));
    }
}
