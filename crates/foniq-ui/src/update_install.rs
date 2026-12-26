//! Installing a newer release in place of the running one, on the user's
//! request: the package that matches how FONIQ was installed is downloaded,
//! checked against the release's SHA-256 sums (which carry the release key's
//! Ed25519 signature), and put where the running
//! files are. As in suhina, a running program's files are never written
//! over: on Windows they are renamed to `.old` first and deleted at the next
//! start; elsewhere a new file is moved over the old one, which the running
//! program keeps open until it quits.
//!
//! Nothing here runs unasked: the update notice's Install button starts it,
//! and FONIQ restarts only when told to.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// The release that the notice offers, with its files.
const RELEASES_API_URL: &str = "https://api.github.com/repos/ant25fr/Foniq/releases/latest";
/// The release file that lists every package's SHA-256 sum.
pub const SUMS_ASSET: &str = "SHA256SUMS.txt";
const USER_AGENT: &str = concat!("foniq/", env!("CARGO_PKG_VERSION"));
/// Packages are tens of megabytes; a slow line still gets there.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(600);
/// The detached Ed25519 signature of [`SUMS_ASSET`], 64 raw bytes.
pub const SIGNATURE_ASSET: &str = "SHA256SUMS.txt.sig";
/// The public key that signs the sums of a release, made by
/// `scripts/make_signing_key.sh`; its private half lives only in the
/// `FONIQ_SIGNING_KEY` secret of the release workflow. A sum that this key
/// did not sign is not trusted, so a package is no longer believed just
/// because GitHub served it with a sum beside it.
const SIGNING_KEY: [u8; 32] = [
    0x03, 0xef, 0xdb, 0x9a, 0x9f, 0x3b, 0xe7, 0x1b, 0x60, 0x86, 0x0d, 0xcf, 0x70, 0x18, 0x78, 0x4e,
    0xa8, 0x0b, 0x1b, 0xa5, 0x3f, 0x3f, 0xa7, 0xda, 0xea, 0xb1, 0x0b, 0x2c, 0x5f, 0xd2, 0xdb, 0x59,
];
/// The last release published without a signature; every later one has it,
/// so a later release without it is not installed.
const LAST_UNSIGNED: (u32, u32, u32) = (1, 1, 1);
/// The last release published without [`SUMS_ASSET`]; every later one has
/// it, so a later release without it is not installed.
const LAST_WITHOUT_SUMS: (u32, u32, u32) = (1, 0, 0);
/// What a file renamed out of the way is called until the next start.
const OLD_SUFFIX: &str = "old";

/// How this copy of FONIQ was installed, which decides the package to fetch
/// and how it goes in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallKind {
    /// Windows, with the installer's uninstaller beside it.
    WindowsInstaller,
    /// Windows, unpacked from the portable zip into `folder`.
    WindowsPortable { folder: PathBuf },
    /// Linux, one AppImage file.
    AppImage { file: PathBuf },
    /// Linux, unpacked from the tar.gz into `folder`.
    Tarball { folder: PathBuf },
    /// macOS, the `FONIQ.app` bundle.
    MacBundle { app: PathBuf },
    /// Somewhere FONIQ cannot replace itself; the releases page then.
    Elsewhere(&'static str),
}

/// How a copy running as `exe` was installed. `appimage` is the `APPIMAGE`
/// variable an AppImage sets.
pub fn install_kind(exe: &Path, appimage: Option<PathBuf>) -> InstallKind {
    let folder = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    if cfg!(target_os = "windows") {
        if folder.join("unins000.exe").is_file() {
            InstallKind::WindowsInstaller
        } else {
            InstallKind::WindowsPortable { folder }
        }
    } else if cfg!(target_os = "macos") {
        // .../FONIQ.app/Contents/MacOS/foniq
        let app = folder
            .parent()
            .and_then(Path::parent)
            .filter(|app| app.extension().is_some_and(|extension| extension == "app"));
        match app {
            Some(app) => InstallKind::MacBundle {
                app: app.to_path_buf(),
            },
            None => InstallKind::Elsewhere("FONIQ runs outside its .app bundle"),
        }
    } else if let Some(file) = appimage {
        InstallKind::AppImage { file }
    } else if folder.starts_with("/usr") {
        InstallKind::Elsewhere("FONIQ was installed by the package manager: update it there")
    } else {
        InstallKind::Tarball { folder }
    }
}

/// The platform's part of a package's name, as the release workflow names
/// them.
fn platform_label() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows-x86_64"
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            "macos-arm64"
        } else {
            "macos-x86_64"
        }
    } else {
        "linux-x86_64"
    }
}

/// The package of release `tag` this kind of install takes.
pub fn package_name(kind: &InstallKind, tag: &str) -> Option<String> {
    let base = format!("foniq-{tag}-{}", platform_label());
    Some(match kind {
        InstallKind::WindowsInstaller => format!("{base}-setup.exe"),
        InstallKind::WindowsPortable { .. } => format!("{base}.zip"),
        InstallKind::AppImage { .. } => format!("{base}.AppImage"),
        InstallKind::Tarball { .. } => format!("{base}.tar.gz"),
        InstallKind::MacBundle { .. } => format!("{base}.dmg"),
        InstallKind::Elsewhere(_) => return None,
    })
}

/// The sum `sums` (as `sha256sum` writes them) gives for `name`.
pub fn sum_for<'a>(sums: &'a str, name: &str) -> Option<&'a str> {
    sums.lines().find_map(|line| {
        let (sum, file) = line.split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name).then_some(sum.trim())
    })
}

/// Whether release `tag` (`v1.2.0`) must come with its sums: every release
/// after [`LAST_WITHOUT_SUMS`], and one whose number cannot be read.
pub fn sums_required(tag: &str) -> bool {
    let mut parts = tag
        .trim_start_matches(['v', 'V'])
        .split(['.', '-', '+'])
        .map(|part| part.parse::<u32>().ok());
    match (parts.next(), parts.next(), parts.next()) {
        (Some(Some(major)), Some(Some(minor)), Some(Some(patch))) => {
            (major, minor, patch) > LAST_WITHOUT_SUMS
        }
        _ => true,
    }
}

/// Whether release `tag` must come with a signature: every release after
/// [`LAST_UNSIGNED`], and one whose number cannot be read.
pub fn signature_required(tag: &str) -> bool {
    let mut parts = tag
        .trim_start_matches(['v', 'V'])
        .split(['.', '-', '+'])
        .map(|part| part.parse::<u32>().ok());
    match (parts.next(), parts.next(), parts.next()) {
        (Some(Some(major)), Some(Some(minor)), Some(Some(patch))) => {
            (major, minor, patch) > LAST_UNSIGNED
        }
        _ => true,
    }
}

/// Whether `signature` is `key`'s Ed25519 signature of `message`.
pub fn signature_holds(key: &[u8; 32], message: &[u8], signature: &[u8]) -> bool {
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key)
        .verify(message, signature)
        .is_ok()
}

/// Checks the sums file against the release key.
pub fn check_sums_signature(sums: &[u8], signature: &[u8]) -> Result<(), String> {
    if signature_holds(&SIGNING_KEY, sums, signature) {
        Ok(())
    } else {
        Err(format!(
            "{SUMS_ASSET} is not signed by FONIQ's release key: the update is not installed"
        ))
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// What an install left to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Installed {
    /// The new files are in place: start `exe` and quit.
    Restart { exe: PathBuf, version: String },
    /// The installer runs: FONIQ quits so that it can replace the files.
    QuitForInstaller { version: String },
}

#[derive(serde::Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(serde::Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

async fn get(client: &reqwest::Client, url: &str) -> Result<reqwest::Response, String> {
    let response = client
        .get(url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .send()
        .await
        .map_err(|error| format!("could not reach GitHub ({error})"))?;
    if response.status().is_success() {
        Ok(response)
    } else {
        Err(format!("GitHub answered {}", response.status()))
    }
}

/// Fetches the newest release's package for this install, checks it, and
/// puts it in place.
pub async fn download_and_install() -> Result<Installed, String> {
    foniq_core::offline::ensure_online("update download")?;
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let kind = install_kind(&exe, std::env::var_os("APPIMAGE").map(PathBuf::from));
    if let InstallKind::Elsewhere(reason) = kind {
        return Err(reason.into());
    }
    let client = reqwest::Client::builder()
        .timeout(DOWNLOAD_TIMEOUT)
        .build()
        .map_err(|error| error.to_string())?;
    let release: Release = get(&client, RELEASES_API_URL)
        .await?
        .json()
        .await
        .map_err(|error| format!("the release could not be read ({error})"))?;
    // The release offered may have been withdrawn since: never go back.
    let current = crate::update_check::current_version();
    if crate::update_check::newer_release(&release.tag_name, current).is_none() {
        return Err(format!("there is no release newer than {current}"));
    }
    let name = package_name(&kind, &release.tag_name).ok_or("no package for this install")?;
    let url = |wanted: &str| {
        release
            .assets
            .iter()
            .find(|asset| asset.name == wanted)
            .map(|asset| asset.browser_download_url.clone())
    };
    let package_url = url(&name).ok_or_else(|| format!("the release has no {name}"))?;
    let package = get(&client, &package_url)
        .await?
        .bytes()
        .await
        .map_err(|error| format!("the download broke off ({error})"))?;
    // Only a release older than the sums is taken as GitHub served it.
    let sums_url = url(SUMS_ASSET);
    if sums_url.is_none() && sums_required(&release.tag_name) {
        return Err(format!(
            "the release has no {SUMS_ASSET}: its package cannot be checked"
        ));
    }
    if let Some(sums_url) = sums_url {
        let sums_bytes = get(&client, &sums_url)
            .await?
            .bytes()
            .await
            .map_err(|error| error.to_string())?;
        // A signature that is there must hold, whatever the release; one
        // that is missing is fatal from the first signed release on.
        match url(SIGNATURE_ASSET) {
            Some(signature_url) => {
                let signature = get(&client, &signature_url)
                    .await?
                    .bytes()
                    .await
                    .map_err(|error| error.to_string())?;
                check_sums_signature(&sums_bytes, &signature)?;
            }
            None if signature_required(&release.tag_name) => {
                return Err(format!(
                    "the release has no {SIGNATURE_ASSET}: its package cannot be trusted"
                ));
            }
            None => {}
        }
        let sums = String::from_utf8(sums_bytes.to_vec())
            .map_err(|_| format!("{SUMS_ASSET} is not text"))?;
        let expected = sum_for(&sums, &name).ok_or_else(|| format!("no sum for {name}"))?;
        if !expected.eq_ignore_ascii_case(&sha256_hex(&package)) {
            return Err(format!("{name} is damaged: its sum does not match"));
        }
    }
    let version = release.tag_name.trim_start_matches('v').to_string();
    let package = package.to_vec();
    tokio::task::spawn_blocking(move || install(&kind, &exe, &name, &package, version))
        .await
        .map_err(|error| error.to_string())?
}

/// Puts `package` (named `name`) in place for `kind`, `exe` being the
/// running program.
pub fn install(
    kind: &InstallKind,
    exe: &Path,
    name: &str,
    package: &[u8],
    version: String,
) -> Result<Installed, String> {
    let text = |error: std::io::Error| error.to_string();
    match kind {
        InstallKind::WindowsInstaller => {
            let installer = std::env::temp_dir().join(name);
            std::fs::write(&installer, package).map_err(text)?;
            // Inno Setup closes what runs from the folder and installs.
            std::process::Command::new(&installer)
                .args(["/SILENT", "/CLOSEAPPLICATIONS", "/RESTARTAPPLICATIONS"])
                .spawn()
                .map_err(text)?;
            Ok(Installed::QuitForInstaller { version })
        }
        InstallKind::WindowsPortable { folder } => {
            in_staging(folder, |staging| {
                unzip(package, staging)?;
                replace_from(&package_root(staging)?, folder)
            })?;
            Ok(Installed::Restart {
                exe: exe.to_path_buf(),
                version,
            })
        }
        InstallKind::AppImage { file } => {
            let new = file.with_extension("new");
            let placed = std::fs::write(&new, package)
                .map_err(text)
                .and_then(|()| set_executable(&new))
                .and_then(|()| std::fs::rename(&new, file).map_err(text));
            if placed.is_err() {
                let _ = std::fs::remove_file(&new);
            }
            placed?;
            Ok(Installed::Restart {
                exe: file.clone(),
                version,
            })
        }
        InstallKind::Tarball { folder } => {
            in_staging(folder, |staging| {
                let archive = staging.join(name);
                std::fs::write(&archive, package).map_err(text)?;
                run(
                    "tar",
                    &[
                        "-xzf",
                        &archive.to_string_lossy(),
                        "-C",
                        &staging.to_string_lossy(),
                    ],
                )?;
                std::fs::remove_file(&archive).map_err(text)?;
                replace_from(&package_root(staging)?, folder)
            })?;
            Ok(Installed::Restart {
                exe: exe.to_path_buf(),
                version,
            })
        }
        InstallKind::MacBundle { app } => {
            let beside = app.parent().ok_or("the bundle has no folder")?;
            in_staging(beside, |staging| {
                let image = staging.join(name);
                std::fs::write(&image, package).map_err(text)?;
                let mount = staging.join("mount");
                run(
                    "hdiutil",
                    &[
                        "attach",
                        "-nobrowse",
                        "-readonly",
                        "-mountpoint",
                        &mount.to_string_lossy(),
                        &image.to_string_lossy(),
                    ],
                )?;
                let new_app = staging.join("FONIQ.app");
                let copied = run(
                    "ditto",
                    &[
                        &mount.join("FONIQ.app").to_string_lossy(),
                        &new_app.to_string_lossy(),
                    ],
                );
                let _ = run("hdiutil", &["detach", &mount.to_string_lossy()]);
                copied?;
                let old = app.with_extension(format!("app.{OLD_SUFFIX}"));
                let _ = std::fs::remove_dir_all(&old);
                std::fs::rename(app, &old).map_err(text)?;
                if let Err(error) = std::fs::rename(&new_app, app) {
                    // Put the running one back rather than leave none.
                    let _ = std::fs::rename(&old, app);
                    return Err(error.to_string());
                }
                Ok(())
            })?;
            Ok(Installed::Restart {
                exe: app.join("Contents").join("MacOS").join("foniq"),
                version,
            })
        }
        InstallKind::Elsewhere(reason) => Err((*reason).into()),
    }
}

/// Runs `work` in an unpacking folder beside `folder`, removed afterwards
/// whether it worked or not.
fn in_staging(folder: &Path, work: impl FnOnce(&Path) -> Result<(), String>) -> Result<(), String> {
    let staging = fresh_staging(folder)?;
    let done = work(&staging);
    let _ = std::fs::remove_dir_all(&staging);
    done
}

/// An empty folder for unpacking beside `folder`, on the same disk so that
/// files move in by renaming.
fn fresh_staging(folder: &Path) -> Result<PathBuf, String> {
    let staging = folder.join(".foniq-update");
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|error| error.to_string())?;
    Ok(staging)
}

/// The package's one top folder, where its files are.
fn package_root(staging: &Path) -> Result<PathBuf, String> {
    let mut folders = std::fs::read_dir(staging)
        .map_err(|error| error.to_string())?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir());
    let root = folders.next().ok_or("the package is empty")?;
    Ok(root)
}

fn unzip(package: &[u8], into: &Path) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(package))
        .map_err(|error| format!("not a zip ({error})"))?;
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).map_err(|error| error.to_string())?;
        // A name that would leave the folder is refused.
        let Some(relative) = file.enclosed_name() else {
            return Err("the package names a file outside itself".into());
        };
        let path = into.join(relative);
        if file.is_dir() {
            std::fs::create_dir_all(&path).map_err(|error| error.to_string())?;
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let mut out = std::fs::File::create(&path).map_err(|error| error.to_string())?;
        std::io::copy(&mut file, &mut out).map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Moves every file of `new` into `folder`, the files it replaces renamed
/// to `.old` first; if a move fails, the files moved so far are put back.
pub fn replace_from(new: &Path, folder: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    collect_files(new, new, &mut files);
    let mut done: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    for relative in files {
        let target = folder.join(&relative);
        let result = (|| -> std::io::Result<Option<PathBuf>> {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let old = target.is_file().then(|| old_name(&target));
            if let Some(old) = &old {
                let _ = std::fs::remove_file(old);
                std::fs::rename(&target, old)?;
            }
            std::fs::rename(new.join(&relative), &target)?;
            Ok(old)
        })();
        match result {
            Ok(old) => done.push((target, old)),
            Err(error) => {
                for (target, old) in done.into_iter().rev() {
                    let _ = std::fs::remove_file(&target);
                    if let Some(old) = old {
                        let _ = std::fs::rename(old, &target);
                    }
                }
                return Err(format!("could not replace {}: {error}", relative.display()));
            }
        }
    }
    Ok(())
}

fn old_name(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{OLD_SUFFIX}"));
    path.with_file_name(name)
}

fn collect_files(root: &Path, folder: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files(root, &path, out);
        } else if let Ok(relative) = path.strip_prefix(root) {
            out.push(relative.to_path_buf());
        }
    }
}

/// Whether `name` is a program or library of FONIQ's packages. The folder
/// may also hold the user's files, whose `.old` copies are theirs.
fn is_program_file(name: &str) -> bool {
    let stem = name.strip_suffix(".exe").unwrap_or(name);
    matches!(
        stem,
        "foniq" | "foniq-plugin-scan" | "foniq-plugin-bridge" | "foniq-stem-worker"
    ) || name.contains("onnxruntime")
}

/// Deletes what the last update renamed out of the way, once nothing runs
/// from it.
pub fn remove_leftovers(exe: &Path) {
    let Some(folder) = exe.parent() else {
        return;
    };
    let suffix = format!(".{OLD_SUFFIX}");
    let mut stack = vec![folder.to_path_buf()];
    while let Some(folder) = stack.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() && name != ".foniq-update" {
                // A whole folder of samples is not walked for nothing.
                if stack.len() < 64 {
                    stack.push(path);
                }
            } else if let Some(kept) = name.strip_suffix(&suffix) {
                // Only what an update put aside: the file it replaced is
                // there under its own name.
                if is_program_file(kept) && folder.join(kept).is_file() {
                    let _ = std::fs::remove_file(&path);
                }
            }
        }
    }
    if let InstallKind::MacBundle { app } = install_kind(exe, None) {
        let _ = std::fs::remove_dir_all(app.with_extension(format!("app.{OLD_SUFFIX}")));
    }
}

#[cfg(unix)]
fn set_executable(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .map_err(|error| error.to_string())
}

#[cfg(not(unix))]
fn set_executable(_: &Path) -> Result<(), String> {
    Ok(())
}

fn run(program: &str, args: &[&str]) -> Result<(), String> {
    let status = std::process::Command::new(program)
        .args(args)
        .status()
        .map_err(|error| format!("{program} could not start ({error})"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} failed ({status})"))
    }
}

/// Starts `exe` as a new FONIQ.
pub fn restart(exe: &Path) -> Result<(), String> {
    std::process::Command::new(exe)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_install_takes_its_own_package() {
        let tag = "v1.2.0";
        let label = platform_label();
        let folder = PathBuf::from("somewhere");
        assert_eq!(
            package_name(
                &InstallKind::WindowsPortable {
                    folder: folder.clone()
                },
                tag
            ),
            Some(format!("foniq-v1.2.0-{label}.zip"))
        );
        assert_eq!(
            package_name(&InstallKind::WindowsInstaller, tag),
            Some(format!("foniq-v1.2.0-{label}-setup.exe"))
        );
        assert_eq!(
            package_name(&InstallKind::Tarball { folder }, tag),
            Some(format!("foniq-v1.2.0-{label}.tar.gz"))
        );
        assert_eq!(package_name(&InstallKind::Elsewhere("x"), tag), None);
    }

    #[test]
    fn a_sum_is_read_from_a_sums_file_and_checked() {
        let sums =
            "abc123  foniq-v1.2.0-linux-x86_64.tar.gz\nDEF456 *foniq-v1.2.0-windows-x86_64.zip\n";
        assert_eq!(
            sum_for(sums, "foniq-v1.2.0-windows-x86_64.zip"),
            Some("DEF456")
        );
        assert_eq!(sum_for(sums, "foniq-v1.2.0-macos-arm64.dmg"), None);
        // Releases after 1.0.0 all publish their sums.
        assert!(!sums_required("v1.0.0"));
        assert!(!sums_required("v0.9.3"));
        assert!(sums_required("v1.0.1"));
        assert!(sums_required("v1.1.0-beta"));
        assert!(sums_required("nightly"));
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    /// The sums file `"test\n"` signed by `openssl pkeyutl -sign -rawin`, as
    /// the release workflow signs, with a throwaway key made for this test:
    /// what openssl makes is what the app accepts. The release key itself is
    /// checked against the secret by the workflow.
    const TEST_KEY: &str = "88e9d6386b1dce5bbe25d2ca66619f5d8379328233c67d7b8908689ff87e3130";
    const TEST_SIGNATURE: &str = "d454f5a793b5ee482553302b61bd1eab237ec7cea87fac525c40ecb4265e17431a8ebf75640daf19f9bea4c7ed7482a34d1b2870daabd55dfd8c235e5aeccd02";

    fn unhex(text: &str) -> Vec<u8> {
        (0..text.len() / 2)
            .map(|at| u8::from_str_radix(&text[at * 2..at * 2 + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn a_signature_openssl_made_holds_for_that_file_and_key_alone() {
        let signature = unhex(TEST_SIGNATURE);
        let mut key = [0u8; 32];
        key.copy_from_slice(&unhex(TEST_KEY));
        let holds = |sums: &[u8], signature: &[u8]| signature_holds(&key, sums, signature);
        assert!(holds(b"test\n", &signature));
        // Another file, a flipped bit, a short or empty signature: refused.
        assert!(!holds(b"test", &signature));
        assert!(!holds(b"", &signature));
        let mut flipped = signature.clone();
        flipped[10] ^= 1;
        assert!(!holds(b"test\n", &flipped));
        assert!(!holds(b"test\n", &signature[..63]));
        assert!(!holds(b"test\n", &[]));
        // The app's own check is against the release key, not this one.
        assert!(check_sums_signature(b"test\n", &signature).is_err());
    }

    #[test]
    fn a_signature_by_another_key_does_not_hold() {
        use ring::signature::{Ed25519KeyPair, KeyPair};
        let rng = ring::rand::SystemRandom::new();
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
        let other = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();
        let signature = other.sign(b"sums");
        let mut key = [0u8; 32];
        key.copy_from_slice(other.public_key().as_ref());
        // Its own key accepts it; the release key does not.
        assert!(signature_holds(&key, b"sums", signature.as_ref()));
        assert!(!signature_holds(&SIGNING_KEY, b"sums", signature.as_ref()));
    }

    #[test]
    fn releases_after_the_signed_ones_begin_must_be_signed() {
        assert!(!signature_required("v1.1.1"));
        assert!(!signature_required("v1.0.0"));
        assert!(signature_required("v1.1.2"));
        assert!(signature_required("v1.2.0"));
        assert!(signature_required("v2.0.0-beta"));
        assert!(signature_required("nightly"));
    }

    #[test]
    fn a_portable_install_takes_the_new_files_and_keeps_the_old_until_restart() {
        let folder = tempfile::tempdir().unwrap();
        let install_folder = folder.path().join("FONIQ");
        std::fs::create_dir_all(&install_folder).unwrap();
        std::fs::write(install_folder.join("foniq.exe"), b"old").unwrap();
        std::fs::write(install_folder.join("my-project.foniq"), b"mine").unwrap();
        // A package as the release packs it: one folder holding the files.
        let mut zip_bytes = Vec::new();
        {
            let mut writer = zip::ZipWriter::new(std::io::Cursor::new(&mut zip_bytes));
            let options = zip::write::SimpleFileOptions::default();
            writer
                .start_file("foniq-v9.0.0-windows-x86_64/foniq.exe", options)
                .unwrap();
            std::io::Write::write_all(&mut writer, b"new").unwrap();
            writer
                .start_file("foniq-v9.0.0-windows-x86_64/README.md", options)
                .unwrap();
            std::io::Write::write_all(&mut writer, b"readme").unwrap();
            writer.finish().unwrap();
        }
        let kind = InstallKind::WindowsPortable {
            folder: install_folder.clone(),
        };
        let exe = install_folder.join("foniq.exe");

        let installed = install(&kind, &exe, "foniq.zip", &zip_bytes, "9.0.0".into()).unwrap();

        assert_eq!(
            installed,
            Installed::Restart {
                exe: exe.clone(),
                version: "9.0.0".into()
            }
        );
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
        assert_eq!(
            std::fs::read(install_folder.join("foniq.exe.old")).unwrap(),
            b"old"
        );
        assert_eq!(
            std::fs::read(install_folder.join("my-project.foniq")).unwrap(),
            b"mine"
        );
        assert!(!install_folder.join(".foniq-update").exists());

        remove_leftovers(&exe);
        assert!(!install_folder.join("foniq.exe.old").exists());
        assert!(exe.is_file());
    }

    #[test]
    fn a_package_naming_a_file_outside_itself_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let mut zip_bytes = Vec::new();
        {
            let mut writer = zip::ZipWriter::new(std::io::Cursor::new(&mut zip_bytes));
            writer
                .start_file("../escape.txt", zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.finish().unwrap();
        }
        assert!(unzip(&zip_bytes, folder.path()).is_err());
        assert!(!folder.path().parent().unwrap().join("escape.txt").exists());
    }

    #[test]
    fn a_users_own_old_copies_survive_the_cleanup() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["foniq", "foniq.old", "notes.txt", "notes.txt.old"] {
            std::fs::write(folder.path().join(name), name).unwrap();
        }
        remove_leftovers(&folder.path().join("foniq"));
        assert!(!folder.path().join("foniq.old").exists());
        assert!(folder.path().join("notes.txt.old").is_file());
    }
}
