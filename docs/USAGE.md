# FileDrop Usage Guide

## Starting FileDrop

```bash
filedrop
filedrop --config ~/my-filedrop.toml
```

On first run FileDrop creates `~/.config/filedrop/config.toml` and the receive
directory (`~/Downloads/FileDrop` by default), generates a TLS identity under the data
directory, and starts the encrypted receiver plus LAN discovery.

The header shows the device name, the listening address, and any transfers
awaiting approval. The footer shows the last status message and the keys that are
valid on the current screen. Press `?` or `F1` at any time for the scrollable help
overlay. `Ctrl+C` quits immediately.

## Sending files

1. Start FileDrop on the other machine and open **Receive Files**. Note its
   six-character pairing code.
2. On the sender, open **Send Files**. Devices discovered on the LAN appear in the
   left panel, with their address and pinned certificate fingerprint.
3. Select the receiver and press `Enter`, then type the six-character code
   (hyphens are optional) and press `Enter`.
4. The file browser opens at your Downloads directory.
   - `↑`/`↓` moves the cursor (or `j`/`k`).
   - `Enter` opens a directory, or marks a file.
   - `Space` marks/unmarks the highlighted file or directory.
   - `A` adds the current directory recursively.
   - `a` marks every file in the current directory.
   - `u` clears the selection.
   - `h` shows or hides hidden files.
   - `Backspace` goes to the parent directory.
   - `C` continues to the confirmation screen.
5. Review the file count, total size and receiver, then press `Enter` to send.
6. On the receiver, open **Receive Files**, select the pending request and press
   `A` to approve or `X` to reject. Nothing is uploaded before approval.
7. Both sides display progress. Speed and ETA are shown on the sender. Press `C`
   on the Send screen to cancel; the receiver can cancel with `C` on its selected
   active transfer.

Received files are written to a temporary directory, hashed with SHA-256, and only
then moved into the receive directory. Existing files are never overwritten; a
name such as `report.pdf` becomes `report (1).pdf` when necessary. Directory
transfers preserve their relative structure.

After completion press `Enter` for a new transfer or `Esc` to return to the menu.
Leaving the Send screen with `Esc` does **not** cancel a running transfer; reopen
Send Files to see it. The status line reports completion from anywhere in the app.

## Receiving files

**Receive Files** shows:

- listening address and port;
- the current pairing code and its remaining lifetime;
- the pinned certificate fingerprint (short form);
- destination directory and approval policy;
- pending and active sessions with progress and per-file details.

Press `N` to rotate the pairing code immediately. The receiver never auto-approves
a transfer. Session rows are newest first; pending requests are at the top.

## Downloads Organizer

Open **Downloads Organizer**. FileDrop scans the configured Downloads directory
read-only. Directories are not followed or moved, and symlinks are skipped.

- `S` rescans.
- `1`/`2`/`3` sort by name, size or modification date.
- Large files (default ≥ 500 MiB) are highlighted and listed in the summary.
- `P` builds a preview: every source file, its category destination, and any
  collision rename. The preview does not touch the filesystem. Use `[` and `]`
  to scroll through longer plans.
- `X` asks for confirmation, then moves the files. `Enter` confirms; `Esc`
  cancels. Pressing `X` without a preview builds one first.
- `U` asks for confirmation and restores the most recent move batch.

Categories are configured as extension → category. Files with unknown or missing
extensions go to **Other**. Move operations create category directories under
Downloads and never overwrite an existing file. Cross-filesystem moves fall back
to a create-new copy followed by removal of the source.

Undo restores only moves that are still safe: the destination must exist, the
original source path must be free, and the original directory must still exist.
Conflicts are reported and left untouched. The journal is append-only and records
both moves and undo operations.

The organizer never deletes files and never runs automatically.

## Transfer history

**Transfer History** lists the most recent 200 entries with direction (`SENT` /
`RECV`), peer, file count, size, status and error detail. History is appended to
`~/.local/share/filedrop/history.jsonl`. Malformed trailing lines are ignored on
startup, so a crash cannot make the app unusable.

## Settings

**Settings** shows the effective configuration, data locations and security
posture. The confirmation preference can be toggled with `Space` and written with
`S`. Network, path and limit changes require editing the configuration file and
restarting FileDrop. Receiver approval is always mandatory.

## Command-line options

```
filedrop [OPTIONS]

--config <PATH>   Use a specific configuration file
--check-config    Validate the configuration and exit
--version, -V     Print version
--help, -h        Print help
```

`--check-config` loads the file if present or creates the default, then validates
all invariants and prints the principal paths and ports.

## Leaving FileDrop

Press `Q` from the main menu, or `Ctrl+C` anywhere. Running transfers are
cancelled, the server is asked to shut down gracefully, and the terminal is
restored (including on a panic). Incomplete session temporary directories are
removed; stale ones older than 24 hours are cleaned at the next startup.

## Resetting state

Deleting these files is optional and never done by FileDrop:

- identity: remove `~/.local/share/filedrop/identity/`; a new certificate and a new
  fingerprint are generated. Devices must discover the new fingerprint.
- history/journal: remove the corresponding `.jsonl` files.
- configuration: remove `config.toml` to get a fresh default.

Never delete the journal if you still need undo information for past moves.
