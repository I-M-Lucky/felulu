# Felulu

A frosted-glass file manager for Windows, written in Rust with egui.

## Download and run

1. Open the [latest GitHub release](https://github.com/I-M-Lucky/felulu/releases/latest).
2. Download `Felulu.exe`.
3. Double-click it to launch Felulu.

No VS Code, Rust, or installer is needed. Felulu is currently unsigned, so Windows may show a SmartScreen warning; only run the executable if you trust its source.

## Build from source (developers)

1. Install Rust from https://rustup.rs (run `rustup-init.exe`).
2. When asked, install the Visual Studio C++ Build Tools ("Desktop development with C++").
3. Open a new terminal and check: `cargo --version`

In the project folder, run:

       cargo run --release

The first build takes a few minutes. The executable is then at `target\release\felulu.exe`.

## Turn on the frost

Windows Settings > Personalization > Colors > Transparency effects: On.
The blur can look flat while the window is not focused or in battery saver.

## Use

| Action | How |
|---|---|
| Open | Double-click |
| Action wheel | Right-click or two-finger tap an item |
| Move / copy | Drag onto a folder, sidebar, path or tab; Ctrl copies, Shift moves |
| Copy to another program | Drag out of the window |
| Resize the window | Drag any edge or corner |
| Resize columns | Drag the line between headings |
| New folder / Properties | Ctrl+Shift+N / Alt+Enter |
| Convert a file | Wheel > Convert > format |
| Select several | Ctrl+click or Shift+click |
| Select by mouse | Drag a selection box around items |
| Copy, cut, paste | Ctrl+C, Ctrl+X, Ctrl+V |
| Undo | Ctrl+Z |
| Glass style | `...` > Theme |
| Rename / Delete / Refresh | F2 / Delete / F5 |
| Back, forward, up | Alt + Left, Right, Up |
| Search | Type, then Enter |

- **Home**: folders and recently opened files.
- **This PC**: drives and free space.
- Folder lists are grouped by modified date and can be sorted by name, date, type, or size.
- The View menu provides Details, List, Tiles, Content, and small/medium/large/extra-large icon layouts.
- Details columns can be selected from View > Choose columns; grouping can use name, date, type, or size.
- Sorting also supports creation/access dates and extensions, and file extensions can be toggled in View.
- The details pane stays open and shows selected-item properties and previews.
- File copy/paste uses the Windows file clipboard, so files can be pasted into and out of Explorer.
- Image and video thumbnails use image decoding and Windows Explorer's thumbnail provider.
- **Gallery**: pictures from your user folder and non-C: drives, grouped by month.
  AppData, program folders and files under 20 KB are skipped.
  The first scan can take a while.

## Converting

Images convert to PNG, JPG, WEBP, BMP, TIFF, AVIF and PDF with nothing extra. Word, Excel, PowerPoint and PDF conversions need Microsoft Office or LibreOffice (images to DOCX or PPTX need Office). HEIC needs ImageMagick.

## Files

- `src/main.rs`: app window, toolbar, sidebar, actions
- `src/views.rs`: Home, This PC, Gallery, thumbnails
- `src/theme.rs`: colours, frost tint, font, icons
- `src/fs_ops.rs`: copy, move, ZIP and other file work
- `assets/folder-icon.png`: folder artwork and source for the window and executable icons

## Tweaks

- More or less frost: change `105` in `backdrop()` in `src/theme.rs` (lower is clearer).
- Show smaller pictures in Gallery: change `20_000` (bytes) in `src/main.rs`.

## If the build fails

- `link.exe not found`: install the C++ Build Tools (step 1.2).
- `access is denied` on felulu.exe: close the running app and build again.
- Anything else: copy the first `error` block and send it.
