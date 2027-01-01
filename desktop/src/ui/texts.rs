//! Getting the texts: downloading their file, or opening one that the reader
//! has; and what becomes of the pages fetched by earlier versions.

use super::Ui;
use adw::prelude::*;
use diptych::library::{self, Library};
use diptych_core::fetch::{self, Goods, Release, Trouble};
use diptych_core::store;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

pub const SIZE: &str = "about 155 MB";

/// The foot of the library: what there is, and how a download is going.
pub struct Foot {
    pub view: gtk::Box,
    status: gtk::Label,
    progress: gtk::ProgressBar,
    button: gtk::Button,
    /// Set while the texts are fetched or copied; its flag stops it.
    busy: RefCell<Option<Arc<AtomicBool>>>,
    /// What the button does.
    offers: Cell<Offer>,
}

#[derive(Clone, Copy, PartialEq)]
enum Offer {
    Nothing,
    Fetch,
    Pause,
    Settings,
}

impl Foot {
    pub fn new() -> Foot {
        let status = gtk::Label::builder().css_classes(["sync"]).xalign(0.0).hexpand(true).wrap(true).build();
        let button = gtk::Button::builder().css_classes(["flat"]).valign(gtk::Align::Center).build();
        let progress = gtk::ProgressBar::builder().css_classes(["thin"]).build();
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        line.append(&status);
        line.append(&button);
        let view = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).margin_start(14).margin_end(14).margin_top(8).margin_bottom(10).build();
        view.append(&line);
        view.append(&progress);
        Foot { view, status, progress, button, busy: RefCell::default(), offers: Cell::new(Offer::Nothing) }
    }

    fn say(&self, text: &str, done: Option<f64>, offer: Offer) {
        self.status.set_text(text);
        self.progress.set_visible(done.is_some());
        self.progress.set_fraction(done.unwrap_or_default());
        self.offers.set(offer);
        let (icon, tip) = match offer {
            Offer::Nothing => ("", ""),
            Offer::Fetch => ("folder-download-symbolic", "Download the texts"),
            Offer::Pause => ("media-playback-pause-symbolic", "Pause"),
            Offer::Settings => ("software-update-available-symbolic", "The texts now come in one file. See Settings"),
        };
        self.button.set_visible(offer != Offer::Nothing);
        self.button.set_icon_name(icon);
        self.button.set_tooltip_text(Some(tip));
        self.button.update_property(&[gtk::accessible::Property::Label(tip)]);
    }
}

pub fn connect(ui: &Rc<Ui>) {
    super::annotate::on_click(&ui.shelves.foot.button, ui, |ui| match ui.shelves.foot.offers.get() {
        Offer::Nothing => {}
        Offer::Fetch => get(ui),
        Offer::Pause => stop(ui),
        Offer::Settings => super::appearance::show(ui),
    });
    rest(ui);
    retire_service();
}

/// Show what there is, when nothing is going on.
pub fn rest(ui: &Rc<Ui>) {
    let library = ui.texts.borrow();
    let offer = match *library {
        Library::Texts(_) => Offer::Nothing,
        Library::Pages(_) => Offer::Settings,
        Library::Empty => Offer::Fetch,
    };
    let begun = fetch::part(&library::path()).exists();
    let (text, offer) = if begun { ("The download is not finished".into(), Offer::Fetch) } else { (library.summary(), offer) };
    ui.shelves.foot.say(&text, None, offer);
}

fn stop(ui: &Ui) {
    if let Some(flag) = ui.shelves.foot.busy.borrow().as_ref() {
        flag.store(true, Ordering::Relaxed);
    }
}

pub fn is_busy(ui: &Ui) -> bool {
    ui.shelves.foot.busy.borrow().is_some()
}

fn megabytes(bytes: u64) -> u64 {
    (bytes + 500_000) / 1_000_000
}

/// Where the download tells how it is going, from its own thread.
#[derive(Default)]
struct News {
    there: AtomicU64,
    whole: AtomicU64,
}

/// Run `work` in the background, the foot showing how it goes.
fn run(
    ui: &Rc<Ui>,
    doing: &'static str,
    work: impl FnOnce(&News, &AtomicBool) -> Result<bool, Trouble> + Send + 'static,
    // Told whether there is something new
    then: impl FnOnce(&Rc<Ui>, Result<bool, Trouble>) + 'static,
) {
    if is_busy(ui) {
        return;
    }
    let (flag, news) = (Arc::new(AtomicBool::new(false)), Arc::new(News::default()));
    ui.shelves.foot.busy.replace(Some(flag.clone()));
    ui.shelves.foot.say(doing, Some(0.0), Offer::Pause);
    // It is told there how it goes
    ui.library.set_show_sidebar(true);
    let (weak, told) = (Rc::downgrade(ui), news.clone());
    glib::timeout_add_local(Duration::from_millis(250), move || {
        let Some(ui) = weak.upgrade().filter(|ui| is_busy(ui)) else { return glib::ControlFlow::Break };
        let (there, whole) = (told.there.load(Ordering::Relaxed), told.whole.load(Ordering::Relaxed));
        if whole > 0 {
            let text = if there < whole { format!("{doing} {} of {} MB", megabytes(there), megabytes(whole)) } else { "Checking…".into() };
            ui.shelves.foot.say(&text, Some(there as f64 / whole as f64), Offer::Pause);
        }
        glib::ControlFlow::Continue
    });
    let weak = Rc::downgrade(ui);
    glib::spawn_future_local(async move {
        let done = gio::spawn_blocking(move || work(&news, &flag)).await.unwrap_or_else(|_| Err(Trouble::Failed("The download failed.".into())));
        let Some(ui) = weak.upgrade() else { return };
        ui.shelves.foot.busy.take();
        rest(&ui);
        if done == Ok(true) {
            reload(&ui);
        }
        then(&ui, done);
    });
}

/// Where the latest file is announced: elsewhere for a test.
fn latest() -> String {
    std::env::var("DIPTYCH_TEXTS").unwrap_or_else(|_| Goods::Texts.latest().into())
}

/// Download the latest texts, or go on with it.
pub fn get(ui: &Rc<Ui>) {
    let made = ui.texts.borrow().made();
    run(
        ui,
        "Downloading…",
        move |news, stop| {
            let release: Release = fetch::latest(Goods::Texts, &latest())?;
            if made.is_some_and(|made| made >= release.made) {
                return Ok(false);
            }
            news.whole.store(release.size, Ordering::Relaxed);
            fetch::download(Goods::Texts, &release, &library::path(), &|there| news.there.store(there, Ordering::Relaxed), stop)?;
            Ok(true)
        },
        |ui, done| match done {
            Ok(true) => offer_removal(ui),
            Ok(false) => ui.tell("You have the latest texts", ""),
            Err(Trouble::Stopped) => {}
            Err(Trouble::Offline(why)) => {
                ui.tell("The texts could not be downloaded", &format!("{why}\n\nCheck the connection, and go on with the button below the library. What is already here is kept."));
            }
            Err(Trouble::Failed(why)) => ui.tell("The texts could not be downloaded", &format!("{why}\n\nYou can also download the file from {} and open it.", fetch::RELEASES)),
        },
    );
}

/// Choose a file of the texts on the computer, and copy it in.
pub fn open_file(ui: &Rc<Ui>) {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Texts of Diptych"));
    filter.add_pattern("*.sqlite");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    let dialog = gtk::FileDialog::builder().title("Open a file of the texts").filters(&filters).build();
    let weak = Rc::downgrade(ui);
    dialog.open(Some(&ui.window), gio::Cancellable::NONE, move |chosen| {
        let (Some(ui), Some(file)) = (weak.upgrade(), chosen.ok().and_then(|f| f.path())) else { return };
        import(&ui, file);
    });
}

fn import(ui: &Rc<Ui>, file: PathBuf) {
    run(
        ui,
        "Copying…",
        move |news, stop| {
            news.whole.store(std::fs::metadata(&file).map_or(0, |m| m.len()), Ordering::Relaxed);
            fetch::import(Goods::Texts, &file, &library::path(), &|there| news.there.store(there, Ordering::Relaxed), stop)?;
            fetch::discard(&library::path());
            Ok(true)
        },
        |ui, done| match done {
            Ok(_) => offer_removal(ui),
            Err(Trouble::Stopped) => {}
            Err(e) => ui.tell("The file could not be opened", &e.to_string()),
        },
    );
}

/// Read the library again, and open the page that was open.
fn reload(ui: &Rc<Ui>) {
    let (library, trouble) = Library::open();
    ui.texts.replace(library);
    if let Some(trouble) = trouble {
        ui.tell("The texts cannot be read", &trouble);
    }
    super::library::fill(ui);
    rest(ui);
    let last = ui.settings.borrow().last.clone();
    ui.go(&last);
}

/// The size of the library of earlier versions, if it is not in use.
pub fn old(ui: &Ui) -> Option<u64> {
    let in_use = !matches!(*ui.texts.borrow(), Library::Texts(_));
    (!in_use).then(|| std::fs::metadata(store::default_path()).ok().map(|m| m.len()))?
}

/// Once the new file is here, the old pages only take up room.
pub fn offer_removal(ui: &Rc<Ui>) {
    let Some(size) = old(ui) else { return };
    let dialog = adw::AlertDialog::new(
        Some("Delete the old library?"),
        Some(&format!(
            "The texts now come from the new file. The pages downloaded by earlier versions take up {:.1} GB, and are no longer needed. \
             Your notes and saved questions are not in them, and stay.",
            size as f64 / 1e9
        )),
    );
    dialog.add_responses(&[("keep", "Keep"), ("delete", "Delete")]);
    dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("keep"));
    dialog.set_close_response("keep");
    let weak = Rc::downgrade(ui);
    dialog.connect_response(Some("delete"), move |_, _| {
        let Some(ui) = weak.upgrade() else { return };
        let path = store::default_path();
        if let Err(e) = std::fs::remove_file(&path) {
            return ui.trouble("The old library could not be deleted", e);
        }
        for beside in ["pages.sqlite-wal", "pages.sqlite-shm"] {
            let _ = std::fs::remove_file(path.with_file_name(beside));
        }
    });
    dialog.present(Some(&ui.window));
}

/// What to show in place of a text when there is none.
pub fn welcome(ui: &Rc<Ui>) -> gtk::Box {
    let buttons = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(10).halign(gtk::Align::Center).build();
    let get_them = gtk::Button::builder().label("Download the texts").css_classes(["pill", "suggested-action"]).build();
    super::annotate::on_click(&get_them, ui, get);
    let have = gtk::Button::builder().label("Open a file…").css_classes(["pill"]).build();
    super::annotate::on_click(&have, ui, open_file);
    buttons.append(&get_them);
    buttons.append(&have);
    buttons
}

/// The texts in the settings.
pub fn settings(ui: &Rc<Ui>, close: impl Fn() + Clone + 'static) -> adw::PreferencesGroup {
    let made = ui.texts.borrow().made();
    let about = match (&*ui.texts.borrow(), &made) {
        (Library::Texts(_), Some(made)) => format!("Of {made}"),
        (Library::Pages(_), _) => format!("The texts now come in one file, {SIZE}, in place of pages fetched one by one. Changing to it is optional: your library goes on working, and your notes stay."),
        _ => format!("{SIZE} to download"),
    };
    let group = adw::PreferencesGroup::builder().title("Texts").description(about).build();
    let row = |title: &str, more: &str, run: fn(&Rc<Ui>)| {
        let row = adw::ButtonRow::builder().title(title).build();
        row.set_tooltip_text(Some(more));
        row.set_sensitive(!is_busy(ui));
        let (weak, close) = (Rc::downgrade(ui), close.clone());
        row.connect_activated(move |_| {
            if let Some(ui) = weak.upgrade() {
                close();
                run(&ui);
            }
        });
        group.add(&row);
    };
    row(if made.is_some() { "Look for newer texts" } else { "Download the texts" }, "From Diptych's releases on GitHub", get);
    row("Open a file…", "A file of the texts that you have downloaded", open_file);
    if old(ui).is_some() {
        row("Delete the old library…", "The pages downloaded by earlier versions", offer_removal);
    }
    group
}

/// Earlier versions fetched the pages with a service of systemd, which is no
/// more: turn it off where it was turned on.
fn retire_service() {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
    let link = config.join("systemd/user/default.target.wants/diptych-sync.service");
    if link.symlink_metadata().is_err() {
        return;
    }
    gio::spawn_blocking(move || {
        let systemctl = |args: &[&str]| std::process::Command::new("systemctl").arg("--user").args(args).arg("diptych-sync.service").output();
        let _ = systemctl(&["stop"]);
        let _ = systemctl(&["disable"]);
        // Without the service's own file, systemd may leave the link
        if link.symlink_metadata().is_ok() && !link.exists() {
            let _ = std::fs::remove_file(&link);
        }
    });
}
