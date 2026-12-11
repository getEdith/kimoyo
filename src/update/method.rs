use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

use nodejs_semver::Version;

pub const IMAGE: &str = "pulkitxm/kimoyo";
pub const IMAGE_MARKER: &str = "KIMOYO_IMAGE";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Method {
    Npm,
    Bun,
    Pnpm,
    Yarn,
    Deno,
    Cargo,
    Binstall,
    Homebrew,
    Mise(&'static str),
    Scoop,
    Winget,
    Chocolatey,
    Snap,
    Pipx,
    UvTool,
    Pip,
    Nix,
    Docker,
    Package(Package),
    Standalone,
    Runner(Runner),
    Project(PathBuf),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Runner {
    Npx,
    Bunx,
    PnpmDlx,
    YarnDlx,
    DenoRun,
    Uvx,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Package {
    Deb,
    Dnf,
    Zypper,
    Yum,
    Apk,
    Pacman,
}

#[derive(Debug, Clone, Default)]
pub struct Host {
    pub package: Option<Package>,
    pub deno_launcher: bool,
    pub image: bool,
}

impl Host {
    pub fn probe(executable: &Path) -> Self {
        Self {
            package: package_owner(executable),
            deno_launcher: deno_launcher(),
            image: std::env::var_os(IMAGE_MARKER).is_some(),
        }
    }
}

impl Runner {
    fn slug(self) -> &'static str {
        match self {
            Self::Npx => "npx",
            Self::Bunx => "bunx",
            Self::PnpmDlx => "pnpm-dlx",
            Self::YarnDlx => "yarn-dlx",
            Self::DenoRun => "deno-run",
            Self::Uvx => "uvx",
        }
    }

    pub fn latest_command(self) -> &'static str {
        match self {
            Self::Npx => "npx -y kimoyo@latest",
            Self::Bunx => "bunx kimoyo@latest",
            Self::PnpmDlx => "pnpm dlx kimoyo@latest",
            Self::YarnDlx => "yarn dlx kimoyo@latest",
            Self::DenoRun => "deno run -A npm:kimoyo@latest",
            Self::Uvx => "uvx kimoyo@latest",
        }
    }
}

impl Package {
    fn slug(self) -> &'static str {
        match self {
            Self::Deb => "apt",
            Self::Dnf => "dnf",
            Self::Zypper => "zypper",
            Self::Yum => "yum",
            Self::Apk => "apk",
            Self::Pacman => "pacman",
        }
    }

    fn command(self) -> &'static str {
        match self {
            Self::Deb => "sudo apt update && sudo apt install --only-upgrade kimoyo",
            Self::Dnf => "sudo dnf upgrade kimoyo",
            Self::Zypper => "sudo zypper update kimoyo",
            Self::Yum => "sudo yum update kimoyo",
            Self::Apk => "apk upgrade kimoyo",
            Self::Pacman => {
                "curl -fsSLO https://github.com/getEdith/kimoyo/releases/latest/download/kimoyo-$(uname -m).pkg.tar.zst && sudo pacman -U ./kimoyo-$(uname -m).pkg.tar.zst"
            }
        }
    }
}

impl Method {
    pub fn slug(&self) -> &'static str {
        match self {
            Self::Npm => "npm",
            Self::Bun => "bun",
            Self::Pnpm => "pnpm",
            Self::Yarn => "yarn",
            Self::Deno => "deno",
            Self::Cargo => "cargo",
            Self::Binstall => "cargo-binstall",
            Self::Homebrew => "homebrew",
            Self::Mise(_) => "mise",
            Self::Scoop => "scoop",
            Self::Winget => "winget",
            Self::Chocolatey => "chocolatey",
            Self::Snap => "snap",
            Self::Pipx => "pipx",
            Self::UvTool => "uv-tool",
            Self::Pip => "pip",
            Self::Nix => "nix",
            Self::Docker => "docker",
            Self::Package(package) => package.slug(),
            Self::Standalone => "standalone",
            Self::Runner(runner) => runner.slug(),
            Self::Project(_) => "project",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Npm => "npm",
            Self::Bun => "bun",
            Self::Pnpm => "pnpm",
            Self::Yarn => "yarn",
            Self::Deno => "Deno",
            Self::Cargo => "Cargo",
            Self::Binstall => "cargo-binstall",
            Self::Homebrew => "Homebrew",
            Self::Mise(_) => "mise",
            Self::Scoop => "Scoop",
            Self::Winget => "WinGet",
            Self::Chocolatey => "Chocolatey",
            Self::Snap => "Snap",
            Self::Pipx => "pipx",
            Self::UvTool => "uv",
            Self::Pip => "pip",
            Self::Nix => "Nix",
            Self::Docker => "the container image",
            Self::Package(Package::Deb) => "apt",
            Self::Package(Package::Dnf) => "dnf",
            Self::Package(Package::Zypper) => "zypper",
            Self::Package(Package::Yum) => "yum",
            Self::Package(Package::Apk) => "apk",
            Self::Package(Package::Pacman) => "pacman",
            Self::Standalone => "the release binary",
            Self::Runner(Runner::Npx) => "npx",
            Self::Runner(Runner::Bunx) => "bunx",
            Self::Runner(Runner::PnpmDlx) => "pnpm dlx",
            Self::Runner(Runner::YarnDlx) => "yarn dlx",
            Self::Runner(Runner::DenoRun) => "deno run",
            Self::Runner(Runner::Uvx) => "uvx",
            Self::Project(_) => "a project dependency",
        }
    }

    pub fn origin(&self) -> String {
        match self {
            Self::Standalone => "a standalone binary".to_owned(),
            Self::Project(_) => "a project dependency".to_owned(),
            Self::Docker => format!("running from the {IMAGE} image"),
            Self::Runner(_) => format!("run through {}", self.label()),
            managed => format!("installed with {}", managed.label()),
        }
    }

    pub fn upgrade(&self) -> Option<Vec<&'static str>> {
        match self {
            Self::Npm => Some(vec!["npm", "install", "--global", "kimoyo@latest"]),
            Self::Bun => Some(vec!["bun", "add", "--global", "kimoyo@latest"]),
            Self::Pnpm => Some(vec!["pnpm", "add", "--global", "kimoyo@latest"]),
            Self::Yarn => Some(vec!["yarn", "global", "add", "kimoyo@latest"]),
            Self::Deno => Some(vec![
                "deno",
                "install",
                "--global",
                "--allow-all",
                "--force",
                "--name",
                "kimoyo",
                "npm:kimoyo@latest",
            ]),
            Self::Cargo => Some(vec!["cargo", "install", "kimoyo", "--locked"]),
            Self::Binstall => Some(vec![
                "cargo",
                "binstall",
                "--no-confirm",
                "--disable-strategies",
                "compile",
                "kimoyo",
            ]),
            Self::Homebrew => Some(vec!["brew", "upgrade", "kimoyo"]),
            Self::Mise(tool) => Some(vec!["mise", "upgrade", tool]),
            Self::Pipx => Some(vec!["pipx", "upgrade", "kimoyo"]),
            Self::UvTool => Some(vec!["uv", "tool", "upgrade", "kimoyo"]),
            Self::Scoop
            | Self::Winget
            | Self::Chocolatey
            | Self::Snap
            | Self::Pip
            | Self::Nix
            | Self::Docker
            | Self::Package(_)
            | Self::Standalone
            | Self::Runner(_)
            | Self::Project(_) => None,
        }
    }

    pub fn manual(&self) -> Option<&'static str> {
        match self {
            Self::Scoop => Some("scoop update kimoyo"),
            Self::Winget => Some("winget upgrade --id Pulkitxm.Kimoyo --exact"),
            Self::Chocolatey => Some("choco upgrade kimoyo"),
            Self::Snap => Some("sudo snap refresh kimoyo"),
            Self::Pip => Some("python -m pip install --upgrade kimoyo"),
            Self::Nix => Some("nix profile upgrade kimoyo"),
            Self::Docker => Some("docker pull pulkitxm/kimoyo"),
            Self::Package(package) => Some(package.command()),
            _ => None,
        }
    }

    pub fn installed_executable(&self, executable: &Path) -> PathBuf {
        let marker: fn(&[String], usize) -> bool = match self {
            Self::Homebrew => |parts, index| {
                index >= 2 && parts[index - 2] == "cellar" && parts[index - 1] == "kimoyo"
            },
            Self::Deno => |parts, index| {
                (index >= 2
                    && parts[index - 2] == "registry.npmjs.org"
                    && parts[index - 1].starts_with("kimoyo-"))
                    || (index >= 1
                        && parts[index - 1] == ".deno"
                        && parts[index].starts_with("kimoyo-"))
            },
            Self::Mise(_) => |parts, index| {
                index >= 2
                    && parts[index - 2] == "installs"
                    && parts[index - 1].ends_with("pulkitxm-kimoyo")
            },
            _ => return executable.to_path_buf(),
        };
        newest_sibling(executable, marker).unwrap_or_else(|| executable.to_path_buf())
    }
}

pub fn detect(executable: &Path, host: &Host) -> Method {
    let parts = segments(executable);
    let has = |name: &str| parts.iter().any(|part| part == name);
    let follows = |first: &str, second: &str| {
        parts
            .windows(2)
            .any(|pair| pair[0] == first && pair[1] == second)
    };
    if host.image {
        return Method::Docker;
    }
    if has("_npx") {
        return Method::Runner(Runner::Npx);
    }
    if parts.iter().any(|part| part.starts_with("bunx-")) {
        return Method::Runner(Runner::Bunx);
    }
    if parts.iter().any(|part| part.starts_with("dlx-")) {
        return Method::Runner(Runner::YarnDlx);
    }
    if has("node_modules") {
        if has(".deno") {
            return if follows(".kimoyo", "node_modules") {
                Method::Deno
            } else {
                project(executable)
            };
        }
        if has("dlx") && has(".pnpm") {
            return Method::Runner(Runner::PnpmDlx);
        }
        if has(".bun") || follows("install", "global") {
            return Method::Bun;
        }
        if has(".pnpm") {
            return if follows("pnpm", "global") {
                Method::Pnpm
            } else {
                project(executable)
            };
        }
        if follows("global", "node_modules") && has("yarn") {
            return Method::Yarn;
        }
        if parts
            .windows(3)
            .any(|run| run[0] == "node_modules" && run[1] == "kimoyo" && run[2] == "node_modules")
        {
            return Method::Npm;
        }
        return project(executable);
    }
    if parts.windows(3).any(|run| {
        run[0] == "npm" && run[1] == "registry.npmjs.org" && run[2].starts_with("kimoyo-")
    }) {
        return if host.deno_launcher {
            Method::Deno
        } else {
            Method::Runner(Runner::DenoRun)
        };
    }
    if follows("cellar", "kimoyo") {
        return Method::Homebrew;
    }
    if has("scoop")
        && parts
            .windows(2)
            .any(|pair| pair[0] == "apps" && pair[1] == "kimoyo")
    {
        return Method::Scoop;
    }
    if has("winget")
        && has("packages")
        && parts
            .iter()
            .any(|part| part.starts_with("pulkitxm.kimoyo_"))
    {
        return Method::Winget;
    }
    if let Some(tool) = parts.windows(2).find_map(|pair| {
        (pair[0] == "installs")
            .then(|| match pair[1].as_str() {
                "github-pulkitxm-kimoyo" => Some("github:pulkitxm/kimoyo"),
                "ubi-pulkitxm-kimoyo" => Some("ubi:pulkitxm/kimoyo"),
                "aqua-pulkitxm-kimoyo" => Some("aqua:pulkitxm/kimoyo"),
                "github-getedith-kimoyo" => Some("github:getEdith/kimoyo"),
                "ubi-getedith-kimoyo" => Some("ubi:getEdith/kimoyo"),
                _ => None,
            })
            .flatten()
    }) {
        return Method::Mise(tool);
    }
    if parts.len() > 2 && parts[0] == "nix" && parts[1] == "store" {
        return Method::Nix;
    }
    if parts.len() > 2 && parts[0] == "snap" && parts[1] == "kimoyo" {
        return Method::Snap;
    }
    if parts
        .windows(3)
        .any(|run| run[0] == "chocolatey" && run[1] == "lib" && run[2] == "kimoyo")
    {
        return Method::Chocolatey;
    }
    if (follows("venvs", "kimoyo") && has("pipx"))
        || environment_has(executable, "pipx_metadata.json")
    {
        return Method::Pipx;
    }
    if (follows("tools", "kimoyo") && has("uv")) || environment_has(executable, "uv-receipt.toml") {
        return Method::UvTool;
    }
    if parts.iter().any(|part| part.starts_with("archive-v")) {
        return Method::Runner(Runner::Uvx);
    }
    if pip_installed(executable) {
        return Method::Pip;
    }
    if let Some(package) = host.package {
        return Method::Package(package);
    }
    if ledger_lists(executable, &["binstall", "crates-v1.json"], "\"kimoyo\"") {
        return Method::Binstall;
    }
    if ledger_lists(executable, &[".crates2.json"], "\"kimoyo ")
        || ledger_lists(executable, &[".crates.toml"], "\"kimoyo ")
    {
        return Method::Cargo;
    }
    Method::Standalone
}

fn segments(path: &Path) -> Vec<String> {
    path.to_string_lossy()
        .split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

fn project(executable: &Path) -> Method {
    let root = executable
        .ancestors()
        .filter(|ancestor| {
            ancestor
                .file_name()
                .is_some_and(|name| name == "node_modules" || name == ".yarn")
        })
        .last()
        .and_then(Path::parent)
        .unwrap_or(executable);
    Method::Project(root.to_path_buf())
}

fn ledger_lists(executable: &Path, ledger: &[&str], needle: &str) -> bool {
    let Some(bin) = executable.parent() else {
        return false;
    };
    if bin.file_name().is_none_or(|name| name != "bin") {
        return false;
    }
    let Some(root) = bin.parent() else {
        return false;
    };
    let file = ledger
        .iter()
        .fold(root.to_path_buf(), |path, part| path.join(part));
    fs::read_to_string(file).is_ok_and(|text| text.contains(needle))
}

fn environment_has(executable: &Path, marker: &str) -> bool {
    executable
        .parent()
        .and_then(Path::parent)
        .is_some_and(|root| root.join(marker).is_file())
}

fn pip_installed(executable: &Path) -> bool {
    let Some(bin) = executable.parent() else {
        return false;
    };
    if bin.file_name().is_none_or(|name| {
        !name.eq_ignore_ascii_case("bin") && !name.eq_ignore_ascii_case("scripts")
    }) {
        return false;
    }
    let Some(root) = bin.parent() else {
        return false;
    };
    let lib = |name: &str| {
        fs::read_dir(root.join(name))
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .collect::<Vec<_>>()
    };
    let mut places: Vec<PathBuf> = lib("lib")
        .into_iter()
        .chain(lib("lib64"))
        .flat_map(|python| [python.join("site-packages"), python.join("dist-packages")])
        .collect();
    places.push(root.join("Lib").join("site-packages"));
    places.iter().any(|place| {
        fs::read_dir(place)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .any(|entry| {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                name.starts_with("kimoyo-") && name.ends_with(".dist-info")
            })
    })
}

fn version_name(name: &str) -> Option<Version> {
    let name = name.rsplit_once('@').map_or(name, |(_, version)| version);
    let core = name.trim_start_matches('v').split('_').next()?;
    Version::parse(core).ok()
}

fn newest_sibling(executable: &Path, marker: fn(&[String], usize) -> bool) -> Option<PathBuf> {
    let components: Vec<Component<'_>> = executable.components().collect();
    let names: Vec<String> = components
        .iter()
        .map(|component| component.as_os_str().to_string_lossy().to_ascii_lowercase())
        .collect();
    let index = (0..names.len()).find(|&index| marker(&names, index))?;
    let base: PathBuf = components[..index].iter().collect();
    let rest: PathBuf = components[index + 1..].iter().collect();
    fs::read_dir(&base)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let version = version_name(&entry.file_name().to_string_lossy())?;
            let candidate = entry.path().join(&rest);
            candidate.is_file().then_some((version, candidate))
        })
        .max_by(|left, right| left.0.cmp(&right.0))
        .map(|(_, path)| path)
}

fn deno_launcher() -> bool {
    let root = std::env::var_os("DENO_INSTALL_ROOT")
        .map(PathBuf::from)
        .or_else(|| home().map(|home| home.join(".deno")));
    let Some(root) = root else {
        return false;
    };
    let bin = root.join("bin");
    ["kimoyo", "kimoyo.cmd"].iter().any(|name| {
        fs::read_to_string(bin.join(name)).is_ok_and(|text| text.contains("npm:kimoyo"))
    })
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn package_owner(executable: &Path) -> Option<Package> {
    if cfg!(not(target_os = "linux")) {
        return None;
    }
    let parts = segments(executable);
    let system = matches!(
        parts
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .as_slice(),
        ["usr", "bin" | "sbin", _] | ["bin" | "sbin", _]
    );
    if !system {
        return None;
    }
    let path = executable.as_os_str();
    let owns = |program: &str, args: &[&str]| {
        Command::new(program)
            .args(args)
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    };
    if owns("dpkg-query", &["--search"]) {
        return Some(Package::Deb);
    }
    if owns("rpm", &["-qf"]) {
        return Some(rpm_manager());
    }
    if owns("apk", &["info", "--who-owns"]) {
        return Some(Package::Apk);
    }
    if owns("pacman", &["-Qqo"]) {
        return Some(Package::Pacman);
    }
    None
}

fn rpm_manager() -> Package {
    let present = |program: &str| {
        Command::new(program)
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    };
    if present("dnf") {
        Package::Dnf
    } else if present("zypper") {
        Package::Zypper
    } else {
        Package::Yum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn method(path: &str) -> Method {
        detect(Path::new(path), &Host::default())
    }

    #[test]
    fn npm_global_installs() {
        for path in [
            "/opt/homebrew/lib/node_modules/kimoyo/node_modules/kimoyo-darwin-arm64/bin/kimoyo",
            "/home/pat/.nvm/versions/node/v22.1.0/lib/node_modules/kimoyo/node_modules/kimoyo-linux-x64/bin/kimoyo",
            r"C:\Users\pat\AppData\Roaming\npm\node_modules\kimoyo\node_modules\kimoyo-win32-x64\bin\kimoyo.exe",
        ] {
            assert_eq!(method(path), Method::Npm, "{path}");
        }
    }

    #[test]
    fn bun_pnpm_and_yarn_global_installs() {
        assert_eq!(
            method("/Users/pat/.bun/install/global/node_modules/kimoyo-darwin-arm64/bin/kimoyo"),
            Method::Bun
        );
        assert_eq!(
            method("/opt/bun/install/global/node_modules/kimoyo-linux-x64/bin/kimoyo"),
            Method::Bun
        );
        assert_eq!(
            method(
                "/Users/pat/Library/pnpm/global/5/node_modules/.pnpm/kimoyo-darwin-arm64@0.2.0/node_modules/kimoyo-darwin-arm64/bin/kimoyo"
            ),
            Method::Pnpm
        );
        assert_eq!(
            method(
                r"C:\Users\pat\AppData\Local\pnpm\global\5\node_modules\.pnpm\kimoyo-win32-x64@0.2.0\node_modules\kimoyo-win32-x64\bin\kimoyo.exe"
            ),
            Method::Pnpm
        );
        assert_eq!(
            method("/home/pat/.config/yarn/global/node_modules/kimoyo-linux-x64/bin/kimoyo"),
            Method::Yarn
        );
        assert_eq!(
            method(
                r"C:\Users\pat\AppData\Local\Yarn\Data\global\node_modules\kimoyo-win32-x64\bin\kimoyo.exe"
            ),
            Method::Yarn
        );
    }

    #[test]
    fn one_off_runners() {
        assert_eq!(
            method(
                "/Users/pat/.npm/_npx/8f3c/node_modules/kimoyo/node_modules/kimoyo-darwin-arm64/bin/kimoyo"
            ),
            Method::Runner(Runner::Npx)
        );
        assert_eq!(
            method(
                "/private/var/folders/x/T/bunx-501-kimoyo@latest/node_modules/kimoyo-darwin-arm64/bin/kimoyo"
            ),
            Method::Runner(Runner::Bunx)
        );
        assert_eq!(
            method(
                "/Users/pat/Library/Caches/pnpm/dlx/abc/19a-2f/node_modules/.pnpm/kimoyo-darwin-arm64@0.2.0/node_modules/kimoyo-darwin-arm64/bin/kimoyo"
            ),
            Method::Runner(Runner::PnpmDlx)
        );
        assert_eq!(
            method(
                "/tmp/xfs-1a2b/dlx-4242/.yarn/unplugged/kimoyo-darwin-arm64-npm-0.2.0-9f/node_modules/kimoyo-darwin-arm64/bin/kimoyo"
            ),
            Method::Runner(Runner::YarnDlx)
        );
    }

    #[test]
    fn project_dependencies_point_at_the_project() {
        assert_eq!(
            method("/work/site/node_modules/kimoyo-linux-x64/bin/kimoyo"),
            Method::Project(PathBuf::from("/work/site"))
        );
        assert_eq!(
            method(
                "/work/app/node_modules/.pnpm/kimoyo-linux-x64@0.2.0/node_modules/kimoyo-linux-x64/bin/kimoyo"
            ),
            Method::Project(PathBuf::from("/work/app"))
        );
        assert_eq!(
            method(
                "/work/berry/.yarn/unplugged/kimoyo-linux-x64-npm-0.2.0-9f/node_modules/kimoyo-linux-x64/bin/kimoyo"
            ),
            Method::Project(PathBuf::from("/work/berry"))
        );
    }

    #[test]
    fn cargo_installs_are_found_through_the_ledger() {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        let executable = bin.join("kimoyo");
        fs::write(&executable, b"").unwrap();
        assert_eq!(detect(&executable, &Host::default()), Method::Standalone);
        fs::write(
            root.path().join(".crates2.json"),
            r#"{"installs":{"kimoyo 0.2.0 (registry+https://github.com/rust-lang/crates.io-index)":{}}}"#,
        )
        .unwrap();
        assert_eq!(detect(&executable, &Host::default()), Method::Cargo);
    }

    #[test]
    fn other_locations_are_standalone() {
        for path in [
            "/Users/pat/.local/bin/kimoyo",
            "/usr/local/bin/kimoyo",
            r"C:\Users\pat\AppData\Local\Programs\kimoyo\kimoyo.exe",
        ] {
            assert_eq!(method(path), Method::Standalone, "{path}");
        }
    }

    #[test]
    fn cargo_binstall_is_found_before_cargo() {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        fs::create_dir_all(bin.clone()).unwrap();
        fs::create_dir_all(root.path().join("binstall")).unwrap();
        let executable = bin.join("kimoyo");
        fs::write(&executable, b"").unwrap();
        fs::write(
            root.path().join(".crates2.json"),
            r#"{"installs":{"kimoyo 0.2.0 (registry+https://github.com/rust-lang/crates.io-index)":{}}}"#,
        )
        .unwrap();
        fs::write(
            root.path().join("binstall").join("crates-v1.json"),
            r#"{"name":"kimoyo","version_req":"*","current_version":"0.2.0","source":{"source_type":"Registry","url":"https://github.com/rust-lang/crates.io-index"},"target":"aarch64-apple-darwin","bins":["kimoyo"]}"#,
        )
        .unwrap();
        assert_eq!(detect(&executable, &Host::default()), Method::Binstall);
    }

    #[test]
    fn homebrew_scoop_winget_mise_and_nix() {
        for path in [
            "/opt/homebrew/Cellar/kimoyo/0.2.0/bin/kimoyo",
            "/usr/local/Cellar/kimoyo/0.2.0_1/bin/kimoyo",
            "/home/linuxbrew/.linuxbrew/Cellar/kimoyo/0.2.0/bin/kimoyo",
        ] {
            assert_eq!(method(path), Method::Homebrew, "{path}");
        }
        for path in [
            r"C:\Users\pat\scoop\apps\kimoyo\0.2.0\kimoyo.exe",
            r"C:\ProgramData\scoop\apps\kimoyo\current\kimoyo.exe",
        ] {
            assert_eq!(method(path), Method::Scoop, "{path}");
        }
        assert_eq!(
            method(
                r"C:\Users\pat\AppData\Local\Microsoft\WinGet\Packages\Pulkitxm.Kimoyo_Microsoft.Winget.Source_8wekyb3d8bbwe\kimoyo.exe"
            ),
            Method::Winget
        );
        assert_eq!(
            method("/Users/pat/.local/share/mise/installs/github-pulkitxm-kimoyo/0.2.0/kimoyo"),
            Method::Mise("github:pulkitxm/kimoyo")
        );
        assert_eq!(
            method(
                r"C:\Users\pat\AppData\Local\mise\installs\ubi-pulkitxm-kimoyo\0.2.0\kimoyo.exe"
            ),
            Method::Mise("ubi:pulkitxm/kimoyo")
        );
        assert_eq!(
            method("/Users/pat/.local/share/mise/installs/github-getedith-kimoyo/0.5.0/kimoyo"),
            Method::Mise("github:getEdith/kimoyo")
        );
        assert_eq!(
            method("/nix/store/0c5x7l7f9w6s2r3k1-kimoyo-0.2.0/bin/kimoyo"),
            Method::Nix
        );
        assert_eq!(method("/Users/pat/apps/kimoyo/kimoyo"), Method::Standalone);
    }

    #[test]
    fn deno_installs_and_deno_run() {
        let installed = Host {
            deno_launcher: true,
            ..Host::default()
        };
        for path in [
            "/Users/pat/.deno/bin/.kimoyo/node_modules/.deno/kimoyo-darwin-arm64@0.1.0/node_modules/kimoyo-darwin-arm64/bin/kimoyo",
            r"C:\Users\pat\.deno\bin\.kimoyo\node_modules\.deno\kimoyo-win32-x64@0.2.0\node_modules\kimoyo-win32-x64\bin\kimoyo.exe",
        ] {
            assert_eq!(method(path), Method::Deno, "{path}");
        }
        assert_eq!(
            method(
                "/work/app/node_modules/.deno/kimoyo-linux-x64@0.2.0/node_modules/kimoyo-linux-x64/bin/kimoyo"
            ),
            Method::Project(PathBuf::from("/work/app"))
        );
        for path in [
            "/Users/pat/Library/Caches/deno/npm/registry.npmjs.org/kimoyo-darwin-arm64/0.2.0/bin/kimoyo",
            "/home/pat/.cache/deno/npm/registry.npmjs.org/kimoyo-linux-x64/0.2.0/bin/kimoyo",
            r"C:\Users\pat\AppData\Local\deno\npm\registry.npmjs.org\kimoyo-win32-x64\0.2.0\bin\kimoyo.exe",
        ] {
            assert_eq!(detect(Path::new(path), &installed), Method::Deno, "{path}");
            assert_eq!(method(path), Method::Runner(Runner::DenoRun), "{path}");
        }
    }

    #[test]
    fn system_packages_and_the_image_never_self_replace() {
        for package in [
            Package::Deb,
            Package::Dnf,
            Package::Zypper,
            Package::Yum,
            Package::Apk,
            Package::Pacman,
        ] {
            let host = Host {
                package: Some(package),
                ..Host::default()
            };
            let found = detect(Path::new("/usr/bin/kimoyo"), &host);
            assert_eq!(found, Method::Package(package));
            assert!(found.upgrade().is_none());
            assert!(found.manual().is_some());
        }
        let image = Host {
            image: true,
            ..Host::default()
        };
        let found = detect(Path::new("/usr/local/bin/kimoyo"), &image);
        assert_eq!(found, Method::Docker);
        assert_eq!(found.manual(), Some("docker pull pulkitxm/kimoyo"));
    }

    #[test]
    fn versioned_layouts_check_the_newest_install() {
        let root = tempfile::tempdir().unwrap();
        let cellar = root.path().join("Cellar").join("kimoyo");
        for version in ["0.1.0", "0.2.0_1", "0.10.0"] {
            let bin = cellar.join(version).join("bin");
            fs::create_dir_all(&bin).unwrap();
            fs::write(bin.join("kimoyo"), b"").unwrap();
        }
        fs::create_dir_all(cellar.join("notes")).unwrap();
        let old = cellar.join("0.1.0").join("bin").join("kimoyo");
        assert_eq!(
            Method::Homebrew.installed_executable(&old),
            cellar.join("0.10.0").join("bin").join("kimoyo")
        );
        assert_eq!(Method::Standalone.installed_executable(&old), old);
        let deno = root
            .path()
            .join(".kimoyo")
            .join("node_modules")
            .join(".deno");
        let inside = |version: &str| {
            deno.join(format!("kimoyo-darwin-arm64@{version}"))
                .join("node_modules")
                .join("kimoyo-darwin-arm64")
                .join("bin")
                .join("kimoyo")
        };
        for version in ["0.1.0", "0.2.0"] {
            fs::create_dir_all(inside(version).parent().unwrap()).unwrap();
            fs::write(inside(version), b"").unwrap();
        }
        assert_eq!(
            Method::Deno.installed_executable(&inside("0.1.0")),
            inside("0.2.0")
        );
    }

    #[test]
    fn chocolatey_snap_and_python_installs() {
        assert_eq!(
            method(r"C:\ProgramData\chocolatey\lib\kimoyo\tools\kimoyo.exe"),
            Method::Chocolatey
        );
        assert_eq!(method("/snap/kimoyo/12/kimoyo"), Method::Snap);
        for path in [
            "/Users/pat/.local/pipx/venvs/kimoyo/bin/kimoyo",
            "/home/pat/.local/share/pipx/venvs/kimoyo/bin/kimoyo",
            r"C:\Users\pat\pipx\venvs\kimoyo\Scripts\kimoyo.exe",
        ] {
            assert_eq!(method(path), Method::Pipx, "{path}");
        }
        for path in [
            "/Users/pat/.local/share/uv/tools/kimoyo/bin/kimoyo",
            r"C:\Users\pat\AppData\Roaming\uv\tools\kimoyo\Scripts\kimoyo.exe",
        ] {
            assert_eq!(method(path), Method::UvTool, "{path}");
        }
        for path in [
            "/Users/pat/.cache/uv/archive-v0/Xq1Zk2/bin/kimoyo",
            r"C:\Users\pat\AppData\Local\uv\cache\archive-v0\Xq1Zk2\Scripts\kimoyo.exe",
        ] {
            assert_eq!(method(path), Method::Runner(Runner::Uvx), "{path}");
        }
        let venv = tempfile::tempdir().unwrap();
        let bin = venv.path().join("bin");
        let site = venv
            .path()
            .join("lib")
            .join("python3.13")
            .join("site-packages");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&site).unwrap();
        let executable = bin.join("kimoyo");
        fs::write(&executable, b"").unwrap();
        assert_eq!(detect(&executable, &Host::default()), Method::Standalone);
        fs::create_dir_all(site.join("kimoyo-0.2.0.dist-info")).unwrap();
        assert_eq!(detect(&executable, &Host::default()), Method::Pip);
        fs::write(venv.path().join("uv-receipt.toml"), b"[tool]\n").unwrap();
        assert_eq!(detect(&executable, &Host::default()), Method::UvTool);
        fs::remove_file(venv.path().join("uv-receipt.toml")).unwrap();
        fs::write(venv.path().join("pipx_metadata.json"), b"{}").unwrap();
        assert_eq!(detect(&executable, &Host::default()), Method::Pipx);
    }

    #[test]
    fn every_method_says_how_to_update() {
        for managed in [
            Method::Npm,
            Method::Bun,
            Method::Pnpm,
            Method::Yarn,
            Method::Deno,
            Method::Cargo,
            Method::Binstall,
            Method::Homebrew,
            Method::Mise("github:getEdith/kimoyo"),
            Method::Pipx,
            Method::UvTool,
        ] {
            assert!(managed.upgrade().is_some(), "{managed:?}");
            assert!(managed.manual().is_none(), "{managed:?}");
        }
        for printed in [
            Method::Scoop,
            Method::Winget,
            Method::Chocolatey,
            Method::Snap,
            Method::Pip,
            Method::Nix,
            Method::Docker,
        ] {
            assert!(printed.upgrade().is_none(), "{printed:?}");
            assert!(printed.manual().is_some(), "{printed:?}");
        }
        assert!(Method::Standalone.upgrade().is_none());
        assert!(Method::Standalone.manual().is_none());
    }
}
