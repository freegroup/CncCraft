//! Handing a file to the system: it opens in the program the person has chosen for its kind (a
//! PDF in Preview on a Mac, say), as a double click on it would.

use std::path::Path;
use std::process::Command;

/// Open `path` in the system's program for it. Returns once that program is asked to, not when it
/// is closed.
pub fn open(path: &Path) -> std::io::Result<()> {
    let mut command = if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(target_os = "windows") {
        // WHY the empty "": `start` takes a first quoted word as the window's title
        let mut c = Command::new("cmd");
        c.args(["/C", "start", ""]);
        c
    } else {
        Command::new("xdg-open")
    };
    let status = command.arg(path).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(format!("{status}")))
    }
}
