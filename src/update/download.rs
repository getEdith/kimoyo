use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

const TIMEOUT_SECONDS: &str = "60";
const USER_AGENT: &str = concat!("kimoyo/", env!("CARGO_PKG_VERSION"));

#[derive(Clone, Copy)]
pub enum Downloader {
    Curl,
    Wget,
    PowerShell,
    Native,
}

impl Downloader {
    pub fn detect() -> Self {
        if cfg!(windows) {
            if available("powershell", &["-NoProfile", "-Command", "exit 0"]) {
                return Self::PowerShell;
            }
            return Self::Native;
        }
        if available("curl", &["--version"]) {
            return Self::Curl;
        }
        if available("wget", &["--version"]) {
            return Self::Wget;
        }
        Self::Native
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
            Self::Native => return native_download(url, target, limit),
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
            Self::Curl | Self::Wget | Self::Native => command.arg(url),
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

fn native_download(url: &str, target: &Path, limit: u64) -> Result<()> {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::WebPki)
        .unversioned_rustls_crypto_provider(Arc::new(rustls_rustcrypto::provider()))
        .build();
    let agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(60)))
        .user_agent(USER_AGENT)
        .tls_config(tls)
        .build()
        .new_agent();
    let mut response = agent
        .get(url)
        .call()
        .with_context(|| format!("failed to download {url}"))?;
    let mut reader = response.body_mut().with_config().limit(limit).reader();
    let mut file = fs::File::create(target)
        .with_context(|| format!("failed to write the download from {url}"))?;
    io::copy(&mut reader, &mut file)
        .with_context(|| format!("failed to download {url}, or it is larger than {limit} bytes"))?;
    Ok(())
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
