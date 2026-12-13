mod archives;
mod pdf;
mod server;

use std::net::TcpListener;

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let address = find_available_address()?;
    let server = tiny_http::Server::http(address.as_str())?;

    eprintln!("CAIE Paper Desk is running at http://{address}");
    eprintln!("Paper files are kept in the local downloads folder.");
    eprintln!("Press Ctrl+C to stop the server.");

    let pdfium: pdfium_render::prelude::Pdfium = pdfium_bundled::bind_pdfium_silent()
        .map_err(|error| format!("Could not start the PDF engine: {error}"))?;

    let state = server::AppState::new(pdfium);
    let url = format!("http://{address}");
    if !std::env::args().any(|argument| argument == "--no-browser") {
        open_browser(&url);
    } else {
        eprintln!("Open this URL in your browser: {url}");
    }

    for request in server.incoming_requests() {
        if let Err(error) = server::handle_request(request, &state) {
            eprintln!("Request failed: {error}");
        }
    }

    Ok(())
}

fn find_available_address() -> Result<String, std::io::Error> {
    for port in 8501..=8510 {
        let address = format!("127.0.0.1:{port}");
        if TcpListener::bind(&address).is_ok() {
            return Ok(address);
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AddrInUse,
        "Ports 8501 through 8510 are already in use",
    ))
}

fn open_browser(url: &str) {
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();

    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(url).spawn();

    #[cfg(all(unix, not(target_os = "macos")))]
    let result = std::process::Command::new("xdg-open").arg(url).spawn();

    if let Err(error) = result {
        eprintln!("Open this URL in your browser: {url} ({error})");
    }
}
