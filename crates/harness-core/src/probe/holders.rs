//! The processes whose working directory is in a copy: a server or a watcher
//! left running there keeps its port and its memory once the files are gone.

use std::io::Result;
use std::path::Path;

/// Each process of this user that stands in `directory`, as its number and
/// name, but for this one.
#[cfg(target_os = "linux")]
pub(super) fn of(directory: &Path) -> Result<Vec<String>> {
    let mut holders = Vec::new();
    for entry in std::fs::read_dir("/proc")? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(number) = name.to_str().and_then(|name| name.parse::<u32>().ok()) else {
            continue;
        };
        // Another user's process keeps its directory to itself, and one that
        // ended since has none.
        let Ok(at) = std::fs::read_link(entry.path().join("cwd")) else {
            continue;
        };
        if at.starts_with(directory) && number != std::process::id() {
            let name = std::fs::read_to_string(entry.path().join("comm")).unwrap_or_default();
            holders.push(format!("{number} {}", name.trim_end()));
        }
    }
    Ok(holders)
}

#[cfg(not(target_os = "linux"))]
pub(super) fn of(directory: &Path) -> Result<Vec<String>> {
    use std::io::Error;
    use std::os::unix::fs::MetadataExt;

    let user = std::fs::metadata(directory)?.uid().to_string();
    let output = std::process::Command::new("lsof")
        .args(["-a", "-u", &user, "-d", "cwd", "-F", "pcn"])
        .current_dir("/")
        // In the C locale it spells a name outside ASCII as escapes.
        .env("LC_ALL", "en_US.UTF-8")
        .output()?;
    let printed = String::from_utf8_lossy(&output.stdout);
    // It exits 1 for any one process it could not read, and finds at least
    // itself where it can read at all.
    if printed.is_empty() {
        let said = String::from_utf8_lossy(&output.stderr);
        return Err(Error::other(format!("lsof: {}", said.trim())));
    }
    // A line a field, its first letter saying which: a process, its command,
    // then the directory.
    let (mut number, mut command) = ("", "");
    let mut holders = Vec::new();
    for line in printed.lines() {
        match line.split_at_checked(1) {
            Some(("p", value)) => number = value,
            Some(("c", value)) => command = value,
            Some(("n", value))
                if Path::new(value).starts_with(directory)
                    && number != std::process::id().to_string() =>
            {
                holders.push(format!("{number} {command}"));
            }
            _ => {}
        }
    }
    Ok(holders)
}
