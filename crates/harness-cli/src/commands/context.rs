use std::io::Write;
use std::process::ExitCode;

use clap::Subcommand;
use harness_core::{
    context,
    error::{Error, Result},
};

use super::{working_dir, write_envelope_success};

#[derive(Subcommand)]
pub enum ContextCommand {
    /// Required Claude-owned instructions for file targets, each read by the
    /// repository holding it; no targets returns the project's always-loaded
    /// foundation
    Resolve {
        /// Files the work touches, relative to the project or absolute
        paths: Vec<String>,
    },
    /// The text of those instructions, a page at a time, for a host that
    /// loads no path-scoped rule itself: with file targets, what reading them
    /// adds to what a session starts with; with none, what it starts with.
    /// Files an instruction imports are included
    Read {
        /// Files the work touches, relative to the project or absolute
        paths: Vec<String>,
        /// The page to print; each one says how many there are
        #[arg(long, default_value_t = 1)]
        page: usize,
        /// Print the page as plain text instead of inside an envelope
        #[arg(long)]
        raw: bool,
    },
}

pub fn run<W: Write>(cmd: ContextCommand, out: &mut W) -> Result<ExitCode> {
    let project = context::Project::find(&working_dir()?)?;
    match cmd {
        ContextCommand::Resolve { paths } => {
            write_envelope_success(out, context::resolve(&project, &paths)?)?;
        }
        ContextCommand::Read { paths, page, raw } => {
            let page = context::text::read(&project, &paths, page)?;
            if raw {
                writeln!(out, "{}", page.text).map_err(|source| Error::IoFailure {
                    path: "<stdout>".into(),
                    source,
                })?;
            } else {
                write_envelope_success(out, page)?;
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}
