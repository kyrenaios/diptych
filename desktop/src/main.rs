//! Diptych: the Greek and Latin classics, with their translations and an
//! AI to ask about them.

mod ui;

use adw::prelude::*;
use gtk::{gio, glib};

fn main() -> glib::ExitCode {
    // The icon
    gio::resources_register_include!("diptych.gresource").expect("the resources built in");
    glib::set_application_name("Diptych");
    let app = adw::Application::builder()
        .application_id("io.github.kyrenaios.Diptych")
        .flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE | gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_command_line(|app, line| {
        let page = line.arguments().get(1).and_then(|a| a.to_str().map(String::from));
        ui::open(app, page);
        glib::ExitCode::SUCCESS
    });
    app.run()
}
