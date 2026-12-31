//! Where to find the two programs that do the heavy lifting.

use std::{
    env,
    path::{Path, PathBuf},
};

/// A yt-dlp that somebody else installed. multiplay prefers its own.
pub fn find_yt_dlp() -> Option<PathBuf> {
    find("YT_DLP", "yt-dlp")
}

/// Says what is missing, in words meant for people.
pub fn find_ffmpeg() -> Result<PathBuf, String> {
    let missing =
        || "FFmpeg is missing. Install it with “brew install ffmpeg”, then reopen multiplay.".to_owned();
    find("FFMPEG", "ffmpeg").ok_or_else(missing)
}

/// Looks at the environment, and where Homebrew puts things. Apps don't get the
/// `PATH` of your terminal.
fn find(variable: &str, name: &str) -> Option<PathBuf> {
    let installed = ["/opt/homebrew/bin", "/usr/local/bin"].map(|folder| Path::new(folder).join(name));
    let path = env::var_os("PATH").unwrap_or_default();
    env::var_os(variable)
        .map(PathBuf::from)
        .into_iter()
        .chain(installed)
        .chain(env::split_paths(&path).map(|folder| folder.join(name)))
        .find(|path| path.is_file())
}
