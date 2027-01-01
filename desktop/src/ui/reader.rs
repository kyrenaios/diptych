//! The text: the original and its translation, line by line.

use super::sides::{GAP, Sides};
use super::{Ui, grip};
use adw::prelude::*;
use gtk::glib;
use diptych::pango::escape;
use diptych_core::notes::{self, Piece, Place, Side, Spot};
use diptych_core::page::{Bit, Page};
use diptych::settings::{COLUMN, SHARE};
use diptych::theme;
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

pub struct Reader {
    pub view: adw::ToolbarView,
    pub passages: gtk::DropDown,
    stack: gtk::Stack,
    status: adw::StatusPage,
    scroll: gtk::ScrolledWindow,
    clamp: adw::Clamp,
    column: gtk::Box,
    over: gtk::Overlay,
    /// At the left and right of the text, and between its two sides.
    grips: [gtk::Box; 3],
    share: Rc<Cell<f64>>,
    rows: RefCell<Vec<Line>>,
    /// The original above its translation, in a narrow window.
    stacked: Rc<Cell<bool>>,
    /// The work and passages in the drop-down.
    listed: RefCell<(String, Vec<String>)>,
    filling: Cell<bool>,
    /// The line whose number was clicked last without Shift.
    from: Cell<Option<usize>>,
}

/// A row of the text on the screen.
struct Line {
    row: gtk::Box,
    number: gtk::Label,
    sides: Sides,
    /// The original and the translation, and the underlines in each.
    labels: [gtk::Label; 2],
    marks: RefCell<[Vec<Mark>; 2]>,
}

/// What stands before the text in a row (margins and number), and after it.
const BEFORE: i32 = 18 + 10 + 44 + 14;
const AFTER: i32 = 18 + 10;

/// Where the strips to drag go: across a window of this width, where is the
/// text, and where do its two sides meet.
fn places(width: i32, column: i32, share: f64) -> (i32, i32, i32) {
    let column = column.min(width);
    let left = (width - column) / 2;
    let middle = left + BEFORE + ((column - BEFORE - AFTER - GAP) as f64 * share).round() as i32 + GAP / 2;
    (left, left + column, middle)
}

fn button(icon: &str, tip: &str, action: &str) -> gtk::Button {
    gtk::Button::builder().icon_name(icon).tooltip_text(tip).action_name(action).build()
}

impl Reader {
    pub fn new() -> Reader {
        let column = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .margin_top(28)
            .margin_bottom(56)
            .margin_start(18)
            .margin_end(18)
            .build();
        let clamp = adw::Clamp::builder().unit(adw::LengthUnit::Px).child(&column).build();
        let scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).focusable(true).build();
        let over = gtk::Overlay::builder().child(&clamp).build();
        let grips = ["Drag to resize the text; double-click to reset", "Drag to resize the text; double-click to reset", "Drag to share the width; double-click to reset"].map(grip::grip);
        grips.iter().for_each(|g| over.add_overlay(g));
        scroll.set_child(Some(&over));
        super::steady(&scroll);
        let (share, stacked) = (Rc::new(Cell::new(0.5)), Rc::new(Cell::new(false)));
        over.connect_get_child_position({
            let (grips, share, stacked, clamp) = (grips.clone(), share.clone(), stacked.clone(), clamp.clone());
            move |over, child| {
                let (left, right, middle) = places(over.width(), clamp.maximum_size(), share.get());
                let at = grips.iter().position(|g| g == child)?;
                let x = match at {
                    0 => left + 2,
                    1 => right - grip::WIDTH - 2,
                    _ if stacked.get() => return Some(gtk::gdk::Rectangle::new(-100, 0, grip::WIDTH, 1)),
                    _ => middle - grip::WIDTH / 2,
                };
                Some(gtk::gdk::Rectangle::new(x, 0, grip::WIDTH, over.height()))
            }
        });
        let spinner = adw::Spinner::builder().width_request(36).height_request(36).build();
        let waiting = adw::StatusPage::builder()
            .title("Fetching this passage")
            .description("It goes to the front of the download.")
            .child(&spinner)
            .build();
        let status = adw::StatusPage::new();
        let stack = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).build();
        stack.add_named(&scroll, Some("text"));
        stack.add_named(&waiting, Some("wait"));
        stack.add_named(&status, Some("say"));

        let passages = gtk::DropDown::builder()
            .enable_search(true)
            .search_match_mode(gtk::StringFilterMatchMode::Prefix)
            .expression(gtk::PropertyExpression::new(
                gtk::StringObject::static_type(),
                gtk::Expression::NONE,
                "string",
            ))
            .tooltip_text("Passage")
            .css_classes(["flat"])
            .build();
        let middle = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        middle.append(&button("go-previous-symbolic", "Previous passage (Alt+Left)", "win.previous"));
        middle.append(&passages);
        middle.append(&button("go-next-symbolic", "Next passage (Alt+Right)", "win.next"));
        let header = adw::HeaderBar::builder().title_widget(&middle).show_end_title_buttons(super::buttons()).build();
        header.pack_start(&button("sidebar-show-symbolic", "Library (F9)", "win.library"));
        header.pack_end(&button("sidebar-show-right-symbolic", "Ask, notes and source (F10)", "win.companion"));
        header.pack_end(&button("emblem-system-symbolic", "Settings (Ctrl+,)", "win.appearance"));
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.set_content(Some(&stack));
        Reader {
            view,
            passages,
            stack,
            status,
            scroll,
            clamp,
            column,
            over,
            grips,
            share,
            rows: RefCell::default(),
            stacked,
            listed: RefCell::default(),
            filling: Cell::new(false),
            from: Cell::new(None),
        }
    }

    pub fn stack_sides(&self, stacked: bool) {
        self.stacked.set(stacked);
        self.rows.borrow().iter().for_each(|l| self.arrange(l));
        self.over.queue_allocate();
    }

    /// Set the width of the text, and the share of it for the original.
    pub fn resize(&self, column: f64, share: f64) {
        self.clamp.set_maximum_size(column as i32);
        self.clamp.set_tightening_threshold(column as i32);
        self.share.set(share);
        self.rows.borrow().iter().for_each(|l| self.arrange(l));
        self.over.queue_allocate();
    }

    /// Put the original and the translation side by side, or one above the
    /// other.
    fn arrange(&self, line: &Line) {
        let stacked = self.stacked.get();
        line.sides.set(self.share.get(), stacked);
        if stacked { line.row.add_css_class("stacked") } else { line.row.remove_css_class("stacked") }
        line.number.set_valign(if stacked { gtk::Align::Start } else { gtk::Align::Baseline });
        line.number.set_margin_top(if stacked { 7 } else { 0 });
    }

    /// Give the text the focus, for the keyboard to scroll it.
    pub fn focus(&self) {
        self.scroll.grab_focus();
    }

    pub fn wait(&self) {
        self.stack.set_visible_child_name("wait");
    }

    pub fn say(&self, title: &str, more: &str) {
        self.status.set_title(title);
        self.status.set_description(Some(&escape(more)));
        self.stack.set_visible_child_name("say");
    }

    /// Light up the lines chosen by their numbers.
    pub fn choose(&self, spot: Option<&Spot>) {
        for (i, line) in self.rows.borrow().iter().enumerate() {
            if spot.is_some_and(|s| s.has_row(i)) { line.row.add_css_class("chosen") } else { line.row.remove_css_class("chosen") }
        }
    }

    /// Scroll to a row and light it up for a while.
    pub fn light(&self, index: usize) {
        let rows = self.rows.borrow();
        let Some(row) = rows.get(index).map(|l| &l.row) else { return };
        if let Some(at) = row.compute_point(&self.column, &gtk::graphene::Point::new(0.0, 0.0)) {
            let adjustment = self.scroll.vadjustment();
            let target = (at.y() as f64 - adjustment.page_size() / 3.0)
                .clamp(0.0, (adjustment.upper() - adjustment.page_size()).max(0.0));
            let motion = adw::TimedAnimation::builder()
                .widget(&self.scroll)
                .value_from(adjustment.value())
                .value_to(target)
                .duration(350)
                .target(&adw::PropertyAnimationTarget::new(&adjustment, "value"))
                .build();
            motion.play();
        }
        rows.iter().for_each(|l| l.row.remove_css_class("lit"));
        row.add_css_class("lit");
        let row = row.clone();
        glib::timeout_add_local_once(Duration::from_secs(4), move || row.remove_css_class("lit"));
    }
}

pub fn connect(ui: &Rc<Ui>) {
    // The dictionary points to a word that scrolling moves away
    let weak = Rc::downgrade(ui);
    ui.reader.scroll.vadjustment().connect_value_changed(move |_| {
        if let Some(ui) = weak.upgrade() {
            ui.popup.hide();
        }
    });
    // Where the pointer is across the text, from the middle of its pane
    fn off(ui: &Ui, x: f64) -> Option<f64> {
        let over = &ui.reader.over;
        let at = ui.window.compute_point(over, &gtk::graphene::Point::new(x as f32, 0.0))?;
        Some(at.x() as f64 - over.width() as f64 / 2.0)
    }
    let edge = |ui: &Ui, s: &mut diptych::settings::Settings, x: f64| {
        if let Some(off) = off(ui, x) {
            // No wider than the pane, or dragging back would do nothing at first
            let most = COLUMN.1.min(ui.reader.over.width() as f64).max(COLUMN.0);
            s.column = (2.0 * off.abs() + 14.0).clamp(COLUMN.0, most).round();
        }
    };
    let [left, right, middle] = &ui.reader.grips;
    for side in [left, right] {
        grip::connect(ui, side, edge, |s, d| s.column = d.column);
    }
    grip::connect(
        ui,
        middle,
        |ui, s, x| {
            let width = ui.reader.over.width();
            let column = ui.reader.clamp.maximum_size().min(width);
            if let Some(off) = off(ui, x) {
                let from = (BEFORE + GAP / 2 - column / 2) as f64;
                s.share = ((off - from) / (column - BEFORE - AFTER - GAP).max(1) as f64).clamp(SHARE.0, SHARE.1);
            }
        },
        |s, d| s.share = d.share,
    );
    let weak = Rc::downgrade(ui);
    ui.reader.passages.connect_selected_notify(move |d| {
        let Some(ui) = weak.upgrade() else { return };
        if ui.reader.filling.get() {
            return;
        }
        let urn = {
            let listed = ui.reader.listed.borrow();
            listed.1.get(d.selected() as usize).map(|p| format!("{}:{p}", listed.0))
        };
        if let Some(urn) = urn {
            ui.go(&urn);
        }
    });
}

/// List the passages of `work`, with this one selected.
pub fn show_passages(ui: &Rc<Ui>, work: &str, passage: &str) {
    let reader = &ui.reader;
    reader.filling.set(true);
    if reader.listed.borrow().0 != work {
        let list: Vec<String> = ui
            .store
            .db
            .prepare_cached("SELECT passage FROM pages WHERE work = ?1 AND kind = 'read' ORDER BY id")
            .and_then(|mut q| q.query_map([work], |r| r.get(0))?.collect())
            .unwrap_or_default();
        let names: Vec<&str> = list.iter().map(String::as_str).collect();
        reader.passages.set_model(Some(&gtk::StringList::new(&names)));
        reader.listed.replace((work.into(), list));
    }
    let at = reader.listed.borrow().1.iter().position(|p| p == passage);
    if let Some(at) = at {
        reader.passages.set_selected(at as u32);
    }
    reader.filling.set(false);
}

fn label(text: &str, classes: &[&str]) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .css_classes(classes.to_vec())
        .build()
}

/// An underline in a side of a row.
#[derive(Clone, PartialEq)]
struct Mark {
    words: Range<usize>,
    id: i64,
    /// There is a note with it.
    noted: bool,
}

/// The markup of a side of a row, with the underlines in this colour. Markers
/// after the first stand in the text: the first is in the margin.
fn side(bits: &[Bit], marks: &[Mark], colour: &str) -> String {
    let mut out = String::new();
    let mut at = 0;
    for piece in notes::pieces(bits) {
        match piece {
            Piece::Text(t) => {
                let chars: Vec<char> = t.chars().collect();
                let end = at + chars.len();
                // Cut where an underline starts or ends
                let mut cuts: Vec<usize> = marks.iter().flat_map(|m| [m.words.start, m.words.end]).filter(|c| (at..end).contains(c)).collect();
                cuts.extend([at, end]);
                cuts.sort_unstable();
                cuts.dedup();
                for cut in cuts.windows(2) {
                    let text = escape(&chars[cut[0] - at..cut[1] - at].iter().collect::<String>());
                    let mut over = marks.iter().filter(|m| m.words.contains(&cut[0])).peekable();
                    if over.peek().is_none() {
                        out.push_str(&text);
                        continue;
                    }
                    let tint = if over.any(|m| m.noted) { format!(" background=\"{colour}\" background_alpha=\"18%\"") } else { String::new() };
                    out.push_str(&format!("<span underline=\"single\" underline_color=\"{colour}\"{tint}>{text}</span>"));
                }
                at = end;
            }
            Piece::Marker(m) => out.push_str(&format!("<span size=\"60%\" rise=\"4pt\" alpha=\"60%\"> {} </span>", escape(m))),
            Piece::Note(n) => {
                let n = escape(n);
                out.push_str(&format!("<span size=\"65%\" rise=\"5pt\"><a href=\"note:{n}\">{n}</a></span>"));
            }
        }
    }
    out
}

/// Show the reader's underlines in the text.
pub fn mark(ui: &Rc<Ui>, page: &Page) {
    let palette = ui.settings.borrow().palette.clone();
    let colour = theme::mark(&palette, adw::StyleManager::default().is_dark());
    let here = ui.desk.here.borrow();
    for (i, (line, row)) in ui.reader.rows.borrow().iter().zip(&page.rows).enumerate() {
        let mut whole = false;
        let mut marks = [Vec::new(), Vec::new()];
        for (note, place) in here.iter() {
            let Place::At(spot) = place else { continue };
            if spot.lines > 0 {
                whole |= spot.has_row(i);
            } else if spot.row == i {
                let mark = Mark { words: spot.words.clone(), id: note.id, noted: !note.body.is_empty() };
                marks[(spot.side == Side::Translation) as usize].push(mark);
            }
        }
        if whole { line.row.add_css_class("noted") } else { line.row.remove_css_class("noted") }
        let bits = [&row.source, &row.translation];
        for ((label, bits), marks) in line.labels.iter().zip(bits).zip(&marks) {
            let markup = side(bits, marks, colour);
            if label.label() != markup {
                label.set_markup(&markup);
            }
        }
        line.marks.replace(marks);
    }
}

/// A click on an underline shows its note, unless it starts a selection.
fn follow(ui: &Rc<Ui>, text: &gtk::Label, row: usize, of: Side) {
    let click = gtk::GestureClick::builder().button(1).propagation_phase(gtk::PropagationPhase::Capture).build();
    let weak = Rc::downgrade(ui);
    let clicks = Rc::new(Cell::new(0u32));
    let label = text.downgrade();
    click.connect_pressed(move |_, count, x, y| {
        clicks.set(clicks.get().wrapping_add(1));
        let (Some(ui), Some(text)) = (weak.upgrade(), label.upgrade()) else { return };
        let (left, top) = text.layout_offsets();
        let scale = gtk::pango::SCALE;
        let (inside, byte, _) = text.layout().xy_to_index((x as i32 - left) * scale, (y as i32 - top) * scale);
        let Some(page) = ui.page.borrow().clone().filter(|_| inside && count == 1) else { return };
        let shown = text.text().get(..byte as usize).map_or(0, |t| t.chars().count());
        let Some(bits) = page.rows.get(row).map(|r| if of == Side::Source { &r.source } else { &r.translation }) else { return };
        let at = notes::in_text(bits, shown);
        let id = ui.reader.rows.borrow().get(row).and_then(|l| {
            l.marks.borrow()[(of == Side::Translation) as usize].iter().filter(|m| m.words.contains(&at)).min_by_key(|m| m.words.len()).map(|m| m.id)
        });
        let Some(id) = id else { return };
        let (weak, label, clicks, now) = (weak.clone(), label.clone(), clicks.clone(), clicks.get());
        // The pane that opens moves the text: not before a second click
        glib::timeout_add_local_once(Duration::from_millis(350), move || {
            if let (Some(ui), Some(text)) = (weak.upgrade(), label.upgrade())
                && clicks.get() == now
                && text.selection_bounds().is_none_or(|(a, b)| a == b)
            {
                super::annotate::open(&ui, id);
            }
        });
    });
    text.add_controller(click);
}

/// A click on a number chooses its line; with Shift, all from the last one.
fn choose_by(ui: &Rc<Ui>, number: &gtk::Label, row: usize) {
    let click = gtk::GestureClick::new();
    let weak = Rc::downgrade(ui);
    let label = number.downgrade();
    click.connect_released(move |click, _, _, _| {
        let (Some(ui), Some(number)) = (weak.upgrade(), label.upgrade()) else { return };
        let shift = click.current_event_state().contains(gtk::gdk::ModifierType::SHIFT_MASK);
        let from = ui.reader.from.get().filter(|_| shift).unwrap_or(row);
        ui.reader.from.set(Some(from));
        let spot = Spot::lines(from, row);
        let at = gtk::gdk::Rectangle::new(0, 0, number.width(), number.height());
        super::annotate::offer(&ui, &number, at, spot.clone());
        ui.reader.choose(Some(&spot));
    });
    number.add_controller(click);
}

/// The number shown in the margin, and whether it always shows: of lines,
/// every fifth and the first. The others show under the pointer.
fn margin(page: &Page, index: usize) -> (String, bool) {
    let Some(marker) = page.rows[index].markers().next() else { return ("·".into(), false) };
    if !page.verse {
        return (marker.into(), true);
    }
    let line = marker.rsplit('.').next().unwrap_or(marker);
    let fifth = line.parse::<u32>().is_ok_and(|n| n % 5 == 0);
    if index == 0 { (marker.into(), true) } else { (line.into(), fifth) }
}

pub fn show(ui: &Rc<Ui>, page: &Rc<Page>) {
    let reader = &ui.reader;
    while let Some(child) = reader.column.first_child() {
        reader.column.remove(&child);
    }
    let add = |w: &gtk::Label, top: i32| {
        w.set_xalign(0.5);
        w.set_justify(gtk::Justification::Center);
        w.set_margin_top(top);
        reader.column.append(w);
    };
    add(&label(&page.author, &["byline"]), 0);
    add(&label(&page.title.to_uppercase(), &["work-title", "strong"]), 2);
    let passage = page.urn.rsplit(':').next().unwrap_or_default().replace('-', " – ");
    add(&label(&passage, &["marker"]), 4);
    if !page.summary.is_empty() {
        let summary = label(&page.summary, &["summary"]);
        summary.set_max_width_chars(64);
        summary.set_halign(gtk::Align::Center);
        add(&summary, 14);
    }
    reader.column.append(
        &gtk::Box::builder().css_classes(["rule"]).margin_top(20).margin_bottom(16).halign(gtk::Align::Center).width_request(120).build(),
    );

    let original = if page.greek { "greek" } else { "latin" };
    let weak = Rc::downgrade(ui);
    let mut rows = Vec::new();
    for (i, row) in page.rows.iter().enumerate() {
        let line = gtk::Box::builder().spacing(14).css_classes(["row"]).build();
        if !page.verse {
            line.add_css_class("prose");
        }
        let (name, always) = margin(page, i);
        let number = label(&name, if always { &["marker"] } else { &["marker", "quiet"] });
        number.set_tooltip_text(Some("Choose the line; with Shift, several"));
        number.set_cursor_from_name(Some("pointer"));
        choose_by(ui, &number, i);
        number.set_width_request(44);
        number.set_xalign(1.0);
        number.set_valign(gtk::Align::Baseline);
        number.set_wrap(false);
        number.set_ellipsize(gtk::pango::EllipsizeMode::Start);
        number.set_max_width_chars(8);
        line.append(&number);
        let sides = Sides::new();
        let both = gtk::Box::builder().hexpand(true).valign(gtk::Align::Baseline).build();
        both.set_layout_manager(Some(sides.clone()));
        let side = |bits: &[Bit], classes: &[&str], of: Side| {
            let text = label("", classes);
            text.set_markup(&side(bits, &[], ""));
            text.set_selectable(true);
            let weak = weak.clone();
            text.connect_activate_link(move |_, link| {
                if let (Some(ui), Some(n)) = (weak.upgrade(), link.strip_prefix("note:")) {
                    super::ask::light_note(&ui, n.parse().unwrap_or(1));
                }
                glib::Propagation::Stop
            });
            follow(ui, &text, i, of);
            text
        };
        let source = side(&row.source, &[original, "strong"], Side::Source);
        super::dictionary::watch(ui, &source, super::dictionary::Words::All(page.greek), Some((i, Side::Source)));
        let translation = side(&row.translation, &["latin"], Side::Translation);
        super::dictionary::watch(ui, &translation, super::dictionary::Words::No, Some((i, Side::Translation)));
        both.append(&source);
        both.append(&translation);
        line.append(&both);
        reader.column.append(&line);
        let line = Line { row: line, number, sides, labels: [source, translation], marks: RefCell::default() };
        reader.arrange(&line);
        rows.push(line);
    }
    reader.rows.replace(rows);
    reader.from.set(None);

    let url = format!("https://reader.humanitext.ai/en/read/{}", page.urn.replace('#', "%23"));
    let credit = label("", &["credit"]);
    credit.set_markup(&format!(
        "Translation and notes: <a href=\"{url}\">Humanitext Reader</a>, by AI, CC BY 4.0",
        url = escape(&url)
    ));
    add(&credit, 34);
    reader.scroll.vadjustment().set_value(0.0);
    reader.stack.set_visible_child_name("text");
    // For the keyboard to scroll, and no cursor in the text
    reader.scroll.grab_focus();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn underlines_go_around_the_numbers_in_the_text() {
        let bits = [Bit::Text("arma virum".into()), Bit::Note("1".into()), Bit::Text("que & cano".into())];
        let mark = |words, noted| Mark { words, id: 1, noted };
        let out = side(&bits, &[mark(5..13, false), mark(16..20, true)], "#111111");
        gtk::pango::parse_markup(&out.replace("<a href=\"note:1\">", "").replace("</a>", ""), '\0').unwrap();
        assert!(out.starts_with("arma <span underline") && out.contains(">virum</span>") && out.contains(">que</span> &amp; <span"));
        assert_eq!(out.matches("background=").count(), 1);
    }

    #[test]
    fn the_strips_follow_the_text() {
        // Centred in a wide pane, and as wide as a narrow one
        assert_eq!(places(1400, 1000, 0.5), (200, 1200, 200 + BEFORE + (1000 - BEFORE - AFTER) / 2));
        assert_eq!(places(800, 1000, 0.5).0, 0);
        assert_eq!(places(800, 1000, 0.5).1, 800);
    }
}
