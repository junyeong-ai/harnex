//! # text — instruction text cut to what one message carries
//!
//! Instructions governing one file can outgrow every channel that carries
//! them: a hook's output and a command's output are each cut past a size the
//! host sets, and a cut instruction reads as a whole one. So an instruction is
//! handled as [`Instruction::parts`], the same parts for the same text, and a
//! message takes whole parts until its room runs out ([`Passages::take`]).
//! `guard deliver` fills one hook message with the parts a window lacks, and
//! [`read`] fills page after page with every part.
//!
//! ## What this module refuses to do
//!
//! - Never shorten what it carries. A message says which parts it holds of how
//!   many, and what it leaves out is the next message's.
//! - Never decide what governs a file: [`super::texts`] answers that.

use std::collections::VecDeque;
use std::ops::RangeInclusive;
use std::path::PathBuf;

use serde::Serialize;

use super::{Answer, Project, shown};
use crate::error::{Error, Result};

/// The most bytes one part holds. Small beside [`PAGE_BYTES`] and a hook's
/// cap, since a message ends at the first part that does not fit.
const PART_BYTES: usize = 2_000;

/// The most bytes one page holds. Codex cuts the middle out of a command
/// output past 10,000 tokens by default and Claude Code cuts one past 30,000
/// characters; instruction text runs no denser than about three bytes a token,
/// so a page passes both whole.
pub const PAGE_BYTES: usize = 24_000;

/// What a page opens with, by which a transcript's reader knows one
/// (`session::record`).
pub const PAGE_HEADING: &str = "harnex context read: page ";

/// An instruction file and the text it puts into a window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instruction {
    /// Canonical.
    pub path: PathBuf,
    /// Its current content as the runtime injects it
    /// ([`crate::always_loaded::injected`]).
    pub text: String,
}

impl Instruction {
    /// The text in order, in parts of at most [`PART_BYTES`], each but a lone
    /// one at least half that: cut after the last blank line in reach, else
    /// after the last line end, else between characters. A part no smaller
    /// than that occurs in another text only where the text was copied.
    pub fn parts(&self) -> Vec<&str> {
        let mut parts = Vec::new();
        let mut rest = self.text.as_str();
        while rest.len() > PART_BYTES {
            let aim = rest.len().div_ceil(rest.len().div_ceil(PART_BYTES));
            let reach = &rest[..rest.floor_char_boundary(aim)];
            let cut = ["\n\n", "\n"]
                .into_iter()
                .filter_map(|end| reach.rfind(end).map(|at| at + end.len()))
                .find(|&cut| cut >= PART_BYTES / 2)
                .unwrap_or(reach.len());
            let (part, after) = rest.split_at(cut);
            parts.push(part);
            rest = after;
        }
        if !rest.is_empty() {
            parts.push(rest);
        }
        parts
    }
}

/// One part of one instruction, waiting to be carried.
#[derive(Debug, Clone)]
struct Part<'a> {
    /// The instruction as the message names it.
    name: &'a str,
    /// Counted from 1.
    number: usize,
    of: usize,
    text: &'a str,
}

/// Parts waiting to be carried, in order.
#[derive(Debug, Default)]
pub(crate) struct Passages<'a>(VecDeque<Part<'a>>);

impl<'a> Passages<'a> {
    /// Queue the parts of `parts` that `wanted`, asked with a part's number and
    /// text, keeps, under `name`.
    pub(crate) fn queue(
        &mut self,
        name: &'a str,
        parts: &[&'a str],
        wanted: impl Fn(usize, &str) -> bool,
    ) {
        let numbered = (1..).zip(parts);
        for (number, text) in numbered.filter(|&(number, text)| wanted(number, text)) {
            self.0.push_back(Part {
                name,
                number,
                of: parts.len(),
                text,
            });
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The most waiting parts, from the first, whose message `fits`, each run
    /// of one instruction's parts under a heading naming it. `fits` is asked
    /// with the text carried and what would still wait beside it, since a
    /// message that names the rest is sized by both, and an instruction carried
    /// in part is named at greater length than one not begun.
    pub(crate) fn take(&mut self, fits: impl Fn(&str, &[String]) -> bool) -> String {
        let (mut count, mut taken) = (0, String::new());
        for more in 1..=self.0.len() {
            let text = rendered(self.0.iter().take(more));
            if fits(&text, &names(self.0.iter().skip(more))) {
                (count, taken) = (more, text);
            } else if !fits(&text, &[]) {
                break;
            }
        }
        self.0.drain(..count);
        taken
    }

    /// What still waits, part by part: the name it is queued under and its
    /// number.
    pub(crate) fn ids(&self) -> Vec<(String, usize)> {
        self.0
            .iter()
            .map(|part| (part.name.to_owned(), part.number))
            .collect()
    }

    /// What still waits, each instruction once.
    pub(crate) fn named(&self) -> Vec<String> {
        names(self.0.iter())
    }
}

fn names<'p, 'a: 'p>(parts: impl Iterator<Item = &'p Part<'a>>) -> Vec<String> {
    runs(parts)
        .iter()
        .map(|(part, numbers, _)| label(part, numbers))
        .collect()
}

/// `parts` gathered into runs that follow on from each other in one
/// instruction: the run's first part, the numbers it spans and its text.
fn runs<'p, 'a: 'p>(
    parts: impl Iterator<Item = &'p Part<'a>>,
) -> Vec<(&'p Part<'a>, RangeInclusive<usize>, String)> {
    let mut runs: Vec<(&Part<'_>, RangeInclusive<usize>, String)> = Vec::new();
    for part in parts {
        match runs.last_mut() {
            Some((first, numbers, text))
                if first.name == part.name && numbers.end() + 1 == part.number =>
            {
                *numbers = *numbers.start()..=part.number;
                text.push_str(part.text);
            }
            _ => runs.push((part, part.number..=part.number, part.text.to_owned())),
        }
    }
    runs
}

fn label(part: &Part<'_>, numbers: &RangeInclusive<usize>) -> String {
    let (name, of) = (part.name, part.of);
    match (*numbers.start(), *numbers.end()) {
        (1, end) if end == of => name.to_owned(),
        (start, end) if start == end => format!("{name} (part {start} of {of})"),
        (start, end) => format!("{name} (parts {start} to {end} of {of})"),
    }
}

fn rendered<'p, 'a: 'p>(parts: impl Iterator<Item = &'p Part<'a>>) -> String {
    runs(parts)
        .iter()
        .map(|(part, numbers, text)| format!("\n\nContents of {}:\n\n{text}", label(part, numbers)))
        .collect()
}

/// One page of the text behind what `context resolve` names.
#[derive(Debug, Serialize)]
pub struct Page {
    pub targets: Vec<String>,
    /// Counted from 1.
    pub page: usize,
    pub pages: usize,
    /// The page itself: which one it is, the text, and where the next is.
    pub text: String,
}

/// Page `number`, counted from 1, of the text [`super::texts`] answers with
/// for `inputs`, each file under the name `context resolve` prints.
pub fn read(project: &Project, inputs: &[String], number: usize) -> Result<Page> {
    let answer = Answer::of(project, inputs)?;
    let texts = answer.texts()?;
    let named = texts
        .iter()
        .map(|instruction| {
            shown(answer.root.as_deref(), &instruction.path).map(|name| (name, instruction))
        })
        .collect::<Result<Vec<_>>>()?;
    let mut waiting = Passages::default();
    for (name, instruction) in &named {
        waiting.queue(name, &instruction.parts(), |_, _| true);
    }
    let frame = |page: usize, pages: usize, body: &str| {
        let next = match page < pages {
            true => format!(
                "\n\nPage {page} of {pages}. The rest is printed by this command with --page {}.",
                page + 1
            ),
            false => String::new(),
        };
        format!("{PAGE_HEADING}{page} of {pages}{body}{next}")
    };
    let room = PAGE_BYTES - frame(usize::MAX - 1, usize::MAX, "").len();
    let mut bodies = Vec::new();
    while !waiting.is_empty() {
        bodies.push(waiting.take(|text, _| text.len() <= room));
    }
    if bodies.is_empty() {
        bodies.push("\n\nNo instruction loads here.".to_owned());
    }
    let pages = bodies.len();
    let body = number
        .checked_sub(1)
        .and_then(|at| bodies.get(at))
        .ok_or(Error::ContextPageMissing { number, pages })?;
    Ok(Page {
        targets: answer.targets,
        page: number,
        pages,
        text: frame(number, pages, body),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn instruction(text: String) -> Instruction {
        Instruction {
            path: PathBuf::from("/r/.claude/rules/x.md"),
            text,
        }
    }

    #[test]
    fn parts_rejoin_to_the_text_and_stay_within_their_size() {
        let paragraphs: String = (0..90).map(|i| format!("Rule {i} holds.\n\n")).collect();
        for text in [
            String::new(),
            "short".into(),
            paragraphs.repeat(5),
            "one line\n".repeat(700),
            "한 줄짜리 긴 문장 ".repeat(900),
        ] {
            let whole = instruction(text);
            let parts = whole.parts();
            assert_eq!(parts.concat(), whole.text);
            assert!(parts.iter().all(|part| part.len() <= PART_BYTES));
            if parts.len() > 1 {
                let least = parts.iter().map(|part| part.len()).min().unwrap();
                assert!(least >= PART_BYTES / 2 - 4, "{least}");
            }
        }
        let whole = instruction(paragraphs.repeat(5));
        assert!(whole.parts().iter().all(|part| part.ends_with("\n\n")));
    }

    #[test]
    fn take_carries_whole_parts_in_order_and_names_what_waits() {
        let long = instruction(
            (0..400)
                .map(|i| format!("Line {i:03} of a rule.\n"))
                .collect(),
        );
        let parts = long.parts();
        assert_eq!(parts.len(), 4);
        let mut waiting = Passages::default();
        waiting.queue("long.md", &parts, |number, _| number > 1);
        waiting.queue("short.md", &["Short."], |_, _| true);

        let first = waiting.take(|text, _| text.len() <= 4_200);
        assert!(first.starts_with("\n\nContents of long.md (parts 2 to 3 of 4):\n\n"));
        assert!(first.ends_with(parts[2]) && first.contains(parts[1]));
        assert_eq!(waiting.named(), ["long.md (part 4 of 4)", "short.md"]);
        assert_eq!(waiting.take(|text, _| text.len() <= 10), "", "no part fits");

        let rest = waiting.take(|text, _| text.len() <= 4_200);
        assert!(rest.contains("Contents of short.md:\n\nShort."), "{rest}");
        assert!(waiting.is_empty());
    }
}
