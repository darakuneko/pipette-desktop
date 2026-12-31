// SPDX-License-Identifier: GPL-2.0-or-later
//! The single instance on Windows: the running instance serves a named pipe,
//! which a second start cannot create and connects to instead. The window
//! brings itself forward (GPUI's activation).
//!
//! The pipe's handles are not inherited by the programs this one starts (no
//! security attributes), so the name is free once this process has ended.

use std::path::Path;
use std::time::Duration;

use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeServer, ServerOptions};
use tokio::runtime::Runtime;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use super::{Claim, handover};

/// How long the running instance has to answer a start.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(5);
/// The pipe exists, with no instance of it free just now.
const ERROR_PIPE_BUSY: i32 = 231;
/// The pipe is another's.
const ERROR_ACCESS_DENIED: i32 = 5;
const RETRY: Duration = Duration::from_millis(50);

/// The hold on the pipe: the thread that serves it runs until the process
/// ends.
pub struct SingleInstance {
    _serving: std::thread::JoinHandle<()>,
}

/// Creates the pipe of `user_data`, or hands over to the instance that has it.
pub fn claim(user_data: &Path) -> Claim {
    let name = handover::pipe_name(user_data);
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(err) => return Claim::Unavailable(err.to_string()),
    };
    let created = {
        let _guard = runtime.enter();
        ServerOptions::new().first_pipe_instance(true).create(&name)
    };
    match created {
        Ok(server) => serve_on_a_thread(runtime, name, server),
        Err(err) if err.raw_os_error() == Some(ERROR_ACCESS_DENIED) => match hand_over(&runtime, &name) {
            Ok(()) => Claim::Second,
            Err(err) => Claim::Unanswered(err),
        },
        Err(err) => Claim::Unavailable(err.to_string()),
    }
}

fn serve_on_a_thread(runtime: Runtime, name: String, server: NamedPipeServer) -> Claim {
    let (sender, launches) = unbounded_channel();
    let thread = std::thread::Builder::new()
        .name("pipette-instance".into())
        .spawn(move || runtime.block_on(serve(name, server, sender)));
    match thread {
        Ok(serving) => Claim::First(SingleInstance { _serving: serving }, launches),
        Err(err) => Claim::Unavailable(err.to_string()),
    }
}

async fn serve(name: String, mut server: NamedPipeServer, launches: UnboundedSender<()>) {
    loop {
        let connected = server.connect().await;
        // The next instance of the pipe exists before this one is served, so
        // the name is never free.
        let next = match ServerOptions::new().create(&name) {
            Ok(next) => next,
            Err(err) => {
                log::warn!("A second start is no longer handed over: {err}");
                return;
            }
        };
        let mut connection = std::mem::replace(&mut server, next);
        if let Err(err) = connected {
            log::warn!("a second start could not connect: {err}");
            continue;
        }
        let launches = launches.clone();
        tokio::spawn(async move {
            let answered = handover::answer(&mut connection, &launches);
            match tokio::time::timeout(ANSWER_TIMEOUT, answered).await {
                Ok(Ok(())) => {}
                Ok(Err(err)) => log::warn!("a second start was not answered: {err}"),
                Err(_) => log::warn!("a second start did not finish its request"),
            }
        });
    }
}

fn hand_over(runtime: &Runtime, name: &str) -> Result<(), String> {
    let call = async {
        let mut client = loop {
            match ClientOptions::new().open(name) {
                Ok(client) => break client,
                Err(err) if err.raw_os_error() == Some(ERROR_PIPE_BUSY) => tokio::time::sleep(RETRY).await,
                Err(err) => return Err(err),
            }
        };
        handover::ask(&mut client).await
    };
    match runtime.block_on(async { tokio::time::timeout(ANSWER_TIMEOUT, call).await }) {
        Ok(result) => result.map_err(|err| err.to_string()),
        Err(_) => Err("timed out".to_owned()),
    }
}
