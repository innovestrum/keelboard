//! `keelboard doctor`: what [`doctor::examine`] found, for an agent and for a person to read.

use std::env;
use std::io::{self, Write};
use std::process::ExitCode;

use crate::client::doctor::{self, Finding};
use crate::client::text::plain;

pub(super) fn run() -> ExitCode {
    let findings = doctor::examine(&env::current_dir().unwrap_or_default());
    // Not `print!`, which panics on `| head`.
    let _ = io::stdout().write_all(told(&findings).as_bytes());
    match findings.iter().all(|finding| finding.mend.is_none()) {
        true => ExitCode::SUCCESS,
        false => ExitCode::FAILURE,
    }
}

fn told(findings: &[Finding]) -> String {
    let line = |Finding { about, says, mend }: &Finding| {
        // A path or a refusal can hold what a terminal obeys.
        let says = plain(says);
        match mend {
            None => format!("ok    {about}: {says}\n"),
            Some(mend) => format!("MEND  {about}: {says}\n      -> {}\n", plain(mend)),
        }
    };
    findings.iter().map(line).collect()
}
