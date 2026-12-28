//! Update check at startup (Settings → Startup → Check for updates on startup) and from
//! "? → Check for updates...": asks GitHub for the latest release and offers it when it is
//! newer than this program.
//!
//! The request goes through the system's `curl` (Windows 10 and later, macOS and Linux
//! distributions ship it), so RCON CoDMW needs no TLS library of its own. Any failure (no
//! curl, offline, timeout, rate limit, unexpected answer) is silent at startup; the check
//! from the menu says that it did not work. GitHub's `releases/latest` never returns drafts or pre-releases; the answer is
//! checked for them anyway.
//!
//! "Download now" fetches the package of the latest release that fits this installation
//! ([`this_package`], [`asset_for`]) with `curl` too and checks it against the `.sha256`
//! file the release has for every package.

use std::path::Path;
use std::sync::OnceLock;

use rcon_codmw::query::http::curl;
use serde::Deserialize;

/// The program's own version (also shown in the title bar).
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// Installed from the .deb / .rpm with the RCON CoDMW package repository
/// (`packaging/linux/repo`): apt / dnf bring the updates, so RCON CoDMW does not check for
/// them. Removing the repository file brings the check back.
pub fn package_managed() -> bool {
    static MANAGED: OnceLock<bool> = OnceLock::new();
    *MANAGED.get_or_init(|| {
        cfg!(target_os = "linux")
            && std::env::current_exe().is_ok_and(|e| e == Path::new("/usr/bin/rcon-codmw"))
            && [
                "/etc/apt/sources.list.d/rcon-codmw.list",
                "/etc/yum.repos.d/rcon-codmw.repo",
            ]
            .iter()
            .any(|p| Path::new(p).exists())
    })
}

/// Whole request, connecting included.
const TIMEOUT_SECS: &str = "5";

/// `releases/latest` of the GitHub API for the repository at `homepage`
/// (`https://github.com/<owner>/<repo>`).
fn api_url(homepage: &str) -> Option<String> {
    let repo = homepage.strip_prefix("https://github.com/")?;
    Some(format!(
        "https://api.github.com/repos/{repo}/releases/latest"
    ))
}

/// The releases page opened by "Open the download page".
pub fn releases_page(homepage: &str) -> String {
    format!("{homepage}/releases/latest")
}

/// Version as (major, minor, patch). Accepts "v0.6.0" and "0.6.0"; pre-release ("-rc.1"),
/// build metadata and anything else is not a version this check offers.
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim();
    let s = s.strip_prefix(['v', 'V']).unwrap_or(s);
    let mut parts = s.split('.');
    let mut next = || {
        let p = parts.next()?;
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        p.parse().ok()
    };
    let v = (next()?, next()?, next()?);
    parts.next().is_none().then_some(v)
}

/// The version to offer ("0.6.0"), if the release `tag` is newer than `current` and is not
/// the version the user chose not to be reminded about (`skipped`, may be empty).
pub fn to_offer(tag: &str, current: &str, skipped: &str) -> Option<String> {
    let latest = parse_version(tag)?;
    if latest <= parse_version(current)? || parse_version(skipped) == Some(latest) {
        return None;
    }
    Some(format!("{}.{}.{}", latest.0, latest.1, latest.2))
}

/// Why GitHub could not provide a usable latest release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateError {
    /// The repository/release is missing, private, or only has drafts.
    NotFound,
    /// GitHub denied the request or its anonymous rate limit was reached.
    RateLimited,
    /// The response was not a final release with a version tag.
    InvalidResponse,
    /// Network, curl, or another HTTP failure.
    RequestFailed(String),
}

/// What an update check shows.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// A newer release ("0.6.0").
    Offer(String),
    UpToDate,
    Failed(UpdateError),
}

/// What to show for the answer of a check. The check at start (`manual` false) shows only a
/// newer release that was not skipped; the one from the menu always answers and also offers
/// a skipped release. Unlike the old `Option`-based API, the actual failure is preserved.
pub fn outcome(
    latest: Result<&Latest, &UpdateError>,
    current: &str,
    skipped: &str,
    manual: bool,
) -> Option<Outcome> {
    let result = match latest {
        Ok(latest) if parse_version(&latest.tag).is_some() => {
            match to_offer(&latest.tag, current, if manual { "" } else { skipped }) {
                Some(version) => Outcome::Offer(version),
                None => Outcome::UpToDate,
            }
        }
        Ok(_) => Outcome::Failed(UpdateError::InvalidResponse),
        Err(error) => Outcome::Failed(error.clone()),
    };
    (manual || matches!(result, Outcome::Offer(_))).then_some(result)
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

#[derive(Deserialize)]
struct ReleaseAsset {
    name: String,
}

/// The latest published release: its tag and the file names of its packages.
#[derive(Debug, Clone, PartialEq)]
pub struct Latest {
    pub tag: String,
    pub assets: Vec<String>,
}

/// Tag and package names of a published, final release from the API answer.
fn release_info(json: &[u8]) -> Option<Latest> {
    let r: Release = serde_json::from_slice(json).ok()?;
    (!r.draft && !r.prerelease).then(|| Latest {
        tag: r.tag_name,
        assets: r.assets.into_iter().map(|a| a.name).collect(),
    })
}

#[cfg(test)]
fn release_tag(json: &[u8]) -> Option<String> {
    release_info(json).map(|l| l.tag)
}

/// Separates the API response body from the HTTP status written by curl.
fn curl_response(output: &[u8]) -> Option<(&str, u16)> {
    let text = std::str::from_utf8(output).ok()?;
    let (body, status) = text.rsplit_once('\n')?;
    Some((body, status.trim().parse().ok()?))
}

fn http_failure(status: u16, detail: String) -> UpdateError {
    match status {
        404 => UpdateError::NotFound,
        403 | 429 => UpdateError::RateLimited,
        _ => UpdateError::RequestFailed(detail),
    }
}

/// Asks GitHub for the latest release (blocking, at most about 5 s).
pub fn latest_release(homepage: &str) -> Result<Latest, UpdateError> {
    let url = api_url(homepage)
        .ok_or_else(|| UpdateError::RequestFailed("GitHub repository is not configured".into()))?;
    let mut cmd = curl();
    cmd.args([
        "--silent",
        "--show-error",
        "--location",
        "--proto",
        "=https",
        "--max-time",
        TIMEOUT_SECS,
        // The answer is some 10 KB; never read more than 1 MB.
        "--max-filesize",
        "1000000",
        "--header",
        "Accept: application/vnd.github+json",
        "--header",
        "X-GitHub-Api-Version: 2022-11-28",
        "--user-agent",
        concat!("RCON-CoDMW/", env!("CARGO_PKG_VERSION")),
        "--write-out",
        "\n%{http_code}",
        &url,
    ]);
    let out = cmd
        .output()
        .map_err(|e| UpdateError::RequestFailed(format!("curl: {e}")))?;
    if !out.status.success() {
        let detail = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(UpdateError::RequestFailed(if detail.is_empty() {
            format!("curl: {}", out.status)
        } else {
            detail
        }));
    }
    let Some((body, status)) = curl_response(&out.stdout) else {
        return Err(UpdateError::InvalidResponse);
    };
    if status != 200 {
        return Err(http_failure(status, format!("GitHub HTTP {status}")));
    }
    release_info(body.as_bytes()).ok_or(UpdateError::InvalidResponse)
}

/// The kind of package this copy of RCON CoDMW was installed from; "Download now" fetches the
/// same kind of the latest release.
#[derive(Debug, Clone, Copy, PartialEq)]
// Each system finds only its own kinds; the tests use all of them.
#[allow(dead_code)]
pub enum Package {
    /// Windows MSI setup, recognised by the folder and kind written to the registry.
    Msi,
    /// Windows NSIS `-setup.exe` installer.
    Exe,
    /// Windows `-portable.zip`.
    PortableZip,
    Dmg,
    Flatpak,
    Deb,
    Rpm,
    /// Linux and FreeBSD `.tar.gz` (also any copy that is not a package installation).
    TarGz,
}

/// The package this running program came from (found out once).
pub fn this_package() -> Package {
    static PACKAGE: std::sync::OnceLock<Package> = std::sync::OnceLock::new();
    *PACKAGE.get_or_init(find_package)
}

fn find_package() -> Package {
    #[cfg(target_os = "windows")]
    {
        installed_windows_package().unwrap_or(Package::PortableZip)
    }
    #[cfg(target_os = "macos")]
    {
        Package::Dmg
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use std::path::Path;
        if std::env::var_os("FLATPAK_ID").is_some() || Path::new("/.flatpak-info").exists() {
            return Package::Flatpak;
        }
        // The .deb and .rpm put the program into /usr/bin; dpkg keeps a file list per package.
        let exe = std::env::current_exe().ok();
        if cfg!(target_os = "linux") && exe.as_deref() == Some(Path::new("/usr/bin/rcon-codmw")) {
            return if Path::new("/var/lib/dpkg/info/rcon-codmw.list").exists() {
                Package::Deb
            } else {
                Package::Rpm
            };
        }
        Package::TarGz
    }
}

/// The installer kind when this program runs from the folder registered by MSI or NSIS.
/// Portable copies and copies moved to another folder do not match.
#[cfg(target_os = "windows")]
fn installed_windows_package() -> Option<Package> {
    let dir = std::env::current_exe()
        .ok()?
        .parent()
        .map(|d| d.to_string_lossy().into_owned())?;
    let installed_dir = registry_value("InstallDir")?;
    if !same_dir(&installed_dir, &dir) {
        return None;
    }
    // Older MSI installations did not write InstallKind and remain MSI installations.
    Some(match registry_value("InstallKind").as_deref() {
        Some("exe") => Package::Exe,
        _ => Package::Msi,
    })
}

#[cfg(target_os = "windows")]
fn registry_value(name: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new("reg")
        .args(["query", r"HKLM\Software\RCON CoDMW", "/v", name])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    reg_value(&String::from_utf8_lossy(&out.stdout)).map(str::to_owned)
}

/// The value of the `REG_SZ` line in the output of `reg query`.
#[cfg_attr(not(any(test, target_os = "windows")), allow(dead_code))]
fn reg_value(out: &str) -> Option<&str> {
    out.lines()
        .find_map(|l| l.split_once("REG_SZ"))
        .map(|(_, v)| v.trim())
        .filter(|v| !v.is_empty())
}

/// Windows folder names compare without case and without a trailing backslash.
#[cfg_attr(not(any(test, target_os = "windows")), allow(dead_code))]
fn same_dir(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.trim_end_matches(['\\', '/']).to_lowercase();
    norm(a) == norm(b)
}

/// The file name of `package` for `version` ("0.12.0") on `os` / `arch`
/// (`std::env::consts`) among the packages of the release, if it has one.
pub fn asset_for(
    package: Package,
    version: &str,
    os: &str,
    arch: &str,
    assets: &[String],
) -> Option<String> {
    let win_arch = match arch {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        a => a,
    };
    let exact = match package {
        Package::Msi => Some(format!("rcon-codmw-v{version}-windows-{win_arch}.msi")),
        Package::Exe => Some(format!(
            "rcon-codmw-v{version}-windows-{win_arch}-setup.exe"
        )),
        Package::PortableZip => Some(format!(
            "rcon-codmw-v{version}-windows-{win_arch}-portable.zip"
        )),
        Package::Dmg => Some(format!("rcon-codmw-v{version}-macos-universal.dmg")),
        Package::Flatpak => Some(format!("rcon-codmw-v{version}-linux-{arch}.flatpak")),
        Package::TarGz => Some(format!("rcon-codmw-v{version}-{os}-{arch}.tar.gz")),
        Package::Deb | Package::Rpm => None,
    };
    let found = match (package, exact) {
        (_, Some(name)) => assets.iter().find(|a| **a == name),
        // cargo-deb: rcon-codmw_0.12.0-1_amd64.deb; cargo-generate-rpm: rcon-codmw-0.12.0-1.x86_64.rpm.
        // The headless packages start with rcon-codmw-headless and never match.
        (Package::Deb, None) => {
            let deb_arch = match arch {
                "x86_64" => "amd64",
                "aarch64" => "arm64",
                a => a,
            };
            let (start, end) = (format!("rcon-codmw_{version}-"), format!("_{deb_arch}.deb"));
            assets
                .iter()
                .find(|a| a.starts_with(&start) && a.ends_with(&end))
        }
        (_, None) => {
            let (start, end) = (format!("rcon-codmw-{version}-"), format!(".{arch}.rpm"));
            assets
                .iter()
                .find(|a| a.starts_with(&start) && a.ends_with(&end))
        }
    }?;
    safe_file_name(found).then(|| found.clone())
}

/// The name comes from GitHub and becomes a file name and part of a URL.
fn safe_file_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'+'))
}

/// The SHA-256 in a `<package>.sha256` file (`sha256sum` format: hash, two spaces, name).
fn parse_checksum(text: &str, name: &str) -> Option<String> {
    let mut words = text.split_whitespace();
    let hash = words.next()?.to_ascii_lowercase();
    let file = words.next().map(|f| f.trim_start_matches('*'));
    (hash.len() == 64
        && hash.bytes().all(|b| b.is_ascii_hexdigit())
        && file.is_none_or(|f| f == name))
    .then_some(hash)
}

/// SHA-256 (FIPS 180-4) of a file as lowercase hex. Kept here instead of adding the
/// RustCrypto `sha2` crate and its five dependencies for one checksum; the tests use the
/// FIPS example vectors.
fn sha256_file(path: &std::path::Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut sha = Sha256::new();
    let mut buf = vec![0; 1 << 16];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
    }
    Ok(sha.finish())
}

struct Sha256 {
    h: [u32; 8],
    block: [u8; 64],
    used: usize,
    len: u64,
}

impl Sha256 {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    fn new() -> Self {
        Sha256 {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            block: [0; 64],
            used: 0,
            len: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.len += data.len() as u64;
        while !data.is_empty() {
            let n = (64 - self.used).min(data.len());
            self.block[self.used..self.used + n].copy_from_slice(&data[..n]);
            self.used += n;
            data = &data[n..];
            if self.used == 64 {
                self.compress();
                self.used = 0;
            }
        }
    }

    fn compress(&mut self) {
        let mut w = [0u32; 64];
        for (i, c) in self.block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*c);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.h;
        for (k, w) in Self::K.iter().zip(w) {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(*k)
                .wrapping_add(w);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, y) in self.h.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *x = x.wrapping_add(y);
        }
    }

    fn finish(mut self) -> String {
        let bits = self.len.wrapping_mul(8);
        self.update(&[0x80]);
        while self.used != 56 {
            self.update(&[0]);
        }
        self.update(&bits.to_be_bytes());
        self.h.iter().map(|x| format!("{x:08x}")).collect()
    }
}

/// Downloads `name` of the release `tag` into `dir` (blocking) and checks it against its
/// `.sha256`. Returns the finished file; a download that does not match is deleted.
pub fn download(
    homepage: &str,
    tag: &str,
    name: &str,
    dir: &std::path::Path,
) -> Result<std::path::PathBuf, String> {
    if api_url(homepage).is_none() || parse_version(tag).is_none() || !safe_file_name(name) {
        return Err("unexpected release".into());
    }
    let url = format!("{homepage}/releases/download/{tag}/{name}");
    let fetch = |extra: &[&str]| -> Result<Vec<u8>, String> {
        let mut cmd = curl();
        cmd.args([
            "--silent",
            "--show-error",
            "--fail",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "15",
            "--user-agent",
            concat!("RCON-CoDMW/", env!("CARGO_PKG_VERSION")),
        ]);
        cmd.args(extra);
        let out = cmd.output().map_err(|e| format!("curl: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(format!("curl: {}", err.trim()));
        }
        Ok(out.stdout)
    };
    let sum_url = format!("{url}.sha256");
    let sums = fetch(&["--max-time", "30", "--max-filesize", "10000", &sum_url])?;
    let expected = parse_checksum(&String::from_utf8_lossy(&sums), name)
        .ok_or("the .sha256 file has an unexpected format")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let part = dir.join(format!("{name}.part"));
    let file = dir.join(name);
    let part_arg = part.to_string_lossy().into_owned();
    // Packages are about 10 to 60 MB.
    let got = fetch(&[
        "--max-time",
        "1800",
        "--max-filesize",
        "500000000",
        "--output",
        &part_arg,
        &url,
    ]);
    let checked = got.and_then(|_| {
        let actual = sha256_file(&part).map_err(|e| format!("{}: {e}", part.display()))?;
        if actual == expected {
            Ok(())
        } else {
            Err("the checksum (SHA-256) does not match; the download was deleted".into())
        }
    });
    if let Err(e) = checked {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    // Windows does not rename over an existing file (an earlier download of the same release).
    let _ = std::fs::remove_file(&file);
    std::fs::rename(&part, &file).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(file)
}

/// Where "Download now" saves: the user's Downloads folder, otherwise the home folder.
pub fn download_dir() -> Option<std::path::PathBuf> {
    dirs::download_dir().or_else(dirs::home_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_versions() {
        assert_eq!(parse_version("v0.5.3"), Some((0, 5, 3)));
        assert_eq!(parse_version("0.10.0"), Some((0, 10, 0)));
        assert_eq!(parse_version(" V1.2.3 "), Some((1, 2, 3)));
        for bad in [
            "",
            "v",
            "0.6",
            "0.6.0.1",
            "v0.6.0-rc.1",
            "0.6.0+b1",
            "0.6.x",
            "0..6",
        ] {
            assert_eq!(parse_version(bad), None, "{bad}");
        }
        assert!(parse_version(CURRENT).is_some());
    }

    #[test]
    fn compares_versions() {
        assert_eq!(to_offer("v0.6.0", "0.5.3", ""), Some("0.6.0".into()));
        assert_eq!(to_offer("v0.5.10", "0.5.9", ""), Some("0.5.10".into()));
        assert_eq!(to_offer("v1.0.0", "0.99.99", ""), Some("1.0.0".into()));
        assert_eq!(to_offer("v0.5.3", "0.5.3", ""), None);
        assert_eq!(to_offer("v0.5.2", "0.5.3", ""), None);
        assert_eq!(to_offer("v0.7.0-beta.1", "0.5.3", ""), None);
        assert_eq!(to_offer("nightly", "0.5.3", ""), None);
    }

    #[test]
    fn skips_the_skipped_version_only() {
        assert_eq!(to_offer("v0.6.0", "0.5.3", "0.6.0"), None);
        assert_eq!(to_offer("v0.6.0", "0.5.3", "v0.6.0"), None);
        // A newer release than the skipped one is offered again.
        assert_eq!(to_offer("v0.6.1", "0.5.3", "0.6.0"), Some("0.6.1".into()));
        assert_eq!(to_offer("v0.6.0", "0.5.3", "garbage"), Some("0.6.0".into()));
    }

    fn tagged(tag: &str) -> Latest {
        Latest {
            tag: tag.into(),
            assets: Vec::new(),
        }
    }

    #[test]
    fn startup_check_is_silent_unless_newer() {
        assert_eq!(
            outcome(Ok(&tagged("v0.6.0")), "0.5.3", "", false),
            Some(Outcome::Offer("0.6.0".into()))
        );
        assert_eq!(
            outcome(Ok(&tagged("v0.6.0")), "0.5.3", "0.6.0", false),
            None
        );
        assert_eq!(outcome(Ok(&tagged("v0.5.3")), "0.5.3", "", false), None);
        assert_eq!(outcome(Ok(&tagged("garbage")), "0.5.3", "", false), None);
        assert_eq!(
            outcome(Err(&UpdateError::NotFound), "0.5.3", "", false),
            None
        );
    }

    #[test]
    fn manual_check_always_answers() {
        assert_eq!(
            outcome(Ok(&tagged("v0.6.0")), "0.5.3", "", true),
            Some(Outcome::Offer("0.6.0".into()))
        );
        // A skipped release is offered again when asked for.
        assert_eq!(
            outcome(Ok(&tagged("v0.6.0")), "0.5.3", "0.6.0", true),
            Some(Outcome::Offer("0.6.0".into()))
        );
        assert_eq!(
            outcome(Ok(&tagged("v0.5.3")), "0.5.3", "", true),
            Some(Outcome::UpToDate)
        );
        assert_eq!(
            outcome(Ok(&tagged("v0.5.2")), "0.5.3", "", true),
            Some(Outcome::UpToDate)
        );
        assert_eq!(
            outcome(Ok(&tagged("v0.7.0-rc.1")), "0.5.3", "", true),
            Some(Outcome::Failed(UpdateError::InvalidResponse))
        );
        assert_eq!(
            outcome(Err(&UpdateError::NotFound), "0.5.3", "", true),
            Some(Outcome::Failed(UpdateError::NotFound))
        );
    }

    #[test]
    fn reads_the_api_answer() {
        let ok = br#"{"tag_name":"v0.6.0","draft":false,"prerelease":false,"name":"v0.6.0"}"#;
        assert_eq!(release_tag(ok), Some("v0.6.0".into()));
        assert_eq!(
            release_tag(br#"{"tag_name":"v0.6.0"}"#),
            Some("v0.6.0".into())
        );
        assert_eq!(
            release_tag(br#"{"tag_name":"v0.6.0","prerelease":true}"#),
            None
        );
        assert_eq!(release_tag(br#"{"tag_name":"v0.6.0","draft":true}"#), None);
        // Rate limit / error answers.
        assert_eq!(
            release_tag(br#"{"message":"API rate limit exceeded"}"#),
            None
        );
        assert_eq!(release_tag(b"<html>"), None);
        assert_eq!(release_tag(b""), None);
    }

    #[test]
    fn classifies_http_and_transport_failures() {
        let (body, status) = curl_response(b"{\"tag_name\":\"v1.0.6\"}\n200").unwrap();
        assert_eq!(body, "{\"tag_name\":\"v1.0.6\"}");
        assert_eq!(status, 200);
        assert_eq!(curl_response(b"not a response"), None);
        assert_eq!(http_failure(404, String::new()), UpdateError::NotFound);
        assert_eq!(http_failure(403, String::new()), UpdateError::RateLimited);
        assert_eq!(http_failure(429, String::new()), UpdateError::RateLimited);
        assert_eq!(
            http_failure(500, "GitHub HTTP 500".into()),
            UpdateError::RequestFailed("GitHub HTTP 500".into())
        );
    }

    #[test]
    fn urls_from_homepage() {
        let home = "https://github.com/example/project";
        assert_eq!(
            api_url(home).as_deref(),
            Some("https://api.github.com/repos/example/project/releases/latest")
        );
        assert_eq!(releases_page(home), format!("{home}/releases/latest"));
        assert_eq!(api_url("https://example.org/x"), None);
    }

    #[test]
    fn reads_the_packages_of_a_release() {
        let json =
            br#"{"tag_name":"v0.12.0","assets":[{"name":"a.msi","size":1},{"name":"b.zip"}]}"#;
        assert_eq!(
            release_info(json),
            Some(Latest {
                tag: "v0.12.0".into(),
                assets: vec!["a.msi".into(), "b.zip".into()]
            })
        );
    }

    #[test]
    fn picks_the_matching_package() {
        let v = "0.12.0";
        let assets: Vec<String> = [
            "rcon-codmw-v0.12.0-windows-x64.msi",
            "rcon-codmw-v0.12.0-windows-arm64.msi",
            "rcon-codmw-v0.12.0-windows-x64-setup.exe",
            "rcon-codmw-v0.12.0-windows-x86-portable.zip",
            "rcon-codmw-v0.12.0-macos-universal.dmg",
            "rcon-codmw-v0.12.0-linux-aarch64.flatpak",
            "rcon-codmw-v0.12.0-linux-x86_64.tar.gz",
            "rcon-codmw-headless-v0.12.0-linux-x86_64.tar.gz",
            "rcon-codmw-v0.12.0-freebsd-x86_64.tar.gz",
            "rcon-codmw-headless_0.12.0-1_amd64.deb",
            "rcon-codmw_0.12.0-1_amd64.deb",
            "rcon-codmw-headless-0.12.0-1.riscv64.rpm",
            "rcon-codmw-0.12.0-1.riscv64.rpm",
            "rcon-codmw-v0.12.0-windows-x64.msi.sha256",
        ]
        .map(String::from)
        .to_vec();
        let pick = |p, os, arch| asset_for(p, v, os, arch, &assets);
        use Package::*;
        assert_eq!(
            pick(Msi, "windows", "x86_64").as_deref(),
            Some("rcon-codmw-v0.12.0-windows-x64.msi")
        );
        assert_eq!(
            pick(Msi, "windows", "aarch64").as_deref(),
            Some("rcon-codmw-v0.12.0-windows-arm64.msi")
        );
        assert_eq!(pick(Msi, "windows", "x86"), None);
        assert_eq!(
            pick(Exe, "windows", "x86_64").as_deref(),
            Some("rcon-codmw-v0.12.0-windows-x64-setup.exe")
        );
        assert_eq!(
            pick(PortableZip, "windows", "x86").as_deref(),
            Some("rcon-codmw-v0.12.0-windows-x86-portable.zip")
        );
        assert_eq!(
            pick(Dmg, "macos", "aarch64").as_deref(),
            Some("rcon-codmw-v0.12.0-macos-universal.dmg")
        );
        assert_eq!(
            pick(Flatpak, "linux", "aarch64").as_deref(),
            Some("rcon-codmw-v0.12.0-linux-aarch64.flatpak")
        );
        assert_eq!(
            pick(TarGz, "linux", "x86_64").as_deref(),
            Some("rcon-codmw-v0.12.0-linux-x86_64.tar.gz")
        );
        assert_eq!(
            pick(TarGz, "freebsd", "x86_64").as_deref(),
            Some("rcon-codmw-v0.12.0-freebsd-x86_64.tar.gz")
        );
        assert_eq!(
            pick(Deb, "linux", "x86_64").as_deref(),
            Some("rcon-codmw_0.12.0-1_amd64.deb")
        );
        assert_eq!(
            pick(Rpm, "linux", "riscv64").as_deref(),
            Some("rcon-codmw-0.12.0-1.riscv64.rpm")
        );
        assert_eq!(pick(Rpm, "linux", "x86_64"), None);
        // An older version's package is never taken.
        assert_eq!(asset_for(Msi, "0.13.0", "windows", "x86_64", &assets), None);
        // Names that could leave the download folder are refused.
        let bad = vec!["rcon-codmw_0.12.0-/../x_amd64.deb".to_string()];
        assert_eq!(asset_for(Deb, v, "linux", "x86_64", &bad), None);
    }

    #[test]
    fn reads_checksum_files() {
        let h = "a".repeat(64);
        assert_eq!(
            parse_checksum(&format!("{h}  x.msi\n"), "x.msi"),
            Some(h.clone())
        );
        assert_eq!(
            parse_checksum(&format!("{} *x.msi", h.to_uppercase()), "x.msi"),
            Some(h.clone())
        );
        assert_eq!(parse_checksum(&h, "x.msi"), Some(h.clone()));
        assert_eq!(parse_checksum(&format!("{h}  other.msi"), "x.msi"), None);
        assert_eq!(parse_checksum("abc  x.msi", "x.msi"), None);
        assert_eq!(parse_checksum("", "x.msi"), None);
    }

    #[test]
    fn hashes_files() {
        let path = std::env::temp_dir().join(format!("rcon-codmw-sha-{}", std::process::id()));
        std::fs::write(&path, b"abc").unwrap();
        assert_eq!(
            sha256_file(&path).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        std::fs::remove_file(path).unwrap();
        let hash = |data: &[u8]| {
            let mut sha = Sha256::new();
            // In uneven pieces, to cross block borders inside one update.
            for piece in data.chunks(37) {
                sha.update(piece);
            }
            sha.finish()
        };
        assert_eq!(
            hash(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hash(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert_eq!(
            hash(&vec![b'a'; 1_000_000]),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn reads_the_install_folder_of_the_msi() {
        let out = "\r\nHKEY_LOCAL_MACHINE\\Software\\RCON CoDMW\r\n    InstallDir    REG_SZ    C:\\Program Files\\RCON CoDMW\\\r\n\r\n";
        let dir = reg_value(out).unwrap();
        assert!(same_dir(dir, r"c:\program files\RCON CoDMW"));
        assert!(!same_dir(dir, r"C:\Tools\RCON CoDMW"));
        assert_eq!(reg_value("ERROR: not found"), None);
    }

    /// `cargo test -- --ignored`: the latest real release has a package for every kind and
    /// a download passes its SHA-256 check.
    #[test]
    #[ignore = "network: downloads from GitHub"]
    fn downloads_and_checks_the_latest_release() {
        let home = "https://github.com/K-Faktor/RCON-CoDMW";
        let latest = latest_release(home).unwrap();
        let (a, b, c) = parse_version(&latest.tag).unwrap();
        let v = format!("{a}.{b}.{c}");
        use Package::*;
        for (p, os, arch) in [
            (Msi, "windows", "x86_64"),
            (Msi, "windows", "x86"),
            (Msi, "windows", "aarch64"),
            (PortableZip, "windows", "x86_64"),
            (Dmg, "macos", "aarch64"),
            (Flatpak, "linux", "x86_64"),
            (Deb, "linux", "x86_64"),
            (Deb, "linux", "riscv64"),
            (Rpm, "linux", "aarch64"),
            (TarGz, "linux", "x86_64"),
            (TarGz, "freebsd", "x86_64"),
        ] {
            let name = asset_for(p, &v, os, arch, &latest.assets);
            println!("{p:?} {os} {arch}: {name:?}");
            assert!(name.is_some(), "{p:?} {os} {arch}");
        }
        let dir = std::env::temp_dir().join(format!("rcon-codmw-dl-{}", std::process::id()));
        let name = asset_for(TarGz, &v, "linux", "x86_64", &latest.assets).unwrap();
        let file = download(home, &latest.tag, &name, &dir).unwrap();
        assert_eq!(file, dir.join(&name));
        assert!(!dir.join(format!("{name}.part")).exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
