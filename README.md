# Find Text In Files

**English** | [Português](README.pt-BR.md)

**Text search across many files, written in Rust, with the Windows 11 look and feel.**

Find Text In Files searches for a text in every file of a folder, subfolders included, and uses all CPU cores to do it. The interface is built with egui and follows the WinUI 3 (Fluent) design. The program runs on Linux (Wayland and X11) and on Windows.

![Search results in the light theme](docs/images/resultados-claro.png)

![Search results in the dark theme](docs/images/resultados-escuro.png)

> The interface is available in Portuguese and English: it follows the system language and can be changed in Settings → Appearance → Language.

## What runs in parallel

| Task | How it is done |
|---|---|
| **Folder walk** | All cores walk the folders and search the files at the same time. |
| **Reading and search** | Each file is read whole, up to 32 MB, or in 1 MB blocks. In most cases the search runs on the raw bytes, before any decoding, and most files leave at that point without being decoded. |
| **Binary files** | Images, executables and other binary files are detected and skipped. |
| **Results** | The first results show up while the search goes on. The status bar shows the progress and the file count. |
| **Memory** | When another search starts, the memory of the previous one is given back to the system. |

## Features

- Case-insensitive text search, accented letters included.
- File type filter with wildcards, separated by commas: `*.*`, `*.m`, `*.i*`.
- Editable list of ignored extensions. The **Default** button restores the original list.
- ISO-8859-1 (Windows-1252), UTF-8 and IBM850 encodings. A file that starts with a UTF-8 BOM is read as UTF-8.
- Each result shows the line number and the excerpt with the text highlighted. Double-clicking the file name opens the file.
- Date and time of the last modification right after the path. A switch on the **Settings** page shows or hides it.
- **Settings** page with the theme (light, dark or the system's), the language (Brazilian Portuguese or English) and the accent color. The navigation pane remembers whether it was left open or closed.

![Settings page with theme, language, accent color and modified date](docs/images/configuracoes.png)

- **Export all** saves the paths with the lines found. **Export list** saves only the paths.
- History of folders, file types and searched texts.
- On Linux, the program creates or updates its shortcut in the applications menu when it starts.

## Download

The binaries are on the [releases](https://github.com/germanohs/FindTextInFiles/releases) page:

| System | File |
|---|---|
| Linux (x86-64) | `FindTextInFiles-<version>-linux-x86_64.tar.gz` |
| Windows (x86-64) | `FindTextInFiles-<version>-windows-x86_64.zip` |

Each file has a `.sha256` next to it to check the download:

```bash
sha256sum -c FindTextInFiles-0.0.2-linux-x86_64.tar.gz.sha256
```

On Linux, extract the archive and run `./FindTextInFilesRust`. On Windows, extract the zip into a folder you can write to (the program saves its settings in a JSON file next to the executable) and open `FindTextInFilesRust.exe`.

## Build

You need Rust installed. In the project root:

```bash
cargo build --release                                              # default version (wgpu)
cargo build --release --no-default-features --features usar-glow   # OpenGL version
```

Each release build increments the build number in `build_info.txt`, and that number shows in the window title. This repository's `.cargo/config.toml` builds with `target-cpu=native`, which is great for your machine, but the binary may not run on older processors. To distribute it, put `RUSTFLAGS="-C target-cpu=x86-64-v2"` before the build command.

## Performance

In a folder with 124 thousand files (3.7 GB, mostly source code and text), searching for a rare term, on Linux on an Intel Core i9-14900HX:

| Program | Time |
|---|---:|
| Find Text In Files | about 0.09 s |
| ripgrep | 0.09 to 0.15 s |
| ugrep | 0.15 s |
| grep (GNU) | 1.7 s |

The other programs' numbers are from 12/10/2026, in the same folder. Find Text In Files' results were checked byte by byte against the program's previous version, in the same cases. Times vary with the machine and the disk.

## Status

The Linux version opens and shows the window, and the searches were checked with the same code. The Windows version is built from that code, but it has not been tested on a real Windows machine yet.

## License

MIT. See the [LICENSE](LICENSE) file.
