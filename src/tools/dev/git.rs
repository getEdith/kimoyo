use std::collections::HashSet;
use std::fmt::Write as _;

use anyhow::Result;
use regex::Regex;
use serde_json::{Value, json};

use super::invalid;
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, int, list, short, text};
use crate::{aliases, examples, params};

const COMMIT_TYPES: &[&str] = &[
    "feat", "fix", "docs", "style", "refactor", "perf", "test", "build", "ci", "chore", "revert",
];

const GIT_CATEGORIES: &[&str] = &[
    "setup", "basics", "branches", "remote", "history", "undo", "stash", "tags", "rebase",
    "inspect",
];

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "git-commands",
            Category::Developer,
            "Searchable reference of everyday git commands, each with how to undo it",
            params![
                short("query", "Keyword such as undo commit, rename branch, stash or tag").len(1, 100).optional().pos(),
                choice("category", "Only this group", GIT_CATEGORIES).optional(),
            ],
            git_commands,
        )
        .examples(examples![
            example("Search by task", r##"{"query":"rename branch"}"##).expect("git branch -m <new-name>"),
            example("One category", r##"{"category":"tags"}"##).expect("git tag -a v1.2.0"),
        ])
        .aliases(aliases![
            alias("git-cheatsheet", "Everyday git commands"),
            alias("git-undo", "How to undo common git actions").preset(&[("category", "undo")]),
        ]),
        Tool::new(
            "gitignore",
            Category::Developer,
            "Build a .gitignore from built-in templates (Node, Python, Go, Rust, Java, Next.js, Vite, macOS, Windows, JetBrains, VS Code...), merged without duplicates",
            params![
                list("templates", "Templates to combine; leave empty to list them").default("[]").len(0, 30).item_len(30),
                list("extra", "Extra patterns to append").default("[]").len(0, 200).item_len(300),
            ],
            gitignore,
        )
        .examples(examples![
            example("Rust on macOS", r##"{"templates":["rust","macos"]}"##).expect("# Rust\ntarget/"),
            example("Node with extra patterns", r##"{"templates":["node","vscode"],"extra":["*.local.db"]}"##).expect("# Project\n*.local.db"),
            example("List templates", r##"{}"##).expect("Templates:"),
        ])
        .aliases(aliases![alias("gitignore-generator", "Generate a .gitignore file")]),
        Tool::new(
            "conventional-commit",
            Category::Developer,
            "Build a Conventional Commits message, or validate an existing one",
            params![
                text("message", "Commit message to validate; leave out to build one").optional().pos().len(1, 100_000),
                choice("type", "Commit type", COMMIT_TYPES).optional(),
                short("scope", "Optional scope, such as api or parser").len(1, 50).optional(),
                short("description", "Short imperative summary").len(1, 200).optional(),
                text("body", "Longer explanation").optional().len(1, 20_000),
                flag("breaking", "Mark as a breaking change with !"),
                short("breaking_note", "Text for the BREAKING CHANGE footer").len(1, 1000).optional(),
                list("footers", "Footers such as `Refs: #123` or `Reviewed-by: Ann`").default("[]").len(0, 20).item_len(500),
            ],
            conventional_commit,
        )
        .examples(examples![
            example("Build a message", r##"{"type":"fix","scope":"parser","description":"handle empty input"}"##).expect("fix(parser): handle empty input"),
            example("Breaking change with footers", r##"{"type":"feat","scope":"api","description":"add paging","breaking_note":"page param removed","footers":["Refs: #12"]}"##).expect("feat(api)!: add paging\n\nBREAKING CHANGE: page param removed\nRefs: #12"),
            example("Validate a message", r##"{"message":"Added stuff"}"##).expect("Not a valid Conventional Commit"),
        ])
        .aliases(aliases![
            alias("commit-message", "Write a conventional commit message"),
            alias("commitlint", "Check a commit message against Conventional Commits"),
        ]),
        Tool::new(
            "git-branch-name",
            Category::Developer,
            "Turn an issue title into a clean git branch name such as feature/ABC-12-add-login",
            params![
                text("title", "Issue or task title").pos().len(1, 1000).no_file(),
                choice(
                    "type",
                    "Branch prefix",
                    &["feature", "fix", "bugfix", "hotfix", "chore", "docs", "refactor", "test", "release", "none"]
                )
                .default("feature"),
                short("ticket", "Ticket ID such as ABC-123").len(1, 40).optional(),
                int("max_length", "Maximum branch name length", 10, 200).default("60"),
                choice("separator", "Word separator", &["-", "_"]).default("-"),
            ],
            git_branch_name,
        )
        .examples(examples![
            example("Feature branch with ticket", r##"{"title":"Add OAuth login (Google & GitHub)!","ticket":"abc-12"}"##).expect("feature/ABC-12-add-oauth-login-google-github"),
            example("Short fix branch", r##"{"title":"Fix crash when the user uploads a very large file","type":"fix","max_length":30}"##).expect("fix/fix-crash-when-the-user"),
        ])
        .aliases(aliases![alias("branch-name-generator", "Branch names from issue titles")]),
    ]
}

struct GitCommand {
    category: &'static str,
    command: &'static str,
    description: &'static str,
    undo: &'static str,
}

const fn cmd(
    category: &'static str,
    command: &'static str,
    description: &'static str,
    undo: &'static str,
) -> GitCommand {
    GitCommand {
        category,
        command,
        description,
        undo,
    }
}

const GIT: &[GitCommand] = &[
    cmd(
        "setup",
        "git config --global user.name \"Your Name\"",
        "Set the name recorded in commits",
        "git config --global --unset user.name",
    ),
    cmd(
        "setup",
        "git config --global user.email you@example.com",
        "Set the email recorded in commits",
        "git config --global --unset user.email",
    ),
    cmd(
        "setup",
        "git config --global init.defaultBranch main",
        "Name new repositories' first branch main",
        "git config --global --unset init.defaultBranch",
    ),
    cmd(
        "setup",
        "git config --global pull.rebase true",
        "Rebase instead of merge when pulling",
        "git config --global --unset pull.rebase",
    ),
    cmd(
        "setup",
        "git config --list --show-origin",
        "Show every setting and the file it comes from",
        "",
    ),
    cmd(
        "setup",
        "git init",
        "Create a repository in the current folder",
        "rm -rf .git",
    ),
    cmd(
        "setup",
        "git clone <url> [folder]",
        "Copy a remote repository",
        "rm -rf <folder>",
    ),
    cmd(
        "basics",
        "git status -sb",
        "Short status with the branch and upstream",
        "",
    ),
    cmd(
        "basics",
        "git add <file>",
        "Stage a file",
        "git restore --staged <file>",
    ),
    cmd(
        "basics",
        "git add -p",
        "Stage changes hunk by hunk",
        "git restore --staged -p",
    ),
    cmd(
        "basics",
        "git commit -m \"message\"",
        "Commit staged changes",
        "git reset --soft HEAD~1",
    ),
    cmd(
        "basics",
        "git commit --amend",
        "Change the last commit's message or contents",
        "git reset --soft HEAD@{1}",
    ),
    cmd(
        "basics",
        "git rm --cached <file>",
        "Stop tracking a file but keep it on disk",
        "git add <file>",
    ),
    cmd(
        "basics",
        "git mv <old> <new>",
        "Rename a tracked file",
        "git mv <new> <old>",
    ),
    cmd(
        "basics",
        "git restore <file>",
        "Discard unstaged changes to a file",
        "Not recoverable unless the change was stashed or staged",
    ),
    cmd(
        "branches",
        "git switch -c <branch>",
        "Create a branch and switch to it",
        "git switch - && git branch -d <branch>",
    ),
    cmd(
        "branches",
        "git switch <branch>",
        "Switch to an existing branch",
        "git switch -",
    ),
    cmd(
        "branches",
        "git branch -m <new-name>",
        "Rename the current branch",
        "git branch -m <old-name>",
    ),
    cmd(
        "branches",
        "git branch -d <branch>",
        "Delete a merged branch",
        "git branch <branch> <sha-printed-on-delete>",
    ),
    cmd(
        "branches",
        "git branch -D <branch>",
        "Force-delete a branch",
        "git reflog, then git branch <branch> <sha>",
    ),
    cmd(
        "branches",
        "git branch -vv",
        "List branches with upstreams and last commits",
        "",
    ),
    cmd(
        "branches",
        "git merge <branch>",
        "Merge a branch into the current one",
        "git reset --merge ORIG_HEAD",
    ),
    cmd(
        "branches",
        "git merge --abort",
        "Give up a merge with conflicts",
        "",
    ),
    cmd(
        "branches",
        "git cherry-pick <sha>",
        "Copy one commit onto the current branch",
        "git reset --hard HEAD~1",
    ),
    cmd("remote", "git remote -v", "List remotes and their URLs", ""),
    cmd(
        "remote",
        "git remote add origin <url>",
        "Add a remote",
        "git remote remove origin",
    ),
    cmd(
        "remote",
        "git remote set-url origin <url>",
        "Change a remote's URL",
        "git remote set-url origin <old-url>",
    ),
    cmd(
        "remote",
        "git fetch --all --prune",
        "Download all remotes and drop deleted branches",
        "",
    ),
    cmd(
        "remote",
        "git pull --rebase",
        "Fetch and replay your commits on top",
        "git reset --hard ORIG_HEAD",
    ),
    cmd(
        "remote",
        "git push -u origin <branch>",
        "Push and set the upstream",
        "git push origin --delete <branch>",
    ),
    cmd(
        "remote",
        "git push --force-with-lease",
        "Force-push only if nobody else pushed meanwhile",
        "git push --force-with-lease origin <old-sha>:<branch>",
    ),
    cmd(
        "remote",
        "git push origin --delete <branch>",
        "Delete a remote branch",
        "git push origin <sha>:refs/heads/<branch>",
    ),
    cmd(
        "history",
        "git log --oneline --graph --decorate --all",
        "Compact graph of all branches",
        "",
    ),
    cmd(
        "history",
        "git log -p -- <file>",
        "History of one file with diffs",
        "",
    ),
    cmd(
        "history",
        "git log -S \"text\"",
        "Find commits that added or removed text",
        "",
    ),
    cmd(
        "history",
        "git log --author=\"Name\" --since=\"2 weeks ago\"",
        "Filter commits by author and date",
        "",
    ),
    cmd(
        "history",
        "git shortlog -sn",
        "Commit counts per author",
        "",
    ),
    cmd(
        "undo",
        "git reset --soft HEAD~1",
        "Undo the last commit, keep its changes staged",
        "git reset --soft HEAD@{1}",
    ),
    cmd(
        "undo",
        "git reset HEAD~1",
        "Undo the last commit, keep its changes unstaged",
        "git reset HEAD@{1}",
    ),
    cmd(
        "undo",
        "git reset --hard HEAD~1",
        "Throw away the last commit and its changes",
        "git reset --hard HEAD@{1}",
    ),
    cmd(
        "undo",
        "git revert <sha>",
        "Make a new commit that undoes an old one (safe on shared branches)",
        "git revert <revert-sha>",
    ),
    cmd(
        "undo",
        "git restore --source=<sha> <file>",
        "Bring a file back from an earlier commit",
        "git restore <file>",
    ),
    cmd(
        "undo",
        "git reflog",
        "List every position HEAD has been, to recover lost work",
        "",
    ),
    cmd(
        "undo",
        "git clean -fdn",
        "Preview deleting untracked files (drop -n to delete)",
        "Not recoverable; check with -n first",
    ),
    cmd(
        "undo",
        "git reset --hard origin/<branch>",
        "Make the local branch match the remote exactly",
        "git reset --hard HEAD@{1}",
    ),
    cmd(
        "stash",
        "git stash push -m \"message\"",
        "Shelve uncommitted changes",
        "git stash pop",
    ),
    cmd(
        "stash",
        "git stash push -u",
        "Shelve changes including untracked files",
        "git stash pop",
    ),
    cmd("stash", "git stash list", "List stashes", ""),
    cmd(
        "stash",
        "git stash pop",
        "Apply the latest stash and drop it",
        "git stash push",
    ),
    cmd(
        "stash",
        "git stash apply stash@{1}",
        "Apply a stash and keep it",
        "git restore .",
    ),
    cmd(
        "stash",
        "git stash drop stash@{0}",
        "Delete a stash",
        "git stash apply <sha-printed-on-drop>",
    ),
    cmd(
        "tags",
        "git tag -a v1.2.0 -m \"v1.2.0\"",
        "Create an annotated tag",
        "git tag -d v1.2.0",
    ),
    cmd(
        "tags",
        "git push origin v1.2.0",
        "Publish a tag",
        "git push origin --delete v1.2.0",
    ),
    cmd("tags", "git push --tags", "Publish every local tag", ""),
    cmd(
        "tags",
        "git tag -d v1.2.0",
        "Delete a local tag",
        "git tag v1.2.0 <sha>",
    ),
    cmd(
        "tags",
        "git describe --tags --abbrev=0",
        "Latest tag reachable from HEAD",
        "",
    ),
    cmd(
        "rebase",
        "git rebase main",
        "Replay the current branch on top of main",
        "git reset --hard ORIG_HEAD",
    ),
    cmd(
        "rebase",
        "git rebase -i HEAD~3",
        "Edit, squash or reorder the last three commits",
        "git reset --hard ORIG_HEAD",
    ),
    cmd(
        "rebase",
        "git rebase --continue",
        "Continue after fixing conflicts",
        "",
    ),
    cmd(
        "rebase",
        "git rebase --abort",
        "Cancel a rebase in progress",
        "",
    ),
    cmd(
        "rebase",
        "git commit --fixup <sha> && git rebase -i --autosquash main",
        "Fold a fix into an earlier commit",
        "git reset --hard ORIG_HEAD",
    ),
    cmd("inspect", "git diff", "Unstaged changes", ""),
    cmd("inspect", "git diff --staged", "Staged changes", ""),
    cmd(
        "inspect",
        "git diff main...HEAD",
        "Changes on this branch since it left main",
        "",
    ),
    cmd("inspect", "git show <sha>", "One commit with its diff", ""),
    cmd(
        "inspect",
        "git blame -L 10,20 <file>",
        "Who last changed lines 10 to 20",
        "",
    ),
    cmd(
        "inspect",
        "git bisect start && git bisect bad && git bisect good <sha>",
        "Binary-search for the commit that broke something",
        "git bisect reset",
    ),
    cmd(
        "inspect",
        "git grep -n \"text\"",
        "Search tracked files",
        "",
    ),
];

fn git_commands(args: &Args) -> Result<Output> {
    let query = args.opt_str("query").map(str::to_lowercase);
    let category = args.opt_str("category");
    let words: Vec<&str> = query
        .as_deref()
        .map(|q| q.split_whitespace().collect())
        .unwrap_or_default();
    let found: Vec<&GitCommand> = GIT
        .iter()
        .filter(|entry| category.is_none_or(|wanted| wanted == entry.category))
        .filter(|entry| {
            let haystack = format!(
                "{} {} {} {}",
                entry.category, entry.command, entry.description, entry.undo
            )
            .to_lowercase();
            words.iter().all(|word| haystack.contains(word))
        })
        .collect();
    if found.is_empty() {
        return Err(invalid("no git command matches; try a broader keyword"));
    }
    let mut text = String::new();
    let mut current = "";
    for entry in &found {
        if entry.category != current {
            let _ = writeln!(
                text,
                "{}[{}]",
                if current.is_empty() { "" } else { "\n" },
                entry.category
            );
            current = entry.category;
        }
        let _ = writeln!(text, "  {}\n      {}", entry.command, entry.description);
        if !entry.undo.is_empty() {
            let _ = writeln!(text, "      undo: {}", entry.undo);
        }
    }
    let items: Vec<Value> = found
        .iter()
        .map(|entry| {
            json!({
                "category": entry.category,
                "command": entry.command,
                "description": entry.description,
                "undo": if entry.undo.is_empty() { None } else { Some(entry.undo) },
            })
        })
        .collect();
    Ok(Output::with(
        text.trim_end().to_owned(),
        json!({ "count": items.len(), "commands": items }),
    ))
}

struct Template {
    name: &'static str,
    title: &'static str,
    lines: &'static [&'static str],
}

const TEMPLATES: &[Template] = &[
    Template {
        name: "node",
        title: "Node",
        lines: &[
            "node_modules/",
            "npm-debug.log*",
            "yarn-debug.log*",
            "yarn-error.log*",
            "pnpm-debug.log*",
            ".pnpm-store/",
            ".npm/",
            ".yarn/cache",
            ".yarn/install-state.gz",
            "*.tsbuildinfo",
            "coverage/",
            ".nyc_output/",
            "dist/",
            ".env",
            ".env.*",
            "!.env.example",
            ".eslintcache",
            ".turbo/",
        ],
    },
    Template {
        name: "python",
        title: "Python",
        lines: &[
            "__pycache__/",
            "*.py[cod]",
            "*$py.class",
            "*.so",
            ".venv/",
            "venv/",
            "env/",
            "build/",
            "dist/",
            "*.egg-info/",
            ".eggs/",
            ".pytest_cache/",
            ".mypy_cache/",
            ".ruff_cache/",
            ".tox/",
            ".coverage",
            "htmlcov/",
            ".ipynb_checkpoints/",
            ".env",
        ],
    },
    Template {
        name: "go",
        title: "Go",
        lines: &[
            "*.exe",
            "*.exe~",
            "*.dll",
            "*.so",
            "*.dylib",
            "*.test",
            "*.out",
            "vendor/",
            "go.work",
            "go.work.sum",
            "bin/",
        ],
    },
    Template {
        name: "rust",
        title: "Rust",
        lines: &["target/", "**/*.rs.bk", "*.pdb", "Cargo.lock.bak"],
    },
    Template {
        name: "java",
        title: "Java",
        lines: &[
            "*.class",
            "*.jar",
            "*.war",
            "*.ear",
            "*.log",
            "hs_err_pid*",
            "target/",
            "build/",
            ".gradle/",
            "out/",
            ".mvn/wrapper/maven-wrapper.jar",
        ],
    },
    Template {
        name: "kotlin",
        title: "Kotlin",
        lines: &[
            "*.class",
            "build/",
            ".gradle/",
            ".kotlin/",
            "out/",
            "local.properties",
        ],
    },
    Template {
        name: "android",
        title: "Android",
        lines: &[
            "*.apk",
            "*.aab",
            "*.ap_",
            "build/",
            ".gradle/",
            "local.properties",
            "captures/",
            ".externalNativeBuild/",
            ".cxx/",
            "*.jks",
            "*.keystore",
        ],
    },
    Template {
        name: "swift",
        title: "Swift and Xcode",
        lines: &[
            "xcuserdata/",
            "DerivedData/",
            "*.xcscmblueprint",
            "*.xccheckout",
            ".build/",
            ".swiftpm/",
            "Pods/",
            "Carthage/Build/",
            "*.ipa",
            "*.dSYM.zip",
            "*.dSYM",
        ],
    },
    Template {
        name: "nextjs",
        title: "Next.js",
        lines: &[
            "node_modules/",
            ".next/",
            "out/",
            "build/",
            "next-env.d.ts",
            ".vercel/",
            "*.tsbuildinfo",
            ".env*.local",
        ],
    },
    Template {
        name: "vite",
        title: "Vite",
        lines: &[
            "node_modules/",
            "dist/",
            "dist-ssr/",
            "*.local",
            ".vite/",
            "coverage/",
        ],
    },
    Template {
        name: "nuxt",
        title: "Nuxt",
        lines: &[
            "node_modules/",
            ".nuxt/",
            ".output/",
            ".data/",
            "dist/",
            ".env",
        ],
    },
    Template {
        name: "astro",
        title: "Astro",
        lines: &[
            "node_modules/",
            "dist/",
            ".astro/",
            ".env",
            ".env.production",
        ],
    },
    Template {
        name: "ruby",
        title: "Ruby and Rails",
        lines: &[
            "*.gem",
            ".bundle/",
            "vendor/bundle/",
            "log/*",
            "tmp/*",
            "storage/*",
            "public/assets/",
            "coverage/",
            ".byebug_history",
            "config/master.key",
        ],
    },
    Template {
        name: "php",
        title: "PHP and Laravel",
        lines: &[
            "vendor/",
            "composer.phar",
            ".phpunit.result.cache",
            "storage/*.key",
            ".env",
            "public/hot",
            "public/storage",
            "node_modules/",
        ],
    },
    Template {
        name: "dotnet",
        title: ".NET",
        lines: &[
            "bin/",
            "obj/",
            "*.user",
            "*.suo",
            ".vs/",
            "*.nupkg",
            "TestResults/",
            "*.rsuser",
        ],
    },
    Template {
        name: "unity",
        title: "Unity",
        lines: &[
            "[Ll]ibrary/",
            "[Tt]emp/",
            "[Oo]bj/",
            "[Bb]uild/",
            "[Bb]uilds/",
            "[Ll]ogs/",
            "[Uu]ser[Ss]ettings/",
            "*.csproj",
            "*.sln",
            "*.pidb",
            "*.booproj",
        ],
    },
    Template {
        name: "terraform",
        title: "Terraform",
        lines: &[
            ".terraform/",
            "*.tfstate",
            "*.tfstate.*",
            "crash.log",
            "*.tfvars",
            "*.tfvars.json",
            "override.tf",
            "override.tf.json",
            ".terraformrc",
            "terraform.rc",
        ],
    },
    Template {
        name: "docker",
        title: "Docker",
        lines: &[".docker/", "docker-compose.override.yml", "*.env"],
    },
    Template {
        name: "macos",
        title: "macOS",
        lines: &[
            ".DS_Store",
            ".AppleDouble",
            ".LSOverride",
            "._*",
            ".Spotlight-V100",
            ".Trashes",
            ".fseventsd",
            ".DocumentRevisions-V100",
            ".TemporaryItems",
        ],
    },
    Template {
        name: "windows",
        title: "Windows",
        lines: &[
            "Thumbs.db",
            "Thumbs.db:encryptable",
            "ehthumbs.db",
            "Desktop.ini",
            "$RECYCLE.BIN/",
            "*.lnk",
            "*.stackdump",
        ],
    },
    Template {
        name: "linux",
        title: "Linux",
        lines: &["*~", ".fuse_hidden*", ".directory", ".Trash-*", ".nfs*"],
    },
    Template {
        name: "jetbrains",
        title: "JetBrains IDEs",
        lines: &[".idea/", "*.iml", "*.iws", "*.ipr", "out/", ".fleet/"],
    },
    Template {
        name: "vscode",
        title: "VS Code",
        lines: &[
            ".vscode/*",
            "!.vscode/settings.json",
            "!.vscode/tasks.json",
            "!.vscode/launch.json",
            "!.vscode/extensions.json",
            "*.code-workspace",
            ".history/",
        ],
    },
    Template {
        name: "vim",
        title: "Vim",
        lines: &["*.swp", "*.swo", "*~", "Session.vim", ".netrwhist", "tags"],
    },
    Template {
        name: "logs",
        title: "Logs",
        lines: &["logs/", "*.log", "*.pid", "*.seed"],
    },
    Template {
        name: "secrets",
        title: "Secrets",
        lines: &[
            ".env",
            ".env.*",
            "!.env.example",
            "*.pem",
            "*.key",
            "*.p12",
            "*.pfx",
            "secrets.*",
            "credentials.json",
        ],
    },
];

fn template(name: &str) -> Option<&'static Template> {
    let wanted = name.trim().to_lowercase().replace(['.', ' ', '_'], "");
    let alias = match wanted.as_str() {
        "javascript" | "typescript" | "npm" | "yarn" | "pnpm" | "bun" => "node",
        "next" => "nextjs",
        "react" => "vite",
        "mac" | "osx" => "macos",
        "win" => "windows",
        "intellij" | "idea" | "pycharm" | "webstorm" | "goland" | "rider" | "clion" => "jetbrains",
        "visualstudiocode" | "code" => "vscode",
        "golang" => "go",
        "csharp" | "net" | "aspnet" => "dotnet",
        "rails" => "ruby",
        "laravel" => "php",
        "ios" | "xcode" => "swift",
        "env" => "secrets",
        other => other,
    };
    TEMPLATES.iter().find(|entry| entry.name == alias)
}

fn gitignore(args: &Args) -> Result<Output> {
    let names = args.strings("templates");
    if names.is_empty() {
        let mut text = String::from("Templates:\n");
        for entry in TEMPLATES {
            let _ = writeln!(text, "  {:<10} {}", entry.name, entry.title);
        }
        let items: Vec<Value> = TEMPLATES
            .iter()
            .map(|entry| json!({ "name": entry.name, "title": entry.title }))
            .collect();
        return Ok(Output::with(text, json!({ "templates": items })));
    }
    let mut seen = HashSet::new();
    let mut sections = Vec::new();
    let mut used = Vec::new();
    for name in &names {
        let entry = template(name).ok_or_else(|| {
            invalid(format!(
                "unknown template `{name}`; available: {}",
                TEMPLATES
                    .iter()
                    .map(|entry| entry.name)
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        })?;
        if used.contains(&entry.name) {
            continue;
        }
        used.push(entry.name);
        let fresh: Vec<&str> = entry
            .lines
            .iter()
            .copied()
            .filter(|line| seen.insert((*line).to_owned()))
            .collect();
        if !fresh.is_empty() {
            sections.push(format!("# {}\n{}", entry.title, fresh.join("\n")));
        }
    }
    let extra: Vec<String> = args
        .strings("extra")
        .into_iter()
        .map(|line| line.trim().to_owned())
        .filter(|line| !line.is_empty() && seen.insert(line.clone()))
        .collect();
    if !extra.is_empty() {
        sections.push(format!("# Project\n{}", extra.join("\n")));
    }
    let result = format!("{}\n", sections.join("\n\n"));
    Ok(Output::with(
        result.clone(),
        json!({ "result": result, "templates": used, "patterns": seen.len() }),
    ))
}

fn validate_commit(message: &str) -> Value {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let mut lines = message.lines();
    let header = lines.next().unwrap_or_default().trim_end();
    let rest: Vec<&str> = lines.collect();
    let re = Regex::new(
        r"^(?<type>[A-Za-z]+)(?:\((?<scope>[^()\r\n]*)\))?(?<bang>!)?: (?<description>.*)$",
    )
    .ok();
    let caps = re.as_ref().and_then(|re| re.captures(header));
    let (kind, scope, bang, description) = if let Some(caps) = &caps {
        (
            caps.name("type").map(|m| m.as_str()),
            caps.name("scope").map(|m| m.as_str()),
            caps.name("bang").is_some(),
            caps.name("description").map_or("", |m| m.as_str()),
        )
    } else {
        errors.push(
            "the header must look like `type(scope): description` or `type: description`"
                .to_owned(),
        );
        (None, None, false, "")
    };
    if let Some(kind) = kind {
        if kind != kind.to_lowercase() {
            warnings.push(format!("type `{kind}` should be lowercase"));
        }
        if !COMMIT_TYPES.contains(&kind.to_lowercase().as_str()) {
            warnings.push(format!(
                "type `{kind}` is not one of {}",
                COMMIT_TYPES.join(", ")
            ));
        }
    }
    if scope == Some("") {
        errors.push("the scope in parentheses is empty".to_owned());
    }
    if caps.is_some() {
        if description.trim().is_empty() {
            errors.push("the description after `: ` is empty".to_owned());
        } else {
            if description.ends_with('.') {
                warnings.push("the description should not end with a period".to_owned());
            }
            if description.chars().next().is_some_and(char::is_uppercase) {
                warnings.push("the description usually starts with a lowercase letter".to_owned());
            }
        }
    }
    let length = header.chars().count();
    if length > 100 {
        errors.push(format!(
            "the header is {length} characters; keep it under 100 (72 is ideal)"
        ));
    } else if length > 72 {
        warnings.push(format!(
            "the header is {length} characters; 72 or fewer is ideal"
        ));
    }
    if rest.first().is_some_and(|line| !line.trim().is_empty()) {
        errors.push("leave a blank line between the header and the body".to_owned());
    }
    let footer_re = Regex::new(r"^(?:BREAKING CHANGE|BREAKING-CHANGE|[A-Za-z-]+)(?:: | #)").ok();
    let footers: Vec<&str> = rest
        .iter()
        .rev()
        .take_while(|line| !line.trim().is_empty())
        .filter(|line| footer_re.as_ref().is_some_and(|re| re.is_match(line)))
        .copied()
        .collect();
    let breaking_footer = rest
        .iter()
        .any(|line| line.starts_with("BREAKING CHANGE: ") || line.starts_with("BREAKING-CHANGE: "));
    let body: Vec<&str> = rest.iter().skip(1).copied().collect();
    json!({
        "valid": errors.is_empty(),
        "errors": errors,
        "warnings": warnings,
        "type": kind,
        "scope": scope.filter(|scope| !scope.is_empty()),
        "description": description,
        "breaking": bang || breaking_footer,
        "body": body.join("\n").trim().to_owned(),
        "footers": footers.into_iter().rev().collect::<Vec<_>>(),
    })
}

fn conventional_commit(args: &Args) -> Result<Output> {
    if let Some(message) = args.opt_str("message") {
        let report = validate_commit(message);
        let mut text = if report["valid"] == true {
            "Valid Conventional Commit".to_owned()
        } else {
            "Not a valid Conventional Commit".to_owned()
        };
        for error in report["errors"].as_array().into_iter().flatten() {
            let _ = write!(text, "\nerror: {}", error.as_str().unwrap_or_default());
        }
        for warning in report["warnings"].as_array().into_iter().flatten() {
            let _ = write!(text, "\nwarning: {}", warning.as_str().unwrap_or_default());
        }
        return Ok(Output::with(text, report));
    }
    let kind = args.opt_str("type").ok_or_else(|| {
        invalid("pass `message` to validate, or `type` and `description` to build one")
    })?;
    let description = args
        .opt_str("description")
        .ok_or_else(|| invalid("building a commit message needs `description`"))?
        .trim()
        .trim_end_matches('.');
    let scope = args
        .opt_str("scope")
        .map(|scope| format!("({})", scope.trim()))
        .unwrap_or_default();
    let breaking = args.bool("breaking") || args.has("breaking_note");
    let mut message = format!(
        "{kind}{scope}{}: {description}",
        if breaking { "!" } else { "" }
    );
    if let Some(body) = args.opt_str("body") {
        let _ = write!(message, "\n\n{}", body.trim());
    }
    let mut footers: Vec<String> = Vec::new();
    if let Some(note) = args.opt_str("breaking_note") {
        footers.push(format!("BREAKING CHANGE: {}", note.trim()));
    }
    footers.extend(
        args.strings("footers")
            .into_iter()
            .map(|footer| footer.trim().to_owned())
            .filter(|footer| !footer.is_empty()),
    );
    if !footers.is_empty() {
        let _ = write!(message, "\n\n{}", footers.join("\n"));
    }
    let report = validate_commit(&message);
    let mut data = json!({ "message": message, "warnings": report["warnings"] });
    if let Some(object) = data.as_object_mut() {
        drop(object.insert("valid".to_owned(), report["valid"].clone()));
    }
    Ok(Output::with(message, data))
}

fn git_branch_name(args: &Args) -> Result<Output> {
    let separator = args.str("separator")?;
    let max = args.usize("max_length")?;
    let kind = args.str("type")?;
    let prefix = if kind == "none" {
        String::new()
    } else {
        format!("{kind}/")
    };
    let ticket = args.opt_str("ticket").map(|ticket| {
        ticket
            .trim()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect::<String>()
            .to_uppercase()
    });
    let slug = super::super::text::slugify(args.str("title")?, separator);
    if slug.is_empty() && ticket.is_none() {
        return Err(invalid(
            "`title` has no letters or digits to build a branch name from",
        ));
    }
    let head = match &ticket {
        Some(ticket) if !slug.is_empty() => format!("{prefix}{ticket}{separator}"),
        Some(ticket) => format!("{prefix}{ticket}"),
        None => prefix,
    };
    let room = max.saturating_sub(head.chars().count());
    let mut body = String::new();
    for word in slug.split(separator) {
        let candidate = if body.is_empty() {
            word.to_owned()
        } else {
            format!("{body}{separator}{word}")
        };
        if candidate.chars().count() > room {
            break;
        }
        body = candidate;
    }
    if body.is_empty() && !slug.is_empty() {
        slug.chars()
            .take(room)
            .collect::<String>()
            .trim_end_matches(separator)
            .clone_into(&mut body);
    }
    let name = format!("{head}{body}")
        .trim_end_matches(separator)
        .to_owned();
    Ok(Output::with(
        name.clone(),
        json!({ "branch": name, "command": format!("git switch -c {name}") }),
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::Map;

    use super::*;
    use crate::spec::validate;

    fn run(name: &str, args: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn searches_git_commands() {
        let out = run("git-commands", json!({ "query": "undo last commit" })).unwrap();
        assert!(out.data["count"].as_u64().unwrap() >= 2);
        let out = run("git-commands", json!({ "category": "stash" })).unwrap();
        assert!(
            out.data["commands"]
                .as_array()
                .unwrap()
                .iter()
                .all(|c| c["category"] == "stash")
        );
        assert!(run("git-commands", json!({ "query": "zzzz" })).is_err());
    }

    #[test]
    fn builds_gitignore() {
        let out = run("gitignore", json!({ "templates": ["node", "nextjs", "macOS"], "extra": ["*.local.db", ".DS_Store"] })).unwrap();
        let text = out.text;
        assert!(text.starts_with("# Node\nnode_modules/\n"));
        assert_eq!(text.matches("node_modules/").count(), 1);
        assert_eq!(text.matches(".DS_Store").count(), 1);
        assert!(text.contains("# Next.js\n.next/"));
        assert!(text.ends_with("# Project\n*.local.db\n"));
        assert!(run("gitignore", json!({ "templates": ["cobol"] })).is_err());
        let list = run("gitignore", json!({})).unwrap();
        assert!(list.data["templates"].as_array().unwrap().len() >= 20);
    }

    #[test]
    fn builds_and_validates_commits() {
        let out = run(
            "conventional-commit",
            json!({ "type": "feat", "scope": "api", "description": "add paging.", "body": "Adds cursors.", "breaking_note": "page param removed", "footers": ["Refs: #12"] }),
        )
        .unwrap();
        assert_eq!(
            out.text,
            "feat(api)!: add paging\n\nAdds cursors.\n\nBREAKING CHANGE: page param removed\nRefs: #12"
        );
        assert_eq!(out.data["valid"], true);
        let out = run("conventional-commit", json!({ "message": out.text })).unwrap();
        assert_eq!(out.data["breaking"], true);
        assert_eq!(out.data["scope"], "api");
        assert_eq!(
            out.data["footers"],
            json!(["BREAKING CHANGE: page param removed", "Refs: #12"])
        );
        let out = run(
            "conventional-commit",
            json!({ "message": "Added stuff\nmore" }),
        )
        .unwrap();
        assert_eq!(out.data["valid"], false);
        let out = run(
            "conventional-commit",
            json!({ "message": "fix: Handle nulls." }),
        )
        .unwrap();
        assert_eq!(out.data["valid"], true);
        assert_eq!(out.data["warnings"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn names_branches() {
        let out = run(
            "git-branch-name",
            json!({ "title": "Add OAuth login (Google & GitHub)!", "ticket": "abc-12" }),
        )
        .unwrap();
        assert_eq!(out.text, "feature/ABC-12-add-oauth-login-google-github");
        let out = run("git-branch-name", json!({ "title": "Fix crash when the user uploads a very large file over a slow network", "type": "fix", "max_length": 30 })).unwrap();
        assert_eq!(out.text, "fix/fix-crash-when-the-user");
        assert!(out.text.len() <= 30);
    }

    #[test]
    fn branch_names_handle_unicode_and_limits() {
        let out = run(
            "git-branch-name",
            json!({ "title": "Ünïcödé ñame façade", "type": "none" }),
        )
        .unwrap();
        assert_eq!(out.text, "unicode-name-facade");
        assert_eq!(out.data["command"], "git switch -c unicode-name-facade");
        let out = run(
            "git-branch-name",
            json!({ "title": "!!!", "ticket": "abc-1" }),
        )
        .unwrap();
        assert_eq!(out.text, "feature/ABC-1");
        let out = run(
            "git-branch-name",
            json!({ "title": "Add dark mode", "separator": "_", "type": "chore" }),
        )
        .unwrap();
        assert_eq!(out.text, "chore/add_dark_mode");
        let out = run(
            "git-branch-name",
            json!({ "title": "Supercalifragilisticexpialidocious", "type": "none", "max_length": 10 }),
        )
        .unwrap();
        assert_eq!(out.text, "supercalif");
        let error = run("git-branch-name", json!({ "title": "🚀🚀" })).unwrap_err();
        assert!(error.downcast_ref::<crate::spec::Invalid>().is_some());
    }

    #[test]
    fn commit_validation_edges() {
        let out = run("conventional-commit", json!({ "message": "feat()!: x" })).unwrap();
        assert_eq!(out.data["valid"], false);
        assert_eq!(out.data["breaking"], true);
        let out = run(
            "conventional-commit",
            json!({ "message": format!("fix: {}", "a".repeat(120)) }),
        )
        .unwrap();
        assert_eq!(out.data["valid"], false);
        let out = run(
            "conventional-commit",
            json!({ "message": format!("fix: {}", "a".repeat(70)) }),
        )
        .unwrap();
        assert_eq!(out.data["valid"], true);
        assert_eq!(
            out.data["warnings"],
            json!(["the header is 75 characters; 72 or fewer is ideal"])
        );
        let out = run(
            "conventional-commit",
            json!({ "message": "Feat(ui): add ünïcode\r\n\r\nBody line\r\n\r\nRefs: #9" }),
        )
        .unwrap();
        assert_eq!(out.data["valid"], true);
        assert_eq!(out.data["type"], "Feat");
        assert_eq!(out.data["footers"], json!(["Refs: #9"]));
        assert_eq!(out.data["warnings"][0], "type `Feat` should be lowercase");
        let out = run(
            "conventional-commit",
            json!({ "message": "chore: bump\nno blank line" }),
        )
        .unwrap();
        assert_eq!(
            out.data["errors"],
            json!(["leave a blank line between the header and the body"])
        );
        assert!(run("conventional-commit", json!({ "type": "feat" })).is_err());
        assert!(run("conventional-commit", json!({})).is_err());
        let out = run(
            "conventional-commit",
            json!({ "type": "docs", "description": "fix typo", "breaking": true }),
        )
        .unwrap();
        assert_eq!(out.text, "docs!: fix typo");
    }

    #[test]
    fn gitignore_aliases_and_dedup() {
        let out = run(
            "gitignore",
            json!({ "templates": ["typescript", "node", "osx", "IntelliJ"] }),
        )
        .unwrap();
        assert_eq!(out.data["templates"], json!(["node", "macos", "jetbrains"]));
        assert_eq!(out.text.matches("# Node").count(), 1);
        let out = run(
            "gitignore",
            json!({ "templates": ["rust"], "extra": ["  ", "target/", "*.log"] }),
        )
        .unwrap();
        assert!(out.text.ends_with("# Project\n*.log\n"));
        assert_eq!(out.text.matches("target/").count(), 1);
        let out = run(
            "git-commands",
            json!({ "query": "UNDO", "category": "undo" }),
        )
        .unwrap();
        assert!(out.data["count"].as_u64().unwrap() >= 1);
    }
}
