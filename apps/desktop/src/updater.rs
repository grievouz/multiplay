//! Gets yt-dlp on the first start, and keeps it current. YouTube changes often,
//! and an old yt-dlp stops finding videos sooner or later.
//!
//! It isn't part of the app, because macOS doesn't let a downloaded app run
//! other programs that came with it unless Apple has checked them.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc::{Receiver, channel},
    thread,
};

const RELEASES: &str = "https://github.com/yt-dlp/yt-dlp/releases";
const ARCHIVE: &str = "yt-dlp_macos.zip";
const PROGRAM: &str = "yt-dlp_macos";

/// A yt-dlp on this Mac.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub program: PathBuf,
    /// Unknown if it was installed by somebody else.
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    Checking,
    Downloading(String),
    UpToDate,
    Updated(Installed),
    Failed(&'static str),
}

/// Versions are dates like `2026.12.12`, sometimes with another number.
fn numbers(version: &str) -> Option<Vec<u32>> {
    version.split('.').map(|part| part.parse().ok()).collect()
}

fn is_newer(version: &str, than: Option<&str>) -> bool {
    numbers(version) > than.and_then(numbers)
}

/// Picks the newest one that multiplay has downloaded, or else somebody else's.
pub fn newest(folder: &Path, other: Option<PathBuf>) -> Option<Installed> {
    let downloaded = fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|entry| {
        let version = entry.file_name().into_string().ok()?;
        let program = entry.path().join(PROGRAM);
        (numbers(&version).is_some() && program.is_file())
            .then_some(Installed { program, version: Some(version) })
    });
    downloaded
        .max_by_key(|installed| installed.version.as_deref().and_then(numbers))
        .or(other.map(|program| Installed { program, version: None }))
}

/// Removes downloads that `current` has replaced, and unfinished ones.
pub fn clean_up(folder: &Path, current: &Installed) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        if !current.program.starts_with(entry.path()) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// Looks for a newer version and installs it, in the background.
pub fn update(current: Option<String>, folder: PathBuf) -> Receiver<Progress> {
    let (report, progress) = channel();
    thread::spawn(move || {
        let _ = report.send(Progress::Checking);
        let result = (|| {
            let latest = latest_version().ok_or("Couldn’t check for updates. Are you online?")?;
            if !is_newer(&latest, current.as_deref()) {
                return Ok(Progress::UpToDate);
            }
            let _ = report.send(Progress::Downloading(latest.clone()));
            let program = install(&latest, &folder).map_err(|problem| {
                eprintln!("updating yt-dlp: {problem}");
                "The update didn’t work. Try again later."
            })?;
            Ok(Progress::Updated(Installed { program, version: Some(latest) }))
        })();
        let _ = report.send(result.unwrap_or_else(Progress::Failed));
    });
    progress
}

/// The page of the latest release has its version in the address.
fn latest_version() -> Option<String> {
    let address = run(Command::new("/usr/bin/curl").args([
        "-fsSLI",
        "--max-time",
        "20",
        "-o",
        "/dev/null",
        "-w",
        "%{url_effective}",
        &format!("{RELEASES}/latest"),
    ]))
    .ok()?;
    let version = address.trim().rsplit('/').next()?;
    numbers(version).map(|_| version.to_owned())
}

/// Downloads, checks and unpacks a version. It only gets its final name once
/// it has proven to work.
fn install(version: &str, folder: &Path) -> Result<PathBuf, String> {
    let partial = folder.join(format!("{version}.partial"));
    let _ = fs::remove_dir_all(&partial);
    fs::create_dir_all(&partial).map_err(|error| error.to_string())?;
    let result = unpack(version, &partial).and_then(|()| {
        let finished = folder.join(version);
        let _ = fs::remove_dir_all(&finished);
        fs::rename(&partial, &finished).map_err(|error| error.to_string())?;
        Ok(finished.join(PROGRAM))
    });
    if result.is_err() {
        let _ = fs::remove_dir_all(&partial);
    }
    result
}

fn unpack(version: &str, folder: &Path) -> Result<(), String> {
    let archive = folder.join(ARCHIVE);
    let download = |file: &str, to: &Path| {
        let address = format!("{RELEASES}/download/{version}/{file}");
        run(Command::new("/usr/bin/curl").args(["-fsSL", "--max-time", "600", "-o"]).arg(to).arg(address))
    };
    let sums = folder.join("sums");
    download("SHA2-256SUMS", &sums)?;
    download(ARCHIVE, &archive)?;

    let sums = fs::read_to_string(sums).map_err(|error| error.to_string())?;
    let expected = checksum(&sums, ARCHIVE).ok_or("no checksum for the download")?;
    let actual = run(Command::new("/usr/bin/shasum").args(["-a", "256"]).arg(&archive))?;
    if actual.split_whitespace().next() != Some(expected) {
        return Err("the download is damaged".into());
    }

    run(Command::new("/usr/bin/ditto").arg("-xk").arg(&archive).arg(folder))?;
    let _ = fs::remove_file(&archive);
    // Also lets macOS inspect it now, instead of when it is first needed.
    let runs_as = run(Command::new(folder.join(PROGRAM)).arg("--version"))?;
    if runs_as.trim() == version { Ok(()) } else { Err(format!("it says it is {}", runs_as.trim())) }
}

/// Finds a file in a list of `checksum  name` lines.
fn checksum<'a>(sums: &'a str, file: &str) -> Option<&'a str> {
    sums.lines().find_map(|line| line.strip_suffix(file)?.strip_suffix("  "))
}

fn run(command: &mut Command) -> Result<String, String> {
    let output = command.output().map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_as_dates() {
        assert!(is_newer("2027.1.2", Some("2026.12.12")));
        assert!(is_newer("2026.12.12.1", Some("2026.12.12")));
        assert!(!is_newer("2026.12.12", Some("2026.12.12")));
        assert!(!is_newer("2026.9.30", Some("2026.12.12")));
        assert!(is_newer("2026.12.12", None));
        assert!(!is_newer("nightly", None));
    }

    #[test]
    fn checksums_belong_to_the_exact_file() {
        let sums = "aaa  yt-dlp_macos\nbbb  yt-dlp_macos.zip\nccc  old-yt-dlp_macos.zip\n";
        assert_eq!(checksum(sums, "yt-dlp_macos.zip"), Some("bbb"));
        assert_eq!(checksum(sums, "yt-dlp.exe"), None);
    }

    #[test]
    fn the_newest_one_is_used_and_the_rest_removed() -> std::io::Result<()> {
        let folder = std::env::temp_dir().join(format!("multiplay-test-updates-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let add = |path: PathBuf| -> std::io::Result<PathBuf> {
            fs::create_dir_all(&path)?;
            fs::write(path.join(PROGRAM), "")?;
            Ok(path.join(PROGRAM))
        };
        let other = add(folder.join("homebrew"))?;
        let updates = folder.join("updates");
        add(updates.join("2027.1.1.partial"))?;
        assert_eq!(newest(&updates, None), None);
        let found = newest(&updates, Some(other.clone()));
        assert_eq!(found, Some(Installed { program: other.clone(), version: None }));

        add(updates.join("2026.11.1"))?;
        add(updates.join("2026.12.12"))?;
        let current = newest(&updates, Some(other)).ok_or(std::io::ErrorKind::NotFound)?;
        assert_eq!(current.version.as_deref(), Some("2026.12.12"));

        clean_up(&updates, &current);
        let left: Vec<_> = fs::read_dir(&updates)?.flatten().map(|entry| entry.file_name()).collect();
        assert_eq!(left, ["2026.12.12"]);
        fs::remove_dir_all(folder)
    }
}
