//! Command-line entry point for the OpenAPI contract workflow.

use std::process::ExitCode;

use insight_api_docs::{contract_path, verify_contract, write_contract};

fn main() -> ExitCode {
    let command = std::env::args().nth(1);
    match command.as_deref() {
        Some("generate") => match write_contract() {
            Ok(()) => {
                println!("wrote {}", contract_path().display());
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("error: {error}");
                ExitCode::FAILURE
            }
        },
        Some("verify") => match verify_contract() {
            Ok(()) => {
                println!("OpenAPI contract is valid and up to date");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("error: {error}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("usage: insight-api-docs <generate|verify>");
            ExitCode::from(2)
        }
    }
}
