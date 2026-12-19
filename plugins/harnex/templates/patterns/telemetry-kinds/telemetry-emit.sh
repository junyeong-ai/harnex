#!/usr/bin/env bash
# PostToolUse / PostToolUseFailure: hand the event to `harnex guard
# telemetry-emit`, which owns what is recorded. Always silent and always exit 0,
# without harnex and on any failure of it, because telemetry must never show an
# error on the tool call it observed.
set -uo pipefail
command -v harnex >/dev/null 2>&1 || exit 0
harnex guard telemetry-emit >/dev/null 2>&1 || true
exit 0
