use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph};

use super::centered;
use crate::keys::Keymap;

/// A piece of a help row's key column.
enum K {
    /// Keys bound to an action (from the active keymap).
    A(&'static str),
    /// `5` + the action's first key, to show count usage (`5G`).
    Count(&'static str),
    /// Fixed text.
    T(&'static str),
}
use K::{A, Count, T};

const ROWS: &[(&[K], &str)] = &[
    (&[], "Navigation"),
    (&[A("left"), A("right")], "previous / next list"),
    (
        &[A("down"), A("up")],
        "next / previous card (with count: 5j)",
    ),
    (
        &[A("top"), A("goto"), Count("goto")],
        "first / last / 5th card",
    ),
    (
        &[A("half_page_down"), A("half_page_up")],
        "half page down / up",
    ),
    (&[A("open")], "open card / board"),
    (
        &[T("Esc"), A("close")],
        "close / back to boards; close on boards quits",
    ),
    (&[], "Cards"),
    (
        &[A("new_below"), A("new_above")],
        "new card below / above (Enter adds another, Esc stops)",
    ),
    (
        &[A("new_list")],
        "new list after current (Enter adds another, Esc stops)",
    ),
    (&[A("rename"), A("change")], "edit name / replace name"),
    (&[A("edit_desc")], "edit description (vim-style editor)"),
    (&[A("archive"), A("undo")], "archive / undo archive"),
    (&[A("delete")], "delete card permanently (asks y/N)"),
    (&[A("archive_list")], "archive current list (asks y/N)"),
    (
        &[A("move_left"), A("move_right")],
        "move card to previous / next list",
    ),
    (
        &[A("move_down"), A("move_up")],
        "move card down / up (with count)",
    ),
    (&[], "Search & commands"),
    (
        &[A("search"), A("next_match"), A("prev_match")],
        "search, next / previous match",
    ),
    (&[T(":b [name]")], "switch board"),
    (&[T(":r"), A("refresh")], "refresh"),
    (&[T(":noh")], "clear search highlight"),
    (&[T(":q"), A("quit")], "quit"),
    (&[A("help")], "this help"),
];

fn keys_column(keymap: &Keymap, parts: &[K]) -> String {
    let mut out = Vec::new();
    for part in parts {
        match part {
            K::A(name) => out.push(keymap.display(name)),
            K::Count(name) => {
                let first = keymap.display(name);
                let first = first.split(',').next().unwrap_or("");
                if first != "-" {
                    out.push(format!("5{first}"));
                }
            }
            K::T(t) => out.push((*t).to_string()),
        }
    }
    out.join(" / ")
}

pub fn draw(f: &mut Frame, area: Rect, keymap: &Keymap) {
    let area = centered(area, 70, 90);
    let lines: Vec<Line> = ROWS
        .iter()
        .map(|&(parts, d)| {
            if parts.is_empty() {
                Line::styled(d, Style::new().bold().cyan())
            } else {
                let k = keys_column(keymap, parts);
                Line::from(vec![
                    Span::styled(format!("  {k:<22}"), Style::new().yellow()),
                    Span::raw(d),
                ])
            }
        })
        .collect();
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .title(" Keys ".bold())
        .title_bottom(" any key to close ".dim());
    f.render_widget(Clear, area);
    f.render_widget(Paragraph::new(lines).block(block), area);
}
