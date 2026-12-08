//! Interactive terminal UI.

use crate::app::{App, Report};
use crate::target::Kind;
use crate::util::{ADMIN, human, parse_selection};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Cell, Clear, Paragraph, Row, Table, TableState, Wrap};
use ratatui::Frame;
use std::io;

enum Mode {
    Browse,
    Input(String),
    Confirm,
    Deleting { done: usize, total: usize, current: String },
    Done(Report),
}

struct Ui<'a> {
    app: &'a App,
    selected: Vec<bool>,
    table: TableState,
    mode: Mode,
    status: Option<String>,
}

/// Runs the TUI. Returns the report if anything was deleted.
pub fn run(app: &App) -> io::Result<Option<Report>> {
    let mut term = ratatui::init();
    let res = Ui {
        app,
        selected: vec![false; app.items.len()],
        table: TableState::default().with_selected(Some(0)),
        mode: Mode::Browse,
        status: None,
    }
    .event_loop(&mut term);
    ratatui::restore();
    res
}

impl Ui<'_> {
    fn picked(&self) -> Vec<usize> {
        (0..self.selected.len()).filter(|&i| self.selected[i]).collect()
    }

    fn event_loop(&mut self, term: &mut DefaultTerminal) -> io::Result<Option<Report>> {
        loop {
            term.draw(|f| self.draw(f))?;
            let Event::Key(k) = event::read()? else { continue };
            if k.kind != KeyEventKind::Press {
                continue;
            }
            if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
                return Ok(None);
            }
            let n = self.selected.len();
            let cur = self.table.selected().unwrap_or(0);
            match &mut self.mode {
                Mode::Browse => {
                    self.status = None;
                    match k.code {
                        KeyCode::Char('q') | KeyCode::Esc => return Ok(None),
                        KeyCode::Down | KeyCode::Char('j') => self.table.select(Some((cur + 1).min(n - 1))),
                        KeyCode::Up | KeyCode::Char('k') => self.table.select(Some(cur.saturating_sub(1))),
                        KeyCode::PageDown => self.table.select(Some((cur + 15).min(n - 1))),
                        KeyCode::PageUp => self.table.select(Some(cur.saturating_sub(15))),
                        KeyCode::Home | KeyCode::Char('g') => self.table.select(Some(0)),
                        KeyCode::End | KeyCode::Char('G') => self.table.select(Some(n - 1)),
                        KeyCode::Char(' ') => {
                            self.selected[cur] ^= true;
                            self.table.select(Some((cur + 1).min(n - 1)));
                        }
                        KeyCode::Char('a') => {
                            let all = self.selected.iter().all(|&s| s);
                            self.selected.iter_mut().for_each(|s| *s = !all);
                        }
                        KeyCode::Char(c) if c.is_ascii_digit() => self.mode = Mode::Input(c.to_string()),
                        KeyCode::Char(':') | KeyCode::Char('#') => self.mode = Mode::Input(String::new()),
                        KeyCode::Enter | KeyCode::Char('d') => {
                            if self.picked().is_empty() {
                                self.status = Some("Nothing selected yet. Space to tick, or type numbers like 1 3 5-7.".into());
                            } else {
                                self.mode = Mode::Confirm;
                            }
                        }
                        _ => {}
                    }
                }
                Mode::Input(buf) => match k.code {
                    KeyCode::Esc => self.mode = Mode::Browse,
                    KeyCode::Backspace => {
                        buf.pop();
                    }
                    KeyCode::Char(c) if c.is_ascii_digit() || " ,-".contains(c) || c.is_ascii_alphabetic() => buf.push(c),
                    KeyCode::Enter => {
                        match parse_selection(buf, n) {
                            Ok(idx) => {
                                for &i in &idx {
                                    self.selected[i] ^= true;
                                }
                                self.status = Some(format!("Toggled {} item(s).", idx.len()));
                            }
                            Err(e) => self.status = Some(e),
                        }
                        self.mode = Mode::Browse;
                    }
                    _ => {}
                },
                Mode::Confirm => match k.code {
                    KeyCode::Char('y') | KeyCode::Char('Y') => {
                        let picked = self.picked();
                        let app = self.app;
                        let report = app.delete(&picked, |done, total, label| {
                            self.mode = Mode::Deleting { done, total, current: label.to_string() };
                            let _ = term.draw(|f| self.draw(f));
                        });
                        self.mode = Mode::Done(report);
                    }
                    KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc | KeyCode::Char('q') => self.mode = Mode::Browse,
                    _ => {}
                },
                Mode::Deleting { .. } => {}
                Mode::Done(r) => return Ok(Some(r.clone())),
            }
        }
    }

    fn draw(&mut self, f: &mut Frame) {
        let [head, body, foot] = Layout::vertical([Constraint::Length(4), Constraint::Fill(1), Constraint::Length(2)]).areas(f.area());
        self.draw_header(f, head);
        self.draw_table(f, body);
        self.draw_footer(f, foot);
        match &self.mode {
            Mode::Confirm => self.draw_confirm(f),
            Mode::Deleting { done, total, current } => {
                let text = format!("Deleting {}/{}…\n{current}", done + 1, total);
                popup(f, " Working ", vec![Line::raw(text)], 60, 5);
            }
            Mode::Done(r) => {
                let mut lines: Vec<Line> = r.lines().into_iter().map(Line::raw).collect();
                lines.push(Line::raw(""));
                lines.push(Line::raw("Press any key to exit.").italic());
                let h = lines.len() as u16 + 2;
                popup(f, " Done ", lines, 80, h);
            }
            _ => {}
        }
    }

    fn draw_header(&self, f: &mut Frame, area: Rect) {
        let a = self.app;
        let picked = self.picked();
        let free = a.free_before.map(human).unwrap_or_else(|| "?".into());
        let mut l1 = vec![
            Span::raw("Free space: "),
            Span::styled(free, Style::new().bold().fg(Color::Cyan)),
            Span::raw(format!("   Found: {} items, {}", a.items.len(), human(a.total(0..a.items.len())))),
            Span::raw("   Selected: "),
            Span::styled(format!("{} items, {}", picked.len(), human(a.total(picked.iter().copied()))), Style::new().bold().fg(Color::Green)),
        ];
        if a.dry_run {
            l1.push(Span::styled("   [DRY RUN]", Style::new().fg(Color::Magenta).bold()));
        }
        let l2 = if a.root {
            Line::styled("Running as root/admin: system caches can be deleted too.", Style::new().fg(Color::Red))
        } else if a.items.iter().any(|i| i.target.admin) {
            Line::styled(format!("Not running as admin: items marked [{ADMIN}] will fail. That's fine, your own caches don't need it."), Style::new().fg(Color::Yellow))
        } else {
            Line::raw("")
        };
        let block = Block::bordered().title(format!(" pfae-clean v{} ", env!("CARGO_PKG_VERSION")).bold());
        f.render_widget(Paragraph::new(vec![Line::from(l1), l2]).block(block), area);
    }

    fn draw_table(&mut self, f: &mut Frame, area: Rect) {
        let a = self.app;
        let rows = a.items.iter().enumerate().map(|(i, it)| {
            let mark = if self.selected[i] { "[x]" } else { "[ ]" };
            let mut size = human(it.bytes);
            if it.unreadable > 0 {
                size.push('+');
            }
            let mut name = it.target.label.clone();
            if it.target.admin {
                name.push_str(&format!(" [{ADMIN}]"));
            }
            let kind_color = match it.target.kind {
                Kind::System => Color::Red,
                Kind::App => Color::Blue,
                Kind::Dev => Color::Magenta,
                Kind::Docker => Color::LightBlue,
                Kind::Project => Color::Cyan,
            };
            let style = if self.selected[i] { Style::new().fg(Color::Green).bold() } else { Style::new() };
            Row::new(vec![
                Cell::from(mark),
                Cell::from(format!("{:>3}", i + 1)),
                Cell::from(format!("{size:>10}")),
                Cell::from(it.target.kind.tag()).fg(kind_color),
                Cell::from(name),
                Cell::from(it.target.location(&a.home)).dim(),
            ])
            .style(style)
        });
        let widths = [
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(10),
            Constraint::Length(7),
            Constraint::Fill(2),
            Constraint::Fill(3),
        ];
        let header = Row::new(["", "#", "Size", "Type", "Name", "Path"]).bold().underlined();
        let t = Table::new(rows, widths)
            .header(header)
            .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED))
            .block(Block::bordered().title(" Caches (largest first) "));
        f.render_stateful_widget(t, area, &mut self.table);
    }

    fn draw_footer(&self, f: &mut Frame, area: Rect) {
        let help = Line::from(vec![
            "↑↓".bold(), " move  ".into(),
            "Space".bold(), " tick  ".into(),
            "1-9".bold(), " type numbers (e.g. 1 3 5-7)  ".into(),
            "a".bold(), " all/none  ".into(),
            "Enter".bold(), " delete selected  ".into(),
            "q".bold(), " quit".into(),
        ]);
        let second = match (&self.mode, &self.status) {
            (Mode::Input(buf), _) => Line::from(vec!["Numbers to toggle: ".yellow(), Span::raw(buf.clone()), "▏".into(), "  (Enter apply, Esc cancel)".dim()]),
            (_, Some(s)) => Line::styled(s.clone(), Style::new().fg(Color::Yellow)),
            _ => Line::raw("Size with + means some files inside could not be read.").dim(),
        };
        f.render_widget(Paragraph::new(vec![help, second]), area);
    }

    fn draw_confirm(&self, f: &mut Frame) {
        let a = self.app;
        let picked = self.picked();
        let mut lines = vec![Line::from(vec![
            Span::raw(if a.dry_run { "Simulate deleting " } else { "Permanently delete " }),
            Span::styled(format!("{} items ({})", picked.len(), human(a.total(picked.iter().copied()))), Style::new().bold()),
            Span::raw("?"),
        ])];
        lines.push(Line::raw(""));
        for &i in picked.iter().take(8) {
            let it = &a.items[i];
            lines.push(Line::raw(format!("  {:>3}. {:>10}  {}", i + 1, human(it.bytes), it.target.label)));
        }
        if picked.len() > 8 {
            lines.push(Line::raw(format!("  … and {} more", picked.len() - 8)));
        }
        let admin = a.needs_admin(&picked);
        if admin > 0 {
            lines.push(Line::raw(""));
            lines.push(Line::styled(format!("{admin} item(s) need {ADMIN} and will probably fail."), Style::new().fg(Color::Yellow)));
        }
        lines.push(Line::raw(""));
        if !a.dry_run {
            lines.push(Line::styled("This cannot be undone (files are not moved to Trash).", Style::new().fg(Color::Red)));
        }
        lines.push(Line::from(vec!["y".bold().green(), " yes, delete    ".into(), "n".bold(), " cancel".into()]));
        let h = lines.len() as u16 + 2;
        popup(f, " Confirm ", lines, 80, h);
    }
}

fn popup(f: &mut Frame, title: &str, lines: Vec<Line>, w: u16, h: u16) {
    let area = f.area().centered(Constraint::Length(w.min(f.area().width)), Constraint::Length(h.min(f.area().height)));
    f.render_widget(Clear, area);
    let p = Paragraph::new(lines).wrap(Wrap { trim: false }).block(Block::bordered().title(title.to_string()).bold());
    f.render_widget(p, area);
}
