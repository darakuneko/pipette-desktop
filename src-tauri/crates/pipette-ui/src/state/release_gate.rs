// SPDX-License-Identifier: GPL-2.0-or-later
// What keeps the development tools out of a release, shared by build.rs and
// its test.

/// The refusal of a build that has the dev-tools feature in the release
/// profile (and every profile that inherits from it: the builds that get
/// bundled). `profile` is Cargo's `PROFILE`.
pub fn refused_dev_tools(dev_tools: bool, profile: &str) -> Option<&'static str> {
    (dev_tools && profile == "release").then_some(
        "the dev-tools feature is not allowed in the release profile: it lets the environment point the \
         sync at other servers and keep the key in a plain file",
    )
}
