//! What the deliveries to one subagent that its transcript does not show yet
//! carry.
//!
//! A subagent opens several files in one message, the runtime runs the hook of
//! each call beside the others, and what a hook added is recorded with its
//! call. So a hook cannot find in the transcript what one beside it is
//! delivering, and each would carry the same text. Each delivery is therefore
//! noted here, by its call, until the transcript shows the call is over: the
//! runtime records what a hook added before the call's result, so from then on
//! the transcript alone says what entered, a delivery the runtime dropped or a
//! call that was stopped included. A note outliving its call would withhold
//! the rule from that subagent for good, the one failure here that costs more
//! than a repeat.
//!
//! One hook at a time decides for a subagent, under a lock on its transcript,
//! which the runtime itself neither takes nor waits for. Reading the transcript
//! takes the longest and is done before the lock, or the hooks of one message
//! would wait out each other's reading toward the hook's time bound. The notes
//! are a file in the system's temporary directory naming instructions and
//! holding none of their text. The first delivery to find every noted call over
//! removes it, so a subagent's last one can leave it to the system's own sweep.
//!
//! Everything here fails open: a hook that cannot take the lock within
//! [`MAX_WAIT`] or keep the note delivers by the transcript alone, which costs
//! a repeat.

use std::collections::HashSet;
use std::fs::{File, TryLockError};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::path_guard;
use crate::session::RunningCall;

/// The longest a hook waits for its turn. One turn takes milliseconds, so a
/// longer wait is a lock no delivery will release.
const MAX_WAIT: Duration = Duration::from_secs(1);

/// One part of an instruction: the instruction as a delivery names it, and the
/// part's number.
pub(super) type PartId = (String, usize);

#[derive(Debug, Serialize, Deserialize)]
struct Noted {
    /// The `tool_use_id` of the call the delivery rode on.
    call: String,
    /// How many bytes the transcript held when it was noted.
    at: u64,
    parts: Vec<PartId>,
}

/// The deliveries on their way to one subagent, held against its other hooks
/// until dropped.
pub(super) struct InFlight {
    turn: File,
    path: PathBuf,
    noted: Vec<Noted>,
}

/// Where the deliveries to the subagent writing `transcript` are noted.
fn notes(transcript: &Path) -> std::io::Result<PathBuf> {
    let mut name = DefaultHasher::new();
    transcript.hash(&mut name);
    let user = std::fs::metadata(transcript)?.uid();
    let directory = std::env::temp_dir().join(format!("harnex-{user}"));
    // The temporary directory can be one every user of the machine writes to,
    // and a note there decides what a subagent is not told.
    match std::fs::symlink_metadata(&directory) {
        Ok(found) if found.uid() != user => Err(ErrorKind::PermissionDenied.into()),
        _ => Ok(directory.join(format!("{:016x}.json", name.finish()))),
    }
}

fn read(notes: &Path) -> Vec<Noted> {
    std::fs::read(notes)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// The calls to look for in `transcript`: those whose delivery is noted.
pub(super) fn calls(transcript: &Path) -> Vec<RunningCall> {
    let noted = notes(transcript).map_or_else(|_| Vec::new(), |path| read(&path));
    noted
        .into_iter()
        .map(|Noted { call: id, at, .. }| RunningCall { id, at })
        .collect()
}

impl InFlight {
    /// The deliveries to the subagent writing `transcript`, once no other hook
    /// holds them.
    pub(super) fn take(transcript: &Path) -> std::io::Result<Self> {
        let turn = File::open(transcript)?;
        let last_try = Instant::now() + MAX_WAIT;
        while let Err(refused) = turn.try_lock() {
            match refused {
                TryLockError::WouldBlock if Instant::now() < last_try => {
                    std::thread::sleep(Duration::from_millis(1));
                }
                refused => return Err(refused.into()),
            }
        }
        let path = notes(transcript)?;
        let noted = read(&path);
        Ok(Self { turn, path, noted })
    }

    /// The parts still on their way, where the transcript shows the calls in
    /// `over` to be over. A delivery noted since the transcript was read is
    /// one.
    pub(super) fn parts(&self, over: &HashSet<String>) -> HashSet<&PartId> {
        self.noted
            .iter()
            .filter(|noted| !over.contains(&noted.call))
            .flat_map(|noted| &noted.parts)
            .collect()
    }

    /// Note that `call` carries `parts`, if any, and drop the calls in `over`.
    pub(super) fn note(mut self, call: &str, parts: Vec<PartId>, over: &HashSet<String>) {
        let before = self.noted.len();
        self.noted.retain(|noted| !over.contains(&noted.call));
        let settled = self.noted.len() < before;
        if !parts.is_empty() {
            let Ok(transcript) = self.turn.metadata() else {
                return;
            };
            self.noted.push(Noted {
                call: call.to_owned(),
                at: transcript.len(),
                parts,
            });
        } else if !settled {
            return;
        }
        let _ = match self.noted.is_empty() {
            true => std::fs::remove_file(&self.path).map_err(drop),
            false => serde_json::to_vec(&self.noted)
                .map_err(drop)
                .and_then(|bytes| path_guard::write_atomic(&self.path, &bytes).map_err(drop)),
        };
    }
}
