# harnex

[![CI](https://github.com/junyeong-ai/harnex/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/junyeong-ai/harnex/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/junyeong-ai/harnex)](https://github.com/junyeong-ai/harnex/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

**Give a project its own Claude Code harness, and keep it correct.**

A harness is what steers Claude Code in a repository: hooks, permissions,
`CLAUDE.md` and path-scoped rules. Many mistakes in it are silent: Claude Code
ignores a misspelled key, and a hook with the wrong matcher never fires. harnex
writes these files from tested templates, then checks them for you.

```mermaid
flowchart TD
    templates["Tested templates"]
    binary["harnex binary"]
    harness["Your harness<br/>hooks · permissions · rules"]
    sessions["Claude Code sessions"]

    templates -- "/harnex scaffold" --> harness
    binary -. "check · audit" .-> harness
    harness -- "guides and guards" --> sessions
    sessions -- "/harnex:measure<br/>what to add or remove" --> harness
```

| Part | What it does |
|---|---|
| **Plugin** `/harnex` | Writes the harness into your repository, as files you commit and own. |
| **Binary** `harnex` | Checks the harness, runs its guard hooks and reads your transcripts. No AI, no outbound connection, JSON output. |

## Quick start

**1. Install the binary** on macOS or Linux, x86-64 or arm64. The plugin does not
install it for you.

```bash
curl -fsSL https://github.com/junyeong-ai/harnex/raw/main/scripts/install.sh | bash
```

**2. Install the plugin and scaffold**, in Claude Code v2.1.332 or later:

```
/plugin marketplace add junyeong-ai/harnex
/plugin install harnex@harnex
/harnex scaffold
```

**3. Turn on the git hooks and check the result:**

```bash
git config core.hooksPath hooks     # where scaffold wrote hooks/pre-commit
harnex check
```

`scaffold` never overwrites a file the project already has. It reports what
conflicts with your own instructions and hooks, and you decide. Settle that before
`git config`, which turns off the hook files git reads from any other directory,
such as Git LFS's in `.git/hooks`.

## The plugin

| Command | Use it to |
|---|---|
| `/harnex scaffold` | Write the harness for the first time |
| `/harnex extend <verb>` | Add one hook, rule, skill, permission or pattern |
| `/harnex audit` | See what is missing, changed or too strict, without changing anything |
| `/harnex regenerate` | Bring harnex's own parts up to the current templates, and take up what a later release added |
| `/harnex retire <verb>` | Remove a hook or rule, after seeing the evidence |
| `/harnex:measure` | Find out from your transcripts what you keep repeating and what the harness costs |

### What scaffold adds

| When | Hook | What happens |
|---|---|---|
| A session starts | `session-start.sh` | Claude learns how the branch stands and which other worktrees exist |
| Before a git command | `check-floor.sh` | A command that skips the git hooks, such as `--no-verify`, is blocked |
| A subagent opens a file | `deliver-instructions.sh` | The subagent gets the path-scoped rules of that file |
| After an edit | `post-format-<lang>.sh` | The file is formatted |
| Claude stops | `check-on-stop.sh` | You are told about uncommitted work |
| `git commit` | `pre-commit`, `commit-msg` | Secrets are scanned for where `gitleaks` is installed, then your own checks in `hooks/pre-commit.d/` and your commit message rules run |

It also writes `CLAUDE.md`, `.claude/settings.json` with permission rules,
`.claude/rules/`, a `harness-upkeep` skill and `harness.toml`. The full list is
[`scaffold.toml`](plugins/harnex/templates/scaffold.toml).

Formatting, toolchain permissions and a conventions rule come for
**TypeScript/Node**, **Python**, **Rust** and **JVM** (Java, Kotlin), once per
stack found. Any other stack gets the rest.

### Patterns to add later

`/harnex extend pattern <name>` fits one of these to the project:

| Pattern | Gives you |
|---|---|
| `review` | Read-only reviews by a fresh agent, and a loop that fixes only confirmed findings |
| `design-plan` | One design file for a change that needs approval or spans several commits |
| `enforcement-floor` | A freeze on the files that define your gates, which only you can lift |

## The binary

| To | Run |
|---|---|
| Check the harness, locally or in CI | `harnex check` |
| Compare it with the templates it came from | `harnex audit --plugin-root <path>`, which `/harnex audit` fills in |
| Check one kind of file | `harnex validate rules\|skills\|agents\|output-styles\|settings\|commit-msg` |
| Measure what loads into every session | `harnex validate always-loaded` |
| List or print the instructions for a file | `harnex context resolve\|read <paths>`, `harnex governs resolve <paths>` |
| Find rules and skills that are stale or uncited | `harnex lifecycle retire` |
| See week by week whether reviews, tests and documents pile up | `harnex trend` |
| Read your own transcripts | `harnex session facts\|submissions\|index\|baseline` |
| Try an edit in a throwaway copy | `harnex probe open\|close` |
| Ask a person on a local page | `harnex ask serve\|current\|words` |
| Verify what documents claim | `harnex evidence verify\|record` |
| Generate or audit permissions, pin tool versions | `harnex policy permissions\|versions` |
| Run as a Claude Code hook | `harnex guard floor\|deliver` |
| Set up an editor or shell | `harnex export schema <target>`, `harnex completions <shell>` |

`harnex <command> --help` has every option.

**Output** is one JSON object on stdout: `{ok, data, warnings}` or
`{ok, error}`. `--raw`, where a command has it, prints plain text instead, and
`harnex guard` answers in Claude Code's hook format.

| Exit code | Meaning |
|---|---|
| 0 | Passed. Advisory findings may be listed |
| 1 | A blocker or major finding, or a result that did not pass |
| 2 | The command could not run |

<details>
<summary><b>Other ways to install</b></summary>

```bash
scripts/install.sh --version v1.2.3   # a specific release
scripts/install.sh --build            # build from source with cargo
scripts/install.sh --check            # show what is installed, change nothing
```

On a platform without a release binary, the installer builds from source. Each
release archive is checked against its sha256 and carries its build provenance:

```bash
gh attestation verify harnex-<target>.tar.gz --repo junyeong-ai/harnex
```

Install it directly rather than through a version manager's shim. The hooks call
it on most tool calls, and a shim slows each one. One machine holds one binary
for all its repositories.

</details>

## Configuration

`scaffold` writes `harness.toml`. To start without the plugin, copy
[`harness.toml.minimal`](examples/harness.toml.minimal) or the broader
[`harness.toml.team`](examples/harness.toml.team). A check runs once its section
is there:

| Section | What `harnex check` then holds |
|---|---|
| none needed | `.claude/settings.json`: hook shapes and permission rules Claude Code would ignore, and hooks that start a script that is missing or not executable |
| `[validate.rules]`, `[validate.skills]`, `[validate.agents]`, `[validate.output_styles]` | Frontmatter, length, and `paths:` that match real files |
| `[validate.always_loaded]` | A character budget for what loads into every session |
| `[evidence]` | Claims that documents make about the code |
| `[policy.permissions]` | `.claude/settings.json` against the permission profiles you name |
| `[guard.floor]` | Frozen files that the Bash sandbox leaves writable |

More settings worth knowing:

- `budget_base = "origin/main"` under `[validate]` fails only what has grown since
  that ref, for a project already over a budget.
- `strict_paths = true` under `[validate]` turns advice about `paths:` into
  failures.
- `max_first_read_chars` under `[validate.rules]` limits what opening one file
  adds to a session.

For completion in an editor, map `harness.toml` to
[`harness.schema.json`](schemas/harness.schema.json), or with Taplo put
`#:schema https://raw.githubusercontent.com/junyeong-ai/harnex/<tag>/schemas/harness.schema.json`
on its first line.

### Claims checked against the code

Mark what a rule or `CLAUDE.md` says about the code, and a rename fails the check
instead of leaving the document wrong:

```
[file: Cargo.toml]                                                the file exists
[file: crates/harness-core/src/path_guard.rs :: fn write_atomic]  and spells that, once
[file: .claude/rules/making-changes.md § Verification]            and has that heading, once
[file: crates/harness-core/src/path_guard.rs:81]                  and that line is not blank
```

Prefer a name or heading. A line number still resolves after its subject moves.

### Versions

```toml
[meta]
harnex_version = ">=0.45.2"
```

- This names the oldest release that can read the file. An older binary refuses
  it, but its hooks do not block a session over that.
- A minor release may change a verdict. A patch only adds, or fixes a wrong one.
  Add an upper bound at the next minor to decide yourself when to move.
- In CI, install the release this names. What passes there passes on the oldest
  binary the project allows:

```yaml
- run: curl -fsSL https://github.com/junyeong-ai/harnex/raw/main/scripts/install.sh | bash -s -- --version <tag>
- run: ~/.local/bin/harnex check
```

## Features

### Keep the harness from piling up

Rules, tests and documents pile up one reasonable change at a time. `harnex trend`
reads from git how large each group of files stood at the end of every week, and
how many review passes the changes took:

```toml
[trend]
branch = "origin/main"           # where work lands
review_trailer = "Review-Passes" # optional: the commit trailer that holds the number

[[trend.groups]]                 # a file counts in the first group that matches it
name = "tests"
globs = ["tests/**"]

[[trend.groups]]
name = "code"
globs = ["src/**"]
```

Ask Claude how the harness is doing, and the `harness-upkeep` skill that
`scaffold` writes finds what grew, changes the one thing that causes it and
records the effect to look for. The next pass checks that effect first, and takes
back a change that did not have it. The same skill reads the instructions whole
when you ask it to tidy them.

### Try an edit in a copy

`harnex probe` makes a throwaway copy of a commit, to break something on purpose
or test an idea without touching your checkout. The copy has the same branches,
tags, settings and hooks:

```mermaid
flowchart TD
    checkout["Your checkout"]
    copy["Copy in the temporary directory<br/>edit · test · commit"]
    gone["Deleted, naming what went with it"]
    remote["Remote"]

    checkout -- "probe open" --> copy
    copy -- "probe close" --> gone
    copy -. "push goes nowhere" .-x remote
```

```bash
copy=$(harnex probe open --raw)     # HEAD, or name a commit
cd "$copy"                          # edit, run the tests, commit
cd - && harnex probe close "$copy"
```

To install dependencies in each copy, name the command in `harness.toml`:

```toml
[probe]
prepare = ["pnpm", "install", "--frozen-lockfile", "--offline"]
```

<details>
<summary><b>Before you rely on it</b></summary>

- Uncommitted work is not in the copy.
- `open` runs `prepare` without asking wherever `harnex` itself is allowed to run
  without asking.
- An environment active in your shell, such as a virtualenv, is still the
  checkout's and can run the checkout's code.
- A submodule fetched in the copy is a repository of its own: it pushes as usual,
  and `close` does not name its commits.
- `close` refuses while a process has its working directory in the copy.
- Only you can read the copy, because its settings can hold a credential.
- `git config harnex.probeSource` in the copy gives the original's git directory,
  for a tool that keeps a lock or other shared state there.

</details>

### Ask a person

`harnex ask serve <page> <asks.json>` opens an HTML page in the browser and waits
for one set of answers, so a session need not guess a decision.

| Result | Exit code | Meaning |
|---|---|---|
| answered | 0 | Each answer comes back with what its question showed |
| `stale` | 1 | A file the page was made from changed, so the answers were refused |
| `unanswered` | 1 | Time ran out (`--within`, 120 minutes by default) |

`harnex ask current` later tells which answers still hold. The page follows the
markup described in [`script.js`](crates/harness-core/src/ask/script.js), and
`harnex export schema asks` describes the questions file.

<details>
<summary><b>In a sandbox or on a shared machine</b></summary>

- **macOS sandbox**: set `sandbox.network.allowLocalBinding`, or add
  `harnex ask serve:*` to `sandbox.excludedCommands`.
- **Linux sandbox**: use `excludedCommands`. No browser can reach a page served
  from inside.
- **Shared Linux machine**: other users can read the address from the browser's
  command line. Use `--no-open` and open the address printed on stderr.

</details>

### Measure your sessions

`harnex session` counts what happened in your transcripts: what you repeated,
what you corrected, which rules loaded, what hooks cost. It judges nothing, and
leaves out what was typed unless you pass `--with-text`.

```bash
harnex session facts --project .                              # this project so far
harnex session baseline save --label before --project .       # freeze a window
harnex session baseline save --label after --project .        # later, the next one
harnex session baseline diff --from before --to after         # how the two differ
```

`/harnex:measure` does this for you and suggests one thing to change.

### Rules where Claude Code does not load them

- **Subagents.** Claude Code loads the path-scoped rules of a file opened with
  `Read`, `Edit` or `Write`, or by a shell command that reads only that file,
  with no pipe. A subagent that opens files another way, or works in its own
  worktree, may not get them. The `deliver-instructions.sh` hook adds them.
- **Other tools.** For an agent that does not read `.claude/rules/`, such as
  Codex, `harnex context read --raw <files>` prints the rules of those files, a
  page at a time. Tell it in its instructions to run that before editing.

## Limits

The hook guard is a tripwire, not a security boundary. It stops the ordinary ways
to skip git hooks, and misses a command hidden in `sh -c`, a git alias or shell
expansion. Run the same gates in CI.

Project-specific lint, such as language ASTs, data models or design systems, is
out of scope.

## For organizations

Set these in [managed settings](https://code.claude.com/docs/en/managed-settings),
where a repository cannot weaken them:

| Goal | Key |
|---|---|
| Allow only approved plugin sources | `strictKnownMarketplaces: [{"source": "github", "repo": "junyeong-ai/harnex"}]` |
| Make your permission rules the only ones | `allowManagedPermissionRulesOnly: true`. Put the deny rules in the managed file too, since a project's are then ignored |
| Give every project the same instructions | `claudeMd` |
| Turn off shell commands inside skills | `disableSkillShellExecution: true`. harnex does not use them |
| Lock project customization | `strictPluginOnlyCustomization`. This also blocks the hooks and skills harnex writes into a project, so deploy those centrally first |

## Development

`rust-toolchain.toml` pins the compiler, and
[`ci.yml`](.github/workflows/ci.yml) holds every gate. Run the tests with
`cargo nextest run`.

The browser tests for `ask serve` are in `crates/harness-cli/tests/ask-page`:

```bash
cargo build --locked
cd crates/harness-cli/tests/ask-page
npm ci && npx playwright install chromium firefox webkit && npm test
```

This README is written for people. `CLAUDE.md` and `.claude/rules/` are what
Claude reads to work here.

## License

[MIT](LICENSE)
