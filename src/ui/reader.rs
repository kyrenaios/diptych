//! The text: the original and its translation, line by line.

use super::sides::{GAP, Sides};
use super::{Ui, grip};
use adw::prelude::*;
use gtk::glib;
use diptych::markup::escape;
use diptych::parse::{Bit, Page};
use diptych::settings::{COLUMN, SHARE};
use std::cell::{Cell, RefCell};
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
}

/// A row of the text on the screen.
struct Line {
    row: gtk::Box,
    number: gtk::Label,
    sides: Sides,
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

/// The markup of a side of a row. Markers after the first stand in the text:
/// the first is in the margin.
fn side(bits: &[Bit]) -> String {
    let mut out = String::new();
    let mut started = false;
    for bit in bits {
        match bit {
            Bit::Text(t) => {
                out.push_str(&escape(if started { t } else { t.trim_start() }));
                started = true;
            }
            Bit::Marker(m) if started => {
                out.push_str(&format!("<span size=\"60%\" rise=\"4pt\" alpha=\"60%\"> {} </span>", escape(m)));
            }
            Bit::Marker(_) => {}
            Bit::Note(n) => {
                let n = escape(n);
                out.push_str(&format!("<span size=\"65%\" rise=\"5pt\"><a href=\"note:{n}\">{n}</a></span>"));
            }
        }
    }
    out
}

/// The number shown in the margin: of lines, every fifth and the first.
fn margin(page: &Page, index: usize) -> String {
    let Some(marker) = page.rows[index].markers().next() else { return String::new() };
    if !page.verse {
        return marker.into();
    }
    let line = marker.rsplit('.').next().unwrap_or(marker);
    let fifth = line.parse::<u32>().is_ok_and(|n| n % 5 == 0);
    if index == 0 { marker.into() } else if fifth { line.into() } else { String::new() }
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
        let number = label(&margin(page, i), &["marker"]);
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
        let side = |bits: &[Bit], classes: &[&str]| {
            let text = label("", classes);
            text.set_markup(&side(bits));
            text.set_selectable(true);
            let weak = weak.clone();
            text.connect_activate_link(move |_, link| {
                if let (Some(ui), Some(n)) = (weak.upgrade(), link.strip_prefix("note:")) {
                    super::ask::light_note(&ui, n.parse().unwrap_or(1));
                }
                glib::Propagation::Stop
            });
            text
        };
        let source = side(&row.source, &[original, "strong"]);
        super::dictionary::watch(ui, &source, super::dictionary::Words::All(page.greek));
        both.append(&source);
        both.append(&side(&row.translation, &["latin"]));
        line.append(&both);
        reader.column.append(&line);
        let line = Line { row: line, number, sides };
        reader.arrange(&line);
        rows.push(line);
    }
    reader.rows.replace(rows);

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
    fn the_strips_follow_the_text() {
        // Centred in a wide pane, and as wide as a narrow one
        assert_eq!(places(1400, 1000, 0.5), (200, 1200, 200 + BEFORE + (1000 - BEFORE - AFTER) / 2));
        assert_eq!(places(800, 1000, 0.5).0, 0);
        assert_eq!(places(800, 1000, 0.5).1, 800);
    }
}
