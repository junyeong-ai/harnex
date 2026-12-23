use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Subcommand;
use serde::Serialize;

use harness_core::config::Config;
use harness_core::envelope::Warning;
use harness_core::error::{Error, Result};
use harness_core::probe;

use super::{config_dir, working_dir, write_envelope_success, write_envelope_success_warned};

#[derive(Subcommand)]
pub enum ProbeCommand {
    /// Make a copy of a commit in a repository of its own, with the branches,
    /// settings and hooks of the one it came from, and run `[probe] prepare`
    /// in it. Whatever is edited, committed or moved there reaches nothing
    /// else, and a push to one of its remotes goes nowhere. Uncommitted work is
    /// not in it. Exits 1 where `prepare` fails, and keeps the copy
    Open {
        /// The commit the copy holds, as git names one
        #[arg(default_value = "HEAD")]
        revision: String,
        /// Leave `[probe] prepare` out
        #[arg(long)]
        no_prepare: bool,
        /// Print the copy's path alone, before `prepare` starts, and on stderr
        /// again once it has ended
        #[arg(long)]
        raw: bool,
    },
    /// Remove a copy, naming the uncommitted files git does not ignore and the
    /// commits that go with it. Refuses while a process has its working
    /// directory there
    Close {
        /// The path `open` gave
        path: PathBuf,
    },
}

#[derive(Serialize)]
struct Opened {
    path: PathBuf,
    commit: String,
    /// Whether `prepare` ran to its end.
    prepared: bool,
}

pub fn run<W: Write>(cmd: ProbeCommand, out: &mut W) -> Result<ExitCode> {
    let working_dir = working_dir()?;
    match cmd {
        ProbeCommand::Open {
            revision,
            no_prepare,
            raw,
        } => {
            let declared = if no_prepare {
                None
            } else {
                match Config::load(&working_dir) {
                    Ok((config, path)) => config
                        .probe
                        .map(|probe| (probe.prepare, config_dir(&path, &working_dir))),
                    Err(Error::ConfigNotFound { .. }) => None,
                    Err(e) => return Err(e),
                }
            };
            let preparing = match declared {
                Some((command, project)) => {
                    probe::place(&working_dir, &project)?.map(|place| (command, place))
                }
                None => None,
            };
            let copy = probe::open(&working_dir, &revision)?;
            if raw {
                writeln!(out, "{}", copy.path.display())
                    .and_then(|()| out.flush())
                    .map_err(|source| Error::IoFailure {
                        path: "<stdout>".into(),
                        source,
                    })?;
            }
            let prepared = preparing.map(|(command, place)| copy.prepare(&command, &place));
            let failure = prepared.as_ref().and_then(|ran| ran.as_ref().err());
            if raw {
                if let Some(message) = failure {
                    eprintln!("harnex probe open: {message}");
                }
                // An install prints more than a caller keeps of the output, so
                // the path printed ahead of it is lost to whoever reads the end.
                if prepared.is_some() {
                    eprintln!("{}", copy.path.display());
                }
            } else {
                let warnings = failure.map(|message| Warning {
                    code: "probe-prepare-failed".into(),
                    message: message.clone(),
                });
                let opened = Opened {
                    path: copy.path,
                    commit: copy.commit,
                    prepared: matches!(prepared, Some(Ok(()))),
                };
                write_envelope_success_warned(out, opened, warnings.into_iter().collect())?;
            }
            Ok(match failure {
                Some(_) => ExitCode::from(1),
                None => ExitCode::SUCCESS,
            })
        }
        ProbeCommand::Close { path } => {
            write_envelope_success(out, probe::close(&path)?)?;
            Ok(ExitCode::SUCCESS)
        }
    }
}
