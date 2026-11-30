//! Running system tools (nmcli, bluetoothctl, lpstat…) without blocking the UI.

use std::process::Command;

pub fn run_str(program: &str, args: &[&str]) -> Result<String, String> {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    run(program, &args)
}

pub fn run(program: &str, args: &[String]) -> Result<String, String> {
    let out = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() {
        Ok(stdout)
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let msg = if stderr.is_empty() { stdout.trim().to_string() } else { stderr };
        Err(clean_error(&msg))
    }
}

/// Runs a command on a worker thread and hands the result back on the main thread.
pub fn spawn<F>(program: &str, args: &[&str], done: F)
where
    F: FnOnce(Result<String, String>) + 'static,
{
    let program = program.to_string();
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    gtk::glib::spawn_future_local(async move {
        let result = gtk::gio::spawn_blocking(move || run(&program, &args))
            .await
            .unwrap_or_else(|_| Err("command crashed".into()));
        done(result);
    });
}

/// Runs arbitrary blocking work (usually several commands) off the main thread.
pub fn bg<T, W, F>(work: W, done: F)
where
    T: Send + 'static,
    W: FnOnce() -> T + Send + 'static,
    F: FnOnce(T) + 'static,
{
    gtk::glib::spawn_future_local(async move {
        if let Ok(value) = gtk::gio::spawn_blocking(work).await {
            done(value);
        }
    });
}

/// Starts a GUI tool and forgets about it.
pub fn launch(program: &str, args: &[&str]) -> Result<(), String> {
    Command::new(program)
        .args(args)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("{program}: {e}"))
}

/// Opens a terminal window running `script` (for things that ask for a password), then waits
/// for Enter so the output can be read.
pub fn run_in_terminal(title: &str, script: &str) -> Result<(), String> {
    let script = format!("{script}; echo; read -rp 'Done. Press Enter to close… '");
    let title_eq = format!("--title={title}");
    let terms: Vec<(&str, Vec<&str>)> = vec![
        ("kitty", vec!["--title", title, "--", "bash", "-lc"]),
        ("foot", vec![title_eq.as_str(), "bash", "-lc"]),
        ("ghostty", vec!["-e", "bash", "-lc"]),
        ("alacritty", vec!["--title", title, "-e", "bash", "-lc"]),
        ("wezterm", vec!["start", "--", "bash", "-lc"]),
        ("ptyxis", vec!["--new-window", "--", "bash", "-lc"]),
        ("gnome-terminal", vec!["--", "bash", "-lc"]),
        ("konsole", vec!["-e", "bash", "-lc"]),
        ("xterm", vec!["-e", "bash", "-lc"]),
    ];
    let (term, args) = terms.iter().find(|(t, _)| exists(t)).ok_or("no terminal app found")?;
    let mut all: Vec<&str> = args.clone();
    all.push(&script);
    launch(term, &all)
}

pub fn exists(program: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
        .unwrap_or(false)
}

/// Keeps the first useful line of a tool's error output.
fn clean_error(msg: &str) -> String {
    msg.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("failed")
        .trim_start_matches("Error: ")
        .to_string()
}

/// Splits one line of `nmcli -t` output, honouring `\:` and `\\` escapes.
pub fn split_terse(line: &str) -> Vec<String> {
    let mut fields = vec![String::new()];
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(next) = chars.next() {
                    fields.last_mut().unwrap().push(next);
                }
            }
            ':' => fields.push(String::new()),
            _ => fields.last_mut().unwrap().push(c),
        }
    }
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terse_split_handles_escaped_colons() {
        assert_eq!(split_terse(r"*:My\:Net:80:WPA2"), vec!["*", "My:Net", "80", "WPA2"]);
        assert_eq!(split_terse(":Cafe::"), vec!["", "Cafe", "", ""]);
    }

    #[test]
    fn errors_keep_the_first_line() {
        assert_eq!(clean_error("Error: Connection activation failed.\nmore"), "Connection activation failed.");
    }
}
