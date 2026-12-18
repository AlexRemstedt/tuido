# tuido

A kanban board in the terminal for a `todo.md` file.

## Find the file

tuido starts in the current directory. It walks up to your home directory. It opens the first `todo.md` it finds. When there is none, it uses `~/todo.md`.

## Keys

| Key | Action |
|-----|--------|
| `h` `l` | Select the previous or next column |
| `1` `2` `3` `4` | Select Inbox, Doing, Waiting, or Done |
| `+` `_` | Focus the column: make it half the screen, then the whole screen, then all equal again. `_` steps back. |
| `j` `k` | Select the next or previous item |
| `gg` `G` | Select the first or last item |
| `Enter` | Open the item: its text, column, created date and notes. `a` adds a note. Any other key closes it. |
| `/` | Filter items by text. `Enter` keeps the filter, `Esc` clears it. |
| `H` `L` | Move the item to the previous or next column |
| `X` | Mark the item done: move it to Done and select the next item |
| `J` `K` | Move the item down or up |
| `a` | Add an item to Inbox |
| `e` | Edit the item |
| `dd` | Delete the item. Press the second `d` within one second. |
| `?` | Show the keys |
| `q` | Quit |

In the input line, press Enter to accept. Press Esc to cancel.

## File format

Each column is a `##` heading. Each item is one `- [ ]` line. Items under Done are `- [x]`. Indented lines under an item belong to it: `created:` holds the date the item was added, in UTC, and the other lines are its notes.

```markdown
## Inbox

- [ ] Call the supplier
  created: 2026-12-18
  Asked for a quote

## Doing

## Waiting

## Done

- [x] Send the report
```

tuido writes the file after every change. It reads the file again when another program changes it.

## Install

Download the archive for your platform from the [latest release](https://github.com/AlexRemstedt/tuido/releases/latest). It holds the `tuido` binary. Releases are built for Linux on x86_64 and aarch64.

Or build it from source:

```sh
cargo install --path .
```
