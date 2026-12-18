# Changelog

All notable changes to tuido are listed here, newest first.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added
- `X` marks the selected item done. It moves to Done and the cursor stays in its column, on the next item.
- `+` focuses the selected column, like lazygit's screen modes. Each press widens it to half the screen, then the whole screen, then back to all columns equal. `_` steps the other way.
- `Enter` opens the selected item in a box with its column, created date and notes. `a` in the box adds a note.
- New items get a `created:` line with the date. Indented lines under an item are kept as its notes.

### Changed
- The help overlay is three rows taller and one column wider to fit the new keys.

## [0.5.0] - 2026-12-15

### Added
- `/` filters items by text, ignoring case. `Enter` keeps the filter and `Esc` clears it.
- The filter takes the same line-editing keys as the add and edit input.
- Pushing a `v*` tag publishes a GitHub release with static Linux x86_64 and aarch64 binaries.

### Changed
- The help overlay is one row taller to fit the new key.

## [0.4.0] - 2026-12-15

### Added
- Number keys `1`–`4` jump to Inbox, Doing, Waiting, or Done.
- Column titles show their number, such as `[1] Inbox`.

### Changed
- The help overlay is one row taller to fit the new key.

## [0.3.0] - 2026-12-15

### Added
- `gg` selects the first item in the column and `G` selects the last.

## [0.2.0] - 2026-12-14

### Added
- Shell-style line-editing keys in the add and edit input: `Ctrl-W`, `Ctrl-U`, `Ctrl-K`, `Ctrl-A`, `Ctrl-E`, and word motion with `Alt-b` and `Alt-f`.

### Changed
- Items are deleted with `dd` instead of a single `d`.
- The pending `d` times out after one second.

## [0.1.0] - 2026-12-10

### Added
- Kanban board in the terminal for a `todo.md` file, with four columns: Inbox, Doing, Waiting, and Done.
- Finds the nearest `todo.md` by walking up from the current directory to home, as the `fdtodo` script does.
- Vim-style movement with `h`, `j`, `k`, and `l`.
- Move items between columns with `H` and `L`, and within a column with `J` and `K`.
- Add with `a`, edit with `e`, and delete items.
- Reloads the file when it changes on disk.
- Wraps long items and colors the active column.
- Help popup with `?`.
