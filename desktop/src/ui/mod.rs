//! The window: the library, the text, and at its side Ask, the notes and the
//! source.

mod about;
mod annotate;
mod appearance;
mod ask;
mod dictionary;
mod grip;
mod library;
mod reader;
mod sides;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use diptych_core::notes::Notes;
use diptych_core::page::{Author, Page};
use diptych::settings::{COMPANION, LIBRARY, Settings};
use diptych_core::store::{self, Store};
use diptych::theme;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

pub struct Ui {
    pub settings: RefCell<Settings>,
    pub store: Store,
    pub notes: Notes,
    pub desk: annotate::Desk,
    pub css: gtk::CssProvider,
    pub window: adw::ApplicationWindow,
    pub library: adw::OverlaySplitView,
    pub companion: adw::OverlaySplitView,
    pub shelves: library::Library,
    pub reader: reader::Reader,
    pub ask: ask::Ask,
    pub popup: dictionary::Popup,
    pub authors: RefCell<Vec<Author>>,
    pub page: RefCell<Option<Rc<Page>>>,
    /// Counts the pages opened: a wait for an earlier one gives up.
    pub turn: Cell<u64>,
}

/// The most of the window a side pane takes, whatever its width: the text
/// keeps some room.
const MOST: f64 = 0.45;

/// Keep the text still as it is clicked. GTK scrolls to all of a paragraph
/// that gets the focus, and the word clicked is gone from under the pointer
/// before the second click. With the keyboard, it should scroll.
fn steady(scroll: &gtk::ScrolledWindow) {
    let Some(viewport) = scroll.child().and_downcast::<gtk::Viewport>() else { return };
    viewport.set_scroll_to_focus(false);
    let click = gtk::GestureClick::builder().button(0).propagation_phase(gtk::PropagationPhase::Capture).build();
    let of = viewport.downgrade();
    click.connect_pressed(move |_, _, _, _| {
        if let Some(v) = of.upgrade() {
            v.set_scroll_to_focus(false);
        }
    });
    scroll.add_controller(click);
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let of = viewport.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| {
        if let Some(v) = of.upgrade().filter(|_| matches!(key, gtk::gdk::Key::Tab | gtk::gdk::Key::ISO_Left_Tab)) {
            v.set_scroll_to_focus(true);
        }
        gtk::glib::Propagation::Proceed
    });
    scroll.add_controller(keys);
}

/// `child` with the grip at its edge.
fn edge(child: &impl IsA<gtk::Widget>, grip: &gtk::Box, side: gtk::Align) -> gtk::Overlay {
    grip.set_halign(side);
    let overlay = gtk::Overlay::builder().child(child).build();
    overlay.add_overlay(grip);
    overlay
}

pub fn open(app: &adw::Application, page: Option<String>) {
    let store = match Store::open(&store::default_path()) {
        Ok(store) => store,
        Err(e) => {
            eprintln!("diptych: {}: {e}", store::default_path().display());
            app.quit();
            return;
        }
    };
    let own = store::default_path().with_file_name("notes.sqlite");
    let notes = match Notes::open(&own) {
        Ok(notes) => notes,
        Err(e) => {
            eprintln!("diptych: {}: {e}", own.display());
            app.quit();
            return;
        }
    };
    let settings = Settings::load();
    let css = gtk::CssProvider::new();
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_USER);
    }
    if let Some(s) = gtk::Settings::default() {
        // Else a label selects its whole text as it gets the focus
        s.set_gtk_label_select_on_focus(false);
        let scale = std::env::var("GDK_SCALE").ok();
        let dpi = theme::font_dpi(s.gtk_xft_dpi() as f64 / 1024.0, scale.as_deref());
        s.set_gtk_xft_dpi((dpi * 1024.0) as i32);
    }

    let shelves = library::Library::new();
    let reader = reader::Reader::new();
    let ask = ask::Ask::new();

    let library_grip = grip::grip("Drag to resize; double-click to reset");
    let companion_grip = grip::grip("Drag to resize; double-click to reset");
    let companion = adw::OverlaySplitView::builder()
        .sidebar_position(gtk::PackType::End)
        .content(&reader.view)
        .sidebar(&edge(&ask.view, &companion_grip, gtk::Align::Start))
        .sidebar_width_unit(adw::LengthUnit::Px)
        .min_sidebar_width(COMPANION.0)
        .sidebar_width_fraction(MOST)
        .build();
    let library = adw::OverlaySplitView::builder()
        .sidebar(&edge(&shelves.view, &library_grip, gtk::Align::End))
        .content(&companion)
        .sidebar_width_unit(adw::LengthUnit::Px)
        .min_sidebar_width(LIBRARY.0)
        .sidebar_width_fraction(MOST)
        .build();
    let popup = dictionary::Popup::new();
    popup.overlay.set_child(Some(&library));
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Diptych")
        .default_width(1480)
        .default_height(940)
        .width_request(360)
        .height_request(360)
        .content(&popup.overlay)
        .decorated(buttons())
        .build();

    let ui = Rc::new(Ui {
        settings: RefCell::new(settings),
        store,
        notes,
        desk: Default::default(),
        css,
        window,
        library,
        companion,
        shelves,
        reader,
        ask,
        popup,
        authors: RefCell::default(),
        page: RefCell::default(),
        turn: Cell::new(0),
    });
    ui.restyle();
    ui.relayout();
    grip::connect(
        &ui,
        &library_grip,
        |_, s, x| s.library_width = x.clamp(LIBRARY.0, LIBRARY.1).round(),
        |s, d| s.library_width = d.library_width,
    );
    grip::connect(
        &ui,
        &companion_grip,
        |ui, s, x| s.companion_width = (ui.window.width() as f64 - x).clamp(COMPANION.0, COMPANION.1).round(),
        |s, d| s.companion_width = d.companion_width,
    );
    ui.narrow();
    ui.keys();
    library::connect(&ui);
    reader::connect(&ui);
    ask::connect(&ui);
    dictionary::connect(&ui);

    let last = page.unwrap_or_else(|| ui.settings.borrow().last.clone());
    ui.go(&last);
    ui.window.present();
    ui.reader.focus();
    // The handlers hold it weakly: it lives as long as its window
    let window = ui.window.clone();
    let alive = RefCell::new(Some(ui));
    window.connect_close_request(move |_| {
        if let Some(ui) = alive.take() {
            annotate::finish(&ui);
        }
        glib::Propagation::Proceed
    });
}

/// Whether to show the buttons of the window: tiling window managers, which
/// name no desktop, have no use for them.
pub fn buttons() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| !d.is_empty())
}

impl Ui {
    /// Apply the palette and the typefaces.
    pub fn restyle(&self) {
        let settings = self.settings.borrow();
        adw::StyleManager::default().set_color_scheme(match theme::palette(&settings.palette) {
            Some(p) if p.dark => adw::ColorScheme::ForceDark,
            Some(_) => adw::ColorScheme::ForceLight,
            None => adw::ColorScheme::Default,
        });
        self.css.load_from_string(&theme::css(&settings, !buttons()));
        if let Some(s) = gtk::Settings::default() {
            s.set_gtk_font_name(Some(&format!("{} {}", settings.ui, settings.ui_size)));
        }
    }

    /// Apply the widths.
    pub fn relayout(&self) {
        let settings = self.settings.borrow();
        self.library.set_max_sidebar_width(settings.library_width);
        self.companion.set_max_sidebar_width(settings.companion_width);
        self.reader.resize(settings.column, settings.share);
    }

    pub fn change(self: &Rc<Self>, change: impl FnOnce(&mut Settings)) {
        let looks = |s: &Settings| (s.greek.clone(), s.palette.clone());
        let before = looks(&self.settings.borrow());
        change(&mut self.settings.borrow_mut());
        self.settings.borrow().save();
        self.restyle();
        self.relayout();
        // Notes and answers have the typeface and colours in their markup
        if looks(&self.settings.borrow()) != before {
            ask::show_notes(self);
            annotate::refresh(self);
            ask::repaint(self);
        }
    }

    /// Fold the panes in as the window narrows.
    fn narrow(self: &Rc<Self>) {
        let below = |width: f64| {
            adw::Breakpoint::new(adw::BreakpointCondition::new_length(
                adw::BreakpointConditionLengthType::MaxWidth,
                width,
                adw::LengthUnit::Sp,
            ))
        };
        let medium = below(1180.0);
        medium.add_setter(&self.companion, "collapsed", Some(&true.to_value()));
        medium.add_setter(&self.companion, "show-sidebar", Some(&false.to_value()));
        let small = below(820.0);
        for pane in [&self.companion, &self.library] {
            small.add_setter(pane, "collapsed", Some(&true.to_value()));
            small.add_setter(pane, "show-sidebar", Some(&false.to_value()));
            small.add_setter(pane, "sidebar-width-fraction", Some(&0.85.to_value()));
        }
        for (stacked, connect) in [(true, true), (false, false)] {
            let ui = Rc::downgrade(self);
            let arrange = move |_: &adw::Breakpoint| {
                if let Some(ui) = ui.upgrade() {
                    ui.reader.stack_sides(stacked);
                }
            };
            if connect { small.connect_apply(arrange) } else { small.connect_unapply(arrange) };
        }
        self.window.add_breakpoint(medium);
        self.window.add_breakpoint(small);
    }

    fn keys(self: &Rc<Self>) {
        let action = |name: &str, keys: &[&str], run: fn(&Rc<Ui>)| {
            let action = gio::SimpleAction::new(name, None);
            let ui = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                if let Some(ui) = ui.upgrade() {
                    run(&ui)
                }
            });
            self.window.add_action(&action);
            if let Some(app) = self.window.application() {
                app.set_accels_for_action(&format!("win.{name}"), keys);
            }
        };
        action("library", &["F9"], |ui| ui.library.set_show_sidebar(!ui.library.shows_sidebar()));
        action("companion", &["F10"], |ui| ui.companion.set_show_sidebar(!ui.companion.shows_sidebar()));
        action("find", &["<Control>k"], library::find);
        action("ask", &["<Control>l"], |ui| {
            ui.companion.set_show_sidebar(true);
            ui.ask.stack.set_visible_child_name("ask");
            ui.ask.entry.grab_focus();
        });
        action("appearance", &["<Control>comma"], appearance::show);
        action("about", &["F1"], about::show);
        action("next", &["<Alt>Right", "<Control>Page_Down"], |ui| ui.turn_page(1));
        action("previous", &["<Alt>Left", "<Control>Page_Up"], |ui| ui.turn_page(-1));
        action("larger", &["<Control>plus", "<Control>equal"], |ui| ui.zoom(1.0));
        action("smaller", &["<Control>minus"], |ui| ui.zoom(-1.0));
        action("underline", &["<Control>u"], annotate::underline);
        action("note", &["<Control>m"], annotate::write);
        action("quit", &["<Control>q"], |ui| ui.window.close());
    }

    fn zoom(self: &Rc<Self>, by: f64) {
        self.change(|s| {
            s.greek_size = (s.greek_size + by).clamp(6.0, 40.0);
            s.latin_size = (s.latin_size + by).clamp(6.0, 40.0);
        });
    }

    /// Open the page of this URN; the downloader is asked for it if needed.
    pub fn go(self: &Rc<Self>, urn: &str) {
        let Some((work, passage)) = urn.rsplit_once(':') else { return };
        let turn = self.turn.get() + 1;
        self.turn.set(turn);
        self.popup.hide();
        let found = self.store.db.query_row(
            "SELECT id FROM pages WHERE work = ?1 AND kind = 'read' AND passage = ?2",
            [work, passage],
            |r| r.get::<_, i64>(0),
        );
        reader::show_passages(self, work, passage);
        let Ok(id) = found else {
            self.reader.say("Not in the library yet", "The list of texts is still being downloaded, or this passage has moved.");
            return;
        };
        if self.show(id, urn) {
            return;
        }
        let _ = self.store.want(id);
        self.reader.wait();
        let (ui, urn) = (self.clone(), urn.to_string());
        glib::timeout_add_local(Duration::from_millis(400), move || {
            if ui.turn.get() != turn || ui.show(id, &urn) {
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }

    fn show(self: &Rc<Self>, id: i64, urn: &str) -> bool {
        let Ok(Some(html)) = self.store.html(id) else { return false };
        let Some(page) = Page::parse(&html) else {
            self.reader.say("This page could not be read", urn);
            return true;
        };
        annotate::finish(self);
        let page = Rc::new(page);
        self.page.replace(Some(page.clone()));
        reader::show(self, &page);
        ask::show_notes(self);
        annotate::refresh(self);
        ask::clear(self);
        self.window.set_title(Some(&format!("{}, {} — Diptych", page.author, page.title)));
        self.settings.borrow_mut().last = urn.into();
        self.settings.borrow().save();
        true
    }

    fn turn_page(self: &Rc<Self>, by: i32) {
        let at = self.reader.passages.selected() as i64 + by as i64;
        if at >= 0 && at < self.reader.passages.model().map_or(0, |m| m.n_items()) as i64 {
            self.reader.passages.set_selected(at as u32);
        }
    }
}
