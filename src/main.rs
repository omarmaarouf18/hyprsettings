mod cmd;
mod hypr;
mod lua;
mod pages;
mod store;

use adw::prelude::*;
use pages::Ctx;
use std::cell::RefCell;
use std::rc::Rc;

const APP_ID: &str = "io.github.omarmaarouf18.HyprSettings";

struct PageDef {
    id: &'static str,
    title: &'static str,
    icon: &'static str,
    build: fn(&Ctx) -> adw::PreferencesPage,
}

const PAGES: &[PageDef] = &[
    PageDef { id: "network", title: "Network", icon: "network-wireless-symbolic", build: pages::network::build },
    PageDef { id: "bluetooth", title: "Bluetooth", icon: "bluetooth-symbolic", build: pages::bluetooth::build },
    PageDef { id: "displays", title: "Displays", icon: "video-display-symbolic", build: pages::displays::build },
    PageDef { id: "workspaces", title: "Workspaces", icon: "view-grid-symbolic", build: pages::workspaces::build },
    PageDef { id: "appearance", title: "Appearance", icon: "applications-graphics-symbolic", build: pages::appearance::build },
    PageDef { id: "keyboard", title: "Keyboard", icon: "input-keyboard-symbolic", build: pages::keyboard::build },
    PageDef { id: "printers", title: "Printers", icon: "printer-symbolic", build: pages::printers::build },
    PageDef { id: "shell", title: "Desktop Shell", icon: "preferences-desktop-symbolic", build: pages::shell::build },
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

fn build_ui(app: &adw::Application) {
    let settings = Rc::new(RefCell::new(store::load()));
    let toasts = adw::ToastOverlay::new();

    let save = gtk::Button::with_label("Save");
    save.add_css_class("suggested-action");
    save.set_sensitive(false);
    let dirty: Rc<dyn Fn()> = {
        let save = save.clone();
        Rc::new(move || save.set_sensitive(true))
    };
    let ctx = Ctx { settings: settings.clone(), toasts: toasts.clone(), dirty };

    {
        let ctx = ctx.clone();
        save.connect_clicked(move |button| {
            let snapshot = ctx.settings.borrow().clone();
            let result = store::save(&snapshot).and_then(|()| lua::write(&snapshot));
            match result {
                Ok(()) => {
                    button.set_sensitive(false);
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
    for def in PAGES {
        list.append(&sidebar_row(def));
    }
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
    list.select_row(list.row_at_index(0).as_ref());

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
    window.present();
}

fn main() -> gtk::glib::ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_activate(build_ui);
    app.run()
}
