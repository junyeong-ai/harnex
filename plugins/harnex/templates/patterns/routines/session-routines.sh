#!/usr/bin/env bash
# SessionStart: surface routines that are due, so a session opens knowing what
# the harness is owed. Absence of the oracle is install-to-enable silence; one
# that cannot read the schedule — a release the pin refuses, a routine with no
# `when`, among others — says why in one line, with the cause its envelope
# names, because a blank surface over a broken schedule is indistinguishable
# from a clean one. Always exit 0 — this hook never blocks a session.
set -uo pipefail
command -v harnex >/dev/null 2>&1 || exit 0
if ! command -v jq >/dev/null 2>&1; then
  echo "Routines: jq not installed — schedule not surfaced"
  exit 0
fi
envelope=$(harnex lifecycle routines 2>/dev/null) || true
if [ "$(printf '%s' "$envelope" | jq -r '.ok' 2>/dev/null)" != "true" ]; then
  cause=$(printf '%s' "$envelope" | jq -r '.error // empty
    | "\(.code): \(.message)" + (if .hint then " — \(.hint)" else "" end)
    | gsub("\\s*\\n\\s*"; " ")' 2>/dev/null) || cause=""
  echo "Routines: schedule not read — ${cause:-harnex answered with no error envelope}"
  exit 0
fi
printf '%s' "$envelope" | jq -r '
  def one_line: gsub("\\s+"; " ") | ltrimstr(" ") | rtrimstr(" ");
  .data.items[]
  | select(.state == "overdue")
  | "Routine overdue: \(.slug | one_line) (\(.cadence | one_line), owner \(.owner | one_line)) — due \(.when)"
' 2>/dev/null || echo "Routines: schedule not read — its items did not parse"
exit 0
