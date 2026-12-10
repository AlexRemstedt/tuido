use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Modifier, Style};
use ratatui::widgets::{Block, List, ListState};
use ratatui::Frame;
use std::env;
use std::path::PathBuf;

/// Walk up from the current directory to $HOME and return the first todo.md.
/// Fall back to $HOME/todo.md when none exists. Same search as the fdtodo script.
fn find_todo() -> PathBuf {
    let home = env::home_dir().unwrap_or_else(|| PathBuf::from("/"));
    let mut dir = env::current_dir().unwrap_or_else(|_| home.clone());
    loop {
        let candidate = dir.join("todo.md");
        if candidate.is_file() {
            return candidate;
        }
        if dir == home || !dir.pop() {
            return home.join("todo.md");
        }
    }
}

const COLUMNS: [&str; 4] = ["Inbox", "Doing", "Waiting", "Done"];

#[derive(Default)]
struct Board {
    items: [Vec<String>; 4],
}

impl Board {
    /// Each `## Name` selects a column. Each `- [ ] text` or `- [x] text` is an item.
    /// Lines before a heading, or under an unknown heading, go to Inbox. Other lines are dropped.
    fn parse(text: &str) -> Board {
        let mut board = Board::default();
        let mut col = 0;
        for line in text.lines() {
            if let Some(name) = line.strip_prefix("## ") {
                col = COLUMNS.iter().position(|c| *c == name.trim()).unwrap_or(0);
            } else if let Some(item) = line
                .strip_prefix("- [ ] ")
                .or_else(|| line.strip_prefix("- [x] "))
            {
                board.items[col].push(item.to_string());
            }
        }
        board
    }

    fn to_markdown(&self) -> String {
        let mut out = String::new();
        for (col, name) in COLUMNS.iter().enumerate() {
            let mark = if *name == "Done" { "x" } else { " " };
            out.push_str(&format!("## {name}\n\n"));
            for item in &self.items[col] {
                out.push_str(&format!("- [{mark}] {item}\n"));
            }
            out.push('\n');
        }
        out
    }
}

struct App {
    board: Board,
    col: usize,
    row: usize,
    path: PathBuf,
}

impl App {
    fn clamp_row(&mut self) {
        self.row = self.row.min(self.board.items[self.col].len().saturating_sub(1));
    }

    fn save(&self) -> std::io::Result<()> {
        std::fs::write(&self.path, self.board.to_markdown())
    }

    /// Move the selected item to another column.
    fn move_item_to(&mut self, col: usize) {
        if col == self.col || self.row >= self.board.items[self.col].len() {
            return;
        }
        let item = self.board.items[self.col].remove(self.row);
        self.board.items[col].push(item);
        self.col = col;
        self.row = self.board.items[col].len() - 1;
    }

    /// Swap the selected item with its neighbour in the same column.
    fn move_item_by(&mut self, delta: isize) {
        let len = self.board.items[self.col].len();
        let to = self.row as isize + delta;
        if to < 0 || to as usize >= len || self.row >= len {
            return;
        }
        self.board.items[self.col].swap(self.row, to as usize);
        self.row = to as usize;
    }

    /// Return false to quit.
    fn handle_key(&mut self, key: KeyCode) -> std::io::Result<bool> {
        let mut changed = true;
        match key {
            KeyCode::Char('H') => self.move_item_to(self.col.saturating_sub(1)),
            KeyCode::Char('L') => self.move_item_to((self.col + 1).min(COLUMNS.len() - 1)),
            KeyCode::Char('K') => self.move_item_by(-1),
            KeyCode::Char('J') => self.move_item_by(1),
            _ => changed = false,
        }
        match key {
            KeyCode::Char('q') => return Ok(false),
            KeyCode::Char('h') => self.col = self.col.saturating_sub(1),
            KeyCode::Char('l') => self.col = (self.col + 1).min(COLUMNS.len() - 1),
            KeyCode::Char('k') => self.row = self.row.saturating_sub(1),
            KeyCode::Char('j') => self.row += 1,
            _ => {}
        }
        self.clamp_row();
        if changed {
            self.save()?;
        }
        Ok(true)
    }

    fn draw(&self, frame: &mut Frame) {
        let areas = Layout::horizontal([Constraint::Ratio(1, 4); 4]).split(frame.area());
        for (col, name) in COLUMNS.iter().enumerate() {
            let active = col == self.col;
            let mut block = Block::bordered().title(*name);
            if active {
                block = block.border_style(Style::new().add_modifier(Modifier::BOLD));
            }
            let list = List::new(self.board.items[col].iter().map(String::as_str))
                .block(block)
                .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
            let mut state = ListState::default();
            if active {
                state.select(Some(self.row));
            }
            frame.render_stateful_widget(list, areas[col], &mut state);
        }
    }
}

fn main() -> std::io::Result<()> {
    let path = find_todo();
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let mut app = App { board: Board::parse(&text), col: 0, row: 0, path };
    let mut terminal = ratatui::init();
    loop {
        terminal.draw(|frame| app.draw(frame))?;
        if let Event::Key(key) = event::read()? {
            if key.kind == KeyEventKind::Press && !app.handle_key(key.code)? {
                break;
            }
        }
    }
    ratatui::restore();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let text = "## Inbox\n\n- [ ] one\n- [ ] two\n\n## Doing\n\n\n## Waiting\n\n- [ ] three\n\n## Done\n\n- [x] four\n\n";
        assert_eq!(Board::parse(text).to_markdown(), text);
    }

    #[test]
    fn unknown_lines_go_to_inbox_or_drop() {
        let board = Board::parse("- [ ] a\nfree text\n## Other\n- [x] b\n");
        assert_eq!(board.items[0], vec!["a", "b"]);
        assert!(board.items[1..].iter().all(Vec::is_empty));
    }
}
