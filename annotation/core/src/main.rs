use annotai_core::protocol::read_request;
use annotai_core::{annotations::Actor, execute_with_actor};
use std::io::{self, Write};

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let actor = match args.as_slice() {
        [] => Actor::Agent,
        [flag, value] if flag == "--actor" && value == "human" => Actor::Human,
        _ => {
            eprintln!("annotai-core: unsupported arguments");
            return std::process::ExitCode::from(2);
        }
    };
    let response = match read_request(io::stdin().lock()) {
        Ok(request) => execute_with_actor(request, actor),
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
