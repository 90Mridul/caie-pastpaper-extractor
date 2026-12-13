use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

const MAX_PDF_BYTES: u64 = 128 * 1024 * 1024;
const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131 Safari/537.36";

#[derive(Clone, Debug)]
pub struct PaperRequest {
    pub subject_code: String,
    pub year: u16,
    pub session: char,
    pub variant: String,
}

#[derive(Clone, Debug)]
pub struct DownloadedPaper {
    pub path: PathBuf,
    pub source: String,
}

#[derive(Clone, Debug)]
pub struct PaperPair {
    pub qp: DownloadedPaper,
    pub ms: DownloadedPaper,
    pub key: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaperSource {
    pub name: &'static str,
    pub url: String,
}

impl PaperRequest {
    pub fn validate(&self) -> Result<(), String> {
        if self.subject_code.len() != 4
            || !self.subject_code.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err("Enter a four-digit CAIE syllabus code.".to_owned());
        }
        if !(2000..=2100).contains(&self.year) {
            return Err("Choose a year from 2000 onward.".to_owned());
        }
        if !matches!(self.session, 's' | 'w' | 'm') {
            return Err("Choose May/June, October/November, or February/March.".to_owned());
        }
        if !(1..=3).contains(&self.variant.len())
            || !self.variant.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err("Enter a numeric paper variant, such as 12, 22, or 42.".to_owned());
        }
        Ok(())
    }

    pub fn filename(&self, document_type: &str) -> String {
        format!(
            "{}_{}{}{}_{}_{}.pdf",
            self.subject_code,
            self.session,
            self.year % 100 / 10,
            self.year % 10,
            document_type,
            self.variant
        )
    }

    pub fn key(&self) -> String {
        format!(
            "{}_{}{}{}_{}",
            self.subject_code,
            self.session,
            self.year % 100 / 10,
            self.year % 10,
            self.variant
        )
    }
}

pub fn source_urls_for_paper(
    filename: &str,
    subject_code: &str,
    year: u16,
    session: char,
) -> Vec<PaperSource> {
    let mut sources = vec![PaperSource {
        name: "PapaCambridge",
        url: format!(
            "https://pastpapers.papacambridge.com/directories/CAIE/CAIE-pastpapers/upload/{filename}"
        ),
    }];

    let source_slug = match subject_code {
        "9701" => Some("Chemistry-9701"),
        "9702" => Some("Physics-9702"),
        "9709" => Some("Mathematics-9709"),
        "9700" => Some("Biology-9700"),
        "9706" => Some("Accounting-9706"),
        "9708" => Some("Economics-9708"),
        "9609" => Some("Business-9609"),
        _ => None,
    };
    let period = match session {
        's' => Some("May-June"),
        'w' => Some("Oct-Nov"),
        'm' => Some("March"),
        _ => None,
    };

    if let (Some(subject), Some(period)) = (source_slug, period) {
        sources.push(PaperSource {
            name: "PastPapers.co",
            url: format!("https://pastpapers.co/caie/A-Level/{subject}/{year}-{period}/{filename}"),
        });
    }

    let bestexam_subject = match subject_code {
        "9700" => Some("biology-9700"),
        "9701" => Some("chemistry-9701"),
        "9702" => Some("physics-9702"),
        "9706" => Some("accounting-9706"),
        "9708" => Some("economics-9708"),
        "9609" => Some("business-9609"),
        "9618" => Some("computer-science-9618"),
        "9709" => Some("mathematics-9709"),
        _ => None,
    };
    if let Some(subject) = bestexam_subject {
        sources.push(PaperSource {
            name: "BestExamHelp",
            url: format!(
                "https://bestexamhelp.com/exam/cambridge-international-a-level/{subject}/{year}/{filename}"
            ),
        });
    }

    let xtremepape_subject = match subject_code {
        "9700" => Some("Biology (9700)"),
        "9701" => Some("Chemistry (9701)"),
        "9702" => Some("Physics (9702)"),
        "9706" => Some("Accounting (9706)"),
        "9708" => Some("Economics (9708)"),
        "9609" => Some("Business (9609)"),
        "9618" => Some("Computer Science (for first examination in 2021) (9618)"),
        "9709" => Some("Mathematics (9709)"),
        _ => None,
    };
    if let Some(subject) = xtremepape_subject {
        sources.push(PaperSource {
            name: "XtremePapers",
            url: format!(
                "https://papers.xtremepape.rs/CAIE/AS%20and%20A%20Level/{}/{filename}",
                percent_encode_path_segment(subject)
            ),
        });
    }

    sources.push(PaperSource {
        name: "PapaCambridge",
        url: format!(
            "https://pastpapers.papacambridge.com/download_file.php?files=https%3A%2F%2Fpastpapers.papacambridge.com%2Fdirectories%2FCAIE%2FCAIE-pastpapers%2Fupload%2F{filename}"
        ),
    });
    sources.push(PaperSource {
        name: "Dynamic Papers",
        url: format!("https://dynamicpapers.com/wp-content/uploads/2015/09/{filename}"),
    });
    sources.push(PaperSource {
        name: "PapaCambridge",
        url: format!(
            "https://pastpapers.papacambridge.com/directories/CAIE/CAIE-pastpapers/{subject_code}/{filename}"
        ),
    });
    sources
}

fn percent_encode_path_segment(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

pub fn fetch_pair(request: &PaperRequest, downloads_dir: &Path) -> Result<PaperPair, String> {
    request.validate()?;
    fs::create_dir_all(downloads_dir)
        .map_err(|error| format!("Could not create the downloads folder: {error}"))?;

    let qp = download_file(
        &request.filename("qp"),
        &request.subject_code,
        request.year,
        request.session,
        downloads_dir,
    )?;
    let ms = match download_file(
        &request.filename("ms"),
        &request.subject_code,
        request.year,
        request.session,
        downloads_dir,
    ) {
        Ok(paper) => paper,
        Err(error) => {
            return Err(format!(
                "Found the question paper, but could not retrieve its mark scheme. {error}"
            ));
        }
    };

    Ok(PaperPair {
        qp,
        ms,
        key: request.key(),
    })
}

fn download_file(
    filename: &str,
    subject_code: &str,
    year: u16,
    session: char,
    downloads_dir: &Path,
) -> Result<DownloadedPaper, String> {
    let destination = downloads_dir.join(filename);
    if is_valid_cached_pdf(&destination) {
        return Ok(DownloadedPaper {
            path: destination,
            source: "Local cache".to_owned(),
        });
    }

    if destination.exists() {
        fs::remove_file(&destination)
            .map_err(|error| format!("Could not replace the cached file: {error}"))?;
    }

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(14)))
        .build()
        .into();
    let mut failures = Vec::new();

    for source in source_urls_for_paper(filename, subject_code, year, session) {
        let mut request = agent.get(&source.url).header("User-Agent", USER_AGENT);
        if source.name == "XtremePapers" {
            request = request.header(
                "Referer",
                "https://papers.xtremepape.rs/index.php?dirpath=./CAIE/AS+and+A+Level/&order=0",
            );
        }

        match request.call() {
            Ok(response) => {
                let mut reader = response.into_body().into_reader();
                match save_pdf_response(&mut reader, &destination) {
                    Ok(()) => {
                        return Ok(DownloadedPaper {
                            path: destination,
                            source: source.name.to_owned(),
                        });
                    }
                    Err(error) => failures.push(format!("{}: {error}", source.name)),
                }
            }
            Err(error) => failures.push(format!("{}: {error}", source.name)),
        }
    }

    Err(format!(
        "No configured archive returned a valid PDF for {filename}. {}",
        failures.join(" | ")
    ))
}

fn save_pdf_response(reader: &mut impl Read, destination: &Path) -> Result<(), String> {
    let mut signature = [0; 5];
    reader
        .read_exact(&mut signature)
        .map_err(|error| format!("response was too short: {error}"))?;
    if &signature != b"%PDF-" {
        return Err("archive returned HTML or a non-PDF file".to_owned());
    }

    let mut temp_path = destination.as_os_str().to_owned();
    temp_path.push(".part");
    let temp_path = PathBuf::from(temp_path);
    let write_result = (|| -> Result<(), String> {
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&temp_path)
            .map_err(|error| format!("could not create a temporary file: {error}"))?;
        file.write_all(&signature)
            .map_err(|error| format!("could not write the PDF: {error}"))?;

        let max_remaining = MAX_PDF_BYTES - signature.len() as u64 + 1;
        let copied = io::copy(&mut reader.take(max_remaining), &mut file)
            .map_err(|error| format!("could not finish the PDF download: {error}"))?;
        if copied + signature.len() as u64 > MAX_PDF_BYTES {
            return Err("PDF exceeded the 128 MiB download limit".to_owned());
        }
        file.flush()
            .map_err(|error| format!("could not finish writing the PDF: {error}"))?;
        drop(file);
        fs::rename(&temp_path, destination)
            .map_err(|error| format!("could not save the downloaded PDF: {error}"))?;
        Ok(())
    })();

    if write_result.is_err() && temp_path.exists() {
        let _ = fs::remove_file(temp_path);
    }
    write_result
}

fn is_valid_cached_pdf(path: &Path) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    if metadata.len() < 1024 || metadata.len() > MAX_PDF_BYTES {
        return false;
    }
    File::open(path)
        .and_then(|mut file| {
            let mut signature = [0; 5];
            file.read_exact(&mut signature)?;
            Ok(signature == *b"%PDF-")
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_request_fields_before_url_generation() {
        let mut request = PaperRequest {
            subject_code: "9701".to_owned(),
            year: 2015,
            session: 'w',
            variant: "12".to_owned(),
        };
        assert!(request.validate().is_ok());
        assert_eq!(request.filename("ms"), "9701_w15_ms_12.pdf");

        request.subject_code = "../".to_owned();
        assert!(request.validate().is_err());
        request.subject_code = "9701".to_owned();
        request.variant = "../".to_owned();
        assert!(request.validate().is_err());
    }

    #[test]
    fn builds_fallback_urls_for_supported_archives() {
        let sources = source_urls_for_paper("9701_w15_ms_12.pdf", "9701", 2015, 'w');
        let urls: Vec<_> = sources.iter().map(|source| source.url.as_str()).collect();
        assert!(urls.iter().any(|url| {
            url == &"https://pastpapers.co/caie/A-Level/Chemistry-9701/2015-Oct-Nov/9701_w15_ms_12.pdf"
        }));
        assert!(urls.iter().any(|url| {
            url == &"https://bestexamhelp.com/exam/cambridge-international-a-level/chemistry-9701/2015/9701_w15_ms_12.pdf"
        }));
        assert!(urls.iter().any(|url| {
            url == &"https://papers.xtremepape.rs/CAIE/AS%20and%20A%20Level/Chemistry%20%289701%29/9701_w15_ms_12.pdf"
        }));
        assert!(
            sources
                .iter()
                .position(|source| source.name == "BestExamHelp")
                < sources
                    .iter()
                    .position(|source| source.name == "XtremePapers")
        );
    }

    #[test]
    fn custom_subjects_use_general_archive_patterns() {
        let sources = source_urls_for_paper("1234_s23_qp_12.pdf", "1234", 2023, 's');
        assert!(sources.iter().all(|source| !matches!(
            source.name,
            "BestExamHelp" | "XtremePapers" | "PastPapers.co"
        )));
    }
}
