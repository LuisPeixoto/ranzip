//! Finding Chrome, and starting it inside the confinement with the pipes the DevTools protocol uses.

use std::path::{Path, PathBuf};

/// Where Chrome, Chromium or Edge are looked for after `RANZIP_CHROME`.
#[cfg(target_os = "macos")]
const KNOWN: &[&str] = &[
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
    "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
    "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
];
#[cfg(target_os = "linux")]
const KNOWN: &[&str] = &[
    "/usr/bin/google-chrome",
    "/usr/bin/google-chrome-stable",
    "/usr/bin/chromium",
    "/usr/bin/chromium-browser",
    "/usr/bin/microsoft-edge",
    "/snap/bin/chromium",
];
#[cfg(windows)]
const KNOWN: &[&str] = &[
    "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
    "C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe",
    "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
];
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
const KNOWN: &[&str] = &[];

/// The browser to use: the file `RANZIP_CHROME` names, else the first of the usual places.
pub fn find_chrome() -> Option<PathBuf> {
    if let Some(given) = std::env::var_os("RANZIP_CHROME") {
        let path = PathBuf::from(given);
        return path.is_file().then_some(path);
    }
    KNOWN.iter().map(Path::new).find(|p| p.is_file()).map(Path::to_path_buf)
}

/// The command line of the browser: headless, driven through the pipes, with everything that would reach out of the computer or wake
/// something else switched off. The proxy that answers nowhere and the resolver that finds only the loopback are the second and third
/// of three layers (the confinement is the first, the filter on every request the fourth): a page that asks for anything but the
/// application's own address finds nothing there.
pub fn arguments(profile: &Path) -> Vec<String> {
    vec![
        "--headless=new".into(),
        "--remote-debugging-pipe".into(),
        // Chrome's own sandbox cannot start inside another (the confinement is the sandbox here); the confinement of the browser is the
        // one the system gives it, the same as the application's.
        "--no-sandbox".into(),
        "--disable-gpu".into(),
        format!("--user-data-dir={}", profile.display()),
        "--no-first-run".into(),
        "--no-default-browser-check".into(),
        "--disable-background-networking".into(),
        "--disable-sync".into(),
        "--disable-extensions".into(),
        "--disable-component-update".into(),
        "--disable-default-apps".into(),
        "--disable-breakpad".into(),
        "--disable-crash-reporter".into(),
        "--disable-translate".into(),
        "--disable-features=MediaRouter,OptimizationHints,InterestFeedContentSuggestions".into(),
        "--metrics-recording-only".into(),
        "--mute-audio".into(),
        "--hide-scrollbars".into(),
        "--password-store=basic".into(),
        "--use-mock-keychain".into(),
        "--proxy-server=http://127.0.0.1:1".into(),
        "--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1".into(),
        "about:blank".into(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_line_closes_what_reaches_out_and_never_opens_a_port() {
        let line = arguments(Path::new("/p")).join(" ");
        assert!(line.contains("--remote-debugging-pipe") && !line.contains("--remote-debugging-port"));
        assert!(line.contains("--proxy-server=http://127.0.0.1:1") && line.contains("MAP * ~NOTFOUND"));
        assert!(line.contains("--headless=new") && line.contains("--user-data-dir=/p"));
        assert!(!line.contains("--remote-allow-origins") && !line.contains("--enable-automation"));
    }

    #[test]
    fn a_browser_that_is_not_there_is_not_found() {
        // SAFETY: the tests of this crate do not read this variable at the same time; the value names nothing.
        unsafe { std::env::set_var("RANZIP_CHROME", "/no/such/chrome") };
        assert!(find_chrome().is_none());
        unsafe { std::env::remove_var("RANZIP_CHROME") };
    }
}
