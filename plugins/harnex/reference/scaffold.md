# Scaffold — a harness for a repo with no `harness.toml`

Where `harness.toml` exists, write nothing and name `extend`, `audit` or
`regenerate` instead.

Read [exploration.md](exploration.md), [language-matrix.md](language-matrix.md),
[keep-soften-cut.md](keep-soften-cut.md) and § Permissions of
[spec-facts.md](spec-facts.md).

## Step 1 — Analyze the project

Detect the stacks with language-matrix.md, and run the enforcer sweep of
exploration.md. Read the task files and CI for the commands that build, test
and gate the project, and source files for the conventions no configuration
declares.

## Step 2 — Compare with what already instructs the agent

Read what a session here is already given: the memory files with what they
import, the rules, the skills, `.claude/settings.json` and the git hooks. Hold
each against what Step 3 would add, and report each conflict with both sides
quoted:

- **An instruction the template contradicts**, in a grant or a hook as much as
  in a sentence: a project that asks before every commit, beside the
  `Bash(git commit *)` grant of `permissions.allow.json`.
- **An instruction the template repeats.** Two copies drift apart, and every
  session reads both.
- **A command the project tells the agent to run that a `permissions.deny` rule
  refuses.**
- **An `AGENTS.md` with no `CLAUDE.md`.** Claude Code reads `AGENTS.md` files
  only where no `CLAUDE.md` exists, so writing one turns off every one of them,
  those in subdirectories included. Leave `CLAUDE.md` out, and report what it
  would say that `AGENTS.md` does not, for the operator to add there.
- **A project hook that does what a template's entry does**, such as a
  formatter on the same files. Both would run on every edit.
- **Project rules the seeded `harness.toml` refuses**: one without `paths:`
  that `always_loaded_slugs` does not list, or a path-scoped one without
  `governs:` under `require_governs`. Each fails the first `harnex check`. List
  the first in `always_loaded_slugs`, and set `require_governs = false` while
  the project's rules declare none.
- **Git hooks that already run from elsewhere**: a hook manager, a
  `core.hooksPath` set to another directory, or hooks in `.git/hooks`, where Git
  LFS installs its own. Git reads hook files from one directory,
  so pointing it at `hooks/` turns the others off. Offer two ways: a
  pre-commit check of theirs moves into `hooks/pre-commit.d/` and any other hook
  into `hooks/` under its own name, or `hooks/pre-commit` and `hooks/commit-msg`
  are left out, and with them the session-start notice that asks to arm them.

The operator settles each: theirs stands, theirs changes, or both stay. Until
then leave out the template's side of each conflict and write the rest. A rule
left out leaves `always_loaded_slugs` too.

## Step 3 — Write the artifacts

`templates/scaffold.toml` is the file set. Read its header, which says how each
`content.kind` is written and what an occupied destination gets. Write the
`foundation` tier once and the `language` tier once for each stack detected.
Check that a destination is free before writing to it, `CLAUDE.md` and `hooks/`
above all: a repo without `.claude/` often has both.

Replace every `harnex-fill` marker with what Step 1 observed, and fit each
rule's `paths:` and `live_truth` to files the project has. Delete a section
nothing was observed for, because a default written there reads as this
project's decision. When a `<lang>-conventions.md` has no section left, leave
the rule out.

Four things depend on the project rather than on the manifest:

- **The formatter hook.** Write `hooks/post-format-<lang>.sh` and its
  `PostToolUse` entry where the project formats that language with the tool the
  script runs, or has no source in it yet. Beside another formatter the hook
  rewrites every edit into a style the project's gate refuses.
- **`rustfmt.toml`**, for Rust where the project has none, with the edition
  `Cargo.toml` declares. `rustfmt` run on one file does not read `Cargo.toml`
  and formats as edition 2015.
- **The grant for the gate runner** (language-matrix.md § Gate runner).
- **Cloud and infrastructure denies.** Where task files or CI call `gcloud` or
  `gsutil`, `aws`, or `terraform` or `kubectl`, take the rules of `gcp-strict`,
  `aws-strict` or `infra-strict` from `harnex policy permissions generate` and
  add them to `permissions`. Run it in a scratch directory, on a copy of
  `templates/common/harness.toml` with
  `[policy.permissions] profiles = ["<profile>"]` added.

## Step 4 — Report

Report a finding on a file the project already had, and leave the file as it
is. Beyond what was written, tell the operator:

- each conflict still open, and each destination left alone with the template to
  merge from by hand;
- where `hooks/pre-commit` was written, `git config core.hooksPath hooks`,
  without which it never runs, and each hook elsewhere that this turns off;
- each stack with no profile, and the language-tier files it goes without;
- each program a written hook calls that this machine lacks, such as `ruff`,
  `jq` or `gitleaks`, because the hook passes without it;
- the sweep's count, and each enforced invariant no rule names, as an
  `extend rule` they can ask for;
- the checks nothing enforces, where the project has no CI;
- in a monorepo, that a session started in a package reads none of the root
  `.claude/settings.json`, so its denies and hooks hold only in sessions started
  at the root;
- `/harnex:measure --project <dir>`, where Claude Code has been used here
  before: what the operator keeps correcting is the evidence for what to add.
