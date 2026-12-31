// SPDX-License-Identifier: GPL-2.0-or-later
//! What a second start and the first instance say over the Windows pipe: the
//! second asks for the window, the first answers that it will show it. The
//! talk is over any byte stream, so it is tested on every system.

use std::io;
use std::path::Path;

use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
use tokio::sync::mpsc::UnboundedSender;

const SHOW: &[u8] = b"show\n";
const SHOWN: &[u8] = b"ok\n";

/// The pipe of the instance that runs on `user_data`. The directory is the
/// user's own, so two users of one machine do not meet on one pipe.
pub fn pipe_name(user_data: &Path) -> String {
    // FNV-1a: the name must be the same in every version of the program.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in user_data.to_string_lossy().to_lowercase().bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!(r"\\.\pipe\app.pipette.desktop.SingleInstance-{hash:016x}")
}

/// The first instance's side of one connection: passes a launch on and says
/// so, then waits for the other end to leave, so the answer is not cut off.
pub async fn answer<S>(stream: &mut S, launches: &UnboundedSender<()>) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut request = [0; SHOW.len()];
    stream.read_exact(&mut request).await?;
    if request != SHOW {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not a launch"));
    }
    // The receiver is gone only once the app is ending: then no answer, so the
    // second start says that the app does not respond.
    launches.send(()).map_err(|_| io::Error::other("the app is ending"))?;
    stream.write_all(SHOWN).await?;
    stream.flush().await?;
    // The other end closes, or breaks the pipe.
    let _ = stream.read(&mut [0]).await;
    Ok(())
}

/// The second start's side.
pub async fn ask<S>(stream: &mut S) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    stream.write_all(SHOW).await?;
    stream.flush().await?;
    let mut reply = [0; SHOWN.len()];
    stream.read_exact(&mut reply).await?;
    if reply != SHOWN {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not the answer of an instance"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::sync::mpsc::unbounded_channel;

    use super::*;

    fn run<F: Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(future)
    }

    #[test]
    fn a_second_start_is_passed_on_and_answered() {
        run(async {
            let (sender, mut launches) = unbounded_channel();
            let (mut first, mut second) = tokio::io::duplex(64);
            let second = async move {
                let asked = ask(&mut second).await;
                drop(second);
                asked
            };
            let (answered, asked) = tokio::join!(answer(&mut first, &sender), second);
            answered.unwrap();
            asked.unwrap();
            assert!(launches.try_recv().is_ok());
            assert!(launches.try_recv().is_err());
        });
    }

    #[test]
    fn other_words_do_not_show_the_window() {
        run(async {
            let (sender, mut launches) = unbounded_channel();
            let (mut first, mut other) = tokio::io::duplex(64);
            other.write_all(b"hello").await.unwrap();
            assert_eq!(answer(&mut first, &sender).await.unwrap_err().kind(), io::ErrorKind::InvalidData);
            assert!(launches.try_recv().is_err());
        });
    }

    #[test]
    fn an_instance_that_is_ending_gives_no_answer() {
        run(async {
            let (sender, launches) = unbounded_channel();
            drop(launches);
            let (mut first, mut second) = tokio::io::duplex(64);
            let first = async move {
                let answered = answer(&mut first, &sender).await;
                drop(first);
                answered
            };
            let (answered, asked) = tokio::join!(first, ask(&mut second));
            assert!(answered.is_err());
            assert!(asked.is_err());
        });
    }

    #[test]
    fn a_silent_instance_is_waited_for_no_longer_than_the_caller_says() {
        run(async {
            let (_first, mut second) = tokio::io::duplex(64);
            assert!(tokio::time::timeout(Duration::from_millis(50), ask(&mut second)).await.is_err());
        });
    }

    #[test]
    fn each_data_directory_has_a_pipe_of_its_own() {
        let one = pipe_name(Path::new(r"C:\Users\a\AppData\Roaming\pipette-desktop"));
        assert!(one.starts_with(r"\\.\pipe\app.pipette.desktop.SingleInstance-"), "{one}");
        // Windows paths differ in case only and name one directory.
        assert_eq!(one, pipe_name(Path::new(r"c:\users\A\AppData\Roaming\pipette-desktop")));
        assert_ne!(one, pipe_name(Path::new(r"C:\Users\b\AppData\Roaming\pipette-desktop")));
    }
}
