//! Normal-mode key parser: counts (`5j`), multi-key sequences (`gg`, `dd`, `cw`),
//! driven by a [`Keymap`] that config can override per action.

use std::collections::HashMap;

use anyhow::{Result, bail};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Left(usize),
    Right(usize),
    Down(usize),
    Up(usize),
    Top,
    /// `G` jumps to the last card, `5G` to the 5th.
    Goto(Option<usize>),
    HalfPageDown,
    HalfPageUp,
    Open,
    /// `Esc`: close / go back.
    Back,
    /// `q`: like `Back`, but quits from the board picker.
    Close,
    Quit,
    NewBelow,
    NewAbove,
    /// `A`: new list after the current one.
    NewList,
    /// `r`: edit the card name.
    Rename,
    /// `cw` / `cc`: replace the card name.
    Change,
    EditDesc,
    Archive,
    /// `D`: delete the card permanently (asks first).
    Delete,
    /// `X`: archive the current list (asks first).
    ArchiveList,
    Undo,
    MoveLeft,
    MoveRight,
    MoveDown(usize),
    MoveUp(usize),
    Search,
    NextMatch,
    PrevMatch,
    Command,
    Help,
    Refresh,
}

/// A bindable action: its config name, default keys, and how to build it from a count.
pub struct ActionDef {
    pub name: &'static str,
    keys: &'static [&'static str],
    build: fn(Option<usize>) -> Action,
}

const fn def(
    name: &'static str,
    keys: &'static [&'static str],
    build: fn(Option<usize>) -> Action,
) -> ActionDef {
    ActionDef { name, keys, build }
}

/// Every rebindable action. `Esc` is not one of them: it always cancels.
static ACTIONS: &[ActionDef] = &[
    def("left", &["h", "left"], |n| Action::Left(n.unwrap_or(1))),
    def("right", &["l", "right"], |n| Action::Right(n.unwrap_or(1))),
    def("down", &["j", "down"], |n| Action::Down(n.unwrap_or(1))),
    def("up", &["k", "up"], |n| Action::Up(n.unwrap_or(1))),
    def("top", &["gg"], |_| Action::Top),
    def("goto", &["G"], Action::Goto),
    def("half_page_down", &["ctrl-d"], |_| Action::HalfPageDown),
    def("half_page_up", &["ctrl-u"], |_| Action::HalfPageUp),
    def("open", &["enter", "ctrl-m"], |_| Action::Open),
    def("back", &[], |_| Action::Back),
    def("close", &["q"], |_| Action::Close),
    def("quit", &["ctrl-c"], |_| Action::Quit),
    def("new_below", &["o"], |_| Action::NewBelow),
    def("new_above", &["O"], |_| Action::NewAbove),
    def("new_list", &["A"], |_| Action::NewList),
    def("rename", &["r"], |_| Action::Rename),
    def("change", &["cw", "cc"], |_| Action::Change),
    def("edit_desc", &["e"], |_| Action::EditDesc),
    def("archive", &["dd"], |_| Action::Archive),
    def("delete", &["D"], |_| Action::Delete),
    def("archive_list", &["X"], |_| Action::ArchiveList),
    def("undo", &["u"], |_| Action::Undo),
    def("move_left", &["H"], |_| Action::MoveLeft),
    def("move_right", &["L"], |_| Action::MoveRight),
    def("move_down", &["J"], |n| Action::MoveDown(n.unwrap_or(1))),
    def("move_up", &["K"], |n| Action::MoveUp(n.unwrap_or(1))),
    def("search", &["/"], |_| Action::Search),
    def("next_match", &["n"], |_| Action::NextMatch),
    def("prev_match", &["N"], |_| Action::PrevMatch),
    def("command", &[":"], |_| Action::Command),
    def("help", &["?"], |_| Action::Help),
    def("refresh", &["R", "ctrl-r"], |_| Action::Refresh),
];

/// One key press; only Ctrl is tracked (Shift is already in the char's case).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stroke {
    code: KeyCode,
    ctrl: bool,
}

impl Stroke {
    fn from_event(key: KeyEvent) -> Self {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let code = match key.code {
            // Some terminals report these as Ctrl combos; fold them into the
            // plain keys, as `parse_named` does for the config side.
            KeyCode::Char('m' | 'M') if ctrl => return Stroke::plain(KeyCode::Enter),
            KeyCode::Char('i' | 'I') if ctrl => return Stroke::plain(KeyCode::Tab),
            KeyCode::Char(c) if ctrl => KeyCode::Char(c.to_ascii_lowercase()),
            other => other,
        };
        Stroke { code, ctrl }
    }

    fn plain(code: KeyCode) -> Self {
        Stroke { code, ctrl: false }
    }

    /// A named key (`enter`, `left`, `ctrl-d`, ...), or `None` for anything else.
    fn parse_named(token: &str) -> Option<Self> {
        let t = token.to_ascii_lowercase();
        if let Some(rest) = t.strip_prefix("ctrl-").or_else(|| t.strip_prefix("ctrl+")) {
            let mut chars = rest.chars();
            return match (chars.next(), chars.next()) {
                // Terminals send these as the plain keys, never as Ctrl combos.
                (Some('m'), None) => Some(Stroke::plain(KeyCode::Enter)),
                (Some('i'), None) => Some(Stroke::plain(KeyCode::Tab)),
                (Some(c), None) => Some(Stroke {
                    code: KeyCode::Char(c),
                    ctrl: true,
                }),
                _ => None,
            };
        }
        let code = match t.as_str() {
            "enter" | "return" => KeyCode::Enter,
            "space" => KeyCode::Char(' '),
            "tab" => KeyCode::Tab,
            "backspace" => KeyCode::Backspace,
            "delete" => KeyCode::Delete,
            "left" => KeyCode::Left,
            "right" => KeyCode::Right,
            "up" => KeyCode::Up,
            "down" => KeyCode::Down,
            "home" => KeyCode::Home,
            "end" => KeyCode::End,
            "pageup" => KeyCode::PageUp,
            "pagedown" => KeyCode::PageDown,
            _ => return None,
        };
        Some(Stroke::plain(code))
    }

    fn is_arrow(self) -> bool {
        matches!(
            self.code,
            KeyCode::Left | KeyCode::Right | KeyCode::Up | KeyCode::Down
        )
    }
}

/// Parses `"j"`, `"gg"`, `"ctrl-d"`, `"enter"`, or space-separated mixes like `"g enter"`.
fn parse_keys(spec: &str) -> Result<Vec<Stroke>> {
    let mut out = Vec::new();
    for token in spec.split_whitespace() {
        if token.eq_ignore_ascii_case("esc") || token.eq_ignore_ascii_case("escape") {
            bail!("`Esc` always cancels and can't be bound");
        }
        match Stroke::parse_named(token) {
            Some(s) => out.push(s),
            None if {
                let t = token.to_ascii_lowercase();
                t.starts_with("ctrl-") || t.starts_with("ctrl+")
            } =>
            {
                bail!("unknown key `{token}` (Ctrl combos take one character, e.g. ctrl-d)")
            }
            None => out.extend(token.chars().map(|c| Stroke::plain(KeyCode::Char(c)))),
        }
    }
    if out.is_empty() {
        bail!("empty key binding");
    }
    Ok(out)
}

fn format_stroke(s: Stroke) -> String {
    let base = match s.code {
        KeyCode::Char(' ') => "Space".to_string(),
        KeyCode::Char(c) => c.to_string(),
        KeyCode::Enter => "Enter".into(),
        KeyCode::Tab => "Tab".into(),
        KeyCode::Backspace => "Backspace".into(),
        KeyCode::Delete => "Del".into(),
        KeyCode::Left => "←".into(),
        KeyCode::Right => "→".into(),
        KeyCode::Up => "↑".into(),
        KeyCode::Down => "↓".into(),
        KeyCode::Home => "Home".into(),
        KeyCode::End => "End".into(),
        KeyCode::PageUp => "PgUp".into(),
        KeyCode::PageDown => "PgDn".into(),
        _ => "?".into(),
    };
    if s.ctrl { format!("Ctrl-{base}") } else { base }
}

fn format_strokes(seq: &[Stroke]) -> String {
    let plain = seq
        .iter()
        .all(|s| !s.ctrl && matches!(s.code, KeyCode::Char(c) if c != ' '));
    let parts: Vec<String> = seq.iter().copied().map(format_stroke).collect();
    parts.join(if plain { "" } else { " " })
}

enum Lookup {
    Exact(&'static ActionDef),
    Prefix,
    Miss,
}

/// Key sequences bound to actions: the defaults with the config's `[keys]` applied.
#[derive(Debug, Clone)]
pub struct Keymap {
    bindings: Vec<(Vec<Stroke>, &'static ActionDef)>,
}

impl std::fmt::Debug for ActionDef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name)
    }
}

impl Default for Keymap {
    fn default() -> Self {
        Keymap::new(&HashMap::new()).expect("default keymap is valid")
    }
}

impl Keymap {
    /// Builds the map. `overrides` replaces an action's default keys entirely
    /// (an empty list unbinds it).
    pub fn new(overrides: &HashMap<String, Vec<String>>) -> Result<Self> {
        for name in overrides.keys() {
            if !ACTIONS.iter().any(|a| a.name == name) {
                let all: Vec<_> = ACTIONS.iter().map(|a| a.name).collect();
                bail!(
                    "[keys]: unknown action `{name}` (actions: {})",
                    all.join(", ")
                );
            }
        }

        let mut bindings: Vec<(Vec<Stroke>, &'static ActionDef)> = Vec::new();
        for def in ACTIONS {
            let specs: Vec<&str> = match overrides.get(def.name) {
                Some(v) => v.iter().map(String::as_str).collect(),
                None => def.keys.to_vec(),
            };
            for spec in specs {
                let seq = match parse_keys(spec) {
                    Ok(s) => s,
                    Err(e) => bail!("[keys] {}: `{spec}`: {e}", def.name),
                };
                if let KeyCode::Char(c) = seq[0].code
                    && !seq[0].ctrl
                    && matches!(c, '1'..='9')
                {
                    bail!(
                        "[keys] {}: `{spec}`: digits start a count and can't be bound",
                        def.name
                    );
                }
                if !bindings
                    .iter()
                    .any(|(s, d)| *s == seq && std::ptr::eq(*d, def))
                {
                    bindings.push((seq, def));
                }
            }
        }

        for (i, (a, da)) in bindings.iter().enumerate() {
            for (b, db) in &bindings[i + 1..] {
                let n = a.len().min(b.len());
                if a[..n] == b[..n] {
                    let (ka, kb) = (format_strokes(a), format_strokes(b));
                    if a.len() == b.len() {
                        bail!(
                            "[keys]: `{ka}` is bound to both `{}` and `{}`",
                            da.name,
                            db.name
                        );
                    }
                    bail!(
                        "[keys]: `{ka}` ({}) is a prefix of `{kb}` ({}), so one would shadow the other",
                        da.name,
                        db.name
                    );
                }
            }
        }
        Ok(Keymap { bindings })
    }

    fn lookup(&self, seq: &[Stroke]) -> Lookup {
        let mut prefix = false;
        for (keys, def) in &self.bindings {
            if keys.as_slice() == seq {
                return Lookup::Exact(def);
            }
            prefix |= keys.starts_with(seq);
        }
        if prefix { Lookup::Prefix } else { Lookup::Miss }
    }

    /// Keys bound to the action `name`, for display (arrow keys are hidden when
    /// another key is bound, to keep the help compact).
    pub fn display(&self, name: &str) -> String {
        let all: Vec<&Vec<Stroke>> = self
            .bindings
            .iter()
            .filter(|(_, d)| d.name == name)
            .map(|(s, _)| s)
            .collect();
        let has_other = all.iter().any(|s| !(s.len() == 1 && s[0].is_arrow()));
        let shown: Vec<String> = all
            .into_iter()
            .filter(|s| !(has_other && s.len() == 1 && s[0].is_arrow()))
            .map(|s| format_strokes(s))
            .collect();
        if shown.is_empty() {
            "-".into()
        } else {
            shown.join(",")
        }
    }
}

#[derive(Debug, Default)]
pub struct KeyParser {
    keymap: Keymap,
    count: Option<usize>,
    pending: Vec<Stroke>,
}

impl KeyParser {
    pub fn new(keymap: Keymap) -> Self {
        KeyParser {
            keymap,
            ..Default::default()
        }
    }

    pub fn keymap(&self) -> &Keymap {
        &self.keymap
    }

    pub fn reset(&mut self) {
        self.count = None;
        self.pending.clear();
    }

    /// Keys typed so far that haven't resolved to an action (vim's `showcmd`).
    pub fn pending_display(&self) -> String {
        let mut s = self.count.map(|c| c.to_string()).unwrap_or_default();
        s.push_str(&format_strokes(&self.pending));
        s
    }

    pub fn feed(&mut self, key: KeyEvent) -> Option<Action> {
        if key.code == KeyCode::Esc {
            let had_pending = self.count.is_some() || !self.pending.is_empty();
            self.reset();
            return (!had_pending).then_some(Action::Back);
        }

        let stroke = Stroke::from_event(key);

        if self.pending.is_empty()
            && !stroke.ctrl
            && let KeyCode::Char(c) = stroke.code
            && let Some(d) = c.to_digit(10)
            && (d != 0 || self.count.is_some())
        {
            let n = self
                .count
                .unwrap_or(0)
                .saturating_mul(10)
                .saturating_add(d as usize);
            self.count = Some(n.min(99_999));
            return None;
        }

        self.pending.push(stroke);
        match self.keymap.lookup(&self.pending) {
            Lookup::Exact(def) => {
                let count = self.count.take();
                self.pending.clear();
                Some((def.build)(count))
            }
            Lookup::Prefix => None,
            Lookup::Miss => {
                let count = self.count.take();
                let was_sequence = self.pending.len() > 1;
                self.pending.clear();
                // Ctrl combos (Ctrl-c) still act when they interrupt a sequence.
                if was_sequence
                    && stroke.ctrl
                    && let Lookup::Exact(def) = self.keymap.lookup(&[stroke])
                {
                    return Some((def.build)(count));
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;

    fn feed_str(p: &mut KeyParser, s: &str) -> Vec<Action> {
        s.chars()
            .filter_map(|c| p.feed(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)))
            .collect()
    }

    #[test]
    fn simple_motions() {
        let mut p = KeyParser::default();
        assert_eq!(
            feed_str(&mut p, "hjkl"),
            vec![Left(1), Down(1), Up(1), Right(1)]
        );
    }

    #[test]
    fn counts() {
        let mut p = KeyParser::default();
        assert_eq!(feed_str(&mut p, "5j12k"), vec![Down(5), Up(12)]);
        assert_eq!(feed_str(&mut p, "3J"), vec![MoveDown(3)]);
        assert_eq!(feed_str(&mut p, "G7G"), vec![Goto(None), Goto(Some(7))]);
    }

    #[test]
    fn zero_is_not_a_count_start() {
        let mut p = KeyParser::default();
        assert_eq!(feed_str(&mut p, "0"), vec![]);
        assert_eq!(p.pending_display(), "");
        assert_eq!(feed_str(&mut p, "10j"), vec![Down(10)]);
    }

    #[test]
    fn sequences() {
        let mut p = KeyParser::default();
        assert_eq!(feed_str(&mut p, "gg"), vec![Top]);
        assert_eq!(feed_str(&mut p, "dd"), vec![Archive]);
        assert_eq!(feed_str(&mut p, "cw"), vec![Change]);
        assert_eq!(feed_str(&mut p, "A"), vec![NewList]);
        assert_eq!(feed_str(&mut p, "DX"), vec![Delete, ArchiveList]);
        // Invalid second key cancels the sequence.
        assert_eq!(feed_str(&mut p, "gxj"), vec![Down(1)]);
    }

    #[test]
    fn pending_display_and_escape() {
        let mut p = KeyParser::default();
        feed_str(&mut p, "4d");
        assert_eq!(p.pending_display(), "4d");
        // Esc with something pending only clears it.
        assert_eq!(
            p.feed(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
            None
        );
        assert_eq!(p.pending_display(), "");
        assert_eq!(
            p.feed(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
            Some(Back)
        );
    }

    #[test]
    fn ctrl_keys() {
        let mut p = KeyParser::default();
        let ctrl = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
        assert_eq!(p.feed(ctrl('d')), Some(HalfPageDown));
        assert_eq!(p.feed(ctrl('c')), Some(Quit));
    }

    fn keymap(pairs: &[(&str, &[&str])]) -> Result<Keymap> {
        let o = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.iter().map(|s| s.to_string()).collect()))
            .collect();
        Keymap::new(&o)
    }

    #[test]
    fn remapped_keys() {
        let mut p = KeyParser::new(
            keymap(&[("down", &["w"]), ("archive", &["x x"])]).unwrap_or_else(|e| panic!("{e}")),
        );
        assert_eq!(feed_str(&mut p, "3wxx"), vec![Down(3), Archive]);
        // The old default is unbound (and `j` isn't reassigned).
        assert_eq!(feed_str(&mut p, "j"), vec![]);
    }

    #[test]
    fn arrows_and_named_keys() {
        let mut p = KeyParser::default();
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        assert_eq!(p.feed(key(KeyCode::Down)), Some(Down(1)));
        assert_eq!(p.feed(key(KeyCode::Enter)), Some(Open));
        let mut p = KeyParser::new(keymap(&[("open", &["space"])]).unwrap());
        assert_eq!(feed_str(&mut p, " "), vec![Open]);
    }

    #[test]
    fn ctrl_m_is_enter() {
        // `ctrl+m` spelling works, and is Enter (terminals can't tell them apart).
        let mut p = KeyParser::new(keymap(&[("open", &["enter", "ctrl+m"])]).unwrap());
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        assert_eq!(p.feed(key(KeyCode::Enter)), Some(Open));
        assert!(keymap(&[("open", &["ctrl+"])]).is_err());
        // Terminals that report Ctrl-M as a Ctrl combo still open.
        let ctrl_m = KeyEvent::new(KeyCode::Char('m'), KeyModifiers::CONTROL);
        assert_eq!(p.feed(ctrl_m), Some(Open));
    }

    #[test]
    fn rejects_bad_config() {
        assert!(keymap(&[("nope", &["x"])]).is_err());
        assert!(keymap(&[("down", &["esc"])]).is_err());
        assert!(keymap(&[("down", &["3"])]).is_err());
        // `k` is still `up`'s default.
        assert!(keymap(&[("down", &["k"])]).is_err());
        // `g` would shadow `gg`.
        assert!(keymap(&[("down", &["g"])]).is_err());
        // Unbinding is fine.
        assert!(keymap(&[("down", &[])]).is_ok());
    }

    #[test]
    fn ctrl_interrupts_sequence() {
        let mut p = KeyParser::default();
        feed_str(&mut p, "d");
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(p.feed(ctrl_c), Some(Quit));
    }

    #[test]
    fn display() {
        let m = Keymap::default();
        assert_eq!(m.display("left"), "h");
        assert_eq!(m.display("half_page_down"), "Ctrl-d");
        assert_eq!(m.display("archive"), "dd");
        assert_eq!(m.display("back"), "-");
    }
}
