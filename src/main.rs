use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::layout::{Constraint, Flex, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Clear, List, ListState, Paragraph};
use ratatui::Frame;
use std::env;
use std::path::PathBuf;
use std::time::SystemTime;

fn mtime(path: &PathBuf) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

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

/// Greedy word wrap. A word longer than `width` stays on its own line and is cut by the widget.
fn wrap(text: &str, width: usize) -> String {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().unwrap();
        if !line.is_empty() && line.len() + 3 + word.len() > width {
            lines.push(word.to_string());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    // Bullet on the first line, two spaces on the rest, so wrapped text lines up.
    format!("\u{2022} {}", lines.join("\n  "))
}

const HELP: &str = "\
h l    select column
j k    select item
H L    move item to column
J K    move item up or down
a      add item to Inbox
e      edit item
d      delete item
?      toggle this help
q      quit";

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
    /// Open input line: (text so far, true when it edits the selected item).
    input: Option<(String, bool)>,
    /// Mtime of the file at the last read or write.
    seen: Option<SystemTime>,
    help: bool,
}

impl App {
    fn clamp_row(&mut self) {
        self.row = self.row.min(self.board.items[self.col].len().saturating_sub(1));
    }

    fn save(&mut self) -> std::io::Result<()> {
        std::fs::write(&self.path, self.board.to_markdown())?;
        self.seen = mtime(&self.path);
        Ok(())
    }

    /// Read the file again when another program changed it since the last read or write.
    fn reload_if_changed(&mut self) {
        let now = mtime(&self.path);
        if now == self.seen {
            return;
        }
        self.board = Board::parse(&std::fs::read_to_string(&self.path).unwrap_or_default());
        self.seen = now;
        self.clamp_row();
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

    /// Keys while the input line is open. Return true when the board changed.
    fn handle_input_key(&mut self, key: KeyCode) -> bool {
        let (text, editing) = self.input.as_mut().expect("input is open");
        match key {
            KeyCode::Esc => self.input = None,
            KeyCode::Backspace => drop(text.pop()),
            KeyCode::Char(c) => text.push(c),
            KeyCode::Enter => {
                let text = text.trim().to_string();
                let editing = *editing;
                self.input = None;
                if text.is_empty() {
                    return false;
                }
                if editing {
                    self.board.items[self.col][self.row] = text;
                } else {
                    self.board.items[0].push(text);
                }
                return true;
            }
            _ => {}
        }
        false
    }

    /// Return false to quit.
    fn handle_key(&mut self, key: KeyCode) -> std::io::Result<bool> {
        self.reload_if_changed();
        if self.help {
            self.help = false;
            return Ok(true);
        }
        if self.input.is_some() {
            if self.handle_input_key(key) {
                self.save()?;
            }
            return Ok(true);
        }
        let has_item = self.row < self.board.items[self.col].len();
        let mut changed = true;
        match key {
            KeyCode::Char('?') => {
                self.help = true;
                changed = false;
            }
            KeyCode::Char('a') => {
                self.input = Some((String::new(), false));
                changed = false;
            }
            KeyCode::Char('e') if has_item => {
                self.input = Some((self.board.items[self.col][self.row].clone(), true));
                changed = false;
            }
            KeyCode::Char('d') if has_item => drop(self.board.items[self.col].remove(self.row)),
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
        let [board_area, input_area] =
            Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(frame.area());
        let areas = Layout::horizontal([Constraint::Ratio(1, 4); 4]).split(board_area);
        if let Some((text, editing)) = &self.input {
            let prompt = if *editing { "edit: " } else { "add: " };
            frame.render_widget(Paragraph::new(format!("{prompt}{text}")), input_area);
            frame.set_cursor_position((input_area.x + (prompt.len() + text.len()) as u16, input_area.y));
        }
        for (col, name) in COLUMNS.iter().enumerate() {
            let active = col == self.col;
            let mut block = Block::bordered().title(*name);
            if active {
                block = block.border_style(Style::new().fg(Color::Blue).add_modifier(Modifier::BOLD));
            }
            let width = areas[col].width.saturating_sub(2) as usize;
            let list = List::new(self.board.items[col].iter().map(|item| wrap(item, width)))
                .block(block)
                .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
            let mut state = ListState::default();
            if active {
                state.select(Some(self.row));
            }
            frame.render_stateful_widget(list, areas[col], &mut state);
        }
        if self.help {
            let [area] = Layout::horizontal([Constraint::Length(32)]).flex(Flex::Center).areas(board_area);
            let [area] = Layout::vertical([Constraint::Length(11)]).flex(Flex::Center).areas(area);
            frame.render_widget(Clear, area);
            frame.render_widget(Paragraph::new(HELP).block(Block::bordered().title("Keys")), area);
        }
    }
}

fn main() -> std::io::Result<()> {
    let path = find_todo();
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let seen = mtime(&path);
    let mut app = App { board: Board::parse(&text), col: 0, row: 0, path, input: None, seen, help: false };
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
    fn wrap_breaks_on_words() {
        assert_eq!(wrap("aa bb cc", 7), "\u{2022} aa bb\n  cc");
        assert_eq!(wrap("toolongword x", 4), "\u{2022} toolongword\n  x");
    }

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
