use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Subcommand;

use harness_core::envelope::Warning;
use harness_core::error::{Error, Result};
use harness_core::lifecycle::{
    ConsumerAsk, ConsumerDetector, RetirementClassifier, RetirementSweeper, last_changes, slug_of,
};

use super::{config_dir, load_config, write_envelope_success, write_envelope_success_warned};

const RETIRE_NO_KINDS_CODE: &str = "retire-no-kinds";

#[derive(Subcommand)]
pub enum LifecycleCommand {
    /// Classify a path under retirement signals (stale/no-consumers)
    Classify {
        #[arg(long)]
        kind: String,
        #[arg(long)]
        path: PathBuf,
    },
    /// Sweep every kind × consumer detector. Returns aggregate retirement
    /// verdicts.
    Retire,
}

pub fn run<W: Write>(cmd: LifecycleCommand, out: &mut W) -> Result<ExitCode> {
    let (config, config_path, working_dir) = load_config()?;
    let lc = config
        .lifecycle
        .as_ref()
        .ok_or_else(|| Error::ConfigInvalid {
            message: "no [lifecycle] section in harness.toml".into(),
            location: None,
        })?;
    let root = config_dir(&config_path, &working_dir);

    match cmd {
        LifecycleCommand::Retire => {
            let outcome = RetirementSweeper::new(&config, &root)?.run()?;
            // A sweep over no declared kind returns the same empty verdict
            // list as one that walked every artifact and found nothing to
            // retire; only the declaration tells the two apart.
            let warnings = if config.kinds.is_empty() {
                vec![Warning {
                    code: RETIRE_NO_KINDS_CODE.into(),
                    message: "harness.toml declares no [[kinds]], so the sweep had nothing \
                              to walk: an empty verdict list here says nothing about what \
                              could retire"
                        .into(),
                }]
            } else {
                Vec::new()
            };
            write_envelope_success_warned(out, outcome, warnings)?;
            Ok(ExitCode::SUCCESS)
        }
        LifecycleCommand::Classify { kind, path } => {
            let detector_decl = lc
                .consumer_detectors
                .iter()
                .find(|d| d.kind == kind)
                .ok_or_else(|| Error::ConfigInvalid {
                    message: format!(
                        "no [[lifecycle.consumer_detectors]] for kind '{kind}' in harness.toml"
                    ),
                    location: None,
                })?;
            let detector = ConsumerDetector::new(&root)?;
            let classifier =
                RetirementClassifier::new(lc, config.retirement.as_ref(), jiff::Timestamp::now());
            let target_path = if path.is_absolute() {
                path
            } else {
                root.join(path)
            };
            let changed = last_changes(&root, std::slice::from_ref(&target_path))?[0];
            let slug = slug_of(&target_path);
            let cited_by = detector.find(&[ConsumerAsk {
                decl: detector_decl,
                slug: &slug,
            }])?;
            let verdict = classifier.classify(&kind, &target_path, cited_by[0].len(), changed)?;
            write_envelope_success(out, verdict)?;
            Ok(ExitCode::SUCCESS)
        }
    }
}
