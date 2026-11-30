//! "What did you plug in?" — the small window GNOME shows when headphones go into a combo
//! jack that can't tell a headset from plain headphones. hs-sound-events runs
//! `hyprsettings --jack-dialog` and reads the answer (headphones, headset or microphone)
//! from stdout. Closing it or waiting 30 s answers nothing.

use adw::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

pub const APP_ID: &str = "io.github.omarmaarouf18.HyprSettings.Jack";

const CHOICES: &[(&str, &str, &str)] = &[
    ("headphones", "Headphones", "audio-headphones-symbolic"),
    ("headset", "Headset", "audio-headset-symbolic"),
    ("microphone", "Microphone", "audio-input-microphone-symbolic"),
];

fn choice_button(label: &str, icon: &str) -> gtk::Button {
    let image = gtk::Image::from_icon_name(icon);
    image.set_pixel_size(48);
    let text = gtk::Label::new(Some(label));
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.append(&image);
    content.append(&text);
    content.set_margin_top(14);
    content.set_margin_bottom(14);
    content.set_margin_start(10);
    content.set_margin_end(10);
    let button = gtk::Button::new();
    button.set_child(Some(&content));
    button.set_hexpand(true);
    button.add_css_class("card");
    button.add_css_class("flat");
    button
}

fn build(app: &adw::Application, answered: Rc<Cell<bool>>) {
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Select Audio Device")
        .default_width(460)
        .resizable(false)
        .build();

    let title = gtk::Label::new(Some("What did you plug in?"));
    title.add_css_class("title-2");
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.set_homogeneous(true);
    for (key, label, icon) in CHOICES {
        let button = choice_button(label, icon);
        let (window, answered, key) = (window.clone(), answered.clone(), key.to_string());
        button.connect_clicked(move |_| {
            println!("{key}");
            answered.set(true);
            window.close();
        });
        row.append(&button);
    }
    let cancel = gtk::Button::with_label("Not now");
    cancel.add_css_class("flat");
    cancel.set_halign(gtk::Align::Center);
    {
        let window = window.clone();
        cancel.connect_clicked(move |_| window.close());
    }

    let body = gtk::Box::new(gtk::Orientation::Vertical, 18);
    body.set_margin_top(24);
    body.set_margin_bottom(18);
    body.set_margin_start(24);
    body.set_margin_end(24);
    body.append(&title);
    body.append(&row);
    body.append(&cancel);

    let view = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_show_title(false);
    view.add_top_bar(&header);
    view.set_content(Some(&body));
    window.set_content(Some(&view));

    let keys = gtk::EventControllerKey::new();
    {
        let window = window.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk::gdk::Key::Escape {
                window.close();
                return gtk::glib::Propagation::Stop;
            }
            gtk::glib::Propagation::Proceed
        });
    }
    window.add_controller(keys);

    {
        let window = window.clone();
        gtk::glib::timeout_add_seconds_local_once(30, move || window.close());
    }
    window.present();
}

pub fn run() -> gtk::glib::ExitCode {
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let answered = Rc::new(Cell::new(false));
    {
        let answered = answered.clone();
        app.connect_activate(move |app| build(app, answered.clone()));
    }
    let code = app.run_with_args(&["hyprsettings"]);
    if answered.get() { code } else { gtk::glib::ExitCode::FAILURE }
}
