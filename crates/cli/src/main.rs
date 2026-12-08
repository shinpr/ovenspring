#![cfg_attr(
    test,
    allow(
        clippy::indexing_slicing,
        clippy::panic,
        clippy::unwrap_used,
        clippy::expect_used,
        reason = "Test helpers use concise assertions; production paths remain strict."
    )
)]

use std::alloc::System;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use anyhow::{Context, Result, anyhow, bail};
use clap::{Parser, Subcommand, ValueEnum};
use ovenspring_agents::guard::GuardRules;
use ovenspring_store::{SetRequest, Store, StoreError};

/// Counts the requested size of each live Rust allocation of this process, so `convert-image` can
/// limit that count on every platform; it sets no limit for any other command.
#[global_allocator]
static ALLOCATOR: cap::Cap<System> = cap::Cap::new(System, usize::MAX);

mod app_cmd;
mod daemon_cmd;
mod session_cmd;
mod setup_checks;

#[derive(Parser)]
#[command(
    name = "ovenspring",
    version,
    about = "A software factory that takes issues to merged pull requests"
)]
struct Cli {
    #[command(subcommand)]
    command: Command_,
}

#[derive(Subcommand)]
enum Command_ {
    /// Change a board item (agents): `ovenspring item set <item> status=done`.
    Item {
        #[command(subcommand)]
        action: ItemAction,
    },
    /// Run a command against the product from an issue's worktree (agents).
    App {
        #[command(subcommand)]
        action: AppAction,
    },
    /// Start the factory for this repository in the background.
    Start,
    /// Stop the factory for this repository.
    Stop,
    /// Run the factory in the foreground (what `start` runs).
    #[command(hide = true)]
    Daemon,
    /// Oven Spring's MCP server for your own Claude Code or Codex session, serving the repository
    /// of the directory it runs in. Register it in your CLI; it never starts Oven Spring.
    Mcp,
    /// One line for your CLI's status line: what Oven Spring waits on you for in the repository of
    /// the directory it runs in, or an empty line.
    StatusLine,
    /// Draws the PNG copy of an SVG, BMP or TIFF image read from stdin to stdout (run by the
    /// daemon, so a hostile image cannot exhaust the daemon itself).
    #[command(hide = true, name = ovenspring_daemon::images::CONVERT_COMMAND)]
    ConvertImage { extension: String },
    /// The PreToolUse hook of a factory launch (run by the agent CLI).
    Hook {
        /// The CLI whose hook protocol to speak; Claude Code's and Codex's when absent.
        #[arg(long)]
        cli: Option<HookCli>,
        #[arg(long)]
        rules: PathBuf,
    },
}

/// A CLI whose hook input and answer differ from the default (Claude Code and Codex) form.
#[derive(Clone, Copy, ValueEnum)]
enum HookCli {
    Agy,
}

#[derive(Subcommand)]
enum ItemAction {
    Set {
        item: PathBuf,
        /// `status=done|blocked`
        #[arg(required = true)]
        assignments: Vec<String>,
    },
}

#[derive(Subcommand)]
enum AppAction {
    /// Run a command against this worktree's app, starting it first (agents):
    /// `ovenspring app run -- pnpm e2e`.
    Run {
        #[arg(last = true, required = true)]
        command: Vec<String>,
    },
}

/// Exit status for a refusal the caller should read and act on.
const REFUSED: u8 = 2;

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("ovenspring: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<ExitCode> {
    match cli.command {
        Command_::Item {
            action: ItemAction::Set { item, assignments },
        } => item_set(&item, &assignments),
        Command_::Hook { cli, rules } => Ok(hook(cli, &rules)),
        Command_::ConvertImage { extension } => convert_image(&extension),
        Command_::App {
            action: AppAction::Run { command },
        } => app_cmd::run(&command),
        Command_::Start => {
            println!("{}", daemon_cmd::start(&repository_root()?)?);
            Ok(ExitCode::SUCCESS)
        }
        Command_::Stop => {
            println!("{}", daemon_cmd::stop(&repository_root()?)?);
            Ok(ExitCode::SUCCESS)
        }
        Command_::Mcp => session_cmd::mcp(),
        Command_::StatusLine => Ok(session_cmd::status_line()),
        Command_::Daemon => {
            daemon_cmd::run(&repository_root()?)?;
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn convert_image(extension: &str) -> Result<ExitCode> {
    // An allocation that would take the count of live Rust allocation sizes past the budget fails
    // and ends this process; the daemon counts that as a failed conversion.
    ALLOCATOR
        .set_limit(ovenspring_daemon::images::CONVERSION_MEMORY_MAX)
        .map_err(|()| anyhow!("the converter already holds more than its memory budget"))?;
    let drawn =
        ovenspring_daemon::images::run_converter(extension, std::io::stdin(), std::io::stdout())?;
    Ok(if drawn {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn item_set(item: &Path, assignments: &[String]) -> Result<ExitCode> {
    let item = item
        .canonicalize()
        .with_context(|| format!("no item at {}", item.display()))?;
    // <state>/board/active/<item>.md
    let root = item
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .ok_or_else(|| anyhow!("{} is not a board item", item.display()))?;
    let store = Store::open(root)?;
    let pairs = assignments
        .iter()
        .map(|a| {
            a.split_once('=')
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .ok_or_else(|| anyhow!("{a:?} is not key=value"))
        })
        .collect::<Result<Vec<_>>>()?;
    let launch = std::env::var(ovenspring_store::LAUNCH_ENV).ok();
    let request = SetRequest {
        path: &item,
        assignments: &pairs,
        launch: launch.as_deref(),
    };
    match store.agent_set(&request) {
        Ok(updated) => {
            println!(
                "{} is {}",
                ovenspring_store::item_name(&item),
                updated.front.status.as_str()
            );
            Ok(ExitCode::SUCCESS)
        }
        Err(StoreError::Refused(reason)) => {
            eprintln!("ovenspring item set: {reason}");
            Ok(ExitCode::from(REFUSED))
        }
        Err(e) => Err(e.into()),
    }
}

/// Any failure here denies the call: an agent CLI runs the tool when its hook fails in any other
/// way than its deny answer, so a hook that cannot decide must not let the call through.
fn hook(cli: Option<HookCli>, rules: &Path) -> ExitCode {
    // The tool call is read first, so the CLI writing it never finds the hook already gone.
    let mut input = String::new();
    let decision = std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|e| format!("the hook could not read the tool call: {e}"))
        .and_then(|_| {
            std::fs::read_to_string(rules).map_err(|e| {
                format!(
                    "the factory's guard rules at {} could not be read: {e}",
                    rules.display()
                )
            })
        })
        .and_then(|text| {
            serde_json::from_str::<GuardRules>(&text)
                .map_err(|e| format!("the factory's guard rules are invalid: {e}"))
        })
        .and_then(|rules| match cli {
            None => ovenspring_agents::hook::decide(&input, &rules),
            Some(HookCli::Agy) => ovenspring_agents::hook::decide_agy(&input, &rules),
        });
    // Every CLI runs the call when the hook exits 0 with nothing to say. Antigravity never
    // gets "allow": that would approve the call past agy's own checks.
    let Err(reason) = decision else {
        return ExitCode::SUCCESS;
    };
    match cli {
        // Claude Code and Codex read exit 2 with the reason on stderr as a deny.
        None => {
            eprintln!("{reason}");
            ExitCode::from(REFUSED)
        }
        // Antigravity reads a decision on stdout, after an exit 0.
        Some(HookCli::Agy) => {
            println!(
                "{}",
                serde_json::json!({"decision": "deny", "reason": reason})
            );
            ExitCode::SUCCESS
        }
    }
}

fn repository_root() -> Result<PathBuf> {
    let out = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .context("running git")?;
    if !out.status.success() {
        bail!("not inside a git repository");
    }
    Ok(PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()))
}
