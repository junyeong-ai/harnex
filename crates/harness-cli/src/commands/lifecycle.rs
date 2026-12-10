use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Subcommand;

use harness_core::envelope::{ListResponse, Warning};
use harness_core::error::{Error, Result};
use harness_core::lifecycle::{
    ConsumerAsk, ConsumerDetector, RetirementClassifier, RetirementSweeper, SilenceState,
    last_changes, slug_of,
};
use harness_core::telemetry::{JsonlStorage, TelemetryQuery};

use super::{config_dir, load_config, write_envelope_success, write_envelope_success_warned};

const RETIRE_NO_KINDS_CODE: &str = "retire-no-kinds";

#[derive(Subcommand)]
pub enum LifecycleCommand {
    /// Every routine under .claude/routines/ with its schedule state today
    Routines,
    /// Classify a path under retirement signals (stale/no-consumers/silent)
    Classify {
        #[arg(long)]
        kind: String,
        #[arg(long)]
        path: PathBuf,
        /// The silence state for this slug: `silent` (the invocation record
        /// held the window and never named it), `active` (it did), or
        /// `unmeasured` (no record to read). Asserted here; `retire` derives it.
        #[arg(long, value_parser = silence_state_values())]
        silence: String,
    },
    /// Sweep every kind × consumer detector, deriving each kind's silence from
    /// the invocation record it declares. Returns aggregate retirement verdicts.
    Retire {
        /// Override `[lifecycle].silence_window_days` for this run.
        #[arg(long)]
        window: Option<u32>,
    },
}

/// Source of truth for `--silence` clap value_parser — derives directly from
/// [`SilenceState::ALL`] so adding a variant auto-updates the CLI.
fn silence_state_values() -> Vec<&'static str> {
    SilenceState::ALL.iter().map(|s| s.as_str()).collect()
}

pub fn run<W: Write>(cmd: LifecycleCommand, out: &mut W) -> Result<ExitCode> {
    let (config, config_path, working_dir) = load_config()?;
    if matches!(cmd, LifecycleCommand::Routines) {
        // Routines read the tree and the clock, not the retirement settings —
        // the query works before a project configures [lifecycle].
        let root = config_dir(&config_path, &working_dir);
        let today = jiff::Timestamp::now()
            .to_zoned_datetime(jiff::tz::TimeZone::UTC)
            .date();
        let reports = harness_core::routines::states(&root, today)?;
        write_envelope_success(out, ListResponse::new(reports))?;
        return Ok(ExitCode::SUCCESS);
    }
    let lc = config
        .lifecycle
        .as_ref()
        .ok_or_else(|| Error::ConfigInvalid {
            message: "no [lifecycle] section in harness.toml".into(),
            location: None,
        })?;
    let root = config_dir(&config_path, &working_dir);

    match cmd {
        LifecycleCommand::Routines => unreachable!("answered before [lifecycle] is required"),
        LifecycleCommand::Retire { window } => {
            let tcfg = config
                .telemetry
                .as_ref()
                .ok_or_else(|| Error::ConfigInvalid {
                    message: "no [telemetry] section in harness.toml — retirement Silent signal requires the ledger".into(),
                    location: None,
                })?;
            let storage_dir = if tcfg.storage_dir.is_absolute() {
                tcfg.storage_dir.clone()
            } else {
                root.join(&tcfg.storage_dir)
            };
            let storage = JsonlStorage::new(storage_dir, tcfg.rotate_at_mb);
            let query = TelemetryQuery::new(storage);
            let mut sweep = RetirementSweeper::new(&config, &root, &query)?;
            if let Some(w) = window {
                sweep = sweep.with_silence_window(w);
            }
            let outcome = sweep.run()?;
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
        LifecycleCommand::Classify {
            kind,
            path,
            silence,
        } => {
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
            let silence = SilenceState::from_str(&silence).ok_or_else(|| Error::ConfigInvalid {
                message: format!("unknown silence state '{silence}'"),
                location: None,
            })?;
            let changed = last_changes(&root, std::slice::from_ref(&target_path))?[0];
            let slug = slug_of(&target_path);
            let cited_by = detector.find(&[ConsumerAsk {
                decl: detector_decl,
                slug: &slug,
            }])?;
            let verdict =
                classifier.classify(&kind, &target_path, cited_by[0].len(), silence, changed)?;
            write_envelope_success(out, verdict)?;
            Ok(ExitCode::SUCCESS)
        }
    }
}
