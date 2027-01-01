//! The dictionary, on a card that floats by the word selected. It is part of
//! the window, not a popover: GTK gives the clicks on a popover to what is
//! below it, unless it grabs the pointer, and then another word could not be
//! selected while it is open.

use super::Ui;
use adw::prelude::*;
use gtk::{gdk, gio, glib};
use diptych_core::notes::{self, Side, Spot};
use diptych_core::dictionary::{self, Dictionary, Found, Lemma};
use diptych::lexicon;
use diptych::pango::{self, escape, greek};
use diptych_core::spans::is_greek as is_greek_letter;
use diptych::settings::{CARD_HEIGHT, CARD_WIDTH, Settings};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The card's distance from the word and from the edges of the window.
const GAP: i32 = 6;
const EDGE: i32 = 8;
/// How near an edge or a corner of the card is a place to drag it by.
const GRAB: i32 = 9;
const CORNER: i32 = 20;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

/// Where a card of this size goes in the window: below the word, above it,
/// or beside it, wherever it fits whole; else where there is most room.
fn place(window: (i32, i32), word: Rect, w: i32, h: i32) -> Rect {
    let w = w.min(window.0 - 2 * EDGE);
    let h = h.min(window.1 - 2 * EDGE);
    let x = (word.x + word.w / 2 - w / 2).min(window.0 - EDGE - w).max(EDGE);
    let (above, below) = (word.y - GAP - EDGE, window.1 - EDGE - word.y - word.h - GAP);
    let under = |h| Rect { x, y: word.y + word.h + GAP, w, h };
    let over = |h| Rect { x, y: word.y - GAP - h, w, h };
    if h <= below {
        return under(h);
    }
    if h <= above {
        return over(h);
    }
    let y = word.y.min(window.1 - EDGE - h).max(EDGE);
    let (left, right) = (word.x - GAP - w, word.x + word.w + GAP);
    if right + w <= window.0 - EDGE {
        return Rect { x: right, y, w, h };
    }
    if left >= EDGE {
        return Rect { x: left, y, w, h };
    }
    if below >= above { under(below.max(1)) } else { over(above.max(1)) }
}

/// The sides of the card dragged from a point on it: -1 the left or the top,
/// 1 the right or the bottom, 0 neither.
fn sides(card: Rect, x: i32, y: i32) -> (i32, i32) {
    let (x, y) = (x - card.x, y - card.y);
    if x < 0 || y < 0 || x > card.w || y > card.h {
        return (0, 0);
    }
    let side = |at: i32, size: i32, reach: i32| if at < reach { -1 } else if at > size - reach { 1 } else { 0 };
    let (across, down) = (side(x, card.w, GRAB), side(y, card.h, GRAB));
    if across == 0 && down == 0 {
        return (0, 0);
    }
    // Near a corner an edge is dragged both ways
    (if across == 0 { side(x, card.w, CORNER) } else { across }, if down == 0 { side(y, card.h, CORNER) } else { down })
}

/// The card with those sides moved so far, within the window.
fn stretch(window: (i32, i32), card: Rect, sides: (i32, i32), by: (i32, i32)) -> Rect {
    let along = |at: i32, size: i32, side: i32, by: i32, room: i32, least: i32| match side {
        -1 => {
            let start = (at + by).min(at + size - least).max(EDGE);
            (start, at + size - start)
        }
        1 => (at, (size + by).min(room - EDGE - at).max(least)),
        _ => (at, size),
    };
    let (x, w) = along(card.x, card.w, sides.0, by.0, window.0, CARD_WIDTH.0 as i32);
    let (y, h) = along(card.y, card.h, sides.1, by.1, window.1, CARD_HEIGHT.0 as i32);
    Rect { x, y, w, h }
}

pub struct Popup {
    /// Floats the card over the whole of the window.
    pub overlay: gtk::Overlay,
    card: gtk::Box,
    /// The word's place in the overlay.
    at: Rc<Cell<Rect>>,
    /// The size to have, where there is room.
    size: Rc<Cell<(i32, i32)>>,
    /// Where dragging has put it, until the next word.
    held: Rc<Cell<Option<Rect>>>,
    content: gtk::Box,
    db: RefCell<Option<Dictionary>>,
    /// The word shown, and whether it is Greek.
    word: RefCell<(String, bool)>,
    installing: Cell<bool>,
    /// What a note would be on, if it is in the text.
    spot: RefCell<Option<Spot>>,
    /// The card has only a few buttons, and no size of its own.
    small: Rc<Cell<bool>>,
}

impl Popup {
    pub fn new() -> Popup {
        let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).css_classes(["dictionary"]).build();
        let card = gtk::Box::builder().css_classes(["dictionary-card"]).visible(false).build();
        content.set_hexpand(true);
        card.append(&content);
        let overlay = gtk::Overlay::new();
        overlay.add_overlay(&card);
        let at = Rc::new(Cell::new(Rect::default()));
        let size = Rc::new(Cell::new((0, 0)));
        let held: Rc<Cell<Option<Rect>>> = Rc::default();
        let small: Rc<Cell<bool>> = Rc::default();
        let (word, wanted, kept, tight) = (at.clone(), size.clone(), held.clone(), small.clone());
        overlay.connect_get_child_position(move |overlay, card| {
            let window = (overlay.width(), overlay.height());
            let least = card.measure(gtk::Orientation::Horizontal, -1).0;
            let r = match kept.get() {
                // The window may have shrunk since
                Some(r) => {
                    let (w, h) = (r.w.min(window.0 - 2 * EDGE), r.h.min(window.1 - 2 * EDGE));
                    Rect { x: r.x.min(window.0 - EDGE - w).max(EDGE), y: r.y.min(window.1 - EDGE - h).max(EDGE), w, h }
                }
                None => {
                    let (w, h) = if tight.get() { (0, 100) } else { wanted.get() };
                    let w = w.min(window.0 - 2 * EDGE).max(least);
                    place(window, word.get(), w, h.min(card.measure(gtk::Orientation::Vertical, w).1))
                }
            };
            let w = r.w.max(least);
            Some(gdk::Rectangle::new(r.x, r.y, w, r.h.max(card.measure(gtk::Orientation::Vertical, w).0)))
        });
        Popup { overlay, card, at, size, held, content, db: RefCell::default(), word: RefCell::default(), installing: Cell::new(false), spot: RefCell::default(), small }
    }

    pub fn hide(&self) {
        self.card.set_visible(false);
    }

    /// What the card is about, while it shows.
    pub fn spot(&self) -> Option<Spot> {
        self.spot.borrow().clone().filter(|_| self.card.is_visible())
    }

    /// Where the card is in the overlay.
    fn rect(&self) -> Option<Rect> {
        let b = self.card.compute_bounds(&self.overlay).filter(|_| self.card.is_visible())?;
        Some(Rect { x: b.x() as i32, y: b.y() as i32, w: b.width() as i32, h: b.height() as i32 })
    }

    fn sides_at(&self, x: f64, y: f64) -> (i32, i32) {
        self.rect().filter(|_| !self.small.get()).map_or((0, 0), |card| sides(card, x as i32, y as i32))
    }
}

fn label(markup: &str, classes: &[&str]) -> gtk::Label {
    let label = gtk::Label::builder()
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .css_classes(classes.to_vec())
        .build();
    label.set_markup(markup);
    label
}

pub fn connect(ui: &Rc<Ui>) {
    let weak = Rc::downgrade(ui);
    ui.popup.card.connect_visible_notify(move |card| {
        if let Some(ui) = weak.upgrade().filter(|_| !card.is_visible()) {
            ui.reader.choose(None);
        }
    });
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = Rc::downgrade(ui);
    keys.connect_key_pressed(move |_, key, _, _| match weak.upgrade() {
        Some(ui) if key == gdk::Key::Escape && ui.popup.card.is_visible() => {
            ui.popup.hide();
            glib::Propagation::Stop
        }
        _ => glib::Propagation::Proceed,
    });
    ui.window.add_controller(keys);

    // A click anywhere else puts it away
    let click = gtk::GestureClick::builder().button(0).propagation_phase(gtk::PropagationPhase::Capture).build();
    let weak = Rc::downgrade(ui);
    click.connect_pressed(move |_, count, x, y| {
        let Some(ui) = weak.upgrade() else { return };
        let on = ui.popup.overlay.pick(x, y, gtk::PickFlags::DEFAULT);
        if on.is_some_and(|w| w != ui.popup.card && !w.is_ancestor(&ui.popup.card)) {
            ui.popup.hide();
        } else if count == 2 && ui.popup.sides_at(x, y) != (0, 0) {
            let d = Settings::default();
            ui.popup.held.set(None);
            ui.popup.size.set((d.card_width as i32, d.card_height as i32));
            ui.popup.overlay.queue_allocate();
            {
                let mut s = ui.settings.borrow_mut();
                (s.card_width, s.card_height) = (d.card_width, d.card_height);
            }
            ui.settings.borrow().save();
        }
    });
    ui.popup.overlay.add_controller(click);
    resizable(ui);
}

/// Let the edges and the corners of the card be dragged.
fn resizable(ui: &Rc<Ui>) {
    let popup = &ui.popup;
    let motion = gtk::EventControllerMotion::new();
    motion.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = Rc::downgrade(ui);
    motion.connect_motion(move |_, x, y| {
        let Some(ui) = weak.upgrade() else { return };
        let card = ui.popup.card.compute_point(&ui.popup.overlay, &gtk::graphene::Point::new(x as f32, y as f32));
        let Some(at) = card else { return };
        ui.popup.card.set_cursor_from_name(match ui.popup.sides_at(at.x() as f64, at.y() as f64) {
            (0, 0) => None,
            (0, _) => Some("ns-resize"),
            (_, 0) => Some("ew-resize"),
            (a, b) if a == b => Some("nwse-resize"),
            _ => Some("nesw-resize"),
        });
    });
    popup.card.add_controller(motion);

    // On the overlay, which stays put as the card changes
    let drag = gtk::GestureDrag::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
    let start: Rc<Cell<Option<(Rect, (i32, i32))>>> = Rc::default();
    let (weak, begun) = (Rc::downgrade(ui), start.clone());
    drag.connect_drag_begin(move |_, x, y| {
        let Some(ui) = weak.upgrade() else { return };
        let sides = ui.popup.sides_at(x, y);
        begun.set(ui.popup.rect().filter(|_| sides != (0, 0)).map(|r| (r, sides)));
    });
    let (weak, begun) = (Rc::downgrade(ui), start.clone());
    drag.connect_drag_update(move |drag, dx, dy| {
        let (Some(ui), Some((card, sides))) = (weak.upgrade(), begun.get()) else { return };
        let popup = &ui.popup;
        // A click that shakes a little is no drag
        if popup.held.get().is_none() && dx.abs().max(dy.abs()) < 3.0 {
            return;
        }
        drag.set_state(gtk::EventSequenceState::Claimed);
        let window = (popup.overlay.width(), popup.overlay.height());
        let card = stretch(window, card, sides, (dx as i32, dy as i32));
        popup.held.set(Some(card));
        popup.overlay.queue_allocate();
        // Only what was dragged: a brief entry has a low card
        let mut s = ui.settings.borrow_mut();
        if sides.0 != 0 {
            s.card_width = card.w as f64;
        }
        if sides.1 != 0 {
            s.card_height = card.h as f64;
        }
    });
    let weak = Rc::downgrade(ui);
    drag.connect_drag_end(move |_, _, _| {
        if let Some(ui) = weak.upgrade().filter(|ui| start.take().is_some() && ui.popup.held.get().is_some()) {
            ui.settings.borrow().save();
        }
    });
    popup.overlay.add_controller(drag);
}

/// Which words of a label to look up.
#[derive(Clone, Copy)]
pub enum Words {
    /// All, of a text that is Greek or not.
    All(bool),
    /// Those with a colour of their own, among others that are of no
    /// dictionary here.
    Marked,
    /// None.
    No,
}

/// Is the character at this byte of the label in a colour of its own?
fn is_marked(text: &gtk::Label, byte: i32) -> bool {
    let Some(attributes) = text.layout().attributes() else { return false };
    let mut runs = attributes.iterator();
    loop {
        let (start, end) = runs.range();
        if (start..end).contains(&byte) {
            return runs.get(gtk::pango::AttrType::Foreground).is_some();
        }
        if !runs.next_style_change() {
            return false;
        }
    }
}

/// Look up the words selected in this label; or if it is this side of a row
/// of the text, offer to underline them.
pub fn watch(ui: &Rc<Ui>, text: &gtk::Label, words: Words, of_text: Option<(usize, Side)>) {
    // The label's own gestures take the clicks: see the events themselves
    let events = gtk::EventControllerLegacy::new();
    events.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = Rc::downgrade(ui);
    let of = text.downgrade();
    events.connect_event(move |_, event| {
        if event.event_type() == gdk::EventType::ButtonRelease {
            let (weak, of) = (weak.clone(), of.clone());
            glib::idle_add_local_once(move || {
                let (Some(ui), Some(text)) = (weak.upgrade(), of.upgrade()) else { return };
                let spot = of_text.and_then(|(row, side)| {
                    let (from, to) = text.selection_bounds()?;
                    let page = ui.page.borrow().clone()?;
                    notes::words(&page, row, side, from.min(to) as usize..from.max(to) as usize)
                });
                let found = selected(&text).and_then(|(word, byte, at)| {
                    let is_greek = match words {
                        Words::All(is_greek) => is_greek,
                        Words::Marked if is_marked(&text, byte) => word.chars().any(is_greek_letter),
                        Words::Marked | Words::No => return None,
                    };
                    Some((word, is_greek, at))
                });
                match found {
                    Some((word, is_greek, at)) => show(&ui, &text, word, is_greek, at, spot),
                    None => match (spot, bounds(&text)) {
                        (Some(spot), Some((_, _, at))) => super::annotate::offer(&ui, &text, at, spot),
                        _ => ui.popup.hide(),
                    },
                }
            });
        }
        glib::Propagation::Proceed
    });
    text.add_controller(events);
}

/// What is selected in a label, its first byte there, and where it is.
fn bounds(text: &gtk::Label) -> Option<(String, i32, gdk::Rectangle)> {
    let (from, to) = text.selection_bounds()?;
    let chars: Vec<char> = text.text().chars().collect();
    let (from, mut to) = (from.min(to) as usize, from.max(to) as usize);
    // The apostrophe of an elision may be left out of the selection
    if chars.get(to).is_some_and(|c| matches!(c, 'ʼ' | '’' | '᾽' | '᾿')) {
        to += 1;
    }
    let chosen = chars.get(from..to)?.iter().collect::<String>();
    let byte = |n: usize| chars[..n].iter().map(|c| c.len_utf8()).sum::<usize>() as i32;
    let layout = text.layout();
    let (x, y) = text.layout_offsets();
    let (first, last) = (layout.index_to_pos(byte(from)), layout.index_to_pos(byte(to)));
    let scale = gtk::pango::SCALE;
    let width = if last.y() == first.y() { last.x() - first.x() } else { first.width() };
    Some((chosen, byte(from), gdk::Rectangle::new(x + first.x() / scale, y + first.y() / scale, (width / scale).max(1), first.height() / scale)))
}

/// The same, if it is a word.
fn selected(text: &gtk::Label) -> Option<(String, i32, gdk::Rectangle)> {
    let (chosen, byte, at) = bounds(text)?;
    Some((dictionary::word(&chosen)?, byte, at))
}

/// Point to this place in a widget.
fn point(ui: &Rc<Ui>, by: &impl IsA<gtk::Widget>, at: gdk::Rectangle) -> bool {
    let corner = gtk::graphene::Point::new(at.x() as f32, at.y() as f32);
    let Some(corner) = by.compute_point(&ui.popup.overlay, &corner) else { return false };
    ui.popup.at.set(Rect { x: corner.x() as i32, y: corner.y() as i32, w: at.width(), h: at.height() });
    ui.popup.held.set(None);
    true
}

/// Show the card with only what is put in the box this gives.
pub fn small(ui: &Rc<Ui>, by: &impl IsA<gtk::Widget>, at: gdk::Rectangle, spot: Spot) -> gtk::Box {
    let popup = &ui.popup;
    while let Some(child) = popup.content.first_child() {
        popup.content.remove(&child);
    }
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    popup.content.append(&bar);
    popup.content.set_css_classes(&["few"]);
    popup.small.set(true);
    popup.spot.replace(Some(spot));
    popup.card.set_visible(point(ui, by, at));
    popup.overlay.queue_allocate();
    bar
}

fn show(ui: &Rc<Ui>, text: &gtk::Label, word: String, is_greek: bool, at: gdk::Rectangle, spot: Option<Spot>) {
    if !point(ui, text, at) {
        return;
    }
    ui.popup.small.set(false);
    ui.popup.content.set_css_classes(&["dictionary"]);
    ui.popup.spot.replace(spot);
    let size = (ui.settings.borrow().card_width as i32, ui.settings.borrow().card_height as i32);
    ui.popup.size.set(size);
    ui.popup.word.replace((word, is_greek));
    fill(ui);
    ui.popup.card.set_visible(true);
    ui.popup.overlay.queue_allocate();
}

/// Look the word up, and show what there is.
fn fill(ui: &Rc<Ui>) {
    let popup = &ui.popup;
    let (word, is_greek) = popup.word.borrow().clone();
    if popup.db.borrow().is_none() {
        popup.db.replace(Dictionary::open(&lexicon::path()));
    }
    while let Some(child) = popup.content.first_child() {
        popup.content.remove(&child);
    }
    let found = popup.db.borrow().as_ref().map(|d| d.find(&word, is_greek));
    match found {
        None => offer(ui),
        Some(Err(e)) => popup.content.append(&label(&escape(&format!("The dictionary cannot be read: {e}")), &["warn"])),
        Some(Ok(found)) => show_found(ui, &word, is_greek, found),
    }
}

/// The dictionaries are not here yet: offer to fetch them.
fn offer(ui: &Rc<Ui>) {
    let content = &ui.popup.content;
    content.append(&label("The dictionaries are not here yet", &["heading"]));
    content.append(&label(
        "Liddell–Scott–Jones and Lewis &amp; Short, with the inflected forms, to use offline: \
         55 MB to download, about 480 MB on the disk.",
        &["dim-label"],
    ));
    let status = label("", &["sync"]);
    let button = gtk::Button::builder().label("Download").css_classes(["suggested-action"]).halign(gtk::Align::Start).build();
    button.set_sensitive(!ui.popup.installing.get());
    content.append(&button);
    content.append(&status);
    let weak = Rc::downgrade(ui);
    button.connect_clicked(move |button| {
        let Some(ui) = weak.upgrade() else { return };
        button.set_sensitive(false);
        ui.popup.installing.set(true);
        let news = Arc::new(Mutex::new(String::new()));
        let (told, status) = (news.clone(), status.downgrade());
        let watching = Rc::downgrade(&ui);
        glib::timeout_add_local(Duration::from_millis(200), move || {
            let (Some(ui), Some(status)) = (watching.upgrade(), status.upgrade()) else { return glib::ControlFlow::Break };
            status.set_text(&told.lock().unwrap());
            if ui.popup.installing.get() { glib::ControlFlow::Continue } else { glib::ControlFlow::Break }
        });
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || {
                lexicon::install(&lexicon::path(), |s| *news.lock().unwrap() = s.into())
            })
            .await
            .unwrap_or_else(|_| Err("The dictionaries could not be prepared.".into()));
            ui.popup.installing.set(false);
            fill(&ui);
            if let Err(e) = result {
                ui.popup.content.append(&label(&escape(&e), &["warn"]));
            }
        });
    });
}

fn show_found(ui: &Rc<Ui>, word: &str, is_greek: bool, found: Found) {
    let content = &ui.popup.content;
    let text = if is_greek { "greek" } else { "latin" };
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let heading = label(&escape(word), &[text, "strong", "looked-up"]);
    heading.set_hexpand(true);
    top.append(&heading);
    if ui.popup.spot.borrow().is_some() {
        super::annotate::buttons(ui).iter().for_each(|b| top.append(b));
    }
    let ask = gtk::Button::builder()
        .label("Explain here")
        .css_classes(["flat"])
        .valign(gtk::Align::Center)
        .tooltip_text("Ask the AI what it means in this passage")
        .build();
    let (weak, asked) = (Rc::downgrade(ui), word.to_string());
    ask.connect_clicked(move |_| {
        if let Some(ui) = weak.upgrade() {
            let spot = ui.popup.spot();
            ui.popup.hide();
            super::ask::explain(&ui, &asked, spot);
        }
    });
    top.append(&ask);
    content.append(&top);

    let body = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(7).margin_end(10).build();
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(CARD_HEIGHT.1 as i32)
        .vexpand(true)
        .child(&body)
        .build();
    super::steady(&scroll);
    if found.lemmas.is_empty() {
        content.append(&label("No entry found.", &["dim-label"]));
    } else {
        if found.loosely {
            content.append(&label("Found by its letters: the accents differ.", &["sync"]));
        }
        // A word may be a form of several
        if found.lemmas.len() > 1 {
            let choices = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).max_children_per_line(6).column_spacing(4).row_spacing(4).build();
            let mut group: Option<gtk::ToggleButton> = None;
            for lemma in &found.lemmas {
                let name = label(&escape(&lemma.head), &[text]);
                name.set_wrap(false);
                let choice = gtk::ToggleButton::builder().child(&name).css_classes(["flat", "choice"]).build();
                choice.set_group(group.as_ref());
                let (weak, lemma, body, scroll) = (Rc::downgrade(ui), lemma.clone(), body.clone(), scroll.clone());
                choice.connect_toggled(move |c| {
                    if let Some(ui) = weak.upgrade().filter(|_| c.is_active()) {
                        show_entry(&ui, &body, &lemma, is_greek);
                        scroll.vadjustment().set_value(0.0);
                    }
                });
                choices.append(&choice);
                if group.is_none() {
                    choice.set_active(true);
                    group = Some(choice);
                }
            }
            content.append(&choices);
        } else {
            show_entry(ui, &body, &found.lemmas[0], is_greek);
        }
        content.append(&scroll);
    }

    let source = if is_greek { "Liddell–Scott–Jones" } else { "Lewis &amp; Short" };
    let look = found.lemmas.first().map_or(word, |l| &l.head);
    let look = glib::Uri::escape_string(look, None, false);
    content.append(&label(
        &format!("{source}, by Perseus and Logeion, CC BY-SA 4.0 · <a href=\"https://logeion.uchicago.edu/{look}\">See it in Logeion</a>"),
        &["credit"],
    ));
}

fn show_entry(ui: &Rc<Ui>, body: &gtk::Box, lemma: &Lemma, is_greek: bool) {
    while let Some(child) = body.first_child() {
        body.remove(&child);
    }
    let face = ui.settings.borrow().greek.clone();
    let title = label(&pango::title(lemma, &face), &["latin", "strong"]);
    body.append(&title);
    if !lemma.parses.is_empty() {
        body.append(&label(&escape(&lemma.parses.join("\n")), &["parse"]));
    }
    let senses = ui.popup.db.borrow().as_ref().map(|d| d.entry(is_greek, lemma.entry)).unwrap_or_default();
    for sense in senses {
        let line = gtk::Box::builder().spacing(7).margin_start(12 * (sense.level.clamp(1, 6) as i32 - 1)).build();
        if !sense.label.is_empty() {
            let number = label(&format!("<b>{}</b>", greek(&sense.label, &face)), &["latin", "sense"]);
            number.set_valign(gtk::Align::Start);
            line.append(&number);
        }
        let text = label(&pango::spans(&sense.spans, &pango::Look { face: &face, colour: "" }), &["latin"]);
        text.set_selectable(true);
        text.set_hexpand(true);
        line.append(&text);
        body.append(&line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: (i32, i32) = (1000, 800);

    fn word(x: i32, y: i32) -> Rect {
        Rect { x, y, w: 40, h: 20 }
    }

    #[test]
    fn the_card_goes_where_it_fits_whole() {
        assert_eq!(place(WINDOW, word(480, 100), 400, 500), Rect { x: 300, y: 126, w: 400, h: 500 });
        assert_eq!(place(WINDOW, word(480, 700), 400, 500), Rect { x: 300, y: 194, w: 400, h: 500 });
        // Neither above nor below: beside
        assert_eq!(place(WINDOW, word(200, 400), 400, 500), Rect { x: 246, y: 292, w: 400, h: 500 });
        assert_eq!(place(WINDOW, word(800, 400), 400, 500).x, 394);
        // Nor there: lower, never over the word
        assert_eq!(place(WINDOW, word(480, 300), 800, 700), Rect { x: 100, y: 326, w: 800, h: 466 });
    }

    #[test]
    fn edges_and_corners_are_dragged() {
        let card = Rect { x: 100, y: 100, w: 400, h: 300 };
        assert_eq!(sides(card, 300, 250), (0, 0));
        assert_eq!(sides(card, 498, 250), (1, 0));
        assert_eq!(sides(card, 498, 385), (1, 1));
        assert_eq!(sides(card, 102, 101), (-1, -1));
        assert_eq!(sides(card, 600, 250), (0, 0));
        assert_eq!(stretch(WINDOW, card, (1, 1), (50, 60)), Rect { x: 100, y: 100, w: 450, h: 360 });
        assert_eq!(stretch(WINDOW, card, (-1, 0), (-50, 60)), Rect { x: 50, y: 100, w: 450, h: 300 });
        assert_eq!(stretch(WINDOW, card, (1, -1), (9000, 9000)), Rect { x: 100, y: 240, w: 892, h: 160 });
    }
}
