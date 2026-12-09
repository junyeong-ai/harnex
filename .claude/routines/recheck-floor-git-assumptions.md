---
when: 2027-03-26
cadence: semiannual
owner: harness
prompt: |
  Re-measure the git behaviours `guard::floor::bypass` is built on, against
  the git installed today. The result goes in the body of the commit that
  sets the next when:, and that commit replaces this file's body with what
  the next tick compares against.

  The module's tests assert harnex's verdict on a command line. They cannot
  assert the half the verdict rests on — that git still reads that line the
  way the module assumes — so the suite stays green while the assumption
  rots. Nothing else in this repository looks at that class: `spec` stamps
  Claude Code's surface, and no gate reads git's.

  Measure, do not reason. For each claim below, run it against a throwaway
  repository with a `pre-commit` that exits 1, and record whether the hook
  ran and whether `git config --get core.hooksPath` answers:

  - `--no-verify` resolves from any unambiguous prefix, and `--no-ver` is
    ambiguous against `--no-verbose`.
  - `commit -n` is `--no-verify` while `push -n` and `merge -n` are dry-run.
  - `git config` reaches core.hooksPath through every write form the module
    enumerates, including the valueless ones, and through no read form.
  - A global option that takes a separate value is one of the enumerated
    set; a new one turns its value into a false subcommand and hides the
    flag behind it.
  - `--config-env` applies the key attached and separated, and git rejects
    every abbreviation of it.
  - `GIT_CONFIG_PARAMETERS` applies a pair in either quoting and at any
    position, and refuses an unquoted list outright.
  - `GIT_CONFIG_KEY_<n>` applies the key whatever its case.

  This measurement runs the bypasses it measures, and this repository's own
  floor refuses them — correctly, because they are git commands spelled in a
  session's Bash call. Prepare the runs, hand them to the operator to run
  outside the agent, and record what comes back. Collecting the output is
  not worth routing around the floor for.

  A claim that moved is a floor that no longer holds: fix the module in the
  same pass. Name the git version in the commit body and in the body below.
---

# Last measured

2026-09-26, git 2.55.0: every claim above held.

- Abbreviations of `--config-env` are rejected by git with exit 129, so none
  is a spelling the floor has to carry.
- An unquoted `GIT_CONFIG_PARAMETERS` is refused as `bogus format`, so it is
  not a spelling the floor has to carry.
