// SPDX-License-Identifier: GPL-2.0-or-later
//! Telling the user that the app cannot show a window, without the graphics
//! stack that failed: the system's message box on Windows and macOS, a
//! dialog program or a desktop notification on Linux. stderr and the log get
//! the reason as well, but a program started from a launcher or the Start
//! menu shows neither. English, as the other reasons the app does not start.

use std::any::Any;

/// What the window needs, for the user to act on.
#[cfg(target_os = "windows")]
const NEEDS: &str = "Pipette draws with Direct3D 11. Updating the graphics driver may help.";
#[cfg(target_os = "macos")]
const NEEDS: &str = "Pipette draws with Metal, which this Mac or virtual machine does not offer.";
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
const NEEDS: &str = "Pipette needs a graphics driver with Vulkan or OpenGL. Mesa's software renderer is \
     enough (the package mesa-vulkan-drivers or libgl1-mesa-dri).";

/// The message for a window that could not be opened because of `reason`.
pub fn window_message(reason: &str) -> String {
    format!("Pipette can't open its window.\n\n{NEEDS}\n\nDetails: {reason}")
}

/// The message for the panic `payload`, when it is GPUI giving up on the
/// graphics or the platform at the start (it does so on Windows instead of
/// returning an error).
pub fn panic_message(payload: &(dyn Any + Send)) -> Option<String> {
    let text = payload
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| payload.downcast_ref::<&str>().copied())?;
    text.starts_with("failed to initialize").then(|| window_message(text))
}

/// Shows `message` and returns once the user has closed it, or at once where
/// only a notification can be sent.
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub fn show(message: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title(crate::app::APP_TITLE)
        .set_description(message)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

/// Shows `message` and returns once the user has closed it, or at once where
/// only a notification can be sent.
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn show(message: &str) {
    if linux::run_first(&linux::commands(message)).is_none() {
        log::warn!("No program to show a message with (zenity, kdialog, xmessage, notify-send)");
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod linux {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    /// A dialog that fails sooner than this never appeared.
    const APPEARED: Duration = Duration::from_secs(1);

    pub(super) type Invocation = (&'static str, Vec<String>);

    /// The programs that can show `message`, the preferred one first. They
    /// draw without a GPU.
    pub(super) fn commands(message: &str) -> Vec<Invocation> {
        let owned = |args: &[&str]| args.iter().map(|arg| (*arg).to_owned()).collect();
        let text = format!("--text={message}");
        vec![
            ("zenity", owned(&["--error", "--no-markup", "--width=420", "--title=Pipette", &text])),
            ("kdialog", owned(&["--title", "Pipette", "--error", message])),
            // xmessage does not break lines.
            ("xmessage", owned(&["-center", "-title", "Pipette", &wrapped(message, 80)])),
            ("notify-send", owned(&["--app-name=Pipette", "--urgency=critical", "Pipette", message])),
        ]
    }

    /// `text` with its lines broken between words at `width` characters.
    pub(super) fn wrapped(text: &str, width: usize) -> String {
        let wrap = |line: &str| {
            let mut out = String::new();
            let mut length = 0;
            for word in line.split(' ') {
                let added = word.chars().count();
                if length > 0 {
                    let fits = length + 1 + added <= width;
                    out.push(if fits { ' ' } else { '\n' });
                    length = if fits { length + 1 } else { 0 };
                }
                out.push_str(word);
                length += added;
            }
            out
        };
        text.split('\n').map(wrap).collect::<Vec<_>>().join("\n")
    }

    /// Runs the first of `commands` that works and names it. One that is not
    /// installed, or fails before a user could have seen it, is passed over.
    pub(super) fn run_first(commands: &[Invocation]) -> Option<&'static str> {
        commands.iter().find_map(|(program, args)| {
            let started = Instant::now();
            let mut command = Command::new(program);
            // GTK 4 (zenity) draws on the CPU: the graphics that failed the
            // app can leave its window blank.
            command.args(args).env("GSK_RENDERER", "cairo").stdin(Stdio::null());
            let status = command.status().ok()?;
            // Closing a dialog by its window is a failure status too.
            (status.success() || started.elapsed() >= APPEARED).then_some(*program)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_message_says_what_is_needed_and_keeps_the_reason() {
        let message = window_message("no surface");
        assert!(message.starts_with("Pipette can't open its window."));
        assert!(message.contains(NEEDS));
        assert!(message.ends_with("Details: no surface"));
    }

    #[test]
    fn only_a_panic_about_starting_the_graphics_gets_a_message() {
        let graphics: Box<dyn Any + Send> = Box::new("failed to initialize graphics: no adapter".to_owned());
        assert_eq!(
            panic_message(graphics.as_ref()),
            Some(window_message("failed to initialize graphics: no adapter"))
        );
        let platform: Box<dyn Any + Send> = Box::new("failed to initialize Windows platform");
        assert!(panic_message(platform.as_ref()).is_some());
        let other: Box<dyn Any + Send> = Box::new("index out of bounds".to_owned());
        assert_eq!(panic_message(other.as_ref()), None);
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    #[test]
    fn the_first_program_that_shows_the_message_is_the_only_one_run() {
        let run = |programs: &[&'static str]| {
            let commands: Vec<_> = programs.iter().map(|&program| (program, Vec::new())).collect();
            linux::run_first(&commands)
        };
        assert_eq!(run(&["pipette-no-such-program", "false", "true", "false"]), Some("true"));
        assert_eq!(run(&["pipette-no-such-program", "false"]), None);
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    #[test]
    fn every_program_gets_the_message_as_plain_text() {
        let message = "a <path> & more";
        for (program, args) in linux::commands(message) {
            assert!(args.iter().any(|arg| arg.ends_with(message)), "{program}");
        }
        assert_eq!(linux::wrapped("one two three\n\nfour", 7), "one two\nthree\n\nfour");
        assert!(linux::commands(message)[0].1.contains(&"--no-markup".to_owned()));
    }
}
