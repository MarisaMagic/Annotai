use annotai_core::execute;
use annotai_core::protocol::read_request;
use std::io::{self, Write};

fn main() -> std::process::ExitCode {
    let response = match read_request(io::stdin().lock()) {
        Ok(request) => execute(request),
        Err(response) => response,
    };
    let status = match response.error.as_ref() {
        None => 0,
        Some(error) if error.code == "input_io_error" => 3,
        Some(_) => 2,
    };
    // Errors contain only fixed messages/codes and a validated, bounded identity.
    let mut stdout = io::stdout().lock();
    if serde_json::to_writer(&mut stdout, &response).is_err()
        || stdout.write_all(b"\n").is_err()
        || stdout.flush().is_err()
    {
        eprintln!("annotai-core: unable to write response");
        return std::process::ExitCode::from(3);
    }
    if status == 3 {
        eprintln!("annotai-core: unable to read request");
    }
    std::process::ExitCode::from(status)
}
