<p align="center"><img src="docs/logo.svg" width="96" alt="VibeView"></p>
<h1 align="center">VibeView</h1>
<p align="center">A native PDF reader for Windows that you can draw in.</p>
<p align="center"><a href="https://github.com/Henny263462/vibeview/releases/latest/download/VibeView-Setup.exe">Download for Windows</a> · <a href="https://henny263462.github.io/vibeview/">Website</a></p>

![A PDF with handwriting, a highlight and the tool bar](docs/shots/page-dark.webp)

VibeView opens PDF files, and you write, draw and highlight right on the pages. Everything is saved in the PDF itself, so other readers show it too.
It is written entirely in Rust: [hayro](https://github.com/LaurenzV/hayro) reads and renders the pages, and [GPUI](https://www.gpui.rs) draws the interface on the graphics card. There is no browser inside.

The interface speaks English and German. It follows Windows, or you choose under Settings.

## Download

For Windows 10 and 11, 64-bit:

- [VibeView-Setup.exe](https://github.com/Henny263462/vibeview/releases/latest/download/VibeView-Setup.exe) installs it for your account, without administrator rights. You can remove it in the Windows settings.
- [VibeView.exe](https://github.com/Henny263462/vibeview/releases/latest/download/VibeView.exe) is the portable version: one file that runs from anywhere.

The files are not signed, so Windows may warn you on the first start. Choose "More info" and then "Run anyway" if you trust them, or [build it yourself](#build).

### Default app for PDFs

Windows does not let a program make itself the default. In VibeView, open Settings, Default app and click the button. It opens the right page in the Windows settings, and there you click "Set default". This works for the portable version as well.

### Updates

VibeView updates itself, installed or portable. It looks for a new version at the start and every hour, loads it in the background, compares its SHA-256 with the one GitHub lists and uses it from the next start on. "Restart" at the top switches at once.
Under Settings, Updates you can turn this off or change the channel:

| Channel | What you get |
| --- | --- |
| Release | Finished versions |
| Dev | A new build after every change to the program. It may have bugs. Also under [Releases](https://github.com/Henny263462/vibeview/releases) |

If you go back from Dev to Release, you keep your build until a newer release is out.
The check asks GitHub for the list of versions and sends nothing about you or your files. A program you built yourself does not update.

## What it does

**Reading**
- Tabs, page thumbnails, table of contents, links
- Search in the whole document (`Ctrl F`)
- Opens each PDF where you stopped reading
- PDFs with a password, printing, full screen (`F11`)
- Select and copy text

**Drawing**
- Pens with pressure, highlighter, two kinds of eraser, lasso, shapes
- Hold the pen still at the end of a stroke and it becomes a clean line, circle, rectangle or triangle
- Select text and highlight it in five colours (`Ctrl H` takes the colour of your highlighter)
- Move, scale, recolour and delete what you have drawn, also after saving
- Touch: scroll with one finger, zoom with two. If you like, the finger draws too

## How drawings are saved

Drawings and highlights become ordinary PDF annotations. VibeView appends them to the end of the file and leaves the original content untouched, so saving is quick and nothing in the document changes.
Only drawings made with VibeView can be changed in it. Annotations from other programs are shown, but stay as they are.

Not included yet: filling in forms, adding text notes, and moving or deleting pages.

## Build

You need Windows 10 or 11, [Rust](https://rustup.rs) and the C++ build tools of Visual Studio.

```
git clone https://github.com/Henny263462/vibeview
cd vibeview
cargo build --release
```

The program is then `target/release/vibeview.exe`. Tests run with `cargo test --workspace`.

### Publishing

GitHub builds, tests and publishes. Every push to `main` that changes more than texts becomes a dev build such as `0.1.1-dev.14`, and the ten newest stay online.
For a release, open Actions, Build, "Run workflow" and enter the version, or run `gh workflow run build.yml -f version=0.2.0`. The version comes from there, not from `Cargo.toml`.

## Code

| Folder | Content |
| --- | --- |
| `crates/core` | Reading and writing PDF files, text, search, ink. No window, fully tested |
| `crates/update` | Finds, loads and installs new versions |
| `crates/lang` | English and German texts |
| `crates/app` | The program |
| `tools` | Installer and scripts for the logo, the symbols and the version number |

The feature `drive` lets a script operate the app and take pictures. It is only for tests.

## License

[AGPL-3.0](LICENSE). Fonts and symbols have their own licenses in [licenses](licenses).
