#!/usr/bin/env bash
# PreToolUse and PreSkillShellCommand arm for `harnex guard floor` — the
# hook-bypass tripwire, over a Bash tool call and over a command a skill injects
# as it loads, which PreToolUse never sees; and the enforcement-surface freeze
# where the project wires this for Edit|Write too.
#
# A shell arm rather than the binary wired directly, for two reasons a hook
# `command` cannot answer itself: it is exec form with no shell around it, so
# an absent oracle would fail this hook on every tool call; and an exit of 2
# blocks the agent's action, which is also what an argument parser exits on,
# so an oracle too old to carry this subcommand would block every command it
# was asked about. The probes below leave the tool call alone in both cases,
# and separate out the third: an oracle on PATH that does not run at all.
#
# The binary speaks the hook contract itself, notice channel included; the
# skill event takes PreToolUse's.
# `exec` hands it this process, so its exit code and stdin are the arm's, and
# neither probe may read stdin or the oracle would receive an empty one.
set -uo pipefail

# A machine that never installed the oracle is not told so on every tool call.
command -v harnex >/dev/null 2>&1 || exit 0

# `--help` and not `--version`: clap always carries the first and the second is
# declared, so the narrower flag would read a running oracle as broken. An
# oracle answering neither is on PATH and does not run — a version manager's
# shim with nothing selected, a dangling symlink, an interrupted install — and
# there the floor is down while `command -v` still names a binary, so silence
# would read as a floor standing.
#
# The notice takes the channel the binary's own skips take. A hook that exits 0
# is read for the control JSON on stdout and not for stderr, so a message
# written to stderr here would reach no one. A JSON string body admits no
# character below 0x20, so a path is cleared of that whole class before the two
# characters that could still end the string are escaped. The class and not a
# range: bash 3.2 orders `[\001-\037]` by collation and leaves tab and CR in.
# A path that is not valid UTF-8, which some filesystems allow, ends the object
# all the same and the notice is dropped rather than mangled. Clearing every
# non-ASCII byte would buy that back by mangling every path that is not English.
harnex guard floor --help >/dev/null 2>&1 || {
  if ! harnex --help >/dev/null 2>&1; then
    where=$(command -v harnex)
    where=${where//[[:cntrl:]]/ }
    where=${where//\\/\\\\}
    where=${where//\"/\\\"}
    printf '{"systemMessage":"[floor-check skipped: %s does not run]","suppressOutput":true}\n' "$where"
  fi
  exit 0
}

exec harnex guard floor
