// SPDX-License-Identifier: GPL-2.0-or-later
//! `pipette-mcp --user-data <path>`: Pipette's MCP server over stdio. Its
//! messages go to stderr, as stdout carries the protocol.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("{}", pipette_mcp::USAGE);
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|arg| arg == "--version" || arg == "-V") {
        println!("pipette-mcp {}", env!("PIPETTE_APP_VERSION"));
        return ExitCode::SUCCESS;
    }
    let user_data = match pipette_mcp::parse_args(args) {
        Ok(user_data) => user_data,
        Err(err) => {
            eprintln!("pipette-mcp: {err}\n{}", pipette_mcp::USAGE);
            return ExitCode::from(2);
        }
    };
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(err) => {
            eprintln!("pipette-mcp: {err}");
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(pipette_mcp::run(user_data)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("pipette-mcp: {err}");
            ExitCode::FAILURE
        }
    }
}
