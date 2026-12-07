import os
import urllib.request
from urllib.parse import quote
from typing import Optional, Tuple, List

PAPERS_DIR = os.path.join(os.path.dirname(__file__), "downloads")
os.makedirs(PAPERS_DIR, exist_ok=True)

SOURCES = [
    # papacambridge mirror
    "https://pastpapers.papacambridge.com/directories/CAIE/CAIE-pastpapers/upload/{filename}",
    # PapaCambridge download endpoint
    "https://pastpapers.papacambridge.com/download_file.php?files=https%3A%2F%2Fpastpapers.papacambridge.com%2Fdirectories%2FCAIE%2FCAIE-pastpapers%2Fupload%2F{filename}",
    # dynamicpapers standard CDN
    "https://dynamicpapers.com/wp-content/uploads/2015/09/{filename}",
    # alternative PapaCambridge path
    "https://pastpapers.papacambridge.com/directories/CAIE/CAIE-pastpapers/{subject_code}/{filename}",
]

PASTPAPERS_SUBJECT_SLUGS = {
    "9701": "Chemistry-9701",
    "9702": "Physics-9702",
    "9709": "Mathematics-9709",
    "9700": "Biology-9700",
    "9706": "Accounting-9706",
    "9708": "Economics-9708",
    "9609": "Business-9609",
}

BESTEXAM_SUBJECT_SLUGS = {
    "9700": "biology-9700",
    "9701": "chemistry-9701",
    "9702": "physics-9702",
    "9706": "accounting-9706",
    "9708": "economics-9708",
    "9609": "business-9609",
    "9618": "computer-science-9618",
    "9709": "mathematics-9709",
}

XTREMEPAPERS_SUBJECT_FOLDERS = {
    "9700": "Biology (9700)",
    "9701": "Chemistry (9701)",
    "9702": "Physics (9702)",
    "9706": "Accounting (9706)",
    "9708": "Economics (9708)",
    "9609": "Business (9609)",
    "9618": "Computer Science (for first examination in 2021) (9618)",
    "9709": "Mathematics (9709)",
}

def format_filename(subject_code: str, session: str, year: int or str, doc_type: str, paper_variant: str) -> str:
    year_str = str(year)[-2:]
    return f"{subject_code}_{session.lower()}{year_str}_{doc_type.lower()}_{paper_variant}.pdf"

def source_urls_for_paper(filename: str, subject_code: str, year: str, session: str) -> List[str]:
    urls = [
        source.format(filename=filename, subject_code=subject_code)
        for source in SOURCES
    ]

    subject_slug = PASTPAPERS_SUBJECT_SLUGS.get(str(subject_code))
    period = {
        "s": "May-June",
        "w": "Oct-Nov",
        "m": "March",
    }.get(session.lower())
    if subject_slug and period:
        pastpapers_url = (
            f"https://pastpapers.co/caie/A-Level/{subject_slug}/"
            f"{year}-{period}/{filename}"
        )
        urls.insert(1, pastpapers_url)

    fallback_urls = []
    bestexam_slug = BESTEXAM_SUBJECT_SLUGS.get(str(subject_code))
    if bestexam_slug:
        fallback_urls.append(
            "https://bestexamhelp.com/exam/cambridge-international-a-level/"
            f"{bestexam_slug}/{year}/{filename}"
        )

    xtremepape_folder = XTREMEPAPERS_SUBJECT_FOLDERS.get(str(subject_code))
    if xtremepape_folder:
        encoded_folder = quote(xtremepape_folder, safe="")
        fallback_urls.append(
            "https://papers.xtremepape.rs/CAIE/AS%20and%20A%20Level/"
            f"{encoded_folder}/{filename}"
        )

    urls[2:2] = fallback_urls
    return urls

def download_file_if_needed(filename: str, subject_code: str, year: str, session: str) -> Optional[str]:
    local_path = os.path.join(PAPERS_DIR, filename)
    if os.path.exists(local_path) and os.path.getsize(local_path) > 1024:
        return local_path

    headers = {
        "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/115.0.0.0 Safari/537.36"
    }

    for url in source_urls_for_paper(filename, subject_code, year, session):
        try:
            req = urllib.request.Request(url, headers=headers)
            with urllib.request.urlopen(req, timeout=12) as resp:
                if resp.status == 200:
                    data = resp.read()
                    if data.startswith(b"%PDF"):
                        with open(local_path, "wb") as f:
                            f.write(data)
                        return local_path
        except Exception:
            continue

    return None

def fetch_pair(subject_code: str, session: str, year: int or str, paper_variant: str) -> Tuple[Optional[str], Optional[str], str]:
    qp_fname = format_filename(subject_code, session, year, "qp", paper_variant)
    ms_fname = format_filename(subject_code, session, year, "ms", paper_variant)

    qp_path = download_file_if_needed(qp_fname, subject_code, str(year), session)
    if not qp_path:
        return None, None, f"Could not retrieve Question Paper '{qp_fname}'. Please verify year, session, and paper variant."

    ms_path = download_file_if_needed(ms_fname, subject_code, str(year), session)
    if not ms_path:
        return qp_path, None, f"Found QP '{qp_fname}' but Mark Scheme '{ms_fname}' was not found online."

    return qp_path, ms_path, "Success"
