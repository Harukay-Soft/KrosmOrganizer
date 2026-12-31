//! Updates from the GitHub releases, never without the user: the check runs
//! once per launch only after their yes (`ui::update`), or when they click
//! "check for updates"; the new exe is downloaded and put in place only when
//! they click "update". A failed launch check stays silent.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver};

use eframe::egui;
use serde::Deserialize;

use crate::platform;

const API_HOST: &str = "api.github.com";
/// GitHub leaves drafts and prereleases out of `latest`: a release still
/// waiting for its Defender submission is never offered.
const API_PATH: &str = "/repos/Harukay-Soft/KrosmOrganizer/releases/latest";
/// The answer carries the release notes and the asset list: a few tens of
/// KiB. Anything far larger is not GitHub's answer.
const MAX_BODY: usize = 1 << 20;
const RELEASE_PAGE: &str = "https://github.com/Harukay-Soft/KrosmOrganizer/releases/tag/v";
const DOWNLOAD_HOST: &str = "github.com";
const DOWNLOAD_PATH: &str = "/Harukay-Soft/KrosmOrganizer/releases/download/v";
const ASSET: &str = "KrosmOrganizer.exe";
/// The exe weighs about 10 MB.
const MAX_EXE: usize = 64 << 20;

/// `major.minor.patch`, as in the `v1.6.1` tags. Ordered field by field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u32, u32, u32);

impl Version {
    /// `1.6.1` or `v1.6.1`; anything else (prerelease suffix, missing or
    /// extra field) is None.
    fn parse(s: &str) -> Option<Self> {
        let mut parts = s.strip_prefix('v').unwrap_or(s).split('.');
        let mut field = || -> Option<u32> { parts.next()?.parse().ok() };
        let version = Self(field()?, field()?, field()?);
        parts.next().is_none().then_some(version)
    }

    /// Release page, built from the parsed version rather than from a URL
    /// in the answer: the browser only ever opens this repository.
    pub fn release_page(self) -> String {
        format!("{RELEASE_PAGE}{self}")
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Deserialize)]
struct LatestRelease {
    tag_name: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    #[serde(default)]
    size: usize,
    /// `sha256:<hex>`, computed by GitHub at upload.
    digest: Option<String>,
}

/// A release newer than this build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    /// SHA-256 of its exe. Without it, nothing is installed: the release
    /// page is offered instead.
    pub sha256: Option<[u8; 32]>,
    /// Size of its exe in bytes, 0 if unknown. For the progress bar.
    pub size: usize,
}

fn parse_digest(s: &str) -> Option<[u8; 32]> {
    let hex = s.strip_prefix("sha256:")?;
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// What the API's answer says: `Err` when it can't be read, `Ok(None)` when
/// `current` is up to date.
fn newer_release(body: &[u8], current: &str) -> Result<Option<Release>, ()> {
    let answer: LatestRelease = serde_json::from_slice(body).map_err(|_| ())?;
    let version = Version::parse(&answer.tag_name).ok_or(())?;
    let current = Version::parse(current).ok_or(())?;
    let asset = answer.assets.iter().find(|a| a.name == ASSET);
    let sha256 = asset.and_then(|a| parse_digest(a.digest.as_deref()?));
    let size = asset.map_or(0, |a| a.size);
    Ok((version > current).then_some(Release { version, sha256, size }))
}

fn percentage(received: usize, total: usize) -> u8 {
    match total {
        0 => 0,
        _ => (received.saturating_mul(100) / total).min(100) as u8,
    }
}

/// Runs `work` on a thread of its own and wakes the app with its answer. A
/// worker that can't start drops its sender: the receiver reads
/// disconnected.
fn spawn<T: Send + 'static>(
    ctx: egui::Context,
    name: &str,
    work: impl FnOnce() -> T + Send + 'static,
) -> Receiver<T> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new().name(name.into()).spawn(move || {
        if tx.send(work()).is_ok() {
            ctx.request_repaint();
        }
    });
    rx
}

/// Starts a check. The receiver gets one answer.
pub fn spawn_check(ctx: egui::Context) -> Receiver<Result<Option<Release>, ()>> {
    spawn(ctx, "update-check", || {
        let body = platform::https_get(API_HOST, API_PATH, MAX_BODY).ok_or(())?;
        newer_release(&body, env!("CARGO_PKG_VERSION"))
    })
}

/// Downloads that release's exe, checks it against its SHA-256 and puts it
/// in place of the running one. The receiver gets the path to relaunch, or
/// None with the current exe left as it was.
/// `percent` follows the download.
pub fn spawn_install(
    ctx: egui::Context,
    release: Release,
    percent: Arc<AtomicU8>,
) -> Receiver<Option<PathBuf>> {
    let repaint = ctx.clone();
    spawn(ctx, "update-install", move || {
        let expected = release.sha256?;
        // Built from the parsed version, like the release page: only this
        // repository is ever downloaded from.
        let path = format!("{DOWNLOAD_PATH}{}/{ASSET}", release.version);
        let exe = platform::https_download(DOWNLOAD_HOST, &path, MAX_EXE, |received| {
            let now = percentage(received, release.size);
            if percent.swap(now, Ordering::Relaxed) != now {
                repaint.request_repaint();
            }
        })?;
        if platform::sha256(&exe)? != expected {
            return None;
        }
        platform::replace_exe(&exe)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tags_and_crate_versions() {
        assert_eq!(Version::parse("v1.6.1"), Some(Version(1, 6, 1)));
        assert_eq!(Version::parse("1.10.0"), Some(Version(1, 10, 0)));
    }

    #[test]
    fn rejects_anything_but_three_numbers() {
        for s in [
            "", "v", "1.6", "1.6.1.2", "1.6.1.", "1.6.1.x", "1.7.0-rc1", "v1.x.0", "1..1",
            "vv1.6.1",
        ] {
            assert_eq!(Version::parse(s), None, "{s:?}");
        }
    }

    #[test]
    fn this_build_has_a_comparable_version() {
        // Otherwise every check would silently report nothing new.
        assert!(Version::parse(env!("CARGO_PKG_VERSION")).is_some());
    }

    #[test]
    fn compares_numerically_not_as_text() {
        assert!(Version(1, 10, 0) > Version(1, 9, 9));
        assert!(Version(2, 0, 0) > Version(1, 99, 99));
    }

    #[test]
    fn offers_only_a_newer_release() {
        let answer = br#"{"tag_name": "v1.7.0", "draft": false, "body": "notes"}"#;
        let release = Release { version: Version(1, 7, 0), sha256: None, size: 0 };
        assert_eq!(newer_release(answer, "1.6.1"), Ok(Some(release)));
        assert_eq!(newer_release(answer, "1.7.0"), Ok(None));
        assert_eq!(newer_release(answer, "1.8.0"), Ok(None), "a dev build ahead of the release");
    }

    #[test]
    fn unexpected_answers_are_failures() {
        for answer in [
            &b""[..],
            b"<html>rate limited</html>",
            br#"{"message": "Not Found"}"#,
            br#"{"tag_name": 17}"#,
            br#"{"tag_name": "nightly"}"#,
        ] {
            assert_eq!(newer_release(answer, "1.6.1"), Err(()));
        }
    }

    #[test]
    fn reads_the_exe_digest() {
        let digest = format!("sha256:{}", "0a".repeat(32));
        let answer = format!(
            r#"{{"tag_name": "v2.0.0", "assets": [{{"name": "other", "digest": null}},
                {{"name": "KrosmOrganizer.exe", "digest": "{digest}"}}]}}"#
        );
        let release = newer_release(answer.as_bytes(), "1.0.0").unwrap().unwrap();
        assert_eq!(release.sha256, Some([10; 32]));
        assert_eq!((percentage(5, 10), percentage(20, 10), percentage(5, 0)), (50, 100, 0));
        for bad in ["", "sha256:12", "sha1:aa", &format!("sha256:{}", "+a".repeat(32))] {
            assert_eq!(parse_digest(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn release_page_points_at_the_tag() {
        assert_eq!(
            Version(1, 7, 0).release_page(),
            "https://github.com/Harukay-Soft/KrosmOrganizer/releases/tag/v1.7.0"
        );
    }
}
