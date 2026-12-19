#!/usr/bin/env bash
# PreToolUse arm for `harnex guard deliver` on Bash|Read|Edit|Write|MultiEdit:
# inside a subagent, the path-scoped rules and nested memory files that load with
# a file the call opens and have not entered the subagent's context are added to
# it.
#
# A shell arm rather than the binary wired directly, for the reasons
# `check-floor.sh` gives: a hook `command` is exec form with no shell around
# it, so an absent oracle would fail this hook on every call; and an exit of 2
# blocks the agent's action, which is also what an argument parser exits on,
# so an oracle too old to carry this subcommand could block every call. The
# probes below leave the call alone in both cases, and separate out the third:
# an oracle on PATH that does not run at all. One too old for the subcommand can
# also answer it with a skip notice and exit 0, which would reach the operator on
# every file opened, so the first probe reads the usage it prints and not its
# status.
#
# The binary speaks the hook contract itself and always exits 0. `exec` hands
# it this process, so its stdout and stdin are the arm's, and neither probe may
# read stdin or the oracle would receive an empty one.
set -uo pipefail

# A machine that never installed the oracle is not told so on every call.
command -v harnex >/dev/null 2>&1 || exit 0

# An oracle answering neither probe is on PATH and does not run, and files open
# without their instructions while `command -v` still names a binary. The
# notice takes the channel the binary's own skips take, its path cleared of
# every control character and escaped for a JSON string as `check-floor.sh`
# explains.
[[ "$(harnex guard deliver --help 2>/dev/null </dev/null)" == *"harnex guard deliver"* ]] || {
  if ! harnex --help >/dev/null 2>&1; then
    where=$(command -v harnex)
    where=${where//[[:cntrl:]]/ }
    where=${where//\\/\\\\}
    where=${where//\"/\\\"}
    printf '{"systemMessage":"[instruction delivery skipped: %s does not run]","suppressOutput":true}\n' "$where"
  fi
  exit 0
}

exec harnex guard deliver
