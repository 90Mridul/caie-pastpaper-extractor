# CAIE Past Paper & Mark Scheme Extractor

<img src="web/icon.svg" alt="CAIE Paper Desk icon" width="56">

A lightweight Rust app that runs a local web interface for finding CAIE AS & A Level papers, indexing question numbers, and viewing the matching question and mark-scheme sections. It replaces the former Streamlit/Python desktop workflow with one small local server and a browser tab.

## Features

- Search is on demand: selecting paper details does not start downloads.
- Supports four-digit syllabus codes, years from 2000 onward, all three exam sessions, and paper variants.
- Tries configured archives sequentially and accepts only actual PDF responses.
- Lists detected question numbers and shows question-paper and full-width mark-scheme crops, including marking points and guidance/comments.
- Displays an MCQ answer when a mark-scheme answer key can be identified.
- Provides links to the original full PDFs and identifies the archive used for each.
- Keeps downloaded PDFs in `downloads/` until the user removes them; switching papers or clearing the page does not delete files.
- Processes PDFs locally and serves only on the loopback interface (`127.0.0.1`).
- Adds no watermark and leaves source PDFs unchanged.

Question detection depends on the source PDF's text and layout. The app reports what it detects but cannot guarantee every archive has every paper or that every unusual layout is indexed correctly. Use the full-PDF links to verify the source when a section is missing.

## Requirements

- Rust 1.88 or later (Cargo is included with Rust)
- Internet access when retrieving papers; PDFium is downloaded and integrity-checked on first run
- A modern browser

No Python, Streamlit, or separate desktop PDF application is required.

## Run on Windows

Install Rust from [rustup.rs](https://rustup.rs/), clone the repository, and run:

```powershell
git clone https://github.com/90Mridul/caie-pastpaper-extractor.git
cd caie-pastpaper-extractor
.\run_web.bat
```

The first launch compiles the app and caches PDFium. Later launches reuse both. You can also run it directly:

```powershell
cargo run --release
```

The app prints its local URL (normally <http://127.0.0.1:8501>) and opens it in your browser. If that port is in use, it tries ports 8502 through 8510. Keep the terminal open while using the app; press Ctrl+C there to stop it.

## Run on macOS or Linux

Install Rust with rustup, then run:

```bash
cargo run --release
```

The app prints and opens its local URL. If the browser does not open automatically, copy the URL from the terminal.

## Use

1. Enter a four-digit CAIE syllabus code.
2. Select the year, session (`s` May/June, `w` October/November, or `m` February/March), and variant (for example `12`, `22`, or `42`).
3. Click **Find paper**. The app fetches the question paper and mark scheme, then indexes them locally.
4. Choose a detected question number. Its question-paper crop, corresponding mark-scheme crop(s), and any detected MCQ answer appear below.
5. Use the full-PDF links to inspect or save the original source files.

## Sources and availability

The downloader tries the direct URL patterns for these sources in sequence:

- [PapaCambridge](https://pastpapers.papacambridge.com/)
- [PastPapers.co](https://pastpapers.co/caie/a-level/)
- [BestExamHelp](https://bestexamhelp.com/)
- [XtremePapers](https://papers.xtremepape.rs/index.php?dirpath=./CAIE/AS+and+A+Level/&order=5)
- [Dynamic Papers](https://dynamicpapers.com/)

Subject-specific URL mappings are configured for syllabus codes `9700`, `9701`, `9702`, `9706`, `9708`, `9609`, `9618`, and `9709`. Custom four-digit codes still try the general PapaCambridge and Dynamic Papers patterns. Archives can change their directory structures, block automated downloads, or lack a particular paper; a directory page or HTML viewer is not treated as a PDF.

## Local files, privacy, and memory use

PDFs are cached in `downloads/`. They are not automatically deleted, and the folder is excluded from Git. Delete files from that folder manually when you want to reclaim disk space. Do not commit downloaded papers.

The server binds only to `127.0.0.1`; it is not intended to be exposed to a network. When **Find paper** is pressed, the selected details are used to request the PDFs from the configured third-party archives. Downloaded files are parsed and rendered on your computer.

To keep memory use modest, requests run sequentially, downloaded PDFs are streamed to disk with a size limit, only question/crop metadata is retained, and PDF documents are reopened to render a requested crop rather than holding rendered pages in memory. Only the most recent paper's index is kept in memory.

## Development

```powershell
cargo fmt --check
cargo test
cargo build --release
```

`cargo run -- --no-browser` starts the local server without opening a browser, which is useful for automated checks. The page and API are served from the same binary.

## License and paper rights

The application code is MIT-licensed; see [LICENSE](LICENSE). CAIE papers, mark schemes, and materials on third-party archives remain subject to their respective owners' rights and each source site's terms. The app does not remove source watermarks or attribution.
