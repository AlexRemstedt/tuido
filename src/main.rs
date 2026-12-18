use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Flex, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Clear, List, ListState, Paragraph};
use ratatui::Frame;
use std::env;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How long the first `d` waits for the second. A global until config exists.
const DELETE_TIMEOUT: Duration = Duration::from_secs(1);

fn mtime(path: &PathBuf) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Days since 1970-01-01 as YYYY-MM-DD. Howard Hinnant's civil_from_days.
fn civil_date(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// shortcut: the date is UTC, so near midnight it can be a day off; add a date crate if local time matters.
fn today() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    civil_date((secs / 86_400) as i64)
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
1-4    jump to column
+ _    widen or narrow column
j k    select item
Enter  open item, a adds a note
gg G   first or last item
H L    move item to column
X      mark item done
J K    move item up or down
/      filter items, Esc clears
a      add item to Inbox
e      edit item
dd     delete item
?      toggle this help
q      quit";

const COLUMNS: [&str; 4] = ["Inbox", "Doing", "Waiting", "Done"];

/// A task, with the indented lines under it in the file: its created date and its thread of notes.
#[derive(Debug, Default)]
struct Item {
    text: String,
    /// From a `created: YYYY-MM-DD` line. None for items written before tuido kept dates.
    created: Option<String>,
    notes: Vec<String>,
}

#[cfg(test)]
impl PartialEq<&str> for Item {
    fn eq(&self, text: &&str) -> bool {
        self.text == *text
    }
}

#[derive(Default)]
struct Board {
    items: [Vec<Item>; 4],
}

impl Board {
    /// Each `## Name` selects a column. Each `- [ ] text` or `- [x] text` is an item.
    /// Indented lines after an item belong to it: `created: ` sets its date, the rest are notes.
    /// Lines before a heading, or under an unknown heading, go to Inbox. Other lines are dropped.
    fn parse(text: &str) -> Board {
        let mut board = Board::default();
        let mut col = 0;
        // False after a heading, so indented lines there do not join the previous column's last item.
        let mut after_item = false;
        for line in text.lines() {
            if let Some(name) = line.strip_prefix("## ") {
                col = COLUMNS.iter().position(|c| *c == name.trim()).unwrap_or(0);
                after_item = false;
            } else if let Some(item) = line
                .strip_prefix("- [ ] ")
                .or_else(|| line.strip_prefix("- [x] "))
            {
                board.items[col].push(Item { text: item.to_string(), ..Item::default() });
                after_item = true;
            } else if after_item && line.starts_with([' ', '\t']) && !line.trim().is_empty() {
                let item = board.items[col].last_mut().expect("an item was parsed");
                match line.trim().strip_prefix("created: ") {
                    // Only the first indented line, so a note that starts with `created: ` stays a note.
                    Some(date) if item.created.is_none() && item.notes.is_empty() => {
                        item.created = Some(date.to_string())
                    }
                    // Strip one indent level only, so deeper nesting under the item round-trips.
                    _ => {
                        let line = line.trim_end();
                        let note = line.strip_prefix("  ").or_else(|| line.strip_prefix('\t'));
                        item.notes.push(note.unwrap_or(line.trim_start()).to_string())
                    }
                }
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
                out.push_str(&format!("- [{mark}] {}\n", item.text));
                if let Some(date) = &item.created {
                    out.push_str(&format!("  created: {date}\n"));
                }
                for note in &item.notes {
                    out.push_str(&format!("  {note}\n"));
                }
            }
            out.push('\n');
        }
        out
    }
}

/// What the input line does on Enter.
#[derive(Clone, Copy)]
enum Mode {
    /// Add an item to Inbox.
    Add,
    /// Replace the selected item's text.
    Edit,
    /// Add a note to the selected item's thread.
    Note,
}

/// Open input line. `cursor` is a char index into `text`.
struct Input {
    text: Vec<char>,
    cursor: usize,
    mode: Mode,
}

/// Start of the word before `c`, as the shell's Ctrl-W and Alt-b use it.
fn word_left(text: &[char], mut c: usize) -> usize {
    while c > 0 && text[c - 1].is_whitespace() {
        c -= 1;
    }
    while c > 0 && !text[c - 1].is_whitespace() {
        c -= 1;
    }
    c
}

/// End of the word after `c`, as Alt-f uses it.
fn word_right(text: &[char], mut c: usize) -> usize {
    while c < text.len() && text[c].is_whitespace() {
        c += 1;
    }
    while c < text.len() && !text[c].is_whitespace() {
        c += 1;
    }
    c
}

/// Cursor and editing keys, with the shell's line-editing keys. Shared by the input line and the filter.
fn edit_text(t: &mut Vec<char>, c: &mut usize, event: KeyEvent) {
    let ctrl = event.modifiers.contains(KeyModifiers::CONTROL);
    let alt = event.modifiers.contains(KeyModifiers::ALT);
    match event.code {
        KeyCode::Left if ctrl || alt => *c = word_left(t, *c),
        KeyCode::Right if ctrl || alt => *c = word_right(t, *c),
        KeyCode::Left => *c = c.saturating_sub(1),
        KeyCode::Right => *c = (*c + 1).min(t.len()),
        KeyCode::Home => *c = 0,
        KeyCode::End => *c = t.len(),
        KeyCode::Backspace if ctrl || alt => {
            let start = word_left(t, *c);
            t.drain(start..*c);
            *c = start;
        }
        KeyCode::Backspace if *c > 0 => {
            *c -= 1;
            t.remove(*c);
        }
        KeyCode::Delete if *c < t.len() => drop(t.remove(*c)),
        KeyCode::Char(ch) if ctrl => match ch {
            'a' => *c = 0,
            'e' => *c = t.len(),
            'b' => *c = c.saturating_sub(1),
            'f' => *c = (*c + 1).min(t.len()),
            'h' if *c > 0 => {
                *c -= 1;
                t.remove(*c);
            }
            'd' if *c < t.len() => drop(t.remove(*c)),
            'u' => {
                t.drain(..*c);
                *c = 0;
            }
            'k' => t.truncate(*c),
            'w' => {
                let start = word_left(t, *c);
                t.drain(start..*c);
                *c = start;
            }
            _ => {}
        },
        KeyCode::Char('b') if alt => *c = word_left(t, *c),
        KeyCode::Char('f') if alt => *c = word_right(t, *c),
        KeyCode::Char(ch) if !alt => {
            t.insert(*c, ch);
            *c += 1;
        }
        _ => {}
    }
}

struct App {
    board: Board,
    col: usize,
    row: usize,
    path: PathBuf,
    input: Option<Input>,
    /// Mtime of the file at the last read or write.
    seen: Option<SystemTime>,
    help: bool,
    /// When the first `d` was pressed, if no other key came since.
    pending_delete: Option<Instant>,
    /// A `g` was pressed; a second `g` jumps to the first item.
    pending_g: bool,
    /// Items whose text contains this, ignoring case. Empty shows everything.
    filter: Vec<char>,
    /// Char index of the cursor in `filter`.
    filter_cursor: usize,
    /// True while `/` is taking keys for the filter.
    filter_open: bool,
    /// Width of the selected column: 0 all equal, 1 half the screen, 2 the whole screen.
    zoom: u8,
    /// The box with the selected item's details and thread is open.
    view: bool,
}

impl App {
    /// Indexes into `board.items[col]` of the items the filter keeps, in order.
    fn visible(&self, col: usize) -> Vec<usize> {
        let needle: String = self.filter.iter().collect::<String>().to_lowercase();
        (0..self.board.items[col].len())
            .filter(|&i| self.board.items[col][i].text.to_lowercase().contains(&needle))
            .collect()
    }

    fn clear_filter(&mut self) {
        self.filter.clear();
        self.filter_cursor = 0;
        self.filter_open = false;
    }

    fn clamp_row(&mut self) {
        self.row = self.row.min(self.visible(self.col).len().saturating_sub(1));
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
        let Some(&sel) = self.visible(self.col).get(self.row) else { return };
        if col == self.col {
            return;
        }
        let item = self.board.items[self.col].remove(sel);
        self.board.items[col].push(item);
        self.col = col;
        // The filter is text only, so the moved item still shows, last in its new column.
        self.row = self.visible(col).len() - 1;
    }

    /// Swap the selected item with its neighbour among the shown items in the same column.
    fn move_item_by(&mut self, delta: isize) {
        let vis = self.visible(self.col);
        let to = self.row as isize + delta;
        if to < 0 || to as usize >= vis.len() || self.row >= vis.len() {
            return;
        }
        self.board.items[self.col].swap(vis[self.row], vis[to as usize]);
        self.row = to as usize;
    }

    /// Keys while the input line is open, with the shell's line-editing keys.
    /// Return true when the board changed.
    fn handle_input_key(&mut self, event: KeyEvent) -> bool {
        let ctrl = event.modifiers.contains(KeyModifiers::CONTROL);
        let input = self.input.as_mut().expect("input is open");
        match event.code {
            KeyCode::Esc => self.input = None,
            KeyCode::Char('c') if ctrl => self.input = None,
            KeyCode::Enter => {
                let text: String = input.text.iter().collect();
                let text = text.trim().to_string();
                let mode = input.mode;
                self.input = None;
                if text.is_empty() {
                    return false;
                }
                // `row` counts only the items the filter shows, so look up the item through `visible`.
                let sel = self.visible(self.col).get(self.row).copied();
                match (mode, sel) {
                    (Mode::Add, _) => self.board.items[0].push(Item { text, created: Some(today()), notes: Vec::new() }),
                    (Mode::Edit, Some(sel)) => self.board.items[self.col][sel].text = text,
                    (Mode::Note, Some(sel)) => self.board.items[self.col][sel].notes.push(text),
                    _ => return false,
                }
                return true;
            }
            _ => edit_text(&mut input.text, &mut input.cursor, event),
        }
        false
    }

    /// Return false to quit.
    fn handle_key(&mut self, event: KeyEvent) -> std::io::Result<bool> {
        let key = event.code;
        self.reload_if_changed();
        if self.help {
            self.help = false;
            return Ok(true);
        }
        if self.input.is_some() {
            if self.handle_input_key(event) {
                self.save()?;
            }
            return Ok(true);
        }
        if self.view {
            // Any key but `a` closes the box. Also close it when a reload took the item away.
            self.view = false;
            if key == KeyCode::Char('a') && self.visible(self.col).get(self.row).is_some() {
                self.view = true;
                self.input = Some(Input { text: Vec::new(), cursor: 0, mode: Mode::Note });
            }
            return Ok(true);
        }
        if self.filter_open {
            match key {
                KeyCode::Enter => self.filter_open = false,
                KeyCode::Esc => self.clear_filter(),
                KeyCode::Char('c') if event.modifiers.contains(KeyModifiers::CONTROL) => self.clear_filter(),
                _ => edit_text(&mut self.filter, &mut self.filter_cursor, event),
            }
            self.clamp_row();
            return Ok(true);
        }
        // Index into `board.items[col]` of the selected item; out of range when none is selected.
        let sel = self.visible(self.col).get(self.row).copied().unwrap_or(usize::MAX);
        let has_item = sel < self.board.items[self.col].len();
        let pending_delete = std::mem::take(&mut self.pending_delete)
            .is_some_and(|since| since.elapsed() < DELETE_TIMEOUT);
        let after_g = std::mem::take(&mut self.pending_g);
        let mut changed = true;
        match key {
            KeyCode::Char('?') => {
                self.help = true;
                changed = false;
            }
            KeyCode::Char('a') => {
                self.input = Some(Input { text: Vec::new(), cursor: 0, mode: Mode::Add });
                changed = false;
            }
            KeyCode::Enter if has_item => {
                self.view = true;
                changed = false;
            }
            KeyCode::Char('/') => {
                self.filter_open = true;
                changed = false;
            }
            KeyCode::Esc => {
                self.clear_filter();
                changed = false;
            }
            KeyCode::Char('e') if has_item => {
                let text: Vec<char> = self.board.items[self.col][sel].text.chars().collect();
                self.input = Some(Input { cursor: text.len(), text, mode: Mode::Edit });
                changed = false;
            }
            KeyCode::Char('d') if pending_delete && has_item => drop(self.board.items[self.col].remove(sel)),
            KeyCode::Char('d') => {
                self.pending_delete = Some(Instant::now());
                changed = false;
            }
            KeyCode::Char('H') => self.move_item_to(self.col.saturating_sub(1)),
            KeyCode::Char('L') => self.move_item_to((self.col + 1).min(COLUMNS.len() - 1)),
            // Mark done: the item goes to Done, the cursor stays and lands on the next item.
            KeyCode::Char('X') if has_item && self.col != 3 => {
                let item = self.board.items[self.col].remove(sel);
                self.board.items[3].push(item);
            }
            KeyCode::Char('K') => self.move_item_by(-1),
            KeyCode::Char('J') => self.move_item_by(1),
            _ => changed = false,
        }
        match key {
            KeyCode::Char('q') => return Ok(false),
            KeyCode::Char('h') => self.col = self.col.saturating_sub(1),
            KeyCode::Char('l') => self.col = (self.col + 1).min(COLUMNS.len() - 1),
            // Digits 1-4 select the matching column; the pattern keeps the index in range.
            KeyCode::Char(c @ '1'..='4') => self.col = c as usize - '1' as usize,
            // Cycle the zoom like lazygit's screen modes.
            KeyCode::Char('+') => self.zoom = (self.zoom + 1) % 3,
            KeyCode::Char('_') => self.zoom = (self.zoom + 2) % 3,
            KeyCode::Char('k') => self.row = self.row.saturating_sub(1),
            KeyCode::Char('j') => self.row += 1,
            KeyCode::Char('G') => self.row = self.visible(self.col).len().saturating_sub(1),
            KeyCode::Char('g') if after_g => self.row = 0,
            KeyCode::Char('g') => {
                self.pending_g = true;
                return Ok(true);
            }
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
        let areas = Layout::horizontal((0..COLUMNS.len()).map(|col| match (self.zoom, col == self.col) {
            (0, _) => Constraint::Ratio(1, 4),
            (1, true) => Constraint::Ratio(1, 2),
            (1, false) => Constraint::Ratio(1, 6),
            (_, true) => Constraint::Fill(1),
            (_, false) => Constraint::Length(0),
        }))
        .split(board_area);
        if let Some(input) = &self.input {
            let prompt = match input.mode {
                Mode::Add => "add: ",
                Mode::Edit => "edit: ",
                Mode::Note => "note: ",
            };
            let text: String = input.text.iter().collect();
            frame.render_widget(Paragraph::new(format!("{prompt}{text}")), input_area);
            frame.set_cursor_position((input_area.x + (prompt.len() + input.cursor) as u16, input_area.y));
        } else if self.filter_open || !self.filter.is_empty() {
            let text: String = self.filter.iter().collect();
            frame.render_widget(Paragraph::new(format!("/{text}")), input_area);
            if self.filter_open {
                frame.set_cursor_position((input_area.x + 1 + self.filter_cursor as u16, input_area.y));
            }
        }
        for (col, name) in COLUMNS.iter().enumerate() {
            let active = col == self.col;
            let mut block = Block::bordered().title(format!("[{}] {name}", col + 1));
            if active {
                block = block.border_style(Style::new().fg(Color::Blue).add_modifier(Modifier::BOLD));
            }
            let width = areas[col].width.saturating_sub(2) as usize;
            let list = List::new(self.visible(col).into_iter().map(|i| wrap(&self.board.items[col][i].text, width)))
                .block(block)
                .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
            let mut state = ListState::default();
            if active {
                state.select(Some(self.row));
            }
            frame.render_stateful_widget(list, areas[col], &mut state);
        }
        if self.help {
            let [area] = Layout::horizontal([Constraint::Length(33)]).flex(Flex::Center).areas(board_area);
            let [area] = Layout::vertical([Constraint::Length(17)]).flex(Flex::Center).areas(area);
            frame.render_widget(Clear, area);
            frame.render_widget(Paragraph::new(HELP).block(Block::bordered().title("Keys")), area);
        }
        if let Some(&sel) = self.visible(self.col).get(self.row).filter(|_| self.view) {
            let item = &self.board.items[self.col][sel];
            let [area] = Layout::horizontal([Constraint::Percentage(60)]).flex(Flex::Center).areas(board_area);
            let [area] = Layout::vertical([Constraint::Percentage(60)]).flex(Flex::Center).areas(area);
            let width = area.width.saturating_sub(2) as usize;
            let mut text = format!(
                "{}\n\ncolumn: {}\ncreated: {}",
                wrap(&item.text, width),
                COLUMNS[self.col],
                item.created.as_deref().unwrap_or("unknown")
            );
            if !item.notes.is_empty() {
                // Wrapped by hand, so the line count is exact: drop the oldest lines so the header and the newest note fit.
                let thread = item.notes.iter().map(|n| wrap(n, width)).collect::<Vec<_>>().join("\n");
                let lines: Vec<&str> = thread.lines().collect();
                let room = (area.height.saturating_sub(2) as usize).saturating_sub(text.lines().count() + 2);
                text = format!("{text}\n\nthread:\n{}", lines[lines.len().saturating_sub(room)..].join("\n"));
            }
            let block = Block::bordered().title("Item").title_bottom("a add note, any key closes");
            frame.render_widget(Clear, area);
            frame.render_widget(Paragraph::new(text).block(block), area);
        }
    }
}

fn main() -> std::io::Result<()> {
    let path = find_todo();
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let seen = mtime(&path);
    let mut app = App { board: Board::parse(&text), col: 0, row: 0, path, input: None, seen, help: false, pending_delete: None, pending_g: false, filter: Vec::new(), filter_cursor: 0, filter_open: false, zoom: 0, view: false };
    let mut terminal = ratatui::init();
    loop {
        terminal.draw(|frame| app.draw(frame))?;
        if let Event::Key(key) = event::read()? {
            if key.kind == KeyEventKind::Press && !app.handle_key(key)? {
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

    fn test_app(text: &str, path: PathBuf) -> App {
        App { board: Board::parse(text), col: 0, row: 0, path, input: None, seen: None, help: false, pending_delete: None, pending_g: false, filter: Vec::new(), filter_cursor: 0, filter_open: false, zoom: 0, view: false }
    }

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

    #[test]
    fn input_line_shell_keys() {
        let key = |code, mods| KeyEvent::new(code, mods);
        let none = KeyModifiers::NONE;
        let ctrl = KeyModifiers::CONTROL;
        let mut app = test_app("", PathBuf::new());
        app.input = Some(Input { text: Vec::new(), cursor: 0, mode: Mode::Add });
        let text =|app: &App| app.input.as_ref().unwrap().text.iter().collect::<String>();
        for c in "buy milk now".chars() {
            app.handle_input_key(key(KeyCode::Char(c), none));
        }
        app.handle_input_key(key(KeyCode::Char('w'), ctrl));
        assert_eq!(text(&app), "buy milk ");
        app.handle_input_key(key(KeyCode::Char('a'), ctrl));
        app.handle_input_key(key(KeyCode::Char('x'), none));
        assert_eq!(text(&app), "xbuy milk ");
        app.handle_input_key(key(KeyCode::Char('e'), ctrl));
        app.handle_input_key(key(KeyCode::Char('u'), ctrl));
        assert_eq!(text(&app), "");
        assert!(!app.handle_input_key(key(KeyCode::Char('z'), ctrl)));
        assert_eq!(text(&app), "");
    }

    #[test]
    fn dd_deletes_only_on_second_d() {
        let key = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
        // A file from an earlier run would be reloaded and replace the test board.
        let path = env::temp_dir().join("tuido_dd_test.md");
        let _ = std::fs::remove_file(&path);
        let mut app = test_app("## Inbox\n\n- [ ] one\n- [ ] two\n", path);
        app.handle_key(key('d')).unwrap();
        assert_eq!(app.board.items[0], vec!["one", "two"]);
        app.handle_key(key('j')).unwrap(); // any other key cancels the first d
        app.handle_key(key('d')).unwrap();
        assert_eq!(app.board.items[0], vec!["one", "two"]);
        app.handle_key(key('d')).unwrap();
        assert_eq!(app.board.items[0], vec!["one"]);
    }

    #[test]
    fn dd_times_out() {
        let key = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
        let path = env::temp_dir().join("tuido_dd_timeout_test.md");
        let _ = std::fs::remove_file(&path);
        let mut app = test_app("## Inbox\n\n- [ ] one\n- [ ] two\n", path);
        app.handle_key(key('d')).unwrap();
        // Simulate the first d being older than the timeout.
        app.pending_delete = Some(Instant::now().checked_sub(DELETE_TIMEOUT * 2).unwrap());
        app.handle_key(key('d')).unwrap();
        assert_eq!(app.board.items[0], vec!["one", "two"]);
        app.handle_key(key('d')).unwrap();
        assert_eq!(app.board.items[0], vec!["two"]);
    }

    #[test]
    fn gg_and_g_jump_within_column() {
        let key = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
        let path = env::temp_dir().join("tuido_gg_test.md");
        let _ = std::fs::remove_file(&path);
        let mut app = test_app("## Inbox\n\n- [ ] a\n- [ ] b\n- [ ] c\n", path);
        app.row = 1;
        app.handle_key(key('G')).unwrap();
        assert_eq!(app.row, 2);
        app.handle_key(key('g')).unwrap();
        assert_eq!(app.row, 2, "a single g does not move");
        app.handle_key(key('g')).unwrap();
        assert_eq!(app.row, 0);
        app.handle_key(key('g')).unwrap();
        app.handle_key(key('j')).unwrap();
        assert_eq!(app.row, 1, "g then another key cancels the g");
        assert!(!app.pending_g);
        app.handle_key(key('G')).unwrap();
        assert_eq!(app.row, 2);
    }

    #[test]
    fn digits_select_column() {
        let key = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
        let path = env::temp_dir().join("tuido_digit_test.md");
        let _ = std::fs::remove_file(&path);
        let mut app = test_app("## Inbox\n\n- [ ] a\n- [ ] b\n", path);
        app.handle_key(key('4')).unwrap();
        assert_eq!(app.col, 3);
        app.handle_key(key('1')).unwrap();
        assert_eq!(app.col, 0);
        app.handle_key(key('2')).unwrap();
        assert_eq!(app.col, 1);
        app.handle_key(key('9')).unwrap();
        assert_eq!(app.col, 1, "digits outside 1-4 do nothing");
    }

    #[test]
    fn filter_shows_only_matches_and_moves_within_them() {
        let key = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
        let path = env::temp_dir().join("tuido_filter_test.md");
        let _ = std::fs::remove_file(&path);
        let mut app = test_app("## Inbox\n\n- [ ] milk\n- [ ] Bread\n- [ ] eggs\n", path);
        app.handle_key(key('/')).unwrap();
        app.handle_key(key('e')).unwrap();
        assert_eq!(app.visible(0), vec![1, 2], "case-insensitive match on Bread and eggs");
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)).unwrap();
        app.handle_key(key('j')).unwrap(); // selects eggs, the second shown item
        app.handle_key(key('d')).unwrap();
        app.handle_key(key('d')).unwrap();
        assert_eq!(app.board.items[0], vec!["milk", "Bread"]);
        app.handle_key(key('e')).unwrap(); // the cursor is on Bread, the only shown item
        app.handle_key(key('x')).unwrap();
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)).unwrap();
        assert_eq!(app.board.items[0], vec!["milk", "Breadx"], "edit changes the shown item, not row 0");
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)).unwrap();
        assert_eq!(app.visible(0), vec![0, 1]);
    }

    #[test]
    fn filter_takes_line_editing_keys() {
        let key = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
        let ctrl = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
        let path = env::temp_dir().join("tuido_filter_edit_test.md");
        let _ = std::fs::remove_file(&path);
        let mut app = test_app("## Inbox\n\n- [ ] ab x\n- [ ] cd\n", path);
        app.handle_key(key('/')).unwrap();
        for c in "ab cd".chars() {
            app.handle_key(key(c)).unwrap();
        }
        app.handle_key(ctrl('w')).unwrap();
        assert_eq!(app.filter.iter().collect::<String>(), "ab ");
        assert_eq!(app.visible(0), vec![0]);
        app.handle_key(ctrl('a')).unwrap();
        assert_eq!(app.filter_cursor, 0);
        app.handle_key(ctrl('c')).unwrap();
        assert!(!app.filter_open && app.filter.is_empty());
    }

    #[test]
    fn x_marks_done_and_keeps_the_cursor() {
        let key = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
        let path = env::temp_dir().join("tuido_mark_done_test.md");
        let _ = std::fs::remove_file(&path);
        let mut app = test_app("## Inbox\n\n- [ ] hello\n- [ ] how are you\n- [ ] good\n", path.clone());
        app.row = 1;
        app.handle_key(key('X')).unwrap();
        assert_eq!(app.board.items[0], vec!["hello", "good"]);
        assert_eq!(app.board.items[3], vec!["how are you"]);
        assert_eq!((app.col, app.row), (0, 1), "cursor stays on the next item");
        assert!(std::fs::read_to_string(&path).unwrap().contains("- [x] how are you"));
        app.handle_key(key('X')).unwrap();
        assert_eq!((app.col, app.row), (0, 0), "last item done: cursor clamps up");
        app.handle_key(key('4')).unwrap();
        app.handle_key(key('X')).unwrap();
        assert_eq!(app.board.items[3], vec!["how are you", "good"], "X in Done does nothing");
    }

    #[test]
    fn plus_and_underscore_cycle_the_zoom() {
        let key = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE);
        let mut app = test_app("", PathBuf::new());
        let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 10)).unwrap();
        // Screen x of each column's title in the top row; None when the column is hidden.
        let mut title_x = |app: &App| {
            let buf = terminal.draw(|frame| app.draw(frame)).unwrap().buffer.clone();
            let row: String = (0..80).map(|x| buf[(x, 0)].symbol().to_string()).collect();
            (1..=COLUMNS.len())
                .map(|n| row.find(&format!("[{n}]")).map(|i| row[..i].chars().count()))
                .collect::<Vec<_>>()
        };
        app.handle_key(key('2')).unwrap();
        assert_eq!(title_x(&app), vec![Some(1), Some(21), Some(41), Some(61)]);
        app.handle_key(key('+')).unwrap();
        assert_eq!(title_x(&app), vec![Some(1), Some(14), Some(54), Some(68)], "half: Doing takes 40 of 80");
        app.handle_key(key('+')).unwrap();
        assert_eq!(title_x(&app), vec![None, Some(1), None, None], "full: only the selected column shows");
        app.handle_key(key('l')).unwrap();
        assert_eq!(title_x(&app), vec![None, None, Some(1), None], "the zoom follows the selection");
        app.handle_key(key('+')).unwrap();
        assert_eq!(app.zoom, 0, "+ wraps around to all equal");
        app.handle_key(key('_')).unwrap();
        assert_eq!(app.zoom, 2, "_ steps back");
    }

    #[test]
    fn civil_date_handles_epoch_leap_day_and_today() {
        assert_eq!(civil_date(0), "1970-01-01");
        assert_eq!(civil_date(11_016), "2000-02-29");
        assert_eq!(civil_date(20_805), "2026-12-18");
    }

    #[test]
    fn indented_lines_are_the_items_date_and_thread() {
        let text = "## Inbox\n\n- [ ] call\n  created: 2026-12-18\n  asked for a quote\n  - [ ] sub\n- [ ] old\n\n## Doing\n\n\n## Waiting\n\n\n## Done\n\n\n";
        let board = Board::parse(text);
        assert_eq!(board.items[0][0].created.as_deref(), Some("2026-12-18"));
        assert_eq!(board.items[0][0].notes, vec!["asked for a quote", "- [ ] sub"]);
        assert_eq!(board.items[0][1].created, None);
        assert_eq!(board.to_markdown(), text);
        let board = Board::parse("  stray\n## Doing\n  stray\n- [ ] a\n## Waiting\n  stray\n");
        assert!(board.items[1][0].notes.is_empty(), "indented lines after a heading are dropped");
        let nested = "## Inbox\n\n- [ ] a\n  - [ ] sub\n    - [ ] deep\n\n## Doing\n\n\n## Waiting\n\n\n## Done\n\n\n";
        assert_eq!(Board::parse(nested).to_markdown(), nested, "nested sub-items keep their indent");
        let tabs = Board::parse("- [ ] a\n\t- [ ] sub\n\t\t- [ ] deep\n");
        assert_eq!(tabs.items[0][0].notes, vec!["- [ ] sub", "\t- [ ] deep"], "tab indents keep their nesting");
        let board = Board::parse("- [ ] a\n  note\n  created: later\n");
        assert_eq!(board.items[0][0].created, None, "created: counts only as the first indented line");
        assert_eq!(board.items[0][0].notes, vec!["note", "created: later"]);
    }

    #[test]
    fn enter_opens_the_item_and_a_adds_a_note() {
        let key = |c| KeyEvent::new(c, KeyModifiers::NONE);
        let path = env::temp_dir().join("tuido_view_test.md");
        let _ = std::fs::remove_file(&path);
        let mut app = test_app("## Inbox\n\n- [ ] call\n", path.clone());
        app.handle_key(key(KeyCode::Enter)).unwrap();
        assert!(app.view);
        app.handle_key(key(KeyCode::Char('a'))).unwrap();
        for c in "quote sent".chars() {
            app.handle_key(key(KeyCode::Char(c))).unwrap();
        }
        app.handle_key(key(KeyCode::Enter)).unwrap();
        assert!(app.view && app.input.is_none(), "the box stays open after the note");
        let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();
        let screen: String = terminal.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(screen.contains("created: unknown") && screen.contains("\u{2022} quote sent"));
        assert_eq!(app.board.items[0][0].notes, vec!["quote sent"]);
        assert!(std::fs::read_to_string(&path).unwrap().contains("- [ ] call\n  quote sent\n"));
        app.board.items[0][0].notes.extend((1..=20).map(|i| format!("note {i}")));
        terminal.draw(|f| app.draw(f)).unwrap();
        let screen: String = terminal.backend().buffer().content().iter().map(|c| c.symbol()).collect();
        assert!(screen.contains("note 20"), "a long thread shows the newest note");
        assert!(screen.contains("created: unknown"), "and keeps the item's details on screen");
        app.handle_key(key(KeyCode::Char('j'))).unwrap();
        assert!(!app.view, "any other key closes the box");
        assert_eq!(app.row, 0, "the closing key does nothing else");
        app.handle_key(key(KeyCode::Char('a'))).unwrap();
        for c in "new".chars() {
            app.handle_key(key(KeyCode::Char(c))).unwrap();
        }
        app.handle_key(key(KeyCode::Enter)).unwrap();
        assert_eq!(app.board.items[0][1].created, Some(today()), "added items get a date");
    }

    #[test]
    fn word_motion() {
        let t: Vec<char> = "ab  cd".chars().collect();
        assert_eq!(word_left(&t, 6), 4);
        assert_eq!(word_left(&t, 4), 0);
        assert_eq!(word_right(&t, 0), 2);
        assert_eq!(word_right(&t, 2), 6);
    }
}
