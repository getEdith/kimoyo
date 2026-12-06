use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail, ensure};

const TIMEOUT_SECONDS: &str = "60";
const USER_AGENT: &str = concat!("kimoyo/", env!("CARGO_PKG_VERSION"));

#[derive(Clone, Copy)]
pub enum Downloader {
    Curl,
    Wget,
    PowerShell,
}

impl Downloader {
    pub fn detect() -> Result<Self> {
        if cfg!(windows) {
            if available("powershell", &["-NoProfile", "-Command", "exit 0"]) {
                return Ok(Self::PowerShell);
            }
            bail!("PowerShell is needed to download updates");
        }
        if available("curl", &["--version"]) {
            return Ok(Self::Curl);
        }
        if available("wget", &["--version"]) {
            return Ok(Self::Wget);
        }
        bail!("curl or wget is needed to download updates; install one of them")
    }

    pub fn fetch(self, url: &str, limit: u64) -> Result<Vec<u8>> {
        let target = tempfile::NamedTempFile::new()
            .context("failed to create a temporary download")?
            .into_temp_path();
        self.download(url, &target, limit)?;
        fs::read(&target).with_context(|| format!("failed to read the download from {url}"))
    }

    pub fn download(self, url: &str, target: &Path, limit: u64) -> Result<()> {
        let limit_text = limit.to_string();
        let mut command = match self {
            Self::Curl => {
                let mut curl = Command::new("curl");
                curl.args([
                    "--proto",
                    "=https",
                    "--tlsv1.2",
                    "--fail",
                    "--silent",
                    "--show-error",
                    "--location",
                    "--max-time",
                    TIMEOUT_SECONDS,
                    "--max-filesize",
                    &limit_text,
                    "--user-agent",
                    USER_AGENT,
                    "--output",
                ]);
                curl
            }
            Self::Wget => {
                let mut wget = Command::new("wget");
                wget.args([
                    "--quiet",
                    "--https-only",
                    "--timeout",
                    TIMEOUT_SECONDS,
                    "--tries",
                    "1",
                    "--user-agent",
                    USER_AGENT,
                    "--output-document",
                ]);
                wget
            }
            Self::PowerShell => {
                let mut shell = Command::new("powershell");
                shell.args([
                    "-NoLogo",
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    "$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; Invoke-WebRequest -UseBasicParsing -Uri $args[1] -OutFile $args[0] -TimeoutSec $args[3] -Headers @{'User-Agent'=$args[2]}",
                ]);
                shell
            }
        };
        command.arg(target.as_os_str());
        match self {
            Self::PowerShell => command.args([url, USER_AGENT, TIMEOUT_SECONDS]),
            Self::Curl | Self::Wget => command.arg(url),
        };
        let output = command
            .stdin(Stdio::null())
            .output()
            .with_context(|| format!("failed to start a download of {url}"))?;
        ensure!(
            output.status.success(),
            "failed to download {url}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
        let size = fs::metadata(target)
            .with_context(|| format!("failed to inspect the download from {url}"))?
            .len();
        ensure!(
            size <= limit,
            "the download from {url} is larger than {limit} bytes"
        );
        Ok(())
    }
}

fn available(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}
