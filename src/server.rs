use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};
use tiny_http::{Header, Method, Request, Response, StatusCode};

use crate::archives::{self, PaperRequest};
use crate::pdf::{PaperAnalysis, render_crop_png};

const INDEX_HTML: &str = include_str!("../web/index.html");
const ICON_SVG: &str = include_str!("../web/icon.svg");
const ICON_ICO: &[u8] = include_bytes!("../assets/paper-desk.ico");
const MAX_REQUEST_BYTES: usize = 16 * 1024;
static NEXT_JOB_ID: AtomicU64 = AtomicU64::new(1);

pub struct AppState {
    pdfium: pdfium_render::prelude::Pdfium,
    jobs: Mutex<HashMap<u64, PaperAnalysis>>,
}

impl AppState {
    pub fn new(pdfium: pdfium_render::prelude::Pdfium) -> Self {
        Self {
            pdfium,
            jobs: Mutex::new(HashMap::new()),
        }
    }
}

#[derive(serde::Deserialize)]
struct SearchRequest {
    subject_code: String,
    year: u16,
    session: char,
    variant: String,
}

pub fn handle_request(mut request: Request, state: &AppState) -> Result<(), String> {
    let url = request.url().to_owned();
    let (path, query) = url.split_once('?').unwrap_or((&url, ""));

    match (request.method(), path) {
        (&Method::Get, "/") => respond(
            request,
            Response::from_string(INDEX_HTML)
                .with_header(header("Content-Type", "text/html; charset=utf-8")?),
        ),
        (&Method::Get, "/icon.svg") => respond(
            request,
            Response::from_string(ICON_SVG).with_header(header("Content-Type", "image/svg+xml")?),
        ),
        (&Method::Get, "/favicon.ico") => respond(
            request,
            Response::from_data(ICON_ICO).with_header(header("Content-Type", "image/x-icon")?),
        ),
        (&Method::Get, "/api/health") => respond(
            request,
            json_response(json!({"ok": true}), StatusCode(200))?,
        ),
        (&Method::Post, "/api/search") => {
            let body = match read_request_body(&mut request) {
                Ok(body) => body,
                Err(error) => return respond(request, error_response(error, 400)?),
            };
            let input: SearchRequest = match serde_json::from_slice(&body) {
                Ok(input) => input,
                Err(error) => {
                    return respond(
                        request,
                        error_response(format!("Invalid search request: {error}"), 400)?,
                    );
                }
            };
            handle_search(request, input, state)
        }
        (&Method::Get, "/api/crop") => handle_crop(request, query, state),
        (&Method::Get, "/api/source") => handle_source(request, query, state),
        _ => respond(request, error_response("Route not found.".to_owned(), 404)?),
    }
}

fn handle_search(request: Request, input: SearchRequest, state: &AppState) -> Result<(), String> {
    let paper_request = PaperRequest {
        subject_code: input.subject_code.trim().to_owned(),
        year: input.year,
        session: input.session.to_ascii_lowercase(),
        variant: input.variant.trim().to_owned(),
    };
    if let Err(error) = paper_request.validate() {
        return respond(request, error_response(error, 400)?);
    }

    let downloads_dir = PathBuf::from("downloads");
    let pair = match archives::fetch_pair(&paper_request, &downloads_dir) {
        Ok(pair) => pair,
        Err(error) => return respond(request, error_response(error, 502)?),
    };
    let job_id = NEXT_JOB_ID.fetch_add(1, Ordering::Relaxed);
    let analysis = match PaperAnalysis::from_pair(&state.pdfium, pair, job_id) {
        Ok(analysis) => analysis,
        Err(error) => return respond(request, error_response(error, 422)?),
    };

    let qp_counts: HashMap<String, usize> = analysis
        .qp_questions
        .iter()
        .map(|(question, crops)| (question.to_string(), crops.len()))
        .collect();
    let ms_counts: HashMap<String, usize> = analysis
        .ms_questions
        .iter()
        .map(|(question, crops)| (question.to_string(), crops.len()))
        .collect();
    let result = json!({
        "job_id": analysis.job_id,
        "paper_key": analysis.paper_key,
        "qp_source": analysis.qp_source,
        "ms_source": analysis.ms_source,
        "available_questions": &analysis.available_questions,
        "qp_counts": qp_counts,
        "ms_counts": ms_counts,
        "mcq_answers": analysis.mcq_answers,
    });

    let mut jobs = state
        .jobs
        .lock()
        .map_err(|_| "Paper result storage is unavailable.".to_owned())?;
    jobs.clear();
    jobs.insert(job_id, analysis);
    drop(jobs);
    respond(request, json_response(result, StatusCode(200))?)
}

fn handle_crop(request: Request, query: &str, state: &AppState) -> Result<(), String> {
    let parameters = parse_query(query);
    let Some(job_id) = parameters
        .get("job")
        .and_then(|value| value.parse::<u64>().ok())
    else {
        return respond(
            request,
            error_response("Missing or invalid job ID.".to_owned(), 400)?,
        );
    };
    let Some(question) = parameters
        .get("question")
        .and_then(|value| value.parse::<u8>().ok())
    else {
        return respond(
            request,
            error_response("Missing or invalid question number.".to_owned(), 400)?,
        );
    };
    let Some(index) = parameters
        .get("index")
        .and_then(|value| value.parse::<usize>().ok())
    else {
        return respond(
            request,
            error_response("Missing or invalid image index.".to_owned(), 400)?,
        );
    };
    let Some(document_type) = parameters.get("type").map(String::as_str) else {
        return respond(
            request,
            error_response("Missing document type.".to_owned(), 400)?,
        );
    };

    let jobs = state
        .jobs
        .lock()
        .map_err(|_| "Paper result storage is unavailable.".to_owned())?;
    let Some(analysis) = jobs.get(&job_id) else {
        return respond(
            request,
            error_response("Paper result not found.".to_owned(), 404)?,
        );
    };
    let Some(crop) = analysis
        .crops(document_type, question)
        .and_then(|crops| crops.get(index))
    else {
        return respond(
            request,
            error_response("Question image not found.".to_owned(), 404)?,
        );
    };
    let Some(path) = analysis.source_path(document_type) else {
        return respond(
            request,
            error_response("Invalid document type.".to_owned(), 400)?,
        );
    };
    let image = match render_crop_png(&state.pdfium, path, crop) {
        Ok(image) => image,
        Err(error) => return respond(request, error_response(error, 500)?),
    };
    respond(
        request,
        Response::from_data(image).with_header(header("Content-Type", "image/png")?),
    )
}

fn handle_source(request: Request, query: &str, state: &AppState) -> Result<(), String> {
    let parameters = parse_query(query);
    let Some(job_id) = parameters
        .get("job")
        .and_then(|value| value.parse::<u64>().ok())
    else {
        return respond(
            request,
            error_response("Missing or invalid job ID.".to_owned(), 400)?,
        );
    };
    let Some(document_type) = parameters.get("type").map(String::as_str) else {
        return respond(
            request,
            error_response("Missing document type.".to_owned(), 400)?,
        );
    };
    let jobs = state
        .jobs
        .lock()
        .map_err(|_| "Paper result storage is unavailable.".to_owned())?;
    let Some(analysis) = jobs.get(&job_id) else {
        return respond(
            request,
            error_response("Paper result not found.".to_owned(), 404)?,
        );
    };
    let Some(path) = analysis.source_path(document_type) else {
        return respond(
            request,
            error_response("Invalid document type.".to_owned(), 400)?,
        );
    };
    let Some(name) = analysis.source_name(document_type) else {
        return respond(
            request,
            error_response("Invalid document type.".to_owned(), 400)?,
        );
    };
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) => {
            return respond(
                request,
                error_response(format!("Could not open cached PDF: {error}"), 500)?,
            );
        }
    };
    let filename = format!("{}_{document_type}.pdf", analysis.paper_key);
    let disposition = format!("attachment; filename=\"{filename}\"");
    respond(
        request,
        Response::from_file(file)
            .with_header(header("Content-Type", "application/pdf")?)
            .with_header(header("Content-Disposition", &disposition)?)
            .with_header(header("X-Source-Archive", name)?),
    )
}

fn read_request_body(request: &mut Request) -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    request
        .as_reader()
        .take((MAX_REQUEST_BYTES + 1) as u64)
        .read_to_end(&mut body)
        .map_err(|error| format!("Could not read the request body: {error}"))?;
    if body.len() > MAX_REQUEST_BYTES {
        return Err("Search request is too large.".to_owned());
    }
    Ok(body)
}

fn parse_query(query: &str) -> HashMap<String, String> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect()
}

fn json_response(
    body: Value,
    status: StatusCode,
) -> Result<Response<std::io::Cursor<Vec<u8>>>, String> {
    let body = serde_json::to_string(&body)
        .map_err(|error| format!("Could not serialize response: {error}"))?;
    Ok(Response::from_string(body)
        .with_status_code(status)
        .with_header(header("Content-Type", "application/json; charset=utf-8")?))
}

fn error_response(
    message: String,
    status: u16,
) -> Result<Response<std::io::Cursor<Vec<u8>>>, String> {
    json_response(json!({"error": message}), StatusCode(status))
}

fn header(name: &str, value: &str) -> Result<Header, String> {
    Header::from_bytes(name.as_bytes(), value.as_bytes())
        .map_err(|_| format!("Could not create HTTP header {name}."))
}

fn respond<R: Read + Write + Send + 'static>(
    request: Request,
    response: Response<R>,
) -> Result<(), String> {
    request
        .respond(response)
        .map_err(|error| format!("Could not send HTTP response: {error}"))
}
