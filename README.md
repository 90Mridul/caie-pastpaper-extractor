# CAIE Past Paper & Mark Scheme Extractor

A Streamlit web app that downloads CAIE AS & A Level papers, extracts a selected question and its corresponding mark-scheme section, and displays them side by side.

## Features

- On-demand extraction: changing exam selections does not start a download. Click **Extract** to fetch and process the selected paper.
- Archive years from 2000 through the current year. Actual availability depends on the subject, session, paper variant, and archive.
- Question-specific QP and mark-scheme images, including multi-page questions and subparts where detected.
- MCQ answer display when the mark-scheme answer key can be identified.
- Sequential source fallbacks; HTML error/viewer pages are rejected instead of being treated as PDFs.
- ZIP export containing the selected question and mark-scheme images.
- Downloaded PDFs are cached in `downloads/` and remain there until manually deleted. **Clear** clears the current results; it does not delete downloaded files.
- The app adds no watermark and does not remove source watermarks or attribution.

## Requirements

- Python 3 (Python 3.10 or later recommended)
- Internet access to retrieve papers from the configured archives

Python packages are listed in [`requirements.txt`](requirements.txt): Streamlit, PyMuPDF, and Pillow.

## Installation

Clone the repository and enter its folder:

```powershell
git clone https://github.com/90Mridul/caie-pastpaper-extractor.git
cd caie-pastpaper-extractor
```

Create and activate a virtual environment (recommended), then install dependencies:

```powershell
py -m venv .venv
.\.venv\Scripts\Activate.ps1
python -m pip install --upgrade pip
python -m pip install -r requirements.txt
```

If PowerShell prevents environment activation, either allow activation for the current terminal or run the app using the virtual environment's executable directly:

```powershell
.\.venv\Scripts\streamlit.exe run app.py
```

On macOS or Linux, the equivalent setup is:

```bash
python3 -m venv .venv
source .venv/bin/activate
python -m pip install --upgrade pip
python -m pip install -r requirements.txt
```

## Run

Start the app from the repository folder:

```bash
streamlit run app.py
```

Then open the local URL printed by Streamlit, usually <http://localhost:8501>. On Windows, `run_web.bat` can also be used to start the web app.

To use a different port:

```bash
streamlit run app.py --server.port 8502
```

## Use

1. Select a subject, or choose **Custom Subject Code** and enter a four-digit CAIE syllabus code.
2. Select the exam year and series:
   - `s`: May / June
   - `w`: October / November
   - `m`: February / March
3. Enter the paper variant, for example `12`, `22`, or `42`.
4. Enter a question number from 1 to 99.
5. Click **Extract**. The app fetches the question paper and mark scheme, indexes their questions, and displays the selected content.
6. Use **Save Q… (ZIP)** to download the extracted images.
7. Use **Clear** to clear the current result. The cached source PDFs remain in `downloads/`.

The app lists the question numbers it detected in the downloaded PDFs. Detection depends on the source PDF's text and layout; unusual layouts may not index every question correctly. If a question or mark-scheme section is not found, verify the year, session, and variant, then try another available variant or report the paper details with the issue.

## Subjects and source availability

The preconfigured subjects are:

| Syllabus code | Subject |
| --- | --- |
| 9709 | Mathematics |
| 9702 | Physics |
| 9701 | Chemistry |
| 9618 | Computer Science |

Other four-digit codes can be entered as custom subjects. The downloader tries the configured PapaCambridge and Dynamic Papers URL patterns for custom codes. Additional subject-specific routes are currently mapped for codes `9700`, `9701`, `9702`, `9706`, `9708`, `9609`, `9618`, and `9709`.

Configured archive sources:

- [PapaCambridge](https://pastpapers.papacambridge.com/)
- [PastPapers.co](https://pastpapers.co/caie/a-level/)
- [BestExamHelp](https://bestexamhelp.com/exam/cambridge-international-a-level/)
- [XtremePapers](https://papers.xtremepape.rs/index.php?dirpath=./CAIE/AS+and+A+Level/&order=5)
- [Dynamic Papers](https://dynamicpapers.com/)

Sources are attempted one at a time until a valid PDF is found. Mirrors may be unavailable, rate-limited, or missing a particular year or variant; an archive's directory page or an HTML PDF viewer is not necessarily a direct PDF download. The app does not guarantee that every listed paper is available from every source.

## Local files and privacy

Source PDFs are saved under `downloads/`, which is intended for local cache files and is excluded from version control. Files are not automatically deleted, including after switching papers or pressing **Clear**. To reclaim disk space, stop using the app and manually remove the PDFs from that folder.

When **Extract** is clicked, the app requests the selected paper from the configured third-party source websites. The PDFs are then parsed and rendered locally by the app.

## Development and tests

Run the test suite from the repository root:

```bash
python -m unittest discover -s tests -v
```

Compile-check the Python files:

```bash
python -m compileall -q app.py downloader.py extractor.py tests
```

## Project layout

```text
app.py              Streamlit interface and extraction flow
downloader.py       Paper URL generation, source fallbacks, and local caching
extractor.py        PDF question indexing, mark-scheme indexing, and rendering
tests/              Regression tests for PDF indexing and source URLs
requirements.txt    Python dependencies
run_web.bat         Windows web-app launcher
downloads/          Local paper cache (not committed)
```

## Copyright and license

This repository's code is provided under the MIT License. CAIE papers, mark schemes, and materials hosted by third-party archives remain subject to their respective owners' rights and the source websites' terms. Source watermarks and attribution are preserved; the app only avoids adding a new watermark.
