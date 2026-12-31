//! `harnex` — JSON-first CLI wrapping `harness-core`.
//!
//! Every command emits exactly one envelope on stdout. Exit codes:
//! - 0 = success
//! - 1 = success with gating findings (Blocker | Major) / drift / mismatch
//! - 2 = runtime failure (unexpected error) OR invalid CLI invocation
//!
//! Invalid argument parsing is mapped to an error envelope (exit 2) rather
//! than clap's native stderr message, so the "one envelope on stdout"
//! contract holds even for a malformed invocation. A `guard` invocation is a
//! hook and skips instead, as `.claude/rules/envelope.md` records. `--help` /
//! `--version` remain clap-native (exit 0) — they are not command executions.

use std::io::{self, Write};
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use harness_core::envelope;
use harness_core::error::Error;
use harness_core::guard::{OPERATOR_CHANNEL_KEY, SUPPRESS_OUTPUT_KEY};

mod commands;

#[derive(Parser)]
#[command(
    name = "harnex",
    version,
    about = "Harness engineering toolkit for Claude Code projects"
)]
pub struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Resolve instructions to read before working on explicit file targets
    Context {
        #[command(subcommand)]
        cmd: commands::context::ContextCommand,
    },
    /// Resolve the claims markdown makes about the project
    Evidence {
        #[command(subcommand)]
        cmd: commands::evidence::EvidenceCommand,
    },
    /// Permission profiles + version pins
    Policy {
        #[command(subcommand)]
        cmd: commands::policy::PolicyCommand,
    },
    /// Frontmatter and structural checks for Claude Code surfaces
    Validate {
        #[command(subcommand)]
        cmd: commands::validate::ValidateCommand,
    },
    /// Retirement verdicts over the declared kinds of artifact
    Lifecycle {
        #[command(subcommand)]
        cmd: commands::lifecycle::LifecycleCommand,
    },
    /// Claude Code runtime guards, run as hook arms
    Guard {
        #[command(subcommand)]
        cmd: commands::guard::GuardCommand,
    },
    /// Put a decision to the person on a page, and tell whether its answers
    /// still hold
    Ask {
        #[command(subcommand)]
        cmd: commands::ask::AskCommand,
    },
    /// A copy of a commit to try an edit in, apart from the checkout
    Probe {
        #[command(subcommand)]
        cmd: commands::probe::ProbeCommand,
    },
    /// Emit JSON Schema for the toolkit's user-facing types
    Export {
        #[command(subcommand)]
        cmd: commands::export::ExportCommand,
    },
    /// Observed behaviour read from Claude Code session transcripts
    Session {
        #[command(subcommand)]
        cmd: commands::session::SessionCommand,
    },
    /// How large the project's files stand and how many review passes its
    /// changes take, week by week, read from git
    Trend(commands::trend::TrendArgs),
    /// What each rule is truth about — resolve paths to their governing rules
    Governs {
        #[command(subcommand)]
        cmd: commands::governs::GovernsCommand,
    },
    /// Emit shell completions (bash | zsh | fish | powershell | elvish)
    Completions(commands::completions::CompletionsArgs),
    /// Unified validation gate — runs every enabled validator
    Check(commands::check::CheckArgs),
    /// Harness-engineering compliance gate — holds a generated harness to the
    /// composition it came from and to the live Claude Code spec
    Audit(commands::audit::AuditArgs),
}

fn main() -> ExitCode {
    let stdout = io::stdout();
    let mut out = stdout.lock();

    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(e) => {
            use clap::error::ErrorKind;
            // `--help` / `--version` are clap-native displays, not command
            // executions — print them verbatim (exit 0), do not envelope.
            if matches!(e.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion) {
                let _ = e.print();
                return ExitCode::SUCCESS;
            }
            // Any other parse error is an invalid invocation: emit one error
            // envelope on stdout and exit 2 (runtime failure). The message is
            // assembled from the error's typed context rather than its Display,
            // which renders multi-line usage text unfit for a one-line envelope
            // field — kind alone names neither the argument nor the value.
            use clap::error::{ContextKind, ContextValue};
            let kind = match e.kind() {
                ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => {
                    "a subcommand is required".to_string()
                }
                kind => kind.to_string(),
            };
            let mut message = format!("invalid arguments: {kind}");
            if let Some(ContextValue::String(subcommand)) = e.get(ContextKind::InvalidSubcommand) {
                message.push_str(&format!(" '{subcommand}'"));
            }
            match e.get(ContextKind::InvalidArg) {
                Some(ContextValue::String(arg)) => {
                    message.push_str(&format!(" — {arg}"));
                }
                Some(ContextValue::Strings(args)) => {
                    message.push_str(&format!(" — {}", args.join(", ")));
                }
                _ => {}
            }
            if let Some(ContextValue::String(value)) = e.get(ContextKind::InvalidValue) {
                message.push_str(&format!(", got '{value}'"));
            }
            if let Some(ContextValue::Strings(valid)) = e.get(ContextKind::ValidValue)
                && !valid.is_empty()
            {
                message.push_str(&format!(" (expected one of: {})", valid.join(", ")));
            }
            // A `guard` invocation is a hook, and the runtime reads its exit 2
            // as a Block: an arm this binary cannot parse — a verb it does not
            // have, a flag it does not read — would refuse every tool call or
            // keep a session from stopping. It skips on the operator's channel,
            // as every other reason a guard cannot run does.
            if std::env::args_os().nth(1).is_some_and(|arg| arg == "guard") {
                let body = serde_json::json!({
                    OPERATOR_CHANNEL_KEY: format!("[harnex guard skipped: {message}]"),
                    SUPPRESS_OUTPUT_KEY: true,
                });
                let _ = writeln!(out, "{body}");
                let _ = out.flush();
                return ExitCode::SUCCESS;
            }
            let err = Error::ConfigInvalid {
                message,
                location: None,
            };
            let _ = envelope::write_error(&mut out, &err);
            let _ = out.flush();
            return ExitCode::from(2);
        }
    };

    let result = match cli.command {
        Command::Context { cmd } => commands::context::run(cmd, &mut out),
        Command::Evidence { cmd } => commands::evidence::run(cmd, &mut out),
        Command::Policy { cmd } => commands::policy::run(cmd, &mut out),
        Command::Validate { cmd } => commands::validate::run(cmd, &mut out),
        Command::Lifecycle { cmd } => commands::lifecycle::run(cmd, &mut out),
        Command::Guard { cmd } => commands::guard::run(cmd, &mut out),
        Command::Ask { cmd } => commands::ask::run(cmd, &mut out),
        Command::Probe { cmd } => commands::probe::run(cmd, &mut out),
        Command::Export { cmd } => commands::export::run(cmd, &mut out),
        Command::Session { cmd } => commands::session::run(cmd, &mut out),
        Command::Trend(args) => commands::trend::run(args, &mut out),
        Command::Governs { cmd } => commands::governs::run(cmd, &mut out),
        Command::Completions(args) => commands::completions::run(args, &mut out),
        Command::Check(args) => commands::check::run(args, &mut out),
        Command::Audit(args) => commands::audit::run(args, &mut out),
    };

    match result {
        Ok(exit) => exit,
        Err(e) => {
            let _ = envelope::write_error(&mut out, &e);
            let _ = out.flush();
            ExitCode::from(2)
        }
    }
}
