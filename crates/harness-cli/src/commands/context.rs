use std::io::Write;
use std::process::ExitCode;

use clap::Subcommand;
use harness_core::{context, error::Result};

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
}

pub fn run<W: Write>(cmd: ContextCommand, out: &mut W) -> Result<ExitCode> {
    let project = context::Project::find(&working_dir()?)?;
    match cmd {
        ContextCommand::Resolve { paths } => {
            write_envelope_success(out, context::resolve(&project, &paths)?)?;
        }
    }
    Ok(ExitCode::SUCCESS)
}
