use super::{combo, group, on_selected, page_with, shell_combo, shell_float, shell_missing, shell_switch, text_button, Ctx};
use crate::noctalia;
use adw::prelude::*;
use gtk::{gdk, gio, glib};
use std::path::{Path, PathBuf};
use std::rc::Rc;

const MODES: &[(&str, &str)] = &[("dark", "Dark"), ("light", "Light"), ("auto", "Automatic (sunset to sunrise)")];
const SOURCES: &[(&str, &str)] = &[("wallpaper", "From the wallpaper"), ("builtin", "Ready-made theme")];
const SCHEMES: &[(&str, &str)] = &[
    ("m3-content", "Content — rich colors"),
    ("m3-tonal-spot", "Tonal — balanced"),
    ("vibrant", "Vibrant"),
    ("faithful", "Faithful to the image"),
    ("soft", "Soft"),
    ("muted", "Muted"),
    ("m3-monochrome", "Monochrome"),
    ("m3-fruit-salad", "Playful"),
    ("m3-rainbow", "Rainbow"),
];
const PALETTES: &[(&str, &str)] = &[
    ("Noctalia", "Noctalia"),
    ("Catppuccin", "Catppuccin"),
    ("Tokyo-Night", "Tokyo Night"),
    ("Nord", "Nord"),
    ("Gruvbox", "Gruvbox"),
    ("Dracula", "Dracula"),
    ("Rosé Pine", "Rosé Pine"),
    ("Kanagawa", "Kanagawa"),
    ("Ayu", "Ayu"),
    ("Eldritch", "Eldritch"),
];
const PANELS: &[(&str, &str)] = &[("glass", "Glass — see-through with blur"), ("soft", "Soft — slightly see-through"), ("solid", "Solid")];
const IMAGE_EXT: &[&str] = &["jpg", "jpeg", "png", "webp"];
const MAX_THUMBS: usize = 60;

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    if let Some(page) = shell_missing(ctx) {
        return page;
    }

    // ── Style ──
    let style = group("Style", Some("Colors apply to the bar, dock, apps and the login screen."));
    style.add(&shell_combo(ctx, "Mode", "", &["theme", "mode"], MODES, "dark"));
    let source = shell_combo(ctx, "Colors", "", &["theme", "source"], SOURCES, "wallpaper");
    let scheme = shell_combo(ctx, "Color style", "How colors are picked from the wallpaper", &["theme", "wallpaper_scheme"], SCHEMES, "m3-content");
    let palette = shell_combo(ctx, "Theme", "", &["theme", "builtin"], PALETTES, "Noctalia");
    let sync = |src: &str, scheme: &adw::ComboRow, palette: &adw::ComboRow| {
        scheme.set_visible(src == "wallpaper");
        palette.set_visible(src == "builtin");
    };
    sync(&ctx.shell.string(&["theme", "source"], "wallpaper"), &scheme, &palette);
    {
        let (scheme, palette) = (scheme.clone(), palette.clone());
        on_selected(&source, move |i| sync(SOURCES[i].0, &scheme, &palette));
    }
    style.add(&source);
    style.add(&scheme);
    style.add(&palette);
    style.add(&shell_switch(ctx, "Pure black in dark mode", "Saves power on OLED screens", &["theme", "pure_black_dark"], false));

    // ── Glass ──
    let glass = group("Glass", Some("How see-through the bar, dock, menus and pop-ups are. Blur keeps text readable."));
    let panels = shell_combo(ctx, "Menus and panels", "Control center, launcher, calendar", &["shell", "panel", "transparency_mode"], PANELS, "solid");
    glass.add(&panels);
    let bar_name = ctx.shell.bar_name();
    let bar_op = super::shell_percent(ctx, "Bar", "", &["bar", bar_name.as_str(), "background_opacity"], 0.75);
    let dock_op = super::shell_percent(ctx, "Dock", "", &["dock", "background_opacity"], 0.8);
    let notif_op = super::shell_percent(ctx, "Notifications", "", &["notification", "background_opacity"], 0.95);
    glass.add(&bar_op);
    glass.add(&dock_op);
    glass.add(&notif_op);
    let preset = text_button("Apply Clear Glass");
    preset.set_tooltip_text(Some("Light, see-through surfaces with blur and soft colors"));
    glass.set_header_suffix(Some(&preset));
    {
        let ctx = ctx.clone();
        let (panels, bar_op, dock_op, notif_op, scheme) = (panels.clone(), bar_op.clone(), dock_op.clone(), notif_op.clone(), scheme.clone());
        preset.connect_clicked(move |_| {
            // Setting the rows writes the values through their own handlers.
            panels.set_selected(0);
            bar_op.set_value(55.0);
            dock_op.set_value(50.0);
            notif_op.set_value(70.0);
            if let Some(i) = SCHEMES.iter().position(|(v, _)| *v == "soft") {
                scheme.set_selected(i as u32);
            }
            let bar = ctx.shell.bar_name();
            ctx.shell.set(&["bar", bar.as_str(), "compositor_blur"], true);
            ctx.shell.set(&["dock", "compositor_blur"], true);
            // Hyprland: stop darkening what's behind the blur.
            {
                let mut s = ctx.settings.borrow_mut();
                s.appearance.blur = true;
                s.appearance.blur_brightness = 1.0;
                s.appearance.blur_contrast = 1.0;
                s.appearance.blur_vibrancy = 0.12;
            }
            ctx.applied(crate::lua::apply_appearance(&ctx.settings.borrow()));
            ctx.toast("Clear glass applied. Press Save to keep the window blur settings.");
        });
    }

    // ── Wallpaper ──
    let wallpaper = group("Wallpaper", None);
    let folder = noctalia::expand(&ctx.shell.string(&["wallpaper", "directory"], "~/Pictures/Wallpapers"));
    let choose = text_button("Choose Image…");
    wallpaper.set_header_suffix(Some(&choose));

    let flow = gtk::FlowBox::new();
    flow.set_selection_mode(gtk::SelectionMode::Single);
    flow.set_homogeneous(true);
    flow.set_min_children_per_line(2);
    flow.set_max_children_per_line(5);
    flow.set_column_spacing(10);
    flow.set_row_spacing(10);
    flow.set_activate_on_single_click(true);
    let frame = gtk::Frame::new(None);
    frame.add_css_class("view");
    flow.set_margin_top(10);
    flow.set_margin_bottom(10);
    flow.set_margin_start(10);
    flow.set_margin_end(10);
    frame.set_child(Some(&flow));
    wallpaper.add(&frame);

    let current = noctalia::current_wallpaper(&ctx.shell);
    let images = list_images(&folder);
    if images.is_empty() {
        let empty = gtk::Label::new(Some(&format!("No images in {}", folder.display())));
        empty.add_css_class("dim-label");
        empty.set_margin_top(18);
        empty.set_margin_bottom(18);
        flow.append(&empty);
    }
    let paths: Rc<Vec<PathBuf>> = Rc::new(images.into_iter().take(MAX_THUMBS).collect());
    for path in paths.iter() {
        let picture = gtk::Picture::new();
        picture.set_content_fit(gtk::ContentFit::Cover);
        picture.set_size_request(168, 100);
        picture.set_can_shrink(true);
        let clip = gtk::Frame::new(None);
        clip.set_child(Some(&picture));
        clip.set_tooltip_text(path.file_name().and_then(|n| n.to_str()));
        flow.append(&clip);
        if same_file(Some(path), current.as_deref()) {
            if let Some(child) = flow.last_child().and_downcast::<gtk::FlowBoxChild>() {
                flow.select_child(&child);
            }
        }
        load_thumb(path.clone(), picture);
    }
    {
        let ctx = ctx.clone();
        let paths = paths.clone();
        flow.connect_child_activated(move |_, child| {
            if let Some(path) = paths.get(child.index() as usize) {
                set_wallpaper(&ctx, path);
            }
        });
    }
    {
        let ctx = ctx.clone();
        let folder = folder.clone();
        choose.connect_clicked(move |button| {
            let filter = gtk::FileFilter::new();
            filter.set_name(Some("Images"));
            for ext in IMAGE_EXT {
                filter.add_suffix(ext);
            }
            let filters = gio::ListStore::new::<gtk::FileFilter>();
            filters.append(&filter);
            let dialog = gtk::FileDialog::builder().title("Choose a wallpaper").filters(&filters).modal(true).build();
            if folder.is_dir() {
                dialog.set_initial_folder(Some(&gio::File::for_path(&folder)));
            }
            let window = button.root().and_downcast::<gtk::Window>();
            let ctx = ctx.clone();
            dialog.open(window.as_ref(), gio::Cancellable::NONE, move |res| {
                if let Some(path) = res.ok().and_then(|f| f.path()) {
                    set_wallpaper(&ctx, &path);
                }
            });
        });
    }

    let folder_row = adw::ActionRow::new();
    folder_row.set_title("Wallpaper folder");
    folder_row.set_subtitle(&folder.to_string_lossy());
    let change = text_button("Change…");
    folder_row.add_suffix(&change);
    {
        let ctx = ctx.clone();
        let row = folder_row.clone();
        change.connect_clicked(move |button| {
            let dialog = gtk::FileDialog::builder().title("Wallpaper folder").modal(true).build();
            let window = button.root().and_downcast::<gtk::Window>();
            let (ctx, row) = (ctx.clone(), row.clone());
            dialog.select_folder(window.as_ref(), gio::Cancellable::NONE, move |res| {
                if let Some(path) = res.ok().and_then(|f| f.path()) {
                    let text = path.to_string_lossy().to_string();
                    ctx.shell.set(&["wallpaper", "directory"], text.as_str());
                    row.set_subtitle(&text);
                    ctx.toast("Folder changed. Reopen this page to see its images.");
                }
            });
        });
    }
    let rotate = shell_switch(ctx, "Change wallpaper automatically", "Picks the next image from the folder", &["wallpaper", "automation", "enabled"], false);
    let every = adw::SpinRow::with_range(1.0, 1440.0, 5.0);
    every.set_title("Every (minutes)");
    let secs = ctx.shell.int(&["wallpaper", "automation", "interval_seconds"], 1800);
    every.set_value((secs as f64 / 60.0).round().max(1.0));
    {
        let shell = ctx.shell.clone();
        every.connect_notify_local(Some("value"), move |r, _| {
            shell.set(&["wallpaper", "automation", "interval_seconds"], (r.value().round() as i64) * 60);
        });
    }
    every.set_sensitive(rotate.is_active());
    {
        let every = every.clone();
        rotate.connect_active_notify(move |r| every.set_sensitive(r.is_active()));
    }
    let wallpaper_more = group("", None);
    wallpaper_more.add(&folder_row);
    wallpaper_more.add(&rotate);
    wallpaper_more.add(&every);

    // ── Interface ──
    let ui = group("Interface", None);
    ui.add(&shell_float(ctx, "Corner roundness", "1.0 is the default", &["shell", "corner_radius_scale"], 0.0, 2.0, 0.1, 1, 1.0));
    let anim = shell_switch(ctx, "Animations", "", &["shell", "animation", "enabled"], true);
    let speed = shell_float(ctx, "Animation speed", "Higher is faster", &["shell", "animation", "speed"], 0.25, 3.0, 0.25, 2, 1.0);
    speed.set_sensitive(anim.is_active());
    {
        let speed = speed.clone();
        anim.connect_active_notify(move |r| speed.set_sensitive(r.is_active()));
    }
    ui.add(&anim);
    ui.add(&speed);

    // ── Night light ──
    let night = group("Night Light", Some("Warmer colors in the evening are easier on the eyes."));
    night.add(&shell_switch(ctx, "Night light", "Follows sunset and sunrise for your location", &["nightlight", "enabled"], false));
    night.add(&shell_switch(ctx, "Keep it on all the time", "", &["nightlight", "force"], false));
    let temp = ctx.shell.int(&["nightlight", "temperature_night"], 4000);
    let warmth = combo(
        "Warmth",
        "",
        &[("5500", "Slightly warm"), ("4500", "Warm"), ("4000", "Warmer"), ("3400", "Very warm")],
        &nearest(temp, &[5500, 4500, 4000, 3400]).to_string(),
    );
    {
        let shell = ctx.shell.clone();
        on_selected(&warmth, move |i| shell.set(&["nightlight", "temperature_night"], [5500i64, 4500, 4000, 3400][i]));
    }
    night.add(&warmth);

    page_with(&[&style, &glass, &wallpaper, &wallpaper_more, &ui, &night])
}

fn nearest(v: i64, options: &[i64]) -> i64 {
    *options.iter().min_by_key(|o| (*o - v).abs()).unwrap_or(&options[0])
}

fn set_wallpaper(ctx: &Ctx, path: &Path) {
    let path_s = path.to_string_lossy().to_string();
    let ctx = ctx.clone();
    noctalia::msg_async(&["wallpaper-set", &path_s], move |res| match res {
        Ok(_) => ctx.toast("Wallpaper changed — colors update in a moment"),
        Err(e) => ctx.toast(&format!("Could not set wallpaper: {e}")),
    });
}

fn same_file(a: Option<&Path>, b: Option<&Path>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => {
            a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
        }
        _ => false,
    }
}

pub fn list_images(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| IMAGE_EXT.contains(&e.to_ascii_lowercase().as_str()))
        })
        .filter(|p| p.is_file())
        .collect();
    out.sort();
    out
}

/// Decodes a small preview off the main thread, so big wallpapers never freeze the window.
fn load_thumb(path: PathBuf, picture: gtk::Picture) {
    glib::spawn_future_local(async move {
        let decoded = gio::spawn_blocking(move || {
            let pb = gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(&path, 336, 200, true).ok()?;
            Some((pb.width(), pb.height(), pb.rowstride(), pb.has_alpha(), pb.read_pixel_bytes()))
        })
        .await
        .ok()
        .flatten();
        if let Some((w, h, stride, alpha, bytes)) = decoded {
            let format = if alpha { gdk::MemoryFormat::R8g8b8a8 } else { gdk::MemoryFormat::R8g8b8 };
            let texture = gdk::MemoryTexture::new(w, h, format, &bytes, stride as usize);
            picture.set_paintable(Some(&texture));
        }
    });
}
