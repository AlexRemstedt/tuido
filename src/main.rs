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

fn main() {
    println!("{}", find_todo().display());
}
