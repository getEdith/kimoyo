use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Method {
    Npm,
    Bun,
    Pnpm,
    Yarn,
    Cargo,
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
}

impl Runner {
    fn slug(self) -> &'static str {
        match self {
            Self::Npx => "npx",
            Self::Bunx => "bunx",
            Self::PnpmDlx => "pnpm-dlx",
            Self::YarnDlx => "yarn-dlx",
        }
    }

    pub fn latest_command(self) -> &'static str {
        match self {
            Self::Npx => "npx -y kimoyo@latest",
            Self::Bunx => "bunx kimoyo@latest",
            Self::PnpmDlx => "pnpm dlx kimoyo@latest",
            Self::YarnDlx => "yarn dlx kimoyo@latest",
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
            Self::Cargo => "cargo",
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
            Self::Cargo => "Cargo",
            Self::Standalone => "the release binary",
            Self::Runner(Runner::Npx) => "npx",
            Self::Runner(Runner::Bunx) => "bunx",
            Self::Runner(Runner::PnpmDlx) => "pnpm dlx",
            Self::Runner(Runner::YarnDlx) => "yarn dlx",
            Self::Project(_) => "a project dependency",
        }
    }

    pub fn origin(&self) -> String {
        match self {
            Self::Standalone => "a standalone binary".to_owned(),
            Self::Project(_) => "a project dependency".to_owned(),
            Self::Runner(_) => format!("run through {}", self.label()),
            managed => format!("installed with {}", managed.label()),
        }
    }

    pub fn upgrade(&self) -> Option<&'static [&'static str]> {
        match self {
            Self::Npm => Some(&["npm", "install", "--global", "kimoyo@latest"]),
            Self::Bun => Some(&["bun", "add", "--global", "kimoyo@latest"]),
            Self::Pnpm => Some(&["pnpm", "add", "--global", "kimoyo@latest"]),
            Self::Yarn => Some(&["yarn", "global", "add", "kimoyo@latest"]),
            Self::Cargo => Some(&["cargo", "install", "kimoyo", "--locked"]),
            Self::Standalone | Self::Runner(_) | Self::Project(_) => None,
        }
    }
}

pub fn detect(executable: &Path) -> Method {
    let parts = segments(executable);
    let has = |name: &str| parts.iter().any(|part| part == name);
    let follows = |first: &str, second: &str| {
        parts
            .windows(2)
            .any(|pair| pair[0] == first && pair[1] == second)
    };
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
    if cargo_installed(executable) {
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

fn cargo_installed(executable: &Path) -> bool {
    let Some(bin) = executable.parent() else {
        return false;
    };
    if bin.file_name().is_none_or(|name| name != "bin") {
        return false;
    }
    let Some(root) = bin.parent() else {
        return false;
    };
    [".crates2.json", ".crates.toml"].iter().any(|ledger| {
        fs::read_to_string(root.join(ledger)).is_ok_and(|text| text.contains("\"kimoyo "))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn method(path: &str) -> Method {
        detect(Path::new(path))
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
        assert_eq!(detect(&executable), Method::Standalone);
        fs::write(
            root.path().join(".crates2.json"),
            r#"{"installs":{"kimoyo 0.2.0 (registry+https://github.com/rust-lang/crates.io-index)":{}}}"#,
        )
        .unwrap();
        assert_eq!(detect(&executable), Method::Cargo);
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
    fn managed_methods_have_upgrade_commands() {
        for managed in [
            Method::Npm,
            Method::Bun,
            Method::Pnpm,
            Method::Yarn,
            Method::Cargo,
        ] {
            assert!(managed.upgrade().is_some());
        }
        assert!(Method::Standalone.upgrade().is_none());
    }
}
