//! Displays: drag screens into place (they snap edge to edge), pick resolution,
//! scale and rotation. Every change is applied live; Save persists it.

use super::{combo, group, on_selected, on_value, shell_switch, spin_row, Ctx};
use crate::display_mode::{self, Mode};
use crate::lua;
use crate::store::MonitorCfg;
use adw::prelude::*;
use gtk::cairo;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const ROTATIONS: &[&str] = &["Normal", "90°", "180°", "270°"];
const VRR: &[(&str, &str)] = &[("-1", "Automatic"), ("0", "Off"), ("1", "On"), ("2", "Only in fullscreen (games, video)")];

/// After a change that can leave you without a picture: keep it, or it goes back by itself.
fn confirm_or_revert(ctx: &Ctx, parent: &impl IsA<gtk::Widget>, before: Vec<crate::store::MonitorCfg>, on_revert: Rc<dyn Fn()>) {
    let dialog = adw::AlertDialog::new(Some("Keep these display settings?"), Some("They go back in 15 seconds."));
    dialog.add_response("revert", "Revert");
    dialog.add_response("keep", "Keep Changes");
    dialog.set_response_appearance("keep", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("keep"));
    dialog.set_close_response("revert");
    let decided = Rc::new(Cell::new(false));
    let revert = {
        let (ctx, decided) = (ctx.clone(), decided.clone());
        Rc::new(move || {
            if decided.replace(true) {
                return;
            }
            ctx.settings.borrow_mut().monitors = before.clone();
            ctx.applied(lua::apply_monitors(&ctx.settings.borrow()));
            on_revert();
        })
    };
    {
        let (revert, decided) = (revert.clone(), decided.clone());
        dialog.connect_response(None, move |_, resp| {
            if resp == "keep" {
                decided.set(true);
            } else {
                revert();
            }
        });
    }
    let countdown = Rc::new(Cell::new(15u32));
    {
        let (dialog, revert, decided) = (dialog.clone(), revert.clone(), decided.clone());
        gtk::glib::timeout_add_seconds_local(1, move || {
            if decided.get() {
                return gtk::glib::ControlFlow::Break;
            }
            let left = countdown.get().saturating_sub(1);
            countdown.set(left);
            if left == 0 {
                revert();
                dialog.close();
                return gtk::glib::ControlFlow::Break;
            }
            dialog.set_body(&format!("They go back in {left} seconds."));
            gtk::glib::ControlFlow::Continue
        });
    }
    dialog.present(Some(parent));
}
/// Logical px within which a dragged screen lines up with a neighbour's edge.
const SNAP_ALIGN: i32 = 80;

#[derive(Clone, Copy, Default)]
struct View {
    scale: f64,
    off_x: f64,
    off_y: f64,
    min_x: i32,
    min_y: i32,
}

struct Drag {
    index: usize,
    orig_x: i32,
    orig_y: i32,
}

fn rect(m: &MonitorCfg) -> (i32, i32, i32, i32) {
    let (w, h) = m.logical_size();
    (m.x, m.y, w, h)
}

fn overlaps(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

/// Moves the monitor at `index` to the nearest spot that touches another monitor
/// edge to edge without overlapping any of them, then shifts everything so the
/// layout starts at 0,0.
fn snap(monitors: &mut [MonitorCfg], index: usize) {
    if monitors.len() > 1 {
        let (dx, dy, dw, dh) = rect(&monitors[index]);
        let mut best: Option<(i64, i32, i32)> = None;
        for (j, other) in monitors.iter().enumerate() {
            if j == index {
                continue;
            }
            let (ox, oy, ow, oh) = rect(other);
            // Free position along the shared edge, pulled to the aligned edges when close.
            let magnet = |free: i32, a: i32, b: i32| {
                if (free - a).abs() <= SNAP_ALIGN {
                    a
                } else if (free - b).abs() <= SNAP_ALIGN {
                    b
                } else {
                    free
                }
            };
            let ys = [oy, oy + oh - dh, magnet(dy.clamp(oy - dh + 1, oy + oh - 1), oy, oy + oh - dh)];
            let xs = [ox, ox + ow - dw, magnet(dx.clamp(ox - dw + 1, ox + ow - 1), ox, ox + ow - dw)];
            let mut candidates = Vec::new();
            for y in ys {
                candidates.push((ox + ow, y));
                candidates.push((ox - dw, y));
            }
            for x in xs {
                candidates.push((x, oy + oh));
                candidates.push((x, oy - dh));
            }
            for (cx, cy) in candidates {
                let placed = (cx, cy, dw, dh);
                let clear = monitors
                    .iter()
                    .enumerate()
                    .all(|(k, m)| k == index || !overlaps(placed, rect(m)));
                if !clear {
                    continue;
                }
                let dist = i64::from(cx - dx).pow(2) + i64::from(cy - dy).pow(2);
                if best.is_none_or(|(d, _, _)| dist < d) {
                    best = Some((dist, cx, cy));
                }
            }
        }
        if let Some((_, x, y)) = best {
            monitors[index].x = x;
            monitors[index].y = y;
        }
    }
    normalize(monitors);
}

fn normalize(monitors: &mut [MonitorCfg]) {
    let min_x = monitors.iter().map(|m| m.x).min().unwrap_or(0);
    let min_y = monitors.iter().map(|m| m.y).min().unwrap_or(0);
    for m in monitors.iter_mut() {
        m.x -= min_x;
        m.y -= min_y;
    }
}

/// After a size change, re-places every monitor next to the one before it
/// (left to right), keeping their vertical offsets.
fn repack(monitors: &mut [MonitorCfg]) {
    let mut order: Vec<usize> = (0..monitors.len()).collect();
    order.sort_by_key(|&i| (monitors[i].x, monitors[i].y));
    let mut next_x = 0;
    for i in order {
        monitors[i].x = next_x;
        next_x += monitors[i].logical_size().0;
    }
    normalize(monitors);
}

fn parse_mode(mode: &str) -> Option<(i32, i32, f64)> {
    let (size, rate) = mode.split_once('@')?;
    let (w, h) = size.split_once('x')?;
    let rate = rate.trim_end_matches("Hz");
    Some((w.parse().ok()?, h.parse().ok()?, rate.parse().ok()?))
}

fn draw(cr: &cairo::Context, width: f64, height: f64, monitors: &[MonitorCfg], dragging: Option<usize>, view: &Cell<View>, freeze: bool) {
    if monitors.is_empty() {
        return;
    }
    let v = if freeze {
        view.get()
    } else {
        let min_x = monitors.iter().map(|m| m.x).min().unwrap_or(0);
        let min_y = monitors.iter().map(|m| m.y).min().unwrap_or(0);
        let max_x = monitors.iter().map(|m| m.x + m.logical_size().0).max().unwrap_or(1);
        let max_y = monitors.iter().map(|m| m.y + m.logical_size().1).max().unwrap_or(1);
        let (bw, bh) = (f64::from((max_x - min_x).max(1)), f64::from((max_y - min_y).max(1)));
        let pad = 24.0;
        let scale = ((width - 2.0 * pad) / bw).min((height - 2.0 * pad) / bh).max(0.01);
        let v = View {
            scale,
            off_x: (width - bw * scale) / 2.0,
            off_y: (height - bh * scale) / 2.0,
            min_x,
            min_y,
        };
        view.set(v);
        v
    };

    for (i, m) in monitors.iter().enumerate() {
        let (x, y, w, h) = rect(m);
        let rx = v.off_x + f64::from(x - v.min_x) * v.scale;
        let ry = v.off_y + f64::from(y - v.min_y) * v.scale;
        let (rw, rh) = (f64::from(w) * v.scale, f64::from(h) * v.scale);
        let active = dragging == Some(i);

        cr.rectangle(rx + 2.0, ry + 2.0, rw - 4.0, rh - 4.0);
        if active {
            cr.set_source_rgba(0.30, 0.55, 0.95, 0.95);
        } else {
            cr.set_source_rgba(0.25, 0.42, 0.75, 0.85);
        }
        let _ = cr.fill_preserve();
        cr.set_source_rgba(1.0, 1.0, 1.0, if active { 0.9 } else { 0.35 });
        cr.set_line_width(2.0);
        let _ = cr.stroke();

        cr.set_source_rgba(1.0, 1.0, 1.0, 0.95);
        cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
        cr.set_font_size(14.0);
        let label = &m.name;
        if let Ok(ext) = cr.text_extents(label) {
            cr.move_to(rx + (rw - ext.width()) / 2.0, ry + rh / 2.0);
            let _ = cr.show_text(label);
        }
        cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
        cr.set_font_size(11.0);
        let sub = format!("{}×{} · {}x", m.width, m.height, m.scale);
        if let Ok(ext) = cr.text_extents(&sub) {
            cr.move_to(rx + (rw - ext.width()) / 2.0, ry + rh / 2.0 + 18.0);
            let _ = cr.show_text(&sub);
        }
    }
}

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();

    // --- Arrangement canvas ---
    let arrange = adw::PreferencesGroup::new();
    arrange.set_title("Arrangement");
    arrange.set_description(Some("Drag a screen to where it sits on your desk. It snaps to the nearest edge."));

    let area = gtk::DrawingArea::new();
    area.set_content_height(260);
    area.set_hexpand(true);
    let frame = gtk::Frame::new(None);
    frame.add_css_class("view");
    frame.set_child(Some(&area));
    arrange.add(&frame);

    let view = Rc::new(Cell::new(View::default()));
    let drag: Rc<RefCell<Option<Drag>>> = Rc::new(RefCell::new(None));

    {
        let ctx = ctx.clone();
        let (view, drag) = (view.clone(), drag.clone());
        area.set_draw_func(move |_, cr, w, h| {
            let dragging = drag.borrow().as_ref().map(|d| d.index);
            draw(cr, f64::from(w), f64::from(h), &ctx.settings.borrow().monitors, dragging, &view, dragging.is_some());
        });
    }

    let gesture = gtk::GestureDrag::new();
    {
        let ctx = ctx.clone();
        let (view, drag) = (view.clone(), drag.clone());
        gesture.connect_drag_begin(move |_, x, y| {
            let v = view.get();
            if v.scale <= 0.0 {
                return;
            }
            let lx = (x - v.off_x) / v.scale + f64::from(v.min_x);
            let ly = (y - v.off_y) / v.scale + f64::from(v.min_y);
            let settings = ctx.settings.borrow();
            let hit = settings.monitors.iter().enumerate().rev().find(|(_, m)| {
                let (mx, my, mw, mh) = rect(m);
                lx >= f64::from(mx) && lx < f64::from(mx + mw) && ly >= f64::from(my) && ly < f64::from(my + mh)
            });
            *drag.borrow_mut() = hit.map(|(i, m)| Drag { index: i, orig_x: m.x, orig_y: m.y });
        });
    }
    {
        let ctx = ctx.clone();
        let (view, drag, area) = (view.clone(), drag.clone(), area.clone());
        gesture.connect_drag_update(move |_, dx, dy| {
            let Some(d) = drag.borrow().as_ref().map(|d| (d.index, d.orig_x, d.orig_y)) else { return };
            let v = view.get();
            let mut settings = ctx.settings.borrow_mut();
            let m = &mut settings.monitors[d.0];
            m.x = d.1 + (dx / v.scale).round() as i32;
            m.y = d.2 + (dy / v.scale).round() as i32;
            drop(settings);
            area.queue_draw();
        });
    }
    {
        let ctx = ctx.clone();
        let (drag, area) = (drag.clone(), area.clone());
        gesture.connect_drag_end(move |_, dx, dy| {
            let Some(index) = drag.borrow_mut().take().map(|d| d.index) else { return };
            if dx.abs() < 2.0 && dy.abs() < 2.0 {
                area.queue_draw();
                return;
            }
            snap(&mut ctx.settings.borrow_mut().monitors, index);
            area.queue_draw();
            ctx.applied(lua::apply_monitors(&ctx.settings.borrow()));
        });
    }
    area.add_controller(gesture);
    page.add(&arrange);

    // --- Join / mirror / one screen (Super+P cycles these too) ---
    let modes = display_mode::modes(&ctx.settings.borrow().monitors);
    if !modes.is_empty() {
        let mode_group = group("Multiple displays", Some("Super+P switches between these."));
        let labels: Vec<String> = modes.iter().map(display_mode::label).collect();
        let keys: Vec<String> = modes.iter().map(Mode::key).collect();
        let options: Vec<(&str, &str)> = keys.iter().zip(&labels).map(|(k, l)| (k.as_str(), l.as_str())).collect();
        let now = display_mode::current(&ctx.settings.borrow().monitors).key();
        let row = combo("Mode", "", &options, &now);
        let applying = Rc::new(Cell::new(false));
        {
            let (ctx, area, row_c, applying) = (ctx.clone(), area.clone(), row.clone(), applying.clone());
            let keys = keys.clone();
            on_selected(&row, move |i| {
                if applying.get() {
                    return;
                }
                let Some(mode) = Mode::parse(&keys[i]) else { return };
                if mode == display_mode::current(&ctx.settings.borrow().monitors) {
                    return;
                }
                let before = ctx.settings.borrow().monitors.clone();
                display_mode::apply(&mut ctx.settings.borrow_mut(), &mode);
                area.queue_draw();
                ctx.applied(lua::apply_monitors(&ctx.settings.borrow()));
                let on_revert: Rc<dyn Fn()> = {
                    let (ctx, area, row_c, applying, keys) = (ctx.clone(), area.clone(), row_c.clone(), applying.clone(), keys.clone());
                    Rc::new(move || {
                        let back = display_mode::current(&ctx.settings.borrow().monitors).key();
                        applying.set(true);
                        if let Some(j) = keys.iter().position(|k| *k == back) {
                            row_c.set_selected(j as u32);
                        }
                        applying.set(false);
                        area.queue_draw();
                    })
                };
                confirm_or_revert(&ctx, &row_c, before, on_revert);
            });
        }
        mode_group.add(&row);
        page.add(&mode_group);
    }

    // --- Per-monitor settings ---
    let count = ctx.settings.borrow().monitors.len();
    for index in 0..count {
        let m = ctx.settings.borrow().monitors[index].clone();
        let group = adw::PreferencesGroup::new();
        group.set_title(&m.name);
        if !m.description.is_empty() {
            group.set_description(Some(&m.description));
        }

        let mut modes = m.modes.clone();
        let current = format!("{}x{}@", m.width, m.height);
        if modes.is_empty() {
            modes.push(format!("{}Hz", m.mode_string()));
        }
        let resolution = adw::ComboRow::new();
        resolution.set_title("Resolution");
        let labels: Vec<&str> = modes.iter().map(String::as_str).collect();
        resolution.set_model(Some(&gtk::StringList::new(&labels)));
        let selected = modes
            .iter()
            .position(|s| {
                s.starts_with(&current)
                    && parse_mode(s).is_some_and(|(_, _, r)| (r - m.refresh).abs() < 0.5)
            })
            .or_else(|| modes.iter().position(|s| s.starts_with(&current)))
            .unwrap_or(0);
        resolution.set_selected(selected as u32);

        let scale = spin_row("Scale", "Bigger text and controls", 0.5, 3.0, 0.05, 2, m.scale);
        let rotation = adw::ComboRow::new();
        rotation.set_title("Rotation");
        rotation.set_model(Some(&gtk::StringList::new(ROTATIONS)));
        rotation.set_selected(m.transform.clamp(0, 3) as u32);

        let relayout = {
            let ctx = ctx.clone();
            let area = area.clone();
            move || {
                repack(&mut ctx.settings.borrow_mut().monitors);
                area.queue_draw();
                ctx.applied(lua::apply_monitors(&ctx.settings.borrow()));
            }
        };
        {
            let ctx = ctx.clone();
            let relayout = relayout.clone();
            resolution.connect_selected_notify(move |row| {
                let Some((w, h, r)) = modes.get(row.selected() as usize).and_then(|s| parse_mode(s)) else { return };
                {
                    let mut settings = ctx.settings.borrow_mut();
                    let m = &mut settings.monitors[index];
                    (m.width, m.height, m.refresh) = (w, h, r);
                }
                relayout();
            });
        }
        {
            let ctx = ctx.clone();
            let relayout = relayout.clone();
            on_value(&scale, move |v| {
                ctx.settings.borrow_mut().monitors[index].scale = v;
                relayout();
            });
        }
        {
            let ctx = ctx.clone();
            rotation.connect_selected_notify(move |row| {
                ctx.settings.borrow_mut().monitors[index].transform = row.selected() as i32;
                relayout();
            });
        }

        let vrr = combo("Variable refresh rate", "Smoother games on screens that support it", VRR, &m.vrr.to_string());
        {
            let ctx = ctx.clone();
            on_selected(&vrr, move |i| {
                ctx.settings.borrow_mut().monitors[index].vrr = VRR[i].0.parse().unwrap_or(-1);
                ctx.applied(lua::apply_monitors(&ctx.settings.borrow()));
            });
        }

        group.add(&resolution);
        group.add(&scale);
        group.add(&rotation);
        group.add(&vrr);
        page.add(&group);
    }

    if ctx.shell.available() {
        let external = super::group("Brightness", None);
        external.add(&shell_switch(
            ctx,
            "Control external screens' brightness",
            "Over the screen's cable (DDC/CI). Their sliders show up in the Displays tile of the top-right menu.",
            &["brightness", "enable_ddcutil"],
            false,
        ));
        page.add(&external);
    }

    if count == 0 {
        let empty = adw::PreferencesGroup::new();
        empty.set_title("No screens found");
        empty.set_description(Some("Run this app inside a Hyprland session."));
        page.add(&empty);
    }
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(name: &str, x: i32, y: i32, w: i32, h: i32) -> MonitorCfg {
        MonitorCfg {
            name: name.into(),
            description: String::new(),
            width: w,
            height: h,
            refresh: 60.0,
            x,
            y,
            scale: 1.0,
            transform: 0,
            enabled: true,
            mirror: String::new(),
            vrr: -1,
            modes: vec![],
        }
    }

    #[test]
    fn snaps_dropped_screen_to_the_left_edge() {
        // Laptop at 0,0; external dropped roughly to its left, overlapping a bit.
        let mut ms = vec![mon("eDP-1", 0, 0, 1800, 1125), mon("HDMI-A-1", -1700, 10, 1920, 1080)];
        snap(&mut ms, 1);
        assert_eq!((ms[1].x, ms[1].y), (0, 0));
        assert_eq!((ms[0].x, ms[0].y), (1920, 0));
    }

    #[test]
    fn repack_keeps_left_to_right_order() {
        let mut ms = vec![mon("eDP-1", 1920, 0, 1800, 1125), mon("HDMI-A-1", 0, 0, 2560, 1440)];
        repack(&mut ms);
        assert_eq!(ms[1].x, 0);
        assert_eq!(ms[0].x, 2560);
    }

    #[test]
    fn parses_hyprland_modes() {
        assert_eq!(parse_mode("1920x1080@60.00Hz"), Some((1920, 1080, 60.0)));
        assert_eq!(parse_mode("2880x1800@120.00Hz"), Some((2880, 1800, 120.0)));
    }
}
