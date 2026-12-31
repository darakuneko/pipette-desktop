// SPDX-License-Identifier: GPL-2.0-or-later
//! The descriptors a program started from this one would take along.

/// Marks every open descriptor but the standard three close-on-exec, so that
/// a program started from now on holds none of them. What another thread
/// opens meanwhile is not marked.
pub fn close_others_on_exec() -> std::io::Result<()> {
    for entry in std::fs::read_dir("/proc/self/fd")? {
        let name = entry?.file_name();
        let Some(fd) = name.to_str().and_then(|name| name.parse::<libc::c_int>().ok()) else { continue };
        if fd > libc::STDERR_FILENO {
            // SAFETY: F_SETFD takes no pointer and changes only the flag of
            // the descriptor; one closed since it was listed is refused with
            // EBADF.
            unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) };
        }
    }
    Ok(())
}
