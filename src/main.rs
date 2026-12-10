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

fn main() {
    let path = find_todo();
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    print!("{}", Board::parse(&text).to_markdown());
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
