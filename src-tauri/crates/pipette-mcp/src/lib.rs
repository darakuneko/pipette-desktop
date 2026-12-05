// SPDX-License-Identifier: GPL-2.0-or-later
//! The MCP server `pipette-mcp`, which an MCP client starts over stdio with
//! `--user-data <the app's userData directory>`. The tools run in the
//! running app (through its MCP bridge); the operation guide and the
//! prompts are served without it.

mod client;
mod guide;
mod prompts;
mod server;
mod tools;

use std::path::PathBuf;

use rmcp::ServiceExt;

pub use server::PipetteServer;

/// The usage line `--help` prints and a bad command line shows.
pub const USAGE: &str = "usage: pipette-mcp --user-data <absolute path of Pipette's userData directory>";

/// The userData directory from the arguments (without the program name).
pub fn parse_args(args: impl IntoIterator<Item = String>) -> Result<PathBuf, String> {
    let mut args = args.into_iter();
    let mut user_data = None;
    while let Some(arg) = args.next() {
        let value = match arg.strip_prefix("--user-data") {
            Some("") => args.next(),
            Some(rest) => rest.strip_prefix('=').map(str::to_owned),
            None => None,
        };
        match value {
            Some(value) => user_data = Some(PathBuf::from(value)),
            None => return Err(format!("unexpected argument: {arg}")),
        }
    }
    let user_data = user_data.ok_or("--user-data is required")?;
    if !user_data.is_absolute() {
        return Err("--user-data must be an absolute path".into());
    }
    Ok(user_data)
}

/// Serves MCP on stdin and stdout until the client closes them.
pub async fn run(user_data: PathBuf) -> Result<(), Box<dyn std::error::Error>> {
    let service = PipetteServer::new(user_data).serve(rmcp::transport::stdio()).await?;
    service.waiting().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::parse_args;

    fn args(list: &[&str]) -> Result<std::path::PathBuf, String> {
        parse_args(list.iter().map(|s| (*s).to_owned()))
    }

    #[test]
    fn the_user_data_directory_is_required_and_absolute() {
        let root = if cfg!(windows) { r"C:\data" } else { "/data" };
        assert_eq!(args(&["--user-data", root]), Ok(root.into()));
        assert_eq!(args(&[&format!("--user-data={root}")]), Ok(root.into()));
        assert!(args(&[]).is_err());
        assert!(args(&["--user-data"]).is_err());
        assert!(args(&["--user-data", "relative"]).is_err());
        assert!(args(&["--other"]).is_err());
    }
}
