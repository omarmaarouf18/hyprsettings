mod cmd;
mod desktop;
mod display_mode;
mod gpu;
mod hypr;
mod jack;
mod lua;
mod noctalia;
mod pages;
mod shortcuts_src;
mod store;

use adw::prelude::*;
use pages::Ctx;
use std::cell::RefCell;
use std::rc::Rc;

const APP_ID: &str = "io.github.omarmaarouf18.HyprSettings";

struct PageDef {
    section: &'static str,
    id: &'static str,
    title: &'static str,
    icon: &'static str,
    build: fn(&Ctx) -> adw::PreferencesPage,
}

const PAGES: &[PageDef] = &[
    PageDef { section: "Connections", id: "network", title: "Network", icon: "network-wireless-symbolic", build: pages::network::build },
    PageDef { section: "Connections", id: "bluetooth", title: "Bluetooth", icon: "bluetooth-symbolic", build: pages::bluetooth::build },
    PageDef { section: "Connections", id: "phone", title: "Phone", icon: "phone-symbolic", build: pages::phone::build },
    PageDef { section: "Devices", id: "displays", title: "Displays", icon: "video-display-symbolic", build: pages::displays::build },
    PageDef { section: "Devices", id: "sound", title: "Sound", icon: "audio-speakers-symbolic", build: pages::sound::build },
    PageDef { section: "Devices", id: "power", title: "Power", icon: "battery-good-symbolic", build: pages::power::build },
    PageDef { section: "Devices", id: "mouse", title: "Mouse & Touchpad", icon: "input-mouse-symbolic", build: pages::mouse::build },
    PageDef { section: "Devices", id: "keyboard", title: "Keyboard", icon: "input-keyboard-symbolic", build: pages::keyboard::build },
    PageDef { section: "Devices", id: "shortcuts", title: "Keyboard Shortcuts", icon: "preferences-desktop-keyboard-shortcuts-symbolic", build: pages::shortcuts::build },
    PageDef { section: "Devices", id: "printers", title: "Printers", icon: "printer-symbolic", build: pages::printers::build },
    PageDef { section: "Devices", id: "asus", title: "ASUS", icon: "computer-symbolic", build: pages::asus::build },
    PageDef { section: "Desktop", id: "theme", title: "Appearance", icon: "preferences-desktop-appearance-symbolic", build: pages::theme::build },
    PageDef { section: "Desktop", id: "windows", title: "Windows", icon: "window-symbolic", build: pages::appearance::build },
    PageDef { section: "Desktop", id: "workspaces", title: "Multitasking", icon: "view-grid-symbolic", build: pages::workspaces::build },
    PageDef { section: "Desktop", id: "bar", title: "Top Bar", icon: "view-continuous-symbolic", build: pages::bar::build },
    PageDef { section: "Desktop", id: "dock", title: "Dock", icon: "user-bookmarks-symbolic", build: pages::dock::build },
    PageDef { section: "Desktop", id: "launcher", title: "App Launcher", icon: "view-app-grid-symbolic", build: pages::launcher::build },
    PageDef { section: "Desktop", id: "notifications", title: "Notifications", icon: "preferences-system-notifications-symbolic", build: pages::notifications::build },
    PageDef { section: "System", id: "apps", title: "Apps", icon: "application-x-executable-symbolic", build: pages::apps::build },
    PageDef { section: "System", id: "accessibility", title: "Accessibility", icon: "preferences-desktop-accessibility-symbolic", build: pages::accessibility::build },
    PageDef { section: "System", id: "lock", title: "Lock & Idle", icon: "system-lock-screen-symbolic", build: pages::lock::build },
    PageDef { section: "System", id: "privacy", title: "Privacy", icon: "preferences-system-privacy-symbolic", build: pages::privacy::build },
    PageDef { section: "System", id: "users", title: "Users", icon: "system-users-symbolic", build: pages::users::build },
    PageDef { section: "System", id: "datetime", title: "Date, Time & Language", icon: "preferences-system-time-symbolic", build: pages::datetime::build },
    PageDef { section: "System", id: "about", title: "About & Updates", icon: "help-about-symbolic", build: pages::about::build },
];

fn sidebar_row(def: &PageDef) -> gtk::ListBoxRow {
    let row_box = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row_box.set_margin_top(10);
    row_box.set_margin_bottom(10);
    row_box.set_margin_start(6);
    row_box.set_margin_end(6);
    row_box.append(&gtk::Image::from_icon_name(def.icon));
    let label = gtk::Label::new(Some(def.title));
    label.set_xalign(0.0);
    row_box.append(&label);
    let row = gtk::ListBoxRow::new();
    row.set_child(Some(&row_box));
    row.set_widget_name(def.id);
    row
}

fn build_ui(app: &adw::Application, start_page: Option<&str>) {
    // A second launch (e.g. `hyprsettings --page sound`) focuses the open window.
    if let Some(win) = app.active_window() {
        if let Some(page) = start_page {
            let _ = win.activate_action("win.show-page", Some(&page.to_variant()));
        }
        win.present();
        return;
    }
    let settings = Rc::new(RefCell::new(store::load()));
    lua::refresh_generated(&settings.borrow());
    let toasts = adw::ToastOverlay::new();

    let save = gtk::Button::with_label("Save");
    save.add_css_class("suggested-action");
    save.set_sensitive(false);
    let dirty: Rc<dyn Fn()> = {
        let save = save.clone();
        Rc::new(move || save.set_sensitive(true))
    };
    let shell = noctalia::Live::load();
    {
        let toasts = toasts.clone();
        *shell.on_error.borrow_mut() = Some(Rc::new(move |e: String| {
            toasts.add_toast(adw::Toast::new(&format!("Could not save shell settings: {e}")));
        }));
    }
    let ctx = Ctx {
        settings: settings.clone(),
        toasts: toasts.clone(),
        dirty,
        shell,
        reload_on_save: Rc::new(std::cell::Cell::new(false)),
    };

    {
        let ctx = ctx.clone();
        save.connect_clicked(move |button| {
            let snapshot = ctx.settings.borrow().clone();
            let result = store::save(&snapshot).and_then(|()| lua::write(&snapshot));
            match result {
                Ok(()) => {
                    button.set_sensitive(false);
                    if ctx.reload_on_save.replace(false) {
                        if let Err(e) = hypr::reload() {
                            ctx.toast(&format!("Saved, but Hyprland could not reload: {e}"));
                            return;
                        }
                    }
                    ctx.toast("Saved. Your settings now load with Hyprland.");
                }
                Err(e) => ctx.toast(&format!("Could not save: {e}")),
            }
        });
    }

    // Content: one preferences page per section.
    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    for def in PAGES {
        stack.add_named(&(def.build)(&ctx), Some(def.id));
    }

    let title = adw::WindowTitle::new(PAGES[0].title, "");
    let content_header = adw::HeaderBar::new();
    content_header.set_title_widget(Some(&title));
    content_header.pack_end(&save);
    let content_view = adw::ToolbarView::new();
    content_view.add_top_bar(&content_header);
    content_view.set_content(Some(&stack));
    let content_page = adw::NavigationPage::new(&content_view, PAGES[0].title);

    // Sidebar.
    let list = gtk::ListBox::new();
    list.add_css_class("navigation-sidebar");
    let asus = pages::asus::is_asus();
    for def in PAGES {
        let row = sidebar_row(def);
        // Hardware pages only show up on that hardware.
        row.set_visible(def.id != "asus" || asus);
        list.append(&row);
    }
    // Section titles above the first page of each group.
    list.set_header_func(|row, before| {
        let section = |r: &gtk::ListBoxRow| PAGES.iter().find(|d| d.id == r.widget_name().as_str()).map(|d| d.section);
        let mine = section(row);
        if before.and_then(section) == mine || mine.is_none() {
            row.set_header(None::<&gtk::Widget>);
            return;
        }
        let label = gtk::Label::new(mine);
        label.set_xalign(0.0);
        label.add_css_class("caption-heading");
        label.add_css_class("dim-label");
        label.set_margin_start(12);
        label.set_margin_top(if before.is_some() { 14 } else { 4 });
        label.set_margin_bottom(4);
        row.set_header(Some(&label));
    });
    let sidebar_scroll = gtk::ScrolledWindow::new();
    sidebar_scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    sidebar_scroll.set_child(Some(&list));
    let sidebar_header = adw::HeaderBar::new();
    sidebar_header.set_title_widget(Some(&adw::WindowTitle::new("Settings", "Hyprland")));
    let sidebar_view = adw::ToolbarView::new();
    sidebar_view.add_top_bar(&sidebar_header);
    sidebar_view.set_content(Some(&sidebar_scroll));
    let sidebar_page = adw::NavigationPage::new(&sidebar_view, "Settings");

    let split = adw::NavigationSplitView::new();
    split.set_sidebar(Some(&sidebar_page));
    split.set_content(Some(&content_page));
    split.set_min_sidebar_width(220.0);

    {
        let (stack, title, content_page, split) = (stack.clone(), title.clone(), content_page.clone(), split.clone());
        list.connect_row_selected(move |_, row| {
            let Some(row) = row else { return };
            let id = row.widget_name();
            if let Some(def) = PAGES.iter().find(|d| d.id == id.as_str()) {
                stack.set_visible_child_name(def.id);
                title.set_title(def.title);
                content_page.set_title(def.title);
                split.set_show_content(true);
            }
        });
    }
    let first = start_page.and_then(|id| PAGES.iter().position(|d| d.id == id)).unwrap_or(0);
    list.select_row(list.row_at_index(first as i32).as_ref());

    // Lets a page jump to another one: button.set_action_name("win.show-page") + page id.
    let show_page = gtk::gio::SimpleAction::new("show-page", Some(gtk::glib::VariantTy::STRING));
    {
        let list = list.clone();
        show_page.connect_activate(move |_, target| {
            let Some(id) = target.and_then(|v| v.str().map(str::to_string)) else { return };
            if let Some(i) = PAGES.iter().position(|d| d.id == id) {
                list.select_row(list.row_at_index(i as i32).as_ref());
            }
        });
    }

    toasts.set_child(Some(&split));

    // Collapse to one pane on narrow windows, like GNOME Settings.
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Settings")
        .default_width(1000)
        .default_height(720)
        .width_request(360)
        .height_request(320)
        .content(&toasts)
        .build();
    let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        640.0,
        adw::LengthUnit::Sp,
    ));
    narrow.add_setter(&split, "collapsed", Some(&true.to_value()));
    window.add_breakpoint(narrow);
    window.add_action(&show_page);
    // Shell edits are written a moment after the last change; don't lose them on close.
    {
        let shell = ctx.shell.clone();
        window.connect_close_request(move |_| {
            shell.flush();
            gtk::glib::Propagation::Proceed
        });
    }
    window.present();
}

/// Accepts this app's page ids and Noctalia's settings section names, so Noctalia's
/// "open settings" buttons (shell.settings_command = "hyprsettings --page {page}") land on
/// the matching page. Unknown names open the first page.
fn page_alias(name: &str) -> &str {
    match name.to_ascii_lowercase().as_str() {
        "appearance" | "wallpaper" | "templates" | "theme" => "theme",
        "lock-screen" | "lockscreen" | "idle" | "security" | "lock" => "lock",
        "panels" | "bar" => "bar",
        "dock" => "dock",
        "launcher" => "launcher",
        "notifications" | "osd" | "control-center" => "notifications",
        "power" | "battery" => "power",
        "keybinds" | "shortcuts" => "shortcuts",
        "location" | "calendar" | "datetime" | "time" => "datetime",
        "system" | "services" | "shell" | "about" | "hooks" | "plugins" => "about",
        "audio" | "sound" => "sound",
        "network" | "wifi" => "network",
        "bluetooth" => "bluetooth",
        "display" | "displays" | "monitor" => "displays",
        _ => PAGES.iter().find(|d| d.id == name).map(|d| d.id).unwrap_or(""),
    }
}

fn main() -> gtk::glib::ExitCode {
    // `hyprsettings --page <id>` opens one page directly (ids: network, sound, power, …).
    let args: Vec<String> = std::env::args().collect();
    let page = args
        .iter()
        .position(|a| a == "--page")
        .and_then(|i| args.get(i + 1))
        .map(|p| page_alias(p).to_string());
    // Super+P: join / mirror / one screen. Prints what it switched to.
    if let Some(i) = args.iter().position(|a| a == "--display-mode") {
        let arg = args.get(i + 1).map(String::as_str).unwrap_or("next");
        return match display_mode::run_cli(arg) {
            Ok(label) => {
                let _ = cmd::launch("notify-send", &["-a", "Displays", "-i", "video-display-symbolic", "-t", "2500", &label]);
                println!("{label}");
                gtk::glib::ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("hyprsettings: {e}");
                gtk::glib::ExitCode::FAILURE
            }
        };
    }
    // Lid closed with an external screen on: turn the laptop panel off (clamshell); opened: back
    // to the saved layout. Without an external screen this does nothing (the system suspends).
    if let Some(i) = args.iter().position(|a| a == "--lid") {
        let closed = args.get(i + 1).map(String::as_str) == Some("close");
        let settings = store::load();
        let external_on = settings.monitors.iter().any(|m| m.enabled && !display_mode::is_laptop(&m.name));
        if closed && external_on {
            for m in settings.monitors.iter().filter(|m| display_mode::is_laptop(&m.name)) {
                let _ = hypr::eval(&format!("hl.monitor({{ output = {}, disabled = true }})", hypr::lua_str(&m.name)));
            }
        } else if !closed {
            let _ = lua::apply_monitors(&settings);
        }
        return gtk::glib::ExitCode::SUCCESS;
    }
    // A screen was plugged in or out: use the layout saved for this set of screens.
    if args.iter().any(|a| a == "--apply-profile") {
        let settings = store::load();
        if store::saved_exists() {
            let _ = lua::write(&settings);
            let _ = lua::apply_monitors(&settings);
        }
        return gtk::glib::ExitCode::SUCCESS;
    }
    // The headset question hs-sound-events asks when headphones are plugged in.
    if args.iter().any(|a| a == "--jack-dialog") {
        return jack::run();
    }
    // The GPU tile in the control center.
    if args.iter().any(|a| a == "--gpu-dialog") {
        return gpu::run();
    }
    // After an update: regenerate hyprsettings.lua from the saved settings, then exit.
    if args.iter().any(|a| a == "--refresh") {
        lua::refresh_generated(&store::load());
        return gtk::glib::ExitCode::SUCCESS;
    }
    if args.iter().any(|a| a == "--list-pages") {
        for def in PAGES {
            println!("{:<14} {}", def.id, def.title);
        }
        return gtk::glib::ExitCode::SUCCESS;
    }
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_activate(move |app| build_ui(app, page.as_deref()));
    app.run_with_args(&args[..1])
}
