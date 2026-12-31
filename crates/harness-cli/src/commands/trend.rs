use std::io::Write;
use std::process::ExitCode;

use clap::Args;

use harness_core::envelope::Warning;
use harness_core::error::{Error, Result};
use harness_core::trend;

use super::{config_dir, load_config, write_envelope_success_warned};

#[derive(Args)]
pub struct TrendArgs {
    /// How many weeks back from the branch's newest commit to read
    #[arg(long, default_value_t = 12, value_parser = clap::value_parser!(u16).range(1..))]
    weeks: u16,
}

pub fn run<W: Write>(args: TrendArgs, out: &mut W) -> Result<ExitCode> {
    let (config, config_path, working_dir) = load_config()?;
    let declared = config.trend.as_ref().ok_or_else(|| Error::ConfigInvalid {
        message: "no [trend] section in harness.toml: it names the branch work lands on and the \
                  files to follow"
            .into(),
        location: None,
    })?;
    let root = config_dir(&config_path, &working_dir);
    let measured = trend::measure(&root, declared, args.weeks)?;

    let mut warnings: Vec<Warning> = measured
        .idle_globs
        .iter()
        .map(|(group, glob)| Warning {
            code: "trend-glob-idle".into(),
            message: format!(
                "[[trend.groups]] '{group}' glob '{glob}' took no file in these weeks: it matches \
                 none, or a group before it takes them"
            ),
        })
        .collect();
    if let (Some(first), Some(trailer)) =
        (measured.unread_trailers.first(), &declared.review_trailer)
    {
        warnings.push(Warning {
            code: "trend-review-unread".into(),
            message: format!(
                "`{trailer}` is not a number on {} commit(s), the newest {first}: they are left \
                 out",
                measured.unread_trailers.len()
            ),
        });
    }
    write_envelope_success_warned(out, measured.trend, warnings)?;
    Ok(ExitCode::SUCCESS)
}
