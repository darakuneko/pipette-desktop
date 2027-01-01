// SPDX-License-Identifier: GPL-2.0-or-later
// The resource script of the Windows program: its icon, which GPUI loads as
// resource 1 for the window and which shortcuts show, and its version
// information. Shared by build.rs, which compiles it, and the crate's
// tests. GPUI's build embeds the application manifest, so none is here.

/// The publisher and the copyright line of the program. The Windows installer
/// names the same ones (packaging/windows/installer.nsi, which
/// tests/packaging.rs compares).
pub const COMPANY: &str = "darakuneko";
pub const COPYRIGHT: &str = "Copyright © darakuneko";

/// The script for `version` (package.json's), the icon at `icon`, the
/// publisher `company` and the copyright line `copyright`.
pub fn resource_script(version: &str, icon: &str, company: &str, copyright: &str) -> String {
    // The numeric version has no pre-release part.
    let release = version.split(['-', '+']).next().unwrap_or(version);
    let mut numbers = release.split('.').map(|part| part.parse::<u16>().unwrap_or(0)).chain([0, 0, 0]);
    let fields: Vec<String> = numbers.by_ref().take(3).map(|number| number.to_string()).collect();
    let numeric = format!("{},0", fields.join(","));
    let text = |value: &str| value.replace('\\', "\\\\").replace('"', "\"\"");
    let (icon, version, company, copyright) = (text(icon), text(version), text(company), text(copyright));
    format!(
        r#"#pragma code_page(65001)
1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numeric}
PRODUCTVERSION {numeric}
FILEFLAGSMASK 0x3fL
FILEOS 0x40004L
FILETYPE 0x1L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "{company}"
      VALUE "FileDescription", "Pipette"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "pipette"
      VALUE "LegalCopyright", "{copyright}"
      VALUE "OriginalFilename", "pipette.exe"
      VALUE "ProductName", "Pipette"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_names_the_icon_and_the_version() {
        let script = resource_script("0.7.0-beta.2", r"C:\a b\icon.ico", "darakuneko", "Copyright © d");
        assert!(script.contains(r#"1 ICON "C:\\a b\\icon.ico""#), "{script}");
        assert!(script.contains("FILEVERSION 0,7,0,0\nPRODUCTVERSION 0,7,0,0\n"), "{script}");
        assert!(script.contains(r#"VALUE "FileVersion", "0.7.0-beta.2""#), "{script}");
        assert!(script.contains(r#"VALUE "LegalCopyright", "Copyright © d""#), "{script}");
        assert!(!script.contains("RT_MANIFEST"));
    }

    #[test]
    fn a_short_or_quoted_value_stays_well_formed() {
        let script = resource_script("12", "i.ico", r#"a "b""#, "c");
        assert!(script.contains("FILEVERSION 12,0,0,0\n"), "{script}");
        assert!(script.contains(r#"VALUE "CompanyName", "a ""b""""#), "{script}");
    }
}
