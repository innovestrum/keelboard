use std::process::ExitCode;

use keelboard::cli::Command;

fn main() -> ExitCode {
    let command = match Command::parse(std::env::args_os().skip(1)) {
        Ok(command) => command,
        Err(e) => return e.report(),
    };
    match command.run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("keelboard: {e}");
            ExitCode::FAILURE
        }
    }
}
