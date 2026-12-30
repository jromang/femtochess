//! `cargo xtask`: the repository's checks behind one command.
//!
//! The workflows call these same subcommands, so that what passes here passes there. On a
//! developer's machine every cargo command runs with two jobs, inside a memory limit where systemd
//! offers one: building the emulators otherwise exhausts a small machine.

mod bench;
mod catalogue;
mod coverage;
mod data;
mod fuzz;
mod hardware;
mod layers;
mod locks;
mod manifests;
mod mutants;
mod ratchet;
mod sources;

use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, ExitStatus};

/// What a check returns: nothing, or what is wrong and how to put it right.
type Outcome = Result<()>;

const USAGE: &str = "\
cargo xtask <command>

  ci                the whole of what the workflow checks
  fmt               the formatting of the four workspaces
  policy            the lints reach every crate, the host and the board use the same versions,
                    the crates depend downwards, no `unsafe` strays, files and threads go
                    through the platform, the vintage machines' tables are their manifest's, and
                    the ratcheted counts have not moved
  policy --update   store today's counts
  generate          write the vintage machines' tables from their manifest, catalogue/
  clippy            the lints, warnings denied; the fuzz targets' too
  test              the tests that need no external data, those of the code that the vintage
                    machines' JITs emit included, and the documentation's
  data              fetch the data that some tests need and that anyone may download (600 MB)
  test --data       the tests that need that data
  test --full       every test, those of the vintage machines' ROMs included; fails without them
  fuzz [TARGET] [--seconds N]
                    feed the readers of outside data with anything, a minute each unless told
                    (needs cargo-fuzz)
  coverage          how much of each crate the tests that need no external data run, which may not
                    fall under crates/xtask/coverage.txt (needs cargo-llvm-cov)
  coverage --update raise the floors to today's figures
  mutants --since REVISION | -p CRATE…
                    change the code that has changed since a revision, or that of a crate, one place
                    at a time, and list what no test notices (needs cargo-mutants)
  bench [--data | --full] [--record NAME]
                    count the instructions of the processor cores, the network kernels and the views,
                    and with more, of the engines and the vintage machines; keep them in
                    docs/measurements/releases/ (needs Valgrind)
  bench --compare OLD NEW
                    two records, side by side
  doc               the API documentation, warnings denied
  features          every feature on its own
  web               FemtoChess Web in a browser, served by the application (needs Playwright's
                    Chromium)
  scripts           the JavaScript, Python and shell tools, the workflows, every file's licence
  book              the documentation's pages and their links
  parts             the lints and tests of the emulator's parts
  firmware          the firmware's lints; the first time, it fetches ESP-IDF (7 GB)
  deps              the dependencies' licences, sources and advisories, and the unused ones

FEMTOCHESS_JOBS and FEMTOCHESS_MEMORY change the limits of a local build (2 and 5G).";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let Some(root) = root() else {
        eprintln!("xtask: not in the repository");
        return ExitCode::FAILURE;
    };
    let run = Runner::new(root);
    let outcome = match args.as_slice() {
        ["ci"] => ci(&run),
        ["fmt"] => fmt(&run),
        ["policy"] => policy(&run, false),
        ["policy", "--update"] => policy(&run, true),
        ["generate"] => catalogue::generate(&run.root),
        ["clippy"] => clippy(&run),
        ["data"] => data::fetch(&run.root),
        ["test"] => test(&run, Tests::Hermetic),
        ["test", "--data"] => test(&run, Tests::Data),
        ["test", "--full"] => test(&run, Tests::Full),
        ["fuzz", rest @ ..] => fuzz::run(&run, rest),
        ["coverage"] => coverage::run(&run, false),
        ["coverage", "--update"] => coverage::run(&run, true),
        ["mutants", rest @ ..] => mutants::run(&run, rest),
        ["bench", rest @ ..] => bench::run(&run, rest),
        ["doc"] => doc(&run),
        ["features"] => features(&run),
        ["web"] => web(&run),
        ["scripts"] => scripts(&run),
        ["book"] => book(&run),
        ["parts"] => parts(&run),
        ["firmware"] => firmware(&run),
        ["deps"] => deps(&run),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("\nxtask: {problem:#}");
            ExitCode::FAILURE
        }
    }
}

/// The repository's root, two folders above this crate.
fn root() -> Option<PathBuf> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map(Path::to_path_buf)
}

fn ci(run: &Runner) -> Outcome {
    fmt(run)?;
    policy(run, false)?;
    scripts(run)?;
    book(run)?;
    deps(run)?;
    clippy(run)?;
    test(run, Tests::Hermetic)?;
    doc(run)?;
    features(run)?;
    parts(run)?;
    web(run)
}

fn fmt(run: &Runner) -> Outcome {
    for workspace in manifests::WORKSPACES {
        run.tool(workspace, "cargo", &["fmt", "--all", "--", "--check"])?;
    }
    Ok(())
}

fn policy(run: &Runner, update: bool) -> Outcome {
    let files = sources::tracked(&run.root)?;
    manifests::check(&run.root, &files)?;
    locks::check(&run.root)?;
    layers::check(&run.root, &files)?;
    sources::check_unsafe(&run.root, &files)?;
    hardware::check(&run.root, &files)?;
    catalogue::check(&run.root)?;
    ratchet::check(&run.root, &files, update)
}

fn clippy(run: &Runner) -> Outcome {
    let workspace = "clippy --locked --workspace --all-targets -- -D warnings";
    run.cargo(&workspace.split(' ').collect::<Vec<_>>())?;
    let mut jits = vec!["clippy", "--locked", "--all-targets"];
    jits.extend(JITS);
    jits.extend(["--", "-D", "warnings"]);
    run.cargo(&jits)?;
    // In the main workspace's folder: most of what the targets depend on is built already.
    run.cargo_in(
        "fuzz",
        "clippy --locked --all-targets --target-dir ../target -- -D warnings",
    )
}

/// The vintage machines' JITs, each entry of their code checked. They are features that only the
/// firmware turns on: the simulator has none of this code, and the workspace's tests neither.
const JITS: [&str; 6] = [
    "-p",
    "femtochess-retro-cpu",
    "-p",
    "femtochess-retro",
    "--features",
    "jit-check",
];

/// The same as the firmware has them. Their code is not the same: it does not count what it runs.
const BOARD_JITS: &str = "jit-words";

/// The tests that exist with [`JITS`] alone: the modules of the JITs and what they share.
const JIT_TESTS: &str = "(test(/(^|::)(jit68k|jit|h8_jit|rv32)::/) | binary(berlin_jit))";

/// Which tests to run. One that needs external data is ignored by default and fails without it;
/// one named `measure_…` times something or searches for a position, and is run by hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tests {
    /// Those that need nothing from outside the repository.
    Hermetic,
    /// Those that need what `cargo xtask data` fetches.
    Data,
    /// All of them.
    Full,
}

/// The packages whose ignored tests need the fetched data and nothing else, and the application's.
const DATA_PACKAGES: &str = "package(femtochess-audio) | package(femtochess-gaia) \
    | package(femtochess-m68k) | package(femtochess-maia3) | package(femtochess-rv32-sim) \
    | package(femtochess-tablebase) | (package(femtochess-retro-cpu) & test(/::conformance::/)) \
    | test(the_engines_move_is_heard) | test(web_comparison_memory)";

fn test(run: &Runner, tests: Tests) -> Outcome {
    let measures = "test(/(^|::)measure_[a-z0-9_]+$/)";
    let mut nextest = vec![
        "nextest",
        "run",
        "--locked",
        "--workspace",
        "--no-fail-fast",
    ];
    let filter = match tests {
        Tests::Hermetic => String::new(),
        Tests::Data => format!("({DATA_PACKAGES}) & not {measures}"),
        Tests::Full => format!("not {measures}"),
    };
    match tests {
        Tests::Hermetic => {}
        Tests::Data => nextest.extend(["--run-ignored", "only", "-E", &filter]),
        Tests::Full => nextest.extend(["--run-ignored", "all", "-E", &filter]),
    }
    run.cargo(&nextest)?;
    if tests == Tests::Data {
        return Ok(());
    }
    jit(run, tests, measures)?;
    run.cargo(&["test", "--locked", "--workspace", "--doc"])
}

/// Runs the code that the JITs emit, on an interpreter of the board's instructions.
fn jit(run: &Runner, tests: Tests, measures: &str) -> Outcome {
    let mut nextest = vec!["nextest", "run", "--locked", "--no-fail-fast"];
    nextest.extend(["--lib", "--test", "berlin_jit"]);
    nextest.extend(JITS);
    let filter = format!("{JIT_TESTS} & not {measures}");
    nextest.extend(["-E", &filter]);
    if tests == Tests::Full {
        nextest.extend(["--run-ignored", "all"]);
    }
    run.cargo(&nextest)?;
    // The words that the board's own build emits.
    let mut words = vec!["nextest", "run", "--locked", "--no-fail-fast", "--lib"];
    words.extend(["-p", "femtochess-retro-cpu", "-p", "femtochess-retro"]);
    words.extend(["--features", BOARD_JITS]);
    words.extend(["-E", "test(/(opcodes|jit::words)::/)"]);
    if tests == Tests::Full {
        words.extend(["--run-ignored", "all"]);
    }
    run.cargo(&words)
}

fn doc(run: &Runner) -> Outcome {
    run.cargo_with(
        &[
            "doc",
            "--locked",
            "--workspace",
            "--no-deps",
            "--document-private-items",
            "--keep-going",
        ],
        // For whoever works on the code: private items are documented, so links to them are welcome.
        &[(
            "RUSTDOCFLAGS",
            "-D warnings -A rustdoc::private_intra_doc_links",
        )],
    )
}

fn features(run: &Runner) -> Outcome {
    // `m68k-p4` and `bench-waits` hold code for the board's chip alone, and crates/ui without its
    // default feature is built with the firmware.
    run.cargo(&[
        "hack",
        "check",
        "--locked",
        "--each-feature",
        "--exclude-features",
        "m68k-p4,bench-waits",
        "-p",
        "femtochess-retro",
        "-p",
        "femtochess-retro-cpu",
        "-p",
        "femtochess-romset",
        "-p",
        "femtochess-sdpack",
        "-p",
        "femtochess-m68k",
    ])?;
    // The simulator as Windows and macOS have it, with the card's files inside: nothing else
    // compiles it here.
    run.tool(".", "python3", &["tools/desktop/assets.py", "--stand-ins"])?;
    let desktop = "check --locked -p femtochess-sim --all-targets --features desktop-bundle";
    run.cargo(&desktop.split(' ').collect::<Vec<_>>())
}

fn scripts(run: &Runner) -> Outcome {
    // What checks the Web page's scripts, at the versions of its lock. No package runs a script of
    // its own.
    let npm = |args: &str| run.tool("tools/web", "npm", &args.split(' ').collect::<Vec<_>>());
    npm("ci --ignore-scripts --no-audit --no-fund")?;
    for check in ["lint", "types", "generated"] {
        npm(&format!("run --silent {check}"))?;
    }
    for suite in [
        "tools/web/test.mjs",
        "tools/web/speech.test.mjs",
        "tools/web/page.test.mjs",
        "tools/web/scoresheet.test.mjs",
        "tools/web/inventory.test.mjs",
        "tools/installer/test.mjs",
        "tools/installer/voice/test.mjs",
    ] {
        run.tool(".", "node", &["--test", suite])?;
    }
    run.tool(".", "uv", &["lock", "--check"])?;
    let files = sources::tracked(&run.root)?;
    // A script with packages of its own has its lock beside it.
    for script in files.iter().filter_map(|file| file.strip_suffix(".lock")) {
        if has_extension(script, "py") {
            run.tool(".", "uv", &["lock", "--check", "--script", script])?;
        }
    }
    for check in ["ruff format --check", "ruff check", "ty check", "pytest -q"] {
        let args = format!("run --quiet --locked {check}");
        run.tool(".", "uv", &args.split(' ').collect::<Vec<_>>())?;
    }
    run.tool(
        ".",
        "python3",
        &["tools/voice-commands/guides.py", "--check"],
    )?;

    let shell: Vec<&str> = files
        .iter()
        .map(String::as_str)
        .filter(|f| has_extension(f, "sh"))
        .collect();
    let mut shellcheck = vec!["--severity=warning"];
    shellcheck.extend(shell);
    run.python("shellcheck-py==0.12.0.1", "shellcheck", &shellcheck)?;
    run.python("actionlint-py==1.7.12.25", "actionlint", &[])?;
    run.python(
        "zizmor==1.33.1",
        "zizmor",
        &["--offline", "--quiet", ".github"],
    )?;
    run.python("reuse==6.3.0", "reuse", &["lint", "--quiet"])
}

/// The page's smoke test: a real browser, and the application on hardware in memory.
fn web(run: &Runner) -> Outcome {
    run.cargo(&[
        "build",
        "--locked",
        "-p",
        "femtochess-app",
        "--example",
        "web_fixture",
    ])?;
    let args = ["run", "--locked", "tools/web/smoke.py"];
    let device = run.root.join("target/debug/examples/web_fixture");
    let mut smoke = Command::new("uv");
    smoke.args(args).env("WEB_FIXTURE_BINARY", device);
    run.finish(&mut smoke, ".", "uv", &args)
}

fn book(run: &Runner) -> Outcome {
    run.tool(".", "mdbook", &["build", "docs"])?;
    // A link to our own main branch is checked against this tree.
    let ours = format!(
        "https://github.com/jromang/femtochess/(blob|tree)/main/(.*) file://{}/$2",
        run.root.display()
    );
    let files = sources::tracked(&run.root)?;
    let pages = files.iter().map(String::as_str);
    let mut lychee = vec![
        "--offline",
        "--no-progress",
        "--include-fragments=anchor-only",
    ];
    lychee.extend(["--remap", &ours, "--exclude-path", "404.html"]);
    lychee.extend(pages.filter(|file| has_extension(file, "md")));
    lychee.push("target/book");
    run.tool(".", "lychee", &lychee)
}

fn parts(run: &Runner) -> Outcome {
    let folder = "tools/esp-emu/parts";
    let clippy = "clippy --locked --workspace --all-targets -- -D warnings";
    run.cargo_in(folder, clippy)?;
    run.cargo_in(folder, "test --locked --workspace")
}

fn firmware(run: &Runner) -> Outcome {
    run.cargo_in("boards/corep4x", "clippy --locked -- -D warnings")?;
    // The diagnostics' and the emulator's builds, which nobody makes every day.
    run.cargo_in("boards/corep4x", "check --locked --features pie-check,emu")
}

fn deps(run: &Runner) -> Outcome {
    run.tool(".", "cargo", &["deny", "--locked", "check"])?;
    run.tool(".", "cargo", &["shear", "--locked"])
}

fn has_extension(path: &str, extension: &str) -> bool {
    Path::new(path).extension().is_some_and(|e| e == extension)
}

/// Runs the tools from the repository, and cargo's builds within the machine's limits.
#[derive(Debug)]
struct Runner {
    root: PathBuf,
    /// `None` in CI, whose runners are ours alone.
    limits: Option<Limits>,
}

#[derive(Debug)]
struct Limits {
    jobs: String,
    memory: String,
}

impl Runner {
    fn new(root: PathBuf) -> Self {
        let or = |name: &str, default: &str| std::env::var(name).unwrap_or_else(|_| default.into());
        let limits = std::env::var_os("CI").is_none().then(|| Limits {
            jobs: or("FEMTOCHESS_JOBS", "2"),
            memory: or("FEMTOCHESS_MEMORY", "5G"),
        });
        Self { root, limits }
    }

    /// A build of the main workspace.
    fn cargo(&self, args: &[&str]) -> Outcome {
        self.build(".", args, &[])
    }

    fn cargo_with(&self, args: &[&str], env: &[(&str, &str)]) -> Outcome {
        self.build(".", args, env)
    }

    /// A build of the workspace in `folder`.
    fn cargo_in(&self, folder: &str, args: &str) -> Outcome {
        let args: Vec<&str> = args.split(' ').collect();
        self.cargo_args_in(folder, &args)
    }

    fn cargo_args_in(&self, folder: &str, args: &[&str]) -> Outcome {
        self.build(folder, args, &[])
    }

    fn build(&self, folder: &str, args: &[&str], env: &[(&str, &str)]) -> Outcome {
        let mut command = self.limited(env);
        self.finish(command.args(args), folder, "cargo", args)
    }

    /// A cargo command on the main workspace whose way of failing says something.
    fn cargo_status(&self, args: &[&str], env: &[(&str, &str)]) -> Result<ExitStatus> {
        self.status(self.limited(env).args(args), ".", "cargo", args)
    }

    /// Cargo, within the machine's limits.
    fn limited(&self, env: &[(&str, &str)]) -> Command {
        let mut command = match &self.limits {
            Some(limits) if has_systemd() => {
                let mut command = Command::new("systemd-run");
                command.args(["--user", "--scope", "--quiet", "-p"]);
                command.arg(format!("MemoryMax={}", limits.memory));
                command.args(["-p", "MemorySwapMax=512M", "cargo"]);
                command
            }
            _ => Command::new("cargo"),
        };
        if let Some(limits) = &self.limits {
            command.env("CARGO_BUILD_JOBS", &limits.jobs);
            command.env("CARGO_INCREMENTAL", "0");
        }
        command.envs(env.iter().copied());
        command
    }

    /// A tool from PyPI at a pinned version, which uv fetches.
    fn python(&self, package: &str, name: &str, args: &[&str]) -> Outcome {
        let mut all = vec!["tool", "run", "--quiet", "--from", package, name];
        all.extend(args);
        self.tool(".", "uv", &all)
    }

    fn tool(&self, folder: &str, name: &str, args: &[&str]) -> Outcome {
        self.finish(Command::new(name).args(args), folder, name, args)
    }

    fn finish(&self, command: &mut Command, folder: &str, name: &str, args: &[&str]) -> Outcome {
        let status = self.status(command, folder, name, args)?;
        if status.success() {
            return Ok(());
        }
        bail!("`{name} {}` in {folder}: {status}", args.join(" "))
    }

    fn status(
        &self,
        command: &mut Command,
        folder: &str,
        name: &str,
        args: &[&str],
    ) -> Result<ExitStatus> {
        eprintln!("\n> {name} {}", args.join(" "));
        if folder != "." {
            // Rustup tells `cargo xtask`'s children to keep the root's toolchain: the board's
            // workspace names its own.
            command.env_remove("RUSTUP_TOOLCHAIN");
        }
        command
            .current_dir(self.root.join(folder))
            .status()
            .with_context(|| {
                format!("`{name}` did not start; CONTRIBUTING.md lists the tools to install")
            })
    }
}

fn has_systemd() -> bool {
    Path::new("/run/systemd/system").exists() && std::env::var_os("XDG_RUNTIME_DIR").is_some()
}
