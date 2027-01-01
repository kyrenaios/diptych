//! The authors and their works, a search over them, and how the download is
//! going.

use super::Ui;
use adw::prelude::*;
use gtk::{gio, glib, pango};
use diptych_core::page::Author;
use diptych::settings::Settings;
use diptych_core::store::{self, Store};
use std::rc::Rc;
use std::time::Duration;

pub struct Library {
    pub view: adw::NavigationView,
    authors: gtk::ListBox,
    search: gtk::SearchEntry,
    language: adw::ToggleGroup,
    progress: gtk::ProgressBar,
    status: gtk::Label,
}

fn scrolled(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(child)
        .build()
}

fn row(title: &str, subtitle: &str) -> gtk::ListBoxRow {
    let lines = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .margin_top(5)
        .margin_bottom(5)
        .build();
    lines.append(&gtk::Label::builder().label(title).xalign(0.0).ellipsize(pango::EllipsizeMode::End).build());
    if !subtitle.is_empty() {
        lines.append(
            &gtk::Label::builder()
                .label(subtitle)
                .xalign(0.0)
                .ellipsize(pango::EllipsizeMode::End)
                .css_classes(["caption", "dim-label"])
                .build(),
        );
    }
    gtk::ListBoxRow::builder().child(&lines).tooltip_text(title).build()
}

/// A list of which some are favorites.
#[derive(Clone, Copy)]
struct Shelf {
    favorites: fn(&mut Settings) -> &mut Vec<String>,
    /// The heading of those that are not.
    others: &'static str,
}

const AUTHORS: Shelf = Shelf { favorites: |s| &mut s.favorite_authors, others: "All authors" };
const WORKS: Shelf = Shelf { favorites: |s| &mut s.favorite_works, others: "All works" };

/// The favorites have a star and are first, under a heading of their own.
/// The rest of the order is that in which rows are added.
fn is_favorite(row: &gtk::ListBoxRow) -> bool {
    row.has_css_class("favorite")
}

impl Shelf {
    /// Sort the list by this. The rows' names are their numbers, in order.
    fn arrange(self, list: &gtk::ListBox) {
        list.set_sort_func(|a, b| (!is_favorite(a), number(a)).cmp(&(!is_favorite(b), number(b))).into());
        list.set_header_func(move |row, before| {
            let heading = match (is_favorite(row), before.map(is_favorite)) {
                (true, None) => Some("Favorites"),
                (false, Some(true)) => Some(self.others),
                _ => None,
            };
            let header = heading.map(|h| gtk::Label::builder().label(h).xalign(0.0).css_classes(["shelf"]).build());
            row.set_header(header.as_ref());
        });
    }

    /// Add the row of this number, with a star to click.
    fn add(self, ui: &Rc<Ui>, list: &gtk::ListBox, number: usize, row: &gtk::ListBoxRow, key: String) {
        row.set_widget_name(&number.to_string());
        let star = gtk::Button::builder().css_classes(["flat", "circular", "star"]).valign(gtk::Align::Center).focus_on_click(false).build();
        let mark = |row: &gtk::ListBoxRow, star: &gtk::Button, on: bool| {
            star.set_icon_name(if on { "starred-symbolic" } else { "non-starred-symbolic" });
            star.set_tooltip_text(Some(if on { "Remove from the favorites" } else { "Add to the favorites" }));
            if on { star.add_css_class("on") } else { star.remove_css_class("on") }
            if on { row.add_css_class("favorite") } else { row.remove_css_class("favorite") }
        };
        mark(row, &star, (self.favorites)(&mut ui.settings.borrow_mut()).contains(&key));
        if let Some(lines) = row.child() {
            row.set_child(gtk::Widget::NONE);
            lines.set_hexpand(true);
            let both = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            both.append(&lines);
            both.append(&star);
            row.set_child(Some(&both));
        }
        let (weak, of) = (Rc::downgrade(ui), row.downgrade());
        star.connect_clicked(move |star| {
            let (Some(ui), Some(row)) = (weak.upgrade(), of.upgrade()) else { return };
            let on = Settings::toggle((self.favorites)(&mut ui.settings.borrow_mut()), &key);
            ui.settings.borrow().save();
            mark(&row, star, on);
            row.changed();
            if let Some(list) = row.parent().and_downcast::<gtk::ListBox>() {
                list.invalidate_headers();
            }
        });
        list.append(row);
    }
}

fn number(row: &gtk::ListBoxRow) -> usize {
    row.widget_name().parse().unwrap_or(usize::MAX)
}

impl Library {
    pub fn new() -> Library {
        let authors = gtk::ListBox::builder().css_classes(["navigation-sidebar"]).build();
        let search = gtk::SearchEntry::builder().placeholder_text("Author").build();
        let language = adw::ToggleGroup::builder().homogeneous(true).css_classes(["flat"]).build();
        for (name, label) in [("all", "All"), ("Greek", "Greek"), ("Latin", "Latin")] {
            language.add(adw::Toggle::builder().name(name).label(label).build());
        }
        language.set_active_name(Some("all"));
        let progress = gtk::ProgressBar::builder().css_classes(["thin"]).build();
        let status = gtk::Label::builder().css_classes(["sync"]).xalign(0.0).build();

        let top = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .margin_start(10)
            .margin_end(10)
            .margin_bottom(6)
            .build();
        top.append(&search);
        top.append(&language);
        let bottom = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .margin_start(14)
            .margin_end(14)
            .margin_top(8)
            .margin_bottom(10)
            .build();
        bottom.append(&status);
        bottom.append(&progress);

        let bars = adw::ToolbarView::new();
        let header = adw::HeaderBar::builder().show_end_title_buttons(false).build();
        header.pack_end(
            &gtk::Button::builder()
                .icon_name("system-search-symbolic")
                .tooltip_text("Go to a work (Ctrl+K)")
                .action_name("win.find")
                .build(),
        );
        bars.add_top_bar(&header);
        bars.add_top_bar(&top);
        bars.set_content(Some(&scrolled(&authors)));
        bars.add_bottom_bar(&bottom);
        let view = adw::NavigationView::new();
        view.add(&adw::NavigationPage::new(&bars, "Library"));
        Library { view, authors, search, language, progress, status }
    }
}

/// The authors downloaded so far, by name.
fn read_authors() -> Vec<Author> {
    let read = || -> rusqlite::Result<Vec<Author>> {
        let store = Store::open(&store::default_path())?;
        let ids = store
            .db
            .prepare("SELECT id FROM pages WHERE kind = 'author' AND status = 1")?
            .query_map([], |r| r.get::<_, i64>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(ids
            .into_iter()
            .filter_map(|id| Author::parse(&store.html(id).ok()??))
            .collect())
    };
    let mut authors = read().unwrap_or_else(|e| {
        eprintln!("diptych: {e}");
        Vec::new()
    });
    authors.sort_by_key(|a| a.name.to_lowercase());
    authors
}

pub fn connect(ui: &Rc<Ui>) {
    let shelves = &ui.shelves;
    AUTHORS.arrange(&shelves.authors);
    let weak = Rc::downgrade(ui);
    let filter = weak.clone();
    shelves.authors.set_filter_func(move |row| {
        let Some(ui) = filter.upgrade() else { return true };
        let authors = ui.authors.borrow();
        let Some(author) = authors.get(number(row)) else { return true };
        let language = ui.shelves.language.active_name();
        let language = language.as_deref().unwrap_or("all");
        let wanted = ui.shelves.search.text().to_lowercase();
        (language == "all" || author.about.starts_with(language))
            && (author.name.to_lowercase().contains(&wanted)
                || author.works.iter().any(|w| w.title.to_lowercase().contains(&wanted)))
    });
    let list = shelves.authors.clone();
    shelves.search.connect_search_changed(move |_| list.invalidate_filter());
    let list = shelves.authors.clone();
    shelves.language.connect_active_name_notify(move |_| list.invalidate_filter());
    let open = weak.clone();
    shelves.authors.connect_row_activated(move |_, row| {
        if let Some(ui) = open.upgrade() {
            show_works(&ui, number(row));
        }
    });

    glib::spawn_future_local({
        let ui = weak.clone();
        async move {
            let authors = gio::spawn_blocking(read_authors).await.unwrap_or_default();
            let Some(ui) = ui.upgrade() else { return };
            for (i, a) in authors.iter().enumerate() {
                let count = match &a.works[..] {
                    [work] => work.title.clone(),
                    works => format!("{} works", works.len()),
                };
                let language = a.about.split(" · ").next().unwrap_or_default();
                ui.authors.borrow_mut().push(a.clone());
                AUTHORS.add(&ui, &ui.shelves.authors, i, &row(&a.name, &format!("{language} · {count}")), a.key());
            }
        }
    });

    let refresh = move || {
        let Some(ui) = weak.upgrade() else { return glib::ControlFlow::Break };
        if let Ok((done, left)) = ui.store.progress() {
            ui.shelves.progress.set_visible(left > 0);
            ui.shelves.progress.set_fraction(done as f64 / (done + left).max(1) as f64);
            ui.shelves.status.set_text(&match left {
                0 => format!("{} pages, all offline", grouped(done)),
                _ => format!("{} of {} pages offline", grouped(done), grouped(done + left)),
            });
        }
        glib::ControlFlow::Continue
    };
    refresh();
    glib::timeout_add_local(Duration::from_secs(5), refresh);
}

fn grouped(n: i64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('\u{202f}');
        }
        out.push(c);
    }
    out
}

fn show_works(ui: &Rc<Ui>, author: usize) {
    let author = ui.authors.borrow()[author].clone();
    let list = gtk::ListBox::builder().css_classes(["navigation-sidebar"]).build();
    WORKS.arrange(&list);
    for (i, work) in author.works.iter().enumerate() {
        WORKS.add(ui, &list, i, &row(&work.title, &work.summary), work.id.clone());
    }
    let bars = adw::ToolbarView::new();
    bars.add_top_bar(&adw::HeaderBar::builder().show_end_title_buttons(false).build());
    bars.set_content(Some(&scrolled(&list)));
    let ids: Vec<String> = author.works.iter().map(|w| w.id.clone()).collect();
    let weak = Rc::downgrade(ui);
    list.connect_row_activated(move |_, row| {
        if let Some(ui) = weak.upgrade() {
            open_work(&ui, &ids[number(row)]);
        }
    });
    ui.shelves.view.push(&adw::NavigationPage::new(&bars, &author.name));
}

/// Open a work, by its short id, at its beginning.
fn open_work(ui: &Rc<Ui>, id: &str) {
    let urn = ["greekLit", "latinLit"].iter().find_map(|corpus| {
        let work = format!("urn:cts:{corpus}:{id}");
        ui.store
            .db
            .query_row(
                "SELECT work || ':' || passage FROM pages
                 WHERE work = ?1 AND kind = 'read' ORDER BY id LIMIT 1",
                [work],
                |r| r.get::<_, String>(0),
            )
            .ok()
    });
    match urn {
        Some(urn) => {
            ui.go(&urn);
            if ui.library.is_collapsed() {
                ui.library.set_show_sidebar(false);
            }
        }
        None => ui.reader.say("No English text yet", "This work has no page in the Reader's list of English texts."),
    }
}

/// Titles that start with what was typed come first, then those where every
/// word of it starts one.
fn rank(key: &str, title: &str, words: &[String]) -> u8 {
    let starts = |w: &String| key.split(|c: char| !c.is_alphanumeric()).any(|k| k.starts_with(w.as_str()));
    match words.first() {
        Some(first) if title.to_lowercase().starts_with(first.as_str()) => 0,
        Some(_) if words.iter().all(starts) => 1,
        _ => 2,
    }
}

/// Go to a work by a few letters of its title or author.
pub fn find(ui: &Rc<Ui>) {
    let entry = gtk::SearchEntry::builder()
        .placeholder_text("Go to a work…")
        .margin_top(12)
        .margin_start(12)
        .margin_end(12)
        .build();
    let list = gtk::ListBox::builder().css_classes(["navigation-sidebar"]).build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.append(&entry);
    content.append(&scrolled(&list));
    let dialog = adw::Dialog::builder().title("Go to a work").content_width(520).content_height(460).child(&content).build();

    let all: Rc<Vec<(String, String, String, String)>> = Rc::new(
        ui.authors
            .borrow()
            .iter()
            .flat_map(|a| {
                a.works.iter().map(|w| {
                    let key = format!("{} {}", a.name, w.title).to_lowercase();
                    (key, w.title.clone(), a.name.clone(), w.id.clone())
                })
            })
            .collect(),
    );
    let fill = {
        let (list, all) = (list.clone(), all.clone());
        move |text: &str| {
            list.remove_all();
            let words: Vec<String> = text.to_lowercase().split_whitespace().map(String::from).collect();
            let mut found: Vec<_> =
                all.iter().filter(|(key, ..)| words.iter().all(|w| key.contains(w))).collect();
            found.sort_by_key(|(key, title, ..)| rank(key, title, &words));
            for (_, title, author, id) in found.into_iter().take(40) {
                let row = row(title, author);
                row.set_widget_name(id);
                list.append(&row);
            }
            list.select_row(list.row_at_index(0).as_ref());
        }
    };
    fill("");
    entry.connect_search_changed(move |e| fill(&e.text()));
    let first = list.clone();
    entry.connect_activate(move |_| {
        if let Some(row) = first.selected_row() {
            row.activate();
        }
    });
    let (weak, close) = (Rc::downgrade(ui), dialog.clone());
    list.connect_row_activated(move |_, row| {
        close.close();
        if let Some(ui) = weak.upgrade() {
            open_work(&ui, &row.widget_name());
        }
    });
    dialog.set_focus(Some(&entry));
    dialog.present(Some(&ui.window));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_starting_with_the_words_come_first() {
        let words = ["rep".to_string()];
        assert_eq!(rank("plato republic", "Republic", &words), 0);
        assert_eq!(rank("tertullian on repentance", "On Repentance", &words), 1);
        assert_eq!(rank("ausonius protrepticus", "Protrepticus", &words), 2);
        assert_eq!(grouped(60571), "60\u{202f}571");
    }
}
