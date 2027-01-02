use acuta_cli::mcp::run_stdio_loop;
use std::io;

fn main() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    if let Err(err) = run_stdio_loop(stdin.lock(), stdout.lock()) {
        eprintln!("acuta-mcp error: {err}");
        std::process::exit(1);
    }
}
