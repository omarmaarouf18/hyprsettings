//! Reads keyboard shortcuts from `hyprland.lua` (what each one does) and from Hyprland itself
//! (`hyprctl binds -j`, which knows every shortcut but not what it does in Lua configs).

use crate::hypr::lua_str;
use serde::Deserialize;
use std::collections::BTreeMap;

pub const MOD_SHIFT: u32 = 1;
pub const MOD_CTRL: u32 = 4;
pub const MOD_ALT: u32 = 8;
pub const MOD_SUPER: u32 = 64;

#[derive(Debug, Clone, Deserialize, Default)]
pub struct LiveBind {
    #[serde(default)]
    pub modmask: u32,
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub keycode: u32,
    #[serde(default)]
    pub mouse: bool,
    #[serde(default)]
    pub submap: String,
    #[serde(default)]
    pub has_description: bool,
    #[serde(default)]
    pub description: String,
}

impl LiveBind {
    pub fn key_name(&self) -> String {
        if !self.key.is_empty() {
            self.key.clone()
        } else if self.keycode != 0 {
            format!("code:{}", self.keycode)
        } else {
            String::new()
        }
    }

    /// "SUPER + SHIFT + Q", in Hyprland's usual order.
    pub fn display_key(&self) -> String {
        let mut parts: Vec<String> = mods_of(self.modmask).into_iter().map(str::to_string).collect();
        parts.push(self.key_name());
        parts.join(" + ")
    }
}

pub fn mods_of(mask: u32) -> Vec<&'static str> {
    let mut out = Vec::new();
    for (bit, name) in [(MOD_SUPER, "SUPER"), (MOD_CTRL, "CTRL"), (MOD_ALT, "ALT"), (MOD_SHIFT, "SHIFT")] {
        if mask & bit != 0 {
            out.push(name);
        }
    }
    out
}

pub fn parse_live(json: &str) -> Vec<LiveBind> {
    serde_json::from_str(json).unwrap_or_default()
}

/// Lower-cased, alias-free, order-free form used to compare shortcuts.
pub fn normalize(keys: &str) -> String {
    let mut parts: Vec<String> = keys
        .split('+')
        .map(|p| p.trim().to_ascii_lowercase())
        .filter(|p| !p.is_empty())
        .collect();
    let key = parts.pop().unwrap_or_default();
    let mut mods: Vec<String> = parts
        .into_iter()
        .map(|m| match m.as_str() {
            "control" | "ctrl" => "ctrl".to_string(),
            "win" | "mod4" | "logo" | "meta" | "super" => "super".to_string(),
            "mod1" | "alt" => "alt".to_string(),
            other => other.to_string(),
        })
        .collect();
    mods.sort();
    mods.dedup();
    mods.push(key);
    mods.join("+")
}

#[derive(Debug, Clone, PartialEq)]
pub enum KeySpec {
    /// Fully known, e.g. "SUPER + Q".
    Static(String),
    /// Built in a loop, e.g. `mainMod .. " + " .. i` → ["SUPER + ", *].
    Pattern(Vec<Option<String>>),
}

#[derive(Debug, Clone)]
pub struct SrcBind {
    pub keys: KeySpec,
    /// The action expression with known string locals filled in.
    pub action: String,
    /// The action only uses `hl.*` and literals, so it can be re-bound from another file.
    pub portable: bool,
    pub label: String,
}

impl SrcBind {
    pub fn matches(&self, display_key: &str) -> bool {
        match &self.keys {
            KeySpec::Static(k) => normalize(k) == normalize(display_key),
            KeySpec::Pattern(parts) => pattern_matches(parts, display_key),
        }
    }
}

fn pattern_matches(parts: &[Option<String>], key: &str) -> bool {
    // Glob match with wildcards for unknown pieces, ignoring case and spaces.
    let squash = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
    let text = squash(key);
    let pieces: Vec<Option<String>> = parts.iter().map(|p| p.as_ref().map(|s| squash(s))).collect();
    fn go(pieces: &[Option<String>], text: &str) -> bool {
        match pieces.split_first() {
            None => text.is_empty(),
            Some((Some(lit), rest)) => text.strip_prefix(lit.as_str()).is_some_and(|t| go(rest, t)),
            // A wildcard is one key name: it never swallows a "+".
            Some((None, rest)) => (1..=text.len()).any(|i| text.is_char_boundary(i) && !text[..i].contains('+') && go(rest, &text[i..])),
        }
    }
    go(&pieces, &text)
}

// ── A tiny Lua scanner: enough for `hl.bind(...)` calls and string locals ─────

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Str(String),
    Ident(String),
    Concat,
    Other(char),
}

/// Skips comments and returns the source with comments blanked out (strings kept).
fn strip_comments(src: &str) -> String {
    let b: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == '"' || c == '\'' {
            let q = c;
            out.push(c);
            i += 1;
            while i < b.len() && b[i] != q {
                if b[i] == '\\' && i + 1 < b.len() {
                    out.push(b[i]);
                    i += 1;
                }
                out.push(b[i]);
                i += 1;
            }
            if i < b.len() {
                out.push(b[i]);
                i += 1;
            }
        } else if c == '[' && b.get(i + 1) == Some(&'[') {
            while i < b.len() && !(b[i] == ']' && b.get(i + 1) == Some(&']')) {
                out.push(b[i]);
                i += 1;
            }
            out.push_str("]]");
            i += 2;
        } else if c == '-' && b.get(i + 1) == Some(&'-') {
            if b.get(i + 2) == Some(&'[') && b.get(i + 3) == Some(&'[') {
                while i < b.len() && !(b[i] == ']' && b.get(i + 1) == Some(&']')) {
                    out.push(if b[i] == '\n' { '\n' } else { ' ' });
                    i += 1;
                }
                i += 2;
            } else {
                while i < b.len() && b[i] != '\n' {
                    i += 1;
                }
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

fn tokenize(src: &str) -> Vec<Tok> {
    let b: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '"' || c == '\'' {
            let q = c;
            let mut s = String::new();
            i += 1;
            while i < b.len() && b[i] != q {
                if b[i] == '\\' && i + 1 < b.len() {
                    i += 1;
                    s.push(match b[i] {
                        'n' => '\n',
                        't' => '\t',
                        other => other,
                    });
                } else {
                    s.push(b[i]);
                }
                i += 1;
            }
            i += 1;
            out.push(Tok::Str(s));
        } else if c == '[' && b.get(i + 1) == Some(&'[') {
            let mut s = String::new();
            i += 2;
            while i < b.len() && !(b[i] == ']' && b.get(i + 1) == Some(&']')) {
                s.push(b[i]);
                i += 1;
            }
            i += 2;
            out.push(Tok::Str(s.trim_start_matches('\n').to_string()));
        } else if c == '.' && b.get(i + 1) == Some(&'.') {
            out.push(Tok::Concat);
            i += 2;
        } else if c.is_alphabetic() || c == '_' {
            let mut s = String::new();
            while i < b.len() && (b[i].is_alphanumeric() || b[i] == '_') {
                s.push(b[i]);
                i += 1;
            }
            out.push(Tok::Ident(s));
        } else {
            out.push(Tok::Other(c));
            i += 1;
        }
    }
    out
}

/// `local name = "value"` (or `name = "value"`) at the top level of the file.
pub fn string_locals(src: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in strip_comments(src).lines() {
        let t = line.trim().strip_prefix("local ").unwrap_or(line.trim());
        let toks = tokenize(t);
        if let [Tok::Ident(name), Tok::Other('='), Tok::Str(value)] = toks.as_slice() {
            map.insert(name.clone(), value.clone());
        }
    }
    map
}

/// Byte ranges of the argument list of each `hl.bind(` call.
fn bind_calls(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = src;
    while let Some(pos) = rest.find("hl.bind(") {
        let before = rest[..pos].chars().last();
        let after = &rest[pos + "hl.bind(".len()..];
        if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.') {
            rest = after;
            continue;
        }
        let mut depth = 1;
        let mut end = None;
        let mut quote: Option<char> = None;
        let mut prev = '\0';
        for (i, c) in after.char_indices() {
            match quote {
                Some(q) => {
                    if c == q && prev != '\\' {
                        quote = None;
                    }
                }
                None => match c {
                    '"' | '\'' => quote = Some(c),
                    '(' | '{' => depth += 1,
                    ')' | '}' => {
                        depth -= 1;
                        if depth == 0 {
                            end = Some(i);
                            break;
                        }
                    }
                    _ => {}
                },
            }
            prev = c;
        }
        let Some(end) = end else { break };
        out.push(after[..end].to_string());
        rest = &after[end..];
    }
    out
}

/// Splits on commas that are not nested inside (), {} or strings.
fn split_args(args: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut depth = 0;
    let mut quote: Option<char> = None;
    let mut prev = '\0';
    for c in args.chars() {
        match quote {
            Some(q) => {
                out.last_mut().unwrap().push(c);
                if c == q && prev != '\\' {
                    quote = None;
                }
            }
            None => match c {
                '"' | '\'' => {
                    quote = Some(c);
                    out.last_mut().unwrap().push(c);
                }
                '(' | '{' | '[' => {
                    depth += 1;
                    out.last_mut().unwrap().push(c);
                }
                ')' | '}' | ']' => {
                    depth -= 1;
                    out.last_mut().unwrap().push(c);
                }
                ',' if depth == 0 => out.push(String::new()),
                _ => out.last_mut().unwrap().push(c),
            },
        }
        prev = c;
    }
    out.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

fn key_spec(expr: &str, locals: &BTreeMap<String, String>) -> KeySpec {
    let mut parts: Vec<Option<String>> = Vec::new();
    for tok in tokenize(expr) {
        let piece = match tok {
            Tok::Concat => continue,
            Tok::Str(s) => Some(s),
            Tok::Ident(name) => locals.get(&name).cloned(),
            Tok::Other(_) => None,
        };
        match (piece, parts.last_mut()) {
            (Some(s), Some(Some(prev))) => prev.push_str(&s),
            (p, _) => parts.push(p),
        }
    }
    match parts.as_slice() {
        [Some(s)] => KeySpec::Static(s.clone()),
        _ => KeySpec::Pattern(parts),
    }
}

const LUA_WORDS: &[&str] = &["hl", "true", "false", "nil", "and", "or", "not", "function", "end", "return", "if", "then", "else"];

/// Fills in string locals and reports whether anything unknown is left.
fn portable_action(expr: &str, locals: &BTreeMap<String, String>) -> (String, bool) {
    let chars: Vec<char> = expr.chars().collect();
    let mut out = String::new();
    let mut portable = true;
    let mut i = 0;
    let mut quote: Option<char> = None;
    while i < chars.len() {
        let c = chars[i];
        if let Some(q) = quote {
            out.push(c);
            if c == '\\' && i + 1 < chars.len() {
                out.push(chars[i + 1]);
                i += 2;
                continue;
            }
            if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if c == '"' || c == '\'' {
            quote = Some(c);
            out.push(c);
            i += 1;
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let prev = out.trim_end().chars().last();
            let next = chars[i..].iter().find(|c| !c.is_whitespace()).copied();
            let next2 = chars[i..].iter().filter(|c| !c.is_whitespace()).nth(1).copied();
            let is_field = prev == Some('.') || prev == Some(':');
            let is_table_key = next == Some('=') && next2 != Some('=');
            if is_field || is_table_key || LUA_WORDS.contains(&word.as_str()) {
                out.push_str(&word);
            } else if let Some(v) = locals.get(&word) {
                out.push_str(&lua_str(v));
            } else {
                out.push_str(&word);
                portable = false;
            }
            continue;
        }
        out.push(c);
        i += 1;
    }
    (out, portable)
}

/// "Run firefox", "Window: close", "Desktop: panel-toggle launcher".
pub fn describe(action: &str) -> String {
    let toks = tokenize(action);
    let idents: Vec<&str> = toks.iter().filter_map(|t| if let Tok::Ident(s) = t { Some(s.as_str()) } else { None }).collect();
    let strings: Vec<&str> = toks.iter().filter_map(|t| if let Tok::Str(s) = t { Some(s.as_str()) } else { None }).collect();
    if idents.contains(&"exec_cmd") || idents.contains(&"exec_raw") {
        let command = strings.concat();
        if let Some((_, rest)) = command.split_once(" msg ") {
            return format!("Desktop: {}", rest.trim().replace('-', " "));
        }
        let program = command.split_whitespace().next().unwrap_or("").rsplit('/').next().unwrap_or("");
        return if command.is_empty() { "Run a command".into() } else { format!("Open {}", if program.is_empty() { &command } else { program }) };
    }
    // hl.dsp.window.close() → "Window close"; hl.dsp.focus({ workspace = 1 }) → "Focus workspace 1"
    let path: Vec<&str> = idents.iter().copied().skip_while(|w| *w == "hl" || *w == "dsp").take_while(|w| *w != "function").collect();
    let head_len = path.first().map(|_| ()).and_then(|_| action.find('(')).unwrap_or(action.len());
    let head: Vec<String> = action[..head_len]
        .split('.')
        .map(str::trim)
        .filter(|w| !w.is_empty() && *w != "hl" && *w != "dsp")
        .map(|w| w.replace('_', " "))
        .collect();
    let args: String = action[head_len..]
        .chars()
        .map(|c| if "(){}\"',=".contains(c) { ' ' } else { c })
        .collect();
    let mut words: Vec<String> = head;
    for w in args.split_whitespace() {
        let w = if w.len() <= 3 && w.chars().all(|c| c.is_ascii_lowercase()) && !["up", "down", "l", "r", "u", "d"].contains(&w) { "N" } else { w };
        words.push(w.replace('_', " "));
    }
    let _ = path;
    let text = words.join(" ");
    let mut chars = text.chars();
    match chars.next() {
        Some(f) => f.to_uppercase().collect::<String>() + chars.as_str(),
        None => "Custom action".into(),
    }
}

pub fn parse_source(src: &str) -> Vec<SrcBind> {
    let locals = string_locals(src);
    let clean = strip_comments(src);
    bind_calls(&clean)
        .into_iter()
        .filter_map(|args| {
            let args = split_args(&args);
            let keys = key_spec(args.first()?, &locals);
            let raw_action = args.get(1)?.clone();
            let (action, portable) = portable_action(&raw_action, &locals);
            let label = describe(&action);
            Some(SrcBind { keys, action, portable, label })
        })
        .collect()
}

/// Friendly "Super + Shift + Q" for display.
pub fn pretty(keys: &str) -> String {
    keys.split('+')
        .map(|p| {
            let p = p.trim();
            match p.to_ascii_uppercase().as_str() {
                "SUPER" | "WIN" | "MOD4" | "LOGO" => "Super".to_string(),
                "CTRL" | "CONTROL" => "Ctrl".to_string(),
                "ALT" => "Alt".to_string(),
                "SHIFT" => "Shift".to_string(),
                "RETURN" => "Enter".to_string(),
                "MOUSE:272" => "Left click".to_string(),
                "MOUSE:273" => "Right click".to_string(),
                "MOUSE:274" => "Middle click".to_string(),
                "MOUSE_DOWN" => "Scroll down".to_string(),
                "MOUSE_UP" => "Scroll up".to_string(),
                _ if p.chars().count() == 1 => p.to_uppercase(),
                _ => {
                    let mut c = p.chars();
                    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = r#"
local mainMod = "SUPER"
local terminal = "kitty"
local menu = "noctalia msg panel-toggle launcher"
-- hl.bind(mainMod .. " + Z", hl.dsp.exec_cmd("commented"))
hl.bind(mainMod .. " + Return", hl.dsp.exec_cmd(terminal))
hl.bind(mainMod .. " + Q", hl.dsp.window.close())
hl.bind("SUPER + SPACE", hl.dsp.exec_cmd(menu), { description = "Launcher" })
for i = 1, 10 do
    local key = i % 10
    hl.bind(mainMod .. " + " .. key, hl.dsp.focus({ workspace = i }))
end
hl.bind(mainMod .. " + mouse:272", hl.dsp.window.drag(), { mouse = true })
"#;

    #[test]
    fn source_binds_resolve_locals() {
        let binds = parse_source(SRC);
        assert_eq!(binds.len(), 5);
        assert_eq!(binds[0].keys, KeySpec::Static("SUPER + Return".into()));
        assert_eq!(binds[0].action, "hl.dsp.exec_cmd(\"kitty\")");
        assert!(binds[0].portable);
        assert_eq!(binds[0].label, "Open kitty");
        assert_eq!(binds[1].label, "Window close");
        assert_eq!(binds[2].label, "Desktop: panel toggle launcher");
        assert!(!binds[3].portable, "uses the loop variable");
        assert!(binds[3].matches("SUPER + 3"));
        assert!(!binds[3].matches("SUPER + SHIFT + 3"));
    }

    #[test]
    fn live_binds_compare_regardless_of_order_and_aliases() {
        let live = parse_live(r#"[{"modmask":65,"key":"Q","keycode":0,"mouse":false,"submap":""}]"#);
        assert_eq!(live[0].display_key(), "SUPER + SHIFT + Q");
        assert_eq!(normalize("shift + super + q"), normalize("SUPER + SHIFT + Q"));
        assert_eq!(normalize("CONTROL + x"), normalize("CTRL + X"));
        assert_eq!(pretty("SUPER + SHIFT + return"), "Super + Shift + Enter");
    }
}
