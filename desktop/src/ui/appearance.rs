//! The palette, the typefaces and their sizes.

use super::Ui;
use adw::prelude::*;
use gtk::pango;
use diptych::settings::{CARD_HEIGHT, CARD_WIDTH, COLUMN, COMPANION, LIBRARY, SHARE, Settings};
use diptych::theme::{self, PALETTES};
use std::rc::Rc;

const HOMER: &str = "μῆνιν ἄειδε θεὰ Πηληϊάδεω Ἀχιλῆος";

/// The GFS families installed: those with polytonic Greek, for texts, and
/// the others, for titles.
fn families(ui: &Rc<Ui>) -> (Vec<String>, Vec<String>) {
    let context = ui.window.pango_context();
    let mut names: Vec<String> = context.list_families().iter().map(|f| f.name().to_string()).filter(|n| n.starts_with("GFS")).collect();
    names.sort();
    names.dedup();
    names.into_iter().partition(|name| {
        let description = pango::FontDescription::from_string(&format!("{name} 12"));
        context.load_font(&description).is_some_and(|f| f.has_char('ἄ') && f.has_char('ᾧ'))
    })
}

fn preview(text: &str, family: &str, size: i32) -> gtk::Label {
    let label = gtk::Label::builder().label(text).xalign(0.0).ellipsize(pango::EllipsizeMode::End).build();
    let attributes = pango::AttrList::new();
    let mut font = pango::FontDescription::new();
    font.set_family(family);
    font.set_size(size * pango::SCALE);
    attributes.insert(pango::AttrFontDesc::new(&font));
    label.set_attributes(Some(&attributes));
    label
}

/// A list of typefaces, each showing `sample`; `set` keeps the chosen one.
fn typefaces(ui: &Rc<Ui>, height: i32, names: Vec<String>, sample: &str, current: &str, set: fn(&mut Settings, String)) -> gtk::Widget {
    let list = gtk::ListBox::builder().css_classes(["navigation-sidebar"]).selection_mode(gtk::SelectionMode::Browse).build();
    for name in &names {
        let lines = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(1).margin_top(5).margin_bottom(5).build();
        lines.append(&preview(sample, name, 17));
        lines.append(&gtk::Label::builder().label(name).xalign(0.0).css_classes(["caption", "dim-label"]).build());
        list.append(&lines);
    }
    let at = names.iter().position(|n| n == current);
    let chosen = at.and_then(|i| list.row_at_index(i as i32));
    list.select_row(chosen.as_ref());
    let weak = Rc::downgrade(ui);
    list.connect_row_selected(move |_, row| {
        if let (Some(ui), Some(row)) = (weak.upgrade(), row) {
            let name = names[row.index() as usize].clone();
            ui.change(|s| set(s, name));
        }
    });
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .min_content_height(height)
        .css_classes(["card"])
        .child(&list)
        .build();
    if let Some(row) = chosen {
        // Bring it into view, once laid out
        let (list, scroll) = (list.clone(), scroll.clone());
        let mut tries = 0;
        gtk::glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
            tries += 1;
            let adjustment = scroll.vadjustment();
            if adjustment.page_size() <= 0.0 || adjustment.upper() <= adjustment.page_size() {
                return if tries < 30 { gtk::glib::ControlFlow::Continue } else { gtk::glib::ControlFlow::Break };
            }
            if let Some(at) = row.compute_point(&list, &gtk::graphene::Point::new(0.0, 0.0)) {
                adjustment.set_value(at.y() as f64 - 100.0);
            }
            gtk::glib::ControlFlow::Break
        });
    }
    scroll.upcast()
}

fn group(title: &str, more: &str, child: &impl IsA<gtk::Widget>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder().title(title).description(more).build();
    group.add(child);
    group
}

fn swatches(ui: &Rc<Ui>) -> gtk::FlowBox {
    let flow = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .column_spacing(8)
        .row_spacing(8)
        .max_children_per_line(3)
        .min_children_per_line(2)
        .homogeneous(true)
        .build();
    let following = (theme::FOLLOWING, "Solarized, follow system", None);
    let system = ("system", "Follow system", None);
    for (id, name, palette) in PALETTES.iter().map(|p| (p.id, p.name, Some(p))).chain([following, system]) {
        let face = gtk::Label::builder().use_markup(true).justify(gtk::Justification::Center).build();
        let sample = "<span face=\"GFS Didot\" size=\"18pt\">Ἀα</span>";
        let button = gtk::Button::builder().child(&face).css_classes(["swatch"]).build();
        match palette {
            Some(p) => {
                face.set_markup(&format!(
                    "<span color=\"{}\">{sample}</span>  <span color=\"{}\">●</span><span color=\"{}\">●</span>\n<span color=\"{}\" size=\"small\">{name}</span>",
                    p.strong, p.accent, p.second, p.text
                ));
                let css = gtk::CssProvider::new();
                css.load_from_string(&format!("button.{id} {{ background: {}; }}", p.page));
                button.add_css_class(id);
                gtk::style_context_add_provider_for_display(&button.display(), &css, gtk::STYLE_PROVIDER_PRIORITY_USER + 1);
            }
            // Both of its palettes, one over the other
            None if id == theme::FOLLOWING => {
                let [dark, light] = [true, false].map(|dark| theme::palette(id, dark).unwrap());
                face.set_markup(&format!(
                    "<span color=\"{}\">{sample}</span>  <span color=\"{}\">●</span><span color=\"{}\">●</span>\n<span color=\"{}\" size=\"small\">{name}</span>",
                    dark.strong, dark.accent, dark.second, light.text
                ));
                let css = gtk::CssProvider::new();
                css.load_from_string(&format!("button.{id} {{ background: linear-gradient(to bottom, {} 62%, {} 62%); }}", dark.page, light.page));
                button.add_css_class(id);
                gtk::style_context_add_provider_for_display(&button.display(), &css, gtk::STYLE_PROVIDER_PRIORITY_USER + 1);
            }
            None => face.set_markup(&format!("{sample}\n<span size=\"small\">{name}</span>")),
        }
        if ui.settings.borrow().palette == id {
            button.add_css_class("chosen");
        }
        let (weak, all) = (Rc::downgrade(ui), flow.downgrade());
        button.connect_clicked(move |button| {
            let (Some(ui), Some(flow)) = (weak.upgrade(), all.upgrade()) else { return };
            let mut child = flow.first_child();
            while let Some(c) = child {
                if let Some(b) = c.first_child() {
                    b.remove_css_class("chosen");
                }
                child = c.next_sibling();
            }
            button.add_css_class("chosen");
            ui.change(|s| s.palette = id.into());
        });
        flow.append(&button);
    }
    flow
}

fn spin(ui: &Rc<Ui>, title: &str, value: f64, (low, high, step): (f64, f64, f64), set: fn(&mut Settings, f64)) -> adw::SpinRow {
    let row = adw::SpinRow::with_range(low, high, step);
    row.set_title(title);
    row.set_digits(if step < 0.5 { 2 } else if step < 1.0 { 1 } else { 0 });
    row.set_value(value);
    let weak = Rc::downgrade(ui);
    row.connect_value_notify(move |row| {
        if let Some(ui) = weak.upgrade() {
            let value = row.value();
            ui.change(|s| set(s, value));
        }
    });
    row
}

/// All the families, to pick one from by typing.
fn family(ui: &Rc<Ui>, title: &str, current: &str, set: fn(&mut Settings, String)) -> adw::ComboRow {
    let mut names: Vec<String> = ui.window.pango_context().list_families().iter().map(|f| f.name().to_string()).collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    let list: Vec<&str> = names.iter().map(String::as_str).collect();
    let row = adw::ComboRow::builder()
        .title(title)
        .model(&gtk::StringList::new(&list))
        .expression(gtk::PropertyExpression::new(gtk::StringObject::static_type(), gtk::Expression::NONE, "string"))
        .enable_search(true)
        .search_match_mode(gtk::StringFilterMatchMode::Substring)
        .build();
    let at = names.iter().position(|n| n == current);
    row.set_selected(at.map_or(gtk::INVALID_LIST_POSITION, |i| i as u32));
    let weak = Rc::downgrade(ui);
    row.connect_selected_notify(move |row| {
        if let (Some(ui), Some(name)) = (weak.upgrade(), names.get(row.selected() as usize)) {
            ui.change(|s| set(s, name.clone()));
        }
    });
    row
}

pub fn show(ui: &Rc<Ui>) {
    let s = ui.settings.borrow().clone();
    let (texts, titles) = families(ui);

    // As large as the window allows; in a wide one the typefaces are beside the rest
    let (width, height) = (ui.window.width(), ui.window.height());
    let wide = width >= 1000;
    let content_width = if wide { (width * 4 / 5).min(1240) } else { (width * 9 / 10).min(640) };
    let content_height = (height * 9 / 10).min(1500);
    // Two lists, their headings, and the bar
    let list = if wide { ((content_height - 260) / 2).max(270) } else { 270 };

    let page = adw::PreferencesPage::new();
    let beside = if wide { adw::PreferencesPage::new() } else { page.clone() };
    page.add(&group("Colours", "", &swatches(ui)));
    let interface = adw::PreferencesGroup::builder().title("Interface").build();
    interface.add(&family(ui, "Typeface", &s.ui, |s, v| s.ui = v));
    interface.add(&spin(ui, "Size", s.ui_size, (6.0, 24.0, 0.5), |s, v| s.ui_size = v));
    let square = adw::SwitchRow::builder().title("Square corners").active(s.square).build();
    let weak = Rc::downgrade(ui);
    square.connect_active_notify(move |row| {
        if let Some(ui) = weak.upgrade() {
            ui.change(|s| s.square = row.is_active());
        }
    });
    interface.add(&square);
    page.add(&interface);
    beside.add(&group(
        "Greek",
        "The GFS typefaces installed here",
        &typefaces(ui, list, texts, HOMER, &s.greek, |s, v| s.greek = v),
    ));
    let text = adw::PreferencesGroup::builder().title("Text").build();
    text.add(&spin(ui, "Greek size", s.greek_size, (6.0, 40.0, 0.5), |s, v| s.greek_size = v));
    text.add(&family(ui, "Latin and translation", &s.latin, |s, v| s.latin = v));
    text.add(&spin(ui, "Latin and translation size", s.latin_size, (6.0, 40.0, 0.5), |s, v| s.latin_size = v));
    text.add(&spin(ui, "Line spacing", s.leading, (1.0, 2.5, 0.05), |s, v| s.leading = v));
    page.add(&text);
    let widths = adw::PreferencesGroup::builder().title("Widths").description("Or drag the edges of the panes and of the text").build();
    widths.add(&spin(ui, "Library", s.library_width, (LIBRARY.0, LIBRARY.1, 10.0), |s, v| s.library_width = v));
    widths.add(&spin(ui, "Ask, notes and source", s.companion_width, (COMPANION.0, COMPANION.1, 10.0), |s, v| s.companion_width = v));
    widths.add(&spin(ui, "Text", s.column, (COLUMN.0, COLUMN.1, 20.0), |s, v| s.column = v));
    widths.add(&spin(ui, "Share of the original, %", s.share * 100.0, (SHARE.0 * 100.0, SHARE.1 * 100.0, 1.0), |s, v| s.share = v / 100.0));
    page.add(&widths);
    let card = adw::PreferencesGroup::builder().title("Dictionary card").description("Or drag its edges and corners").build();
    card.add(&spin(ui, "Width", s.card_width, (CARD_WIDTH.0, CARD_WIDTH.1, 20.0), |s, v| s.card_width = v));
    card.add(&spin(ui, "Height, at most", s.card_height, (CARD_HEIGHT.0, CARD_HEIGHT.1, 20.0), |s, v| s.card_height = v));
    page.add(&card);
    beside.add(&group(
        "Titles",
        "The GFS majuscules: they have no accents, so titles only",
        &typefaces(ui, list, titles, "ΟΜΗΡΟΣ  HOMER", &s.display, |s, v| s.display = v),
    ));

    let dialog = adw::Dialog::builder().title("Settings").content_width(content_width).content_height(content_height).build();
    let shown = dialog.downgrade();
    page.add(&super::texts::settings(ui, move || {
        if let Some(dialog) = shown.upgrade() {
            dialog.close();
        }
    }));
    let ai = adw::PreferencesGroup::builder().title("AI").description("The models are those agy offers, asked at each start").build();
    let orchestrators = adw::SwitchRow::builder()
        .title("Hide orchestrator models")
        .subtitle("They direct other agents: slow for a question on a passage")
        .active(!s.orchestrators)
        .build();
    let weak = Rc::downgrade(ui);
    orchestrators.connect_active_notify(move |row| {
        if let Some(ui) = weak.upgrade() {
            ui.change(|s| s.orchestrators = !row.is_active());
            super::ask::offer_models(&ui);
        }
    });
    ai.add(&orchestrators);
    page.add(&ai);

    let bars = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    let about = gtk::Button::builder().label("About").css_classes(["flat"]).tooltip_text("About Diptych, and credits (F1)").build();
    let weak = Rc::downgrade(ui);
    about.connect_clicked(move |_| {
        if let Some(ui) = weak.upgrade() {
            super::about::show(&ui);
        }
    });
    header.pack_start(&about);
    bars.add_top_bar(&header);
    if wide {
        let both = gtk::Box::builder().homogeneous(true).build();
        both.append(&page);
        both.append(&beside);
        bars.set_content(Some(&both));
    } else {
        bars.set_content(Some(&page));
    }
    dialog.set_child(Some(&bars));
    dialog.present(Some(&ui.window));
}
