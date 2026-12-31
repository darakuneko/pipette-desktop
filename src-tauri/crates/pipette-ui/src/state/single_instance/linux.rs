// SPDX-License-Identifier: GPL-2.0-or-later
//! The single instance on the session bus (`tauri-plugin-single-instance`'s
//! name, path and interface).

use std::time::Duration;

use tokio::runtime::Runtime;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use zbus::Connection;
use zbus::connection::Builder;

/// The bus name the running instance owns.
pub const NAME: &str = "app.pipette.desktop.SingleInstance";
const PATH: &str = "/app/pipette/desktop/SingleInstance";
const INTERFACE: &str = "org.SingleInstance.DBus";
/// How long the running instance has to answer a second start.
const HAND_OVER_TIMEOUT: Duration = Duration::from_secs(5);

/// The bus to claim the name on.
pub enum Bus {
    Session,
    Address(String),
}

/// What [`claim`] found.
pub enum Claim {
    /// This is the instance; launches after it arrive on the channel.
    First(SingleInstance, UnboundedReceiver<()>),
    /// Another instance runs and was asked to show its window.
    Second,
    /// There is no bus to claim on; the app runs without the hand-over.
    Unavailable(String),
}

/// The hold on the name, kept while the app runs.
pub struct SingleInstance {
    /// Declared first: the connection closes while its runtime still runs.
    _connection: Connection,
    _runtime: Runtime,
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
    match runtime.block_on(connect(bus, sender)) {
        Ok(connection) => {
            Claim::First(SingleInstance { _connection: connection, _runtime: runtime }, launches)
        }
        Err(zbus::Error::NameTaken) => {
            if let Err(err) = runtime.block_on(hand_over(bus)) {
                log::warn!("The running instance did not answer: {err}");
            }
            Claim::Second
        }
        Err(err) => Claim::Unavailable(err.to_string()),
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
    match tokio::time::timeout(HAND_OVER_TIMEOUT, call).await {
        Ok(result) => result.map_err(|err| err.to_string()),
        Err(_) => Err("timed out".to_owned()),
    }
}

#[cfg(test)]
#[path = "linux_tests.rs"]
mod tests;
