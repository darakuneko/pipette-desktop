// SPDX-License-Identifier: GPL-2.0-or-later
//! The single instance on the session bus (`tauri-plugin-single-instance`'s
//! name, path and interface).

use std::time::Duration;

use tokio::runtime::Runtime;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use zbus::Connection;
use zbus::connection::Builder;

use super::Claim;

/// The bus name the running instance owns.
pub const NAME: &str = "app.pipette.desktop.SingleInstance";
const PATH: &str = "/app/pipette/desktop/SingleInstance";
const INTERFACE: &str = "org.SingleInstance.DBus";
/// How long the bus, and then the running instance, have to answer a start.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(5);
/// How long the end of the app waits for the bus to take the name back.
const RELEASE_TIMEOUT: Duration = Duration::from_secs(1);

/// The bus to claim the name on.
pub enum Bus {
    Session,
    Address(String),
}

/// The hold on the name, kept while the app runs.
pub struct SingleInstance {
    /// Declared first: the connection closes while its runtime still runs.
    connection: Connection,
    runtime: Runtime,
}

impl Drop for SingleInstance {
    /// Waits until the bus has taken the name back: closing the connection
    /// alone leaves it taken for a moment, in which the app an update starts
    /// again would take this ending one for the running instance.
    fn drop(&mut self) {
        let released = self.runtime.block_on(async {
            tokio::time::timeout(RELEASE_TIMEOUT, self.connection.release_name(NAME)).await
        });
        if !matches!(released, Ok(Ok(true))) {
            log::warn!("[single-instance] the name could not be given up: {released:?}");
        }
    }
}

struct Launches(UnboundedSender<()>);

#[zbus::interface(name = "org.SingleInstance.DBus")]
impl Launches {
    fn execute_callback(&mut self, _argv: Vec<String>, _cwd: String) {
        // The receiver is gone only once the app is ending.
        let _ = self.0.send(());
    }
}

/// Takes [`NAME`], or hands over to the instance that holds it.
pub fn claim(bus: &Bus) -> Claim {
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .thread_name("pipette-instance")
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(err) => return Claim::Unavailable(err.to_string()),
    };
    let (sender, launches) = unbounded_channel();
    // A bus that takes the connection and then says nothing must not hold the
    // start before any window exists.
    let connected =
        runtime.block_on(async { tokio::time::timeout(ANSWER_TIMEOUT, connect(bus, sender)).await });
    match connected {
        Ok(Ok(connection)) => Claim::First(SingleInstance { connection, runtime }, launches),
        Ok(Err(zbus::Error::NameTaken)) => match runtime.block_on(hand_over(bus)) {
            Ok(()) => Claim::Second,
            Err(err) => Claim::Unanswered(err),
        },
        Ok(Err(err)) => Claim::Unavailable(err.to_string()),
        Err(_) => Claim::Unavailable("the session bus did not answer".to_owned()),
    }
}

fn builder(bus: &Bus) -> Builder<'_> {
    match bus {
        Bus::Session => Builder::session(),
        Bus::Address(address) => Builder::address(address.as_str()),
    }
}

async fn connect(bus: &Bus, launches: UnboundedSender<()>) -> zbus::Result<Connection> {
    builder(bus)
        .name(NAME)
        .replace_existing_names(false)
        .allow_name_replacements(false)
        .serve_at(PATH, Launches(launches))
        .build()
        .await
}

async fn hand_over(bus: &Bus) -> Result<(), String> {
    let call = async {
        let connection = builder(bus).build().await?;
        let argv: Vec<String> = std::env::args_os().map(|a| a.to_string_lossy().into_owned()).collect();
        let cwd = std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
        connection.call_method(Some(NAME), PATH, Some(INTERFACE), "ExecuteCallback", &(argv, cwd)).await?;
        Ok::<(), zbus::Error>(())
    };
    match tokio::time::timeout(ANSWER_TIMEOUT, call).await {
        Ok(result) => result.map_err(|err| err.to_string()),
        Err(_) => Err("timed out".to_owned()),
    }
}

#[cfg(test)]
#[path = "linux_tests.rs"]
mod tests;
