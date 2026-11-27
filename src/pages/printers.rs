//! Printers through CUPS (`lpstat`, `lp`, `lpoptions`, `cancel`, `lpadmin`).

use super::{group, icon_button, status_row, text_button, Ctx, Dynamic};
use crate::cmd;
use adw::prelude::*;
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq)]
pub struct Printer {
    pub name: String,
    pub state: String,
    pub default: bool,
    pub jobs: usize,
}

#[derive(Debug, Default)]
struct State {
    error: Option<String>,
    printers: Vec<Printer>,
}

/// Parses `lpstat -p` ("printer NAME is idle.  enabled since …"), `lpstat -d`
/// and `lpstat -o` ("NAME-12 user 1024 date").
pub fn parse(printers: &str, default: &str, jobs: &str) -> Vec<Printer> {
    let default_name = default
        .lines()
        .find_map(|l| l.split_once("destination: ").map(|(_, n)| n.trim().to_string()))
        .unwrap_or_default();
    printers
        .lines()
        .filter_map(|l| l.strip_prefix("printer "))
        .filter_map(|rest| {
            let (name, tail) = rest.split_once(' ')?;
            let state = if tail.contains("disabled") {
                "Paused"
            } else if tail.contains("now printing") {
                "Printing"
            } else {
                "Ready"
            };
            let prefix = format!("{name}-");
            Some(Printer {
                name: name.to_string(),
                state: state.to_string(),
                default: name == default_name,
                jobs: jobs.lines().filter(|j| j.starts_with(&prefix)).count(),
            })
        })
        .collect()
}

fn gather() -> State {
    if !cmd::exists("lpstat") {
        return State { error: Some("CUPS is not installed.".into()), ..Default::default() };
    }
    let printers = match cmd::run_str("lpstat", &["-p"]) {
        Ok(p) => p,
        // "No destinations added." is reported as an error.
        Err(e) if e.contains("No destinations") => String::new(),
        Err(e) => return State { error: Some(format!("Printing service is not available: {e}")), ..Default::default() },
    };
    let default = cmd::run_str("lpstat", &["-d"]).unwrap_or_default();
    let jobs = cmd::run_str("lpstat", &["-o"]).unwrap_or_default();
    State { error: None, printers: parse(&printers, &default, &jobs) }
}

fn done(ctx: &Ctx, dynp: &Rc<Dynamic>, ok: String) -> impl FnOnce(Result<String, String>) + 'static {
    let (ctx, dynp) = (ctx.clone(), dynp.clone());
    move |result| {
        match result {
            Ok(_) => ctx.toast(&ok),
            Err(e) => ctx.toast(&e),
        }
        refresh(&ctx, &dynp);
    }
}

fn render(ctx: &Ctx, dynp: &Rc<Dynamic>, st: State) -> Vec<adw::PreferencesGroup> {
    if let Some(error) = st.error {
        return vec![group("Printers", Some(&error))];
    }
    let printers = group(
        "Printers",
        if st.printers.is_empty() { Some("No printers yet. Network printers usually show up on their own.") } else { None },
    );
    let add = text_button("Add printer…");
    {
        let ctx = ctx.clone();
        add.connect_clicked(move |_| {
            if !cmd::exists("system-config-printer") {
                ctx.toast("Install it first: sudo dnf install system-config-printer");
                return;
            }
            if let Err(e) = cmd::launch("system-config-printer", &[]) {
                ctx.toast(&e);
            }
        });
    }
    printers.set_header_suffix(Some(&add));

    for p in &st.printers {
        let mut subtitle = p.state.clone();
        if p.default {
            subtitle.push_str(" · Default");
        }
        if p.jobs > 0 {
            subtitle.push_str(&format!(" · {} in queue", p.jobs));
        }
        let row = status_row(&p.name, &subtitle);
        row.add_prefix(&gtk::Image::from_icon_name("printer-symbolic"));

        if !p.default {
            let make_default = text_button("Make default");
            let (ctx, dynp, name) = (ctx.clone(), dynp.clone(), p.name.clone());
            make_default.connect_clicked(move |_| {
                cmd::spawn("lpoptions", &["-d", &name], done(&ctx, &dynp, format!("{name} is now the default")));
            });
            row.add_suffix(&make_default);
        }
        let test = icon_button("document-print-symbolic", "Print a test page");
        {
            let (ctx, dynp, name) = (ctx.clone(), dynp.clone(), p.name.clone());
            test.connect_clicked(move |_| {
                cmd::spawn(
                    "lp",
                    &["-d", &name, "/usr/share/cups/data/testprint"],
                    done(&ctx, &dynp, format!("Test page sent to {name}")),
                );
            });
        }
        row.add_suffix(&test);
        if p.jobs > 0 {
            let cancel = icon_button("edit-clear-all-symbolic", "Cancel all jobs");
            let (ctx, dynp, name) = (ctx.clone(), dynp.clone(), p.name.clone());
            cancel.connect_clicked(move |_| {
                cmd::spawn("cancel", &["-a", &name], done(&ctx, &dynp, format!("Cleared the queue on {name}")));
            });
            row.add_suffix(&cancel);
        }
        let remove = icon_button("user-trash-symbolic", "Remove printer");
        {
            let (ctx, dynp, name) = (ctx.clone(), dynp.clone(), p.name.clone());
            remove.connect_clicked(move |_| {
                // Removing a queue needs admin rights; pkexec shows the password prompt.
                cmd::spawn("pkexec", &["lpadmin", "-x", &name], done(&ctx, &dynp, format!("Removed {name}")));
            });
        }
        row.add_suffix(&remove);
        printers.add(&row);
    }
    vec![printers]
}

fn refresh(ctx: &Ctx, dynp: &Rc<Dynamic>) {
    if !dynp.begin() {
        return;
    }
    let (ctx, dynp) = (ctx.clone(), dynp.clone());
    cmd::bg(gather, move |st| {
        let groups = render(&ctx, &dynp, st);
        dynp.replace(groups);
        if dynp.finish() {
            refresh(&ctx, &dynp);
        }
    });
}

pub fn build(ctx: &Ctx) -> adw::PreferencesPage {
    let dynp = Dynamic::new();
    let (c, d) = (ctx.clone(), dynp.clone());
    dynp.auto_refresh(15, Rc::new(move || refresh(&c, &d)));
    refresh(ctx, &dynp);
    dynp.page.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cups_status() {
        let p = "printer HP_LaserJet is idle.  enabled since Fri 27 Nov\nprinter Office now printing Office-12.  enabled since Fri\nprinter Old disabled since Mon -\n";
        let d = "system default destination: Office\n";
        let j = "Office-12 omar 1024 Fri\nOffice-13 omar 2048 Fri\n";
        let list = parse(p, d, j);
        assert_eq!(list.len(), 3);
        assert_eq!((list[0].state.as_str(), list[0].default, list[0].jobs), ("Ready", false, 0));
        assert_eq!((list[1].state.as_str(), list[1].default, list[1].jobs), ("Printing", true, 2));
        assert_eq!(list[2].state, "Paused");
    }
}
