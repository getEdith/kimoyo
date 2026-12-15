mod download;
mod method;

use std::fs;
use std::io::{self, Read as _, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, anyhow, bail, ensure};
use clap::{Arg, ArgAction, ArgMatches};
use data_encoding::HEXLOWER;
use nodejs_semver::Version;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use download::Downloader;
use method::{Host, Method};

const REPO: &str = "getEdith/kimoyo";
const LATEST_URL: &str = "https://registry.npmjs.org/kimoyo/latest";
const METADATA_LIMIT: u64 = 1024 * 1024;
const CHECKSUM_LIMIT: u64 = 64 * 1024;
const BINARY_LIMIT: u64 = 128 * 1024 * 1024;

pub fn command() -> clap::Command {
    clap::Command::new("update")
        .about("Update kimoyo to the latest release, the same way it was installed")
        .arg(
            Arg::new("check")
                .long("check")
                .action(ArgAction::SetTrue)
                .help("Only report whether a newer release exists"),
        )
}

const MANAGED_MARKER: &str = "kimoyo.managed";

fn managed_by(executable: &std::path::Path) -> Option<String> {
    let marker = executable.with_file_name(MANAGED_MARKER);
    let text = std::fs::read_to_string(marker).ok()?;
    let name = text.trim();
    Some(if name.is_empty() {
        "another app".to_owned()
    } else {
        name.chars().take(80).collect()
    })
}

pub fn run(matches: &ArgMatches, json: bool) -> Result<()> {
    let executable = std::env::current_exe()
        .context("failed to locate the running kimoyo executable")?
        .canonicalize()
        .context("failed to resolve the running kimoyo executable")?;
    if let Some(manager) = managed_by(&executable) {
        return Err(crate::spec::invalid(format!(
            "this copy of kimoyo is managed by {manager}, which keeps it up to date"
        )));
    }
    let method = method::detect(&executable, &Host::probe(&executable));
    let current = parse_version(env!("CARGO_PKG_VERSION"))?;
    let downloader = Downloader::detect();
    let release = latest_release(downloader)?;
    let mut report = Report {
        status: Status::UpToDate,
        current: current.to_string(),
        latest: release.version.to_string(),
        method: &method,
        path: &executable,
        servers: Vec::new(),
    };
    if release.version <= current {
        report.servers = refresh_servers(&executable, &current);
        return report.emit(json);
    }
    report.status = Status::Available;
    if matches.get_flag("check") {
        return report.emit(json);
    }
    match &method {
        Method::Runner(_) => report.emit(json),
        Method::Project(root) => Err(anyhow!(
            "kimoyo is a dependency of the project in {}; update it there, for example with `npm install kimoyo@latest`",
            root.display()
        )),
        Method::Standalone => {
            install_release(downloader, &executable, &release)?;
            report.status = Status::Updated;
            report.servers = refresh_servers(&executable, &release.version);
            report.emit(json)
        }
        printed if printed.manual().is_some() => {
            report.emit(json)?;
            Err(anyhow!(
                "{} owns this copy of kimoyo, so `kimoyo update` leaves it alone; run the command above",
                printed.label()
            ))
        }
        managed => {
            let argv = managed
                .upgrade()
                .context("no upgrade command for this installation")?;
            if !json {
                note(&format!(
                    "Updating kimoyo {current} to {} with `{}`",
                    release.version,
                    argv.join(" ")
                ));
            }
            run_manager(&argv, json)?;
            let fresh = managed.installed_executable(&executable);
            let mut newest = release.version.clone();
            if let Some(installed) = installed_version(&fresh) {
                ensure!(
                    installed > current,
                    "`{}` finished, but kimoyo is still {installed}; {} may not be published for {} yet",
                    argv.join(" "),
                    release.version,
                    managed.label()
                );
                if installed < release.version {
                    note(&format!(
                        "warning: {} installed kimoyo {installed}; {} may not be published for it yet",
                        managed.label(),
                        release.version
                    ));
                }
                report.latest = installed.to_string();
                newest = installed;
            }
            report.status = Status::Updated;
            report.servers = refresh_servers(&fresh, &newest);
            report.emit(json)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    UpToDate,
    Available,
    Updated,
}

struct Report<'a> {
    status: Status,
    current: String,
    latest: String,
    method: &'a Method,
    path: &'a Path,
    servers: Vec<Restart>,
}

struct Restart {
    port: u16,
    background: bool,
    failure: Option<String>,
}

fn refresh_servers(executable: &Path, newest: &Version) -> Vec<Restart> {
    crate::serve::sessions()
        .into_iter()
        .filter(|session| parse_version(&session.version).is_ok_and(|running| running < *newest))
        .map(|session| {
            let outcome = crate::serve::halt(session.port).and_then(|()| {
                if session.background {
                    relaunch(executable, session.port)
                } else {
                    Ok(())
                }
            });
            Restart {
                port: session.port,
                background: session.background,
                failure: outcome.err().map(|error| format!("{error:#}")),
            }
        })
        .collect()
}

fn relaunch(executable: &Path, port: u16) -> Result<()> {
    let output = Command::new(executable)
        .args([
            "serve",
            "--background",
            "--no-open",
            "--port",
            &port.to_string(),
        ])
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("failed to start {}", executable.display()))?;
    let reason = String::from_utf8_lossy(&output.stderr);
    ensure!(
        output.status.success(),
        "the updated kimoyo did not start serving again: {}",
        reason.trim()
    );
    Ok(())
}

impl Restart {
    fn data(&self) -> Value {
        json!({
            "port": self.port,
            "url": crate::serve::address(self.port),
            "background": self.background,
            "restarted": self.background && self.failure.is_none(),
            "error": self.failure,
        })
    }

    fn text(&self) -> String {
        let url = crate::serve::address(self.port);
        match (&self.failure, self.background) {
            (Some(failure), _) => format!("Could not restart Kimoyo at {url}: {failure}"),
            (None, true) => {
                format!("Restarted Kimoyo in the background at {url} on the new version")
            }
            (None, false) => format!(
                "Stopped Kimoyo at {url}, which ran the old version; start it again with `kimoyo serve`"
            ),
        }
    }
}

impl Report<'_> {
    fn emit(&self, json: bool) -> Result<()> {
        let text = if json {
            serde_json::to_string_pretty(&self.data())?
        } else {
            std::iter::once(self.text())
                .chain(self.servers.iter().map(Restart::text))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let mut stdout = io::stdout().lock();
        writeln!(stdout, "{text}").context("failed to write to standard output")
    }

    fn data(&self) -> Value {
        json!({
            "status": match self.status {
                Status::UpToDate => "up_to_date",
                Status::Available => "available",
                Status::Updated => "updated",
            },
            "current_version": self.current,
            "latest_version": self.latest,
            "method": self.method.slug(),
            "command": self.command(),
            "path": self.path.display().to_string(),
            "servers": self.servers.iter().map(Restart::data).collect::<Vec<_>>(),
        })
    }

    fn command(&self) -> Option<String> {
        match self.method {
            Method::Runner(runner) => Some(runner.latest_command().to_owned()),
            Method::Standalone => Some("kimoyo update".to_owned()),
            Method::Project(_) => None,
            managed => managed
                .manual()
                .map(str::to_owned)
                .or_else(|| managed.upgrade().map(|argv| argv.join(" "))),
        }
    }

    fn text(&self) -> String {
        match self.status {
            Status::UpToDate => format!(
                "kimoyo {} is up to date ({})",
                self.current,
                self.method.origin()
            ),
            Status::Available => match self.command() {
                Some(command) => format!(
                    "kimoyo {} is available (current {}); update with `{command}`",
                    self.latest, self.current
                ),
                None => format!(
                    "kimoyo {} is available (current {})",
                    self.latest, self.current
                ),
            },
            Status::Updated if *self.method == Method::Standalone => format!(
                "Updated kimoyo from {} to {} at {}",
                self.current,
                self.latest,
                self.path.display()
            ),
            Status::Updated => format!(
                "Updated kimoyo from {} to {} with {}",
                self.current,
                self.latest,
                self.method.label()
            ),
        }
    }
}

fn note(text: &str) {
    let mut stderr = io::stderr().lock();
    drop(writeln!(stderr, "{text}"));
}

struct Release {
    tag: String,
    version: Version,
}

fn parse_version(text: &str) -> Result<Version> {
    Version::parse(text).map_err(|error| anyhow!("`{text}` is not a version: {error}"))
}

fn latest_release(downloader: Downloader) -> Result<Release> {
    parse_release(&downloader.fetch(LATEST_URL, METADATA_LIMIT)?)
}

fn parse_release(document: &[u8]) -> Result<Release> {
    let value: Value = serde_json::from_slice(document)
        .context("the registry returned invalid release metadata")?;
    let text = value
        .get("version")
        .and_then(Value::as_str)
        .context("the registry metadata has no version")?;
    let version = parse_version(text)?;
    ensure!(
        !version.is_prerelease(),
        "the latest release `{text}` is a prerelease"
    );
    Ok(Release {
        tag: format!("v{version}"),
        version,
    })
}

fn asset_for(os: &str, arch: &str, translated: bool) -> Result<&'static str> {
    match (os, arch, translated) {
        ("linux", "x86_64", _) => Ok("kimoyo-linux-x86_64.tar.xz"),
        ("linux", "aarch64", _) => Ok("kimoyo-linux-aarch64.tar.xz"),
        ("macos", "x86_64", false) => Ok("kimoyo-macos-x86_64.tar.xz"),
        ("macos", "x86_64", true) | ("macos", "aarch64", _) => Ok("kimoyo-macos-aarch64.tar.xz"),
        ("windows", "x86_64" | "aarch64", _) => Ok("kimoyo-windows-x86_64.zip"),
        _ => bail!(
            "kimoyo has no prebuilt binary for {os} {arch}; build it with `cargo install kimoyo`"
        ),
    }
}

fn release_checksum(document: &str, asset: &str) -> Result<String> {
    let mut found = document.lines().filter_map(|line| {
        let mut fields = line.split_ascii_whitespace();
        let checksum = fields.next()?;
        let name = fields.next()?.trim_start_matches('*');
        (name == asset).then_some(checksum)
    });
    let checksum = found
        .next()
        .with_context(|| format!("the release has no checksum for {asset}"))?;
    ensure!(
        found.next().is_none(),
        "the release lists {asset} more than once"
    );
    ensure!(
        checksum.len() == 64 && checksum.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "the release checksum for {asset} is malformed"
    );
    Ok(checksum.to_ascii_lowercase())
}

fn install_release(downloader: Downloader, executable: &Path, release: &Release) -> Result<()> {
    let asset = asset_for(
        std::env::consts::OS,
        std::env::consts::ARCH,
        rosetta_translated(),
    )?;
    let base = format!(
        "https://github.com/{REPO}/releases/download/{}",
        release.tag
    );
    let sums = downloader.fetch(&format!("{base}/SHA256SUMS"), CHECKSUM_LIMIT)?;
    let expected = release_checksum(
        std::str::from_utf8(&sums).context("the release checksums are not UTF-8")?,
        asset,
    )?;
    let folder = executable
        .parent()
        .context("the kimoyo executable has no parent folder")?;
    let staged = tempfile::Builder::new()
        .prefix(".kimoyo-update-")
        .tempfile_in(folder)
        .with_context(|| {
            format!(
                "cannot write to {}; rerun with permission to change that folder",
                folder.display()
            )
        })?;
    let archive = downloader.fetch(&format!("{base}/{asset}"), BINARY_LIMIT)?;
    let actual = HEXLOWER.encode(&Sha256::digest(&archive));
    ensure!(actual == expected, "checksum mismatch for {asset}");
    let binary = unpack(asset, &archive)?;
    fs::write(staged.path(), binary).context("failed to stage the new kimoyo binary")?;
    replace(executable, staged)
}

fn unpack(asset: &str, archive: &[u8]) -> Result<Vec<u8>> {
    let mut binary = Vec::new();
    let zipped = Path::new(asset)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"));
    if zipped {
        let mut zip = zip::ZipArchive::new(io::Cursor::new(archive))
            .with_context(|| format!("{asset} is not a valid zip archive"))?;
        let entry = zip
            .by_name("kimoyo.exe")
            .with_context(|| format!("{asset} has no kimoyo.exe"))?;
        entry
            .take(BINARY_LIMIT)
            .read_to_end(&mut binary)
            .with_context(|| format!("failed to unpack {asset}"))?;
    } else {
        let xz = lzma_rust2::XzReader::new(archive, false);
        let mut tar = tar::Archive::new(xz);
        let entries = tar
            .entries()
            .with_context(|| format!("{asset} is not a valid tar.xz archive"))?;
        for entry in entries {
            let entry = entry.with_context(|| format!("failed to read {asset}"))?;
            let is_binary = entry.header().entry_type().is_file()
                && entry
                    .path()
                    .is_ok_and(|path| path.as_ref() == Path::new("kimoyo"));
            if is_binary {
                entry
                    .take(BINARY_LIMIT)
                    .read_to_end(&mut binary)
                    .with_context(|| format!("failed to unpack {asset}"))?;
                break;
            }
        }
    }
    ensure!(
        !binary.is_empty(),
        "{asset} does not contain the kimoyo binary"
    );
    Ok(binary)
}

#[cfg(unix)]
fn replace(executable: &Path, staged: tempfile::NamedTempFile) -> Result<()> {
    let permissions = fs::metadata(executable)
        .with_context(|| format!("failed to read {}", executable.display()))?
        .permissions();
    fs::set_permissions(staged.path(), permissions)
        .context("failed to make the download executable")?;
    drop(
        staged
            .persist(executable)
            .map_err(|error| error.error)
            .with_context(|| format!("failed to replace {}", executable.display()))?,
    );
    Ok(())
}

#[cfg(windows)]
fn replace(executable: &Path, staged: tempfile::NamedTempFile) -> Result<()> {
    self_replace::self_replace(staged.path())
        .with_context(|| format!("failed to replace {}", executable.display()))
}

fn run_manager(argv: &[&str], json: bool) -> Result<()> {
    let mut command = manager_command(argv);
    let shown = argv.join(" ");
    if json {
        let output = command
            .stdin(Stdio::null())
            .output()
            .with_context(|| format!("failed to start `{shown}`"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = if stderr.trim().is_empty() {
                String::from_utf8_lossy(&output.stdout).into_owned()
            } else {
                stderr.into_owned()
            };
            bail!("`{shown}` failed: {}", detail.trim());
        }
    } else {
        let status = command
            .status()
            .with_context(|| format!("failed to start `{shown}`; is {} on your PATH?", argv[0]))?;
        ensure!(status.success(), "`{shown}` failed with {status}");
    }
    Ok(())
}

fn manager_command(argv: &[&str]) -> Command {
    let mut command = if cfg!(windows) {
        let mut shell = Command::new("cmd");
        shell.arg("/C").arg(argv[0]);
        shell
    } else {
        Command::new(argv[0])
    };
    command.args(&argv[1..]);
    command
}

fn installed_version(executable: &Path) -> Option<Version> {
    let output = Command::new(executable)
        .arg("--version")
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    Version::parse(text.trim().strip_prefix("kimoyo ")?).ok()
}

#[cfg(target_os = "macos")]
fn rosetta_translated() -> bool {
    Command::new("sysctl")
        .args(["-in", "sysctl.proc_translated"])
        .output()
        .is_ok_and(|output| output.status.success() && output.stdout.trim_ascii() == b"1")
}

#[cfg(not(target_os = "macos"))]
const fn rosetta_translated() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn a_managed_copy_names_its_manager() {
        let dir = tempfile::tempdir().unwrap();
        let executable = dir.path().join("kimoyo");
        assert_eq!(managed_by(&executable), None);
        std::fs::write(dir.path().join(MANAGED_MARKER), "Edith Studio\n").unwrap();
        assert_eq!(managed_by(&executable).as_deref(), Some("Edith Studio"));
    }

    #[test]
    fn registry_versions_parse_into_stable_releases() {
        let release = parse_release(br#"{"name":"kimoyo","version":"0.3.1"}"#).unwrap();
        assert_eq!(release.tag, "v0.3.1");
        assert_eq!(release.version, parse_version("0.3.1").unwrap());
        assert!(parse_release(br#"{"name":"kimoyo"}"#).is_err());
        assert!(parse_release(br#"{"version":"0.4.0-beta.1"}"#).is_err());
        assert!(parse_release(b"not json").is_err());
        assert!(parse_version("0.10.0").unwrap() > parse_version("0.9.9").unwrap());
    }

    #[test]
    fn assets_match_the_release_names() {
        assert_eq!(
            asset_for("macos", "aarch64", false).unwrap(),
            "kimoyo-macos-aarch64.tar.xz"
        );
        assert_eq!(
            asset_for("macos", "x86_64", true).unwrap(),
            "kimoyo-macos-aarch64.tar.xz"
        );
        assert_eq!(
            asset_for("macos", "x86_64", false).unwrap(),
            "kimoyo-macos-x86_64.tar.xz"
        );
        assert_eq!(
            asset_for("linux", "aarch64", false).unwrap(),
            "kimoyo-linux-aarch64.tar.xz"
        );
        assert_eq!(
            asset_for("windows", "x86_64", false).unwrap(),
            "kimoyo-windows-x86_64.zip"
        );
        assert!(asset_for("freebsd", "x86_64", false).is_err());
    }

    fn tar_xz(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut builder = tar::Builder::new(Vec::new());
        for (name, data) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            builder.append_data(&mut header, name, *data).unwrap();
        }
        let tar = builder.into_inner().unwrap();
        let mut xz =
            lzma_rust2::XzWriter::new(Vec::new(), lzma_rust2::XzOptions::with_preset(1)).unwrap();
        xz.write_all(&tar).unwrap();
        xz.finish().unwrap()
    }

    #[test]
    fn archives_unpack_to_the_binary() {
        let archive = tar_xz(&[("README.md", b"docs"), ("kimoyo", b"native")]);
        assert_eq!(
            unpack("kimoyo-linux-x86_64.tar.xz", &archive).unwrap(),
            b"native"
        );
        let missing = tar_xz(&[("other", b"native")]);
        assert!(unpack("kimoyo-linux-x86_64.tar.xz", &missing).is_err());
        assert!(unpack("kimoyo-linux-x86_64.tar.xz", b"garbage").is_err());

        let mut zip = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        zip.start_file("kimoyo.exe", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"windows").unwrap();
        let zipped = zip.finish().unwrap().into_inner();
        assert_eq!(
            unpack("kimoyo-windows-x86_64.zip", &zipped).unwrap(),
            b"windows"
        );
        assert!(unpack("kimoyo-windows-x86_64.zip", &archive).is_err());
    }

    #[test]
    fn checksums_need_exactly_one_valid_entry() {
        let good = "a".repeat(64);
        let document = format!(
            "{good}  kimoyo-linux-x86_64\n{}  kimoyo-macos-aarch64\n",
            "b".repeat(64)
        );
        assert_eq!(
            release_checksum(&document, "kimoyo-linux-x86_64").unwrap(),
            good
        );
        assert!(release_checksum(&document, "kimoyo-linux-aarch64").is_err());
        let twice = format!("{good}  kimoyo-linux-x86_64\n{good} *kimoyo-linux-x86_64\n");
        assert!(release_checksum(&twice, "kimoyo-linux-x86_64").is_err());
        assert!(release_checksum("xyz  kimoyo-linux-x86_64", "kimoyo-linux-x86_64").is_err());
    }

    #[test]
    fn reports_name_the_command_for_each_method() {
        let path = PathBuf::from("/usr/local/bin/kimoyo");
        let npm = Method::Npm;
        let report = Report {
            status: Status::Available,
            current: "0.2.0".to_owned(),
            latest: "0.3.0".to_owned(),
            method: &npm,
            path: &path,
            servers: Vec::new(),
        };
        assert_eq!(
            report.text(),
            "kimoyo 0.3.0 is available (current 0.2.0); update with `npm install --global kimoyo@latest`"
        );
        let data = report.data();
        assert_eq!(data["status"], "available");
        assert_eq!(data["method"], "npm");
        let standalone = Method::Standalone;
        let report = Report {
            status: Status::Updated,
            method: &standalone,
            ..report
        };
        assert_eq!(
            report.text(),
            "Updated kimoyo from 0.2.0 to 0.3.0 at /usr/local/bin/kimoyo"
        );
    }
}
