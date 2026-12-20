use std::process::ExitCode;

fn main() -> ExitCode {
    let run = keelboard::Config::from_env()
        .map_err(keelboard::ServerError::from)
        .and_then(|config| keelboard::server::run(&config));
    match run {
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("keelboard: {e}");
            ExitCode::FAILURE
        }
    }
}
