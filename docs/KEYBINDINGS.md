# Keyboard Reference

FileDrop is keyboard-only. The footer always shows the keys for the current
screen; `?` or `F1` opens the scrollable in-app reference.

## Global

| Key | Action |
|-----|--------|
| `?` / `F1` | Toggle help overlay |
| `↑` / `↓` (in help) | Scroll help |
| `PageUp` / `PageDown` (in help) | Scroll help by 10 lines |
| `Esc` (in help) | Close help |
| `Ctrl+C` | Quit immediately |
| `Esc` | Go back / cancel the current step |
| `Q` (main menu) | Quit |

## Main menu

| Key | Action |
|-----|--------|
| `↑` / `k` | Move selection up |
| `↓` / `j` | Move selection down |
| `Enter` | Open the selected screen |
| `1` … `6` | Jump to Send, Receive, Organizer, History, Settings, About |
| `Q` | Quit |

## Send Files

### Device selection

| Key | Action |
|-----|--------|
| `↑` / `k` | Previous device |
| `↓` / `j` | Next device |
| `Enter` | Select the device and open pairing |
| `Esc` | Return to the main menu |

### Pairing

| Key | Action |
|-----|--------|
| Letter/digit | Add to the six-character code (case-insensitive) |
| `Backspace` | Remove the last character |
| `Enter` | Submit the code |
| `Esc` | Back to device selection |

### File browser

| Key | Action |
|-----|--------|
| `↑` / `k` | Previous entry |
| `↓` / `j` | Next entry |
| `Enter` | Open a directory, or mark/unmark a file |
| `Space` | Mark/unmark the highlighted file or directory |
| `A` | Add the current directory recursively |
| `a` | Mark all files in the current directory |
| `u` | Clear the selection |
| `h` | Show/hide hidden entries |
| `Backspace` / `←` | Parent directory |
| `C` | Continue to confirmation |
| `Esc` | Back to device selection |

Symlinks are displayed but cannot be selected. Directory content is sent
recursively, without following symlinks.

### Confirm and transfer

| Key | Action |
|-----|--------|
| `Enter` (confirm) | Start the transfer |
| `Esc` (confirm) | Back to the file browser |
| `C` (transfer) | Cancel the transfer |
| `Esc` (transfer) | Return to the menu; the transfer continues |
| `Enter` (result) | Start a new transfer |
| `Esc` (result) | Return to the menu |

## Receive Files

| Key | Action |
|-----|--------|
| `↑` / `k` | Previous actionable session |
| `↓` / `j` | Next actionable session |
| `A` | Approve the selected pending transfer |
| `X` | Reject the selected pending transfer |
| `C` | Cancel the selected open/active transfer |
| `N` | Rotate the pairing code |
| `R` | Refresh the session list (also refreshed automatically) |
| `Esc` | Return to the main menu |

## Downloads Organizer

| Key | Action |
|-----|--------|
| `↑` / `k` | Previous file |
| `↓` / `j` | Next file |
| `S` | Rescan Downloads read-only |
| `P` | Build a preview plan (no changes) |
| `1` | Sort by name |
| `2` | Sort by size, largest first |
| `3` | Sort by modification date, newest first |
| `[` / `]` | Scroll the plan preview up/down by 8 files |
| `X` | Confirm and execute the preview (or build one first) |
| `U` | Confirm undo of the most recent move batch |
| `Enter` (dialog) | Confirm the displayed action |
| `Esc` (dialog) | Cancel the dialog |
| `Esc` (no dialog) | Discard preview, then return to the menu |

## Transfer History

| Key | Action |
|-----|--------|
| `↑` / `k` | Scroll up |
| `↓` / `j` | Scroll down |
| `Esc` | Return to the main menu |

## Settings

| Key | Action |
|-----|--------|
| `↑` / `↓` | Select a preference |
| `Space` | Toggle the selected preference |
| `S` | Save configuration |
| `Esc` | Return to the main menu |

## About

| Key | Action |
|-----|--------|
| `Esc` / `Enter` / `Q` | Return to the main menu |
