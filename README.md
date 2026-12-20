# harnex

Harness engineering for Claude Code projects. harnex has two surfaces:

- **The harnex plugin** (primary) — a Claude Code skill that *generates*
  project-fit, project-native harness tooling (hooks, `settings.json`,
  `CLAUDE.md`, path-scoped rules) into a target repo, in that repo's own
  language, from verified spec-correct templates. The value is the
  knowledge of getting the Claude Code spec right, distributed as a skill —
  not a runtime you depend on.
- **The `harnex` binary** (oracle) — a Pure-Rust, JSON-first CLI that
  deterministically verifies a harness — document claims, Claude Code
  surfaces, lifecycle, runtime guards, a unified validation gate — and puts
  decisions to the person on a local page. It is the spec-correct reference
  the plugin's templates are checked against.

## Why

Modern Claude follows in-context conventions well. What it cannot do alone
is keep its harness spec-correct as the upstream surface evolves, enforce
what the runtime would silently corrupt, or fit one harness to many
languages and module shapes. harnex centralizes the *correctness knowledge*
and emits a harness each project owns — never a shared binary every project
must couple to.

## The plugin

A single-skill plugin under `plugins/harnex/`, distributed by the marketplace
at `.claude-plugin/marketplace.json`. Install, then drive it by mode:

```
/plugin marketplace add junyeong-ai/harnex
/plugin install harnex@harnex

/harnex scaffold      # no harness.toml yet: compose the harness, keeping what is there
/harnex extend        # add one guardrail in the incumbent idiom
/harnex retire        # evidence for removing one, with the limit stated
/harnex audit         # read-only: gap report (drift, over-constraint, prose-only musts)
/harnex regenerate    # bring the managed regions to the current templates

/harnex:measure       # read your own transcripts: what you delegated, what leaks,
                      # whether the harness earns its place
```

`measure` is a command rather than a skill mode, and `session-judge` is the
sub-agent it dispatches to read instruction text. Both need the oracle; without
it they say so and stop rather than estimating from the logs. What a window
finds recurring it reports as candidates for the governance rule's promotion
gate, and `/harnex extend` is one decision away from each.

A new project starts with `scaffold` and has something to measure after a few
weeks of transcripts. A project that has used Claude Code for a while starts
with `scaffold` too, and its transcripts already hold the evidence: `scaffold`
reports where the project's own instructions and git hooks conflict with what
it is about to add, leaves each to you before writing anything it touches, and
`measure` then says which additions past the foundation the repeated
corrections call for.

It detects the stack from lockfile + manifest (TypeScript/Node, Python/uv,
Rust/cargo, JVM/Gradle-Maven for Java and Kotlin) and composes the harness
from `templates/scaffold.toml`, which declares every artifact in two tiers: a
**foundation** tier with no language dependency, and a **language** tier that
needs a detected profile. The manifest is the only list of what a harness
contains — read it rather than a summary. A stack harnex has no profile for
still receives the foundation tier and a report of what is missing, and a repo
holding two stacks receives the language tier once per stack. It never
free-generates a hook or permission rule. Knowledge lives in `reference/`,
which the skill reads on demand.

The settings it writes need Claude Code v2.1.332 or later: the hook-bypass
check also runs on `PreSkillShellCommand`, and an earlier version opens each
interactive terminal session with an `Unknown hook event` warning, so update
Claude Code before scaffolding or regenerating; regenerate writes the entry
back.

## The oracle binary

```bash
curl -fsSL https://github.com/junyeong-ai/harnex/raw/main/scripts/install.sh | bash
```

Takes the binary this project releases for your platform, verifies its sha256,
and installs it to `~/.local/bin` — no Rust toolchain involved. Linux archives
link musl statically, so one per architecture runs on any distribution.

macOS and Linux, on x86-64 and arm64, have a release binary. Anywhere else the
installer says so and builds that release's tag from source instead.

```bash
scripts/install.sh --version v1.2.3   # a specific release rather than the latest
scripts/install.sh --build            # build from source instead of downloading
scripts/install.sh --check            # what is installed, changing nothing
scripts/install.sh --help             # every option
```

`--build` runs cargo in the clone, so rustup uses the Rust its
`rust-toolchain.toml` pins, the compiler CI builds with; for the clone's own
tree the script checks for it against the `rust-version` in `Cargo.toml` rather
than holding a second copy. A tag or commit — `--rev`, or a release built where
no binary fits — is fetched by cargo, which holds the compiler to that tree's
own `rust-version`.
`cargo build --release` still works for a local build without installing.

Every asset is built by `.github/workflows/release.yml` from the tag it is
attached to, and carries provenance saying so:

```bash
gh attestation verify harnex-<target>.tar.gz --repo junyeong-ai/harnex
```

Installing the plugin does not install the binary. Enabling a plugin is not
consent to put an executable on the machine, so the two are separate acts and
the plugin reports the oracle as missing rather than fetching it.

### Pin the oracle per repository

`harness.toml` names the oldest release that reads the harness as it was
written, `[meta] harnex_version = ">=0.44.3"`. An older binary refuses every
command that loads the file, except the `guard` hooks, which skip rather than
block a session; a newer one runs and reports as findings what it reads
differently, or refuses the file and names the section where a minor removed
one the file holds. Raise the bound when the harness starts using what a later
release added.

A break ships only in a new minor; a patch changes a gate's verdict on an
unchanged tree only to catch a defect that was already there or to withdraw a
regression it shipped. A project that wants its verdicts held still until it
decides adds an upper bound at the next minor, and then every minor waits for
that project to move it. Without one, two machines holding different releases
can judge one tree differently, so have CI install the release the lower bound
names: what passes there passes on the oldest binary the project admits.

Install the binary directly, at a release the pin admits —
`curl -fsSL https://github.com/junyeong-ai/harnex/raw/main/scripts/install.sh | bash -s -- --version <tag>`,
or `scripts/install.sh --version <tag>` from a clone — rather than through a
tool manager's shim. The hooks call harnex on every commit and session event,
a shim adds its own resolution to each call, and once installed it answers
`harnex` for every repository whose `PATH` puts the shims first. A machine therefore holds one
binary for every repository on it, and one whose range leaves that binary out
refuses with `CONFIG_VERSION_MISMATCH`.

## IDE integration

`schemas/harness.schema.json` ships in this repo. Point your TOML
language server at it for autocomplete + validation on `harness.toml`:

- **Taplo / VS Code Even-Better-TOML**: add a `#:schema` directive at the
  top of `harness.toml` naming the schema of the release your pin admits —
  `https://raw.githubusercontent.com/junyeong-ai/harnex/<tag>/schemas/harness.schema.json`
  — or a `file://` URL of `schemas/harness.schema.json` in a local checkout.
- **IntelliJ family**: Languages & Frameworks → Schemas and DTDs → JSON
  Schema Mappings → add `harness.schema.json` for the pattern `harness.toml`.

Regenerate after upstream schema changes:

```bash
harnex export schema config --raw > schemas/harness.schema.json
```

(`--raw` emits the bare schema; without it the schema is wrapped in the
standard JSON envelope for programmatic consumers.)

## Oracle quickstart

Scaffolding a fresh harness is the plugin's job (`/harnex scaffold`). The
binary verifies one once it exists:

```bash
cd your-project/

# Start from an example config (or let /harnex scaffold generate it)
cp <harnex>/examples/harness.toml.minimal harness.toml

# Unified gate — every enabled validator in one JSON envelope
harnex check
```

`examples/harness.toml.minimal` enables just evidence (document claims
resolved against the tree) — the smallest useful surface.
`examples/harness.toml.team` is a broad config (adds
validate.rules/skills, policy.permissions, lifecycle, …). Start
from one and extend with `[[kinds]]`, `[[lifecycle.consumer_detectors]]`,
`[[policy.versions]]`, `[validate.commit_msg]` as your project grows.

## Trying an edit apart from the checkout

`harnex probe open <commit>` makes a copy to change and run code in: a
repository of its own in the temporary directory, holding the commit's files and
the original's branches, tags, settings and hooks as they stood. Nothing done in
it reaches the checkout or a linked worktree, and a push to one of its remotes
goes nowhere. It holds no uncommitted work. It is for the work at hand: the
history it shows is read from the original. Only you can read the copy, because
the settings it takes can hold a credential.

Two things are not the copy's. An environment activated in your shell, such as a
virtualenv, is still the checkout's, and can run the checkout's code where you
meant to test the copy's. A submodule fetched in the copy is a repository of its
own: it pushes as any other, and `close` says nothing of a commit made in it.

```bash
copy=$(harnex probe open --raw)     # the path alone, for a shell
cd "$copy"                          # edit, run the tests, commit, move a branch
harnex probe close "$copy"          # from outside it
```

`close` removes the copy with whatever was edited there, and lists the
uncommitted files git does not ignore and the commits that went with it. It
refuses while a process has its working directory in the copy.

A project that needs its dependencies installed there names the one command that
does it, which `open` runs unless given `--no-prepare`:

```toml
[probe]
prepare = ["pnpm", "install", "--frozen-lockfile", "--offline"]
```

Where a session may run `harnex` without asking, `open` runs that command
without asking too.

A tool that keeps state in the git common directory, such as a lock the
project's worktrees share, finds the original's in the copy's
`harnex.probeSource` setting: `git config harnex.probeSource`.

## Command surface

```
harnex check [--since <ref>] [--unattended]           # unified validation gate;
                                                      # unattended downgrades
                                                      # unclearable advisory staleness
harnex audit [--plugin-root <path>]                   # generated harness vs. its composition

harnex evidence verify <files...>
harnex evidence record --id <id> [--payload <file|->] # advisory baseline:
                                                      # digests inputs + engine now

harnex policy permissions generate | audit [--path <p>]
harnex policy versions show | check --tool T --installed V

harnex validate rules <files...>
harnex validate skills <files...> [--scope project|user|plugin]
harnex validate agents <files...>
harnex validate output-styles <files...>
harnex validate settings [<path>] [--scope project|local|user|managed]
harnex validate commit-msg <path>                     # closed-enum trailer
harnex validate always-loaded                         # what every session
                                                      # carries, per member

harnex governs resolve <paths...>                     # the rules that are truth
                                                      # about each path
harnex context resolve [paths...]                     # instructions to read;
                                                      # no paths = foundation
harnex context read [paths...] [--page N] [--raw]     # their text, a page at a time

harnex session index  [--since <t>] [--project <dir>] [--session <id>]
harnex session facts  [--since <t>] [--with-text]      # counts + citations, no judgement
harnex session submissions [--with-text] [--sample N]  # one entry per instruction, and what followed it
harnex session baseline save --label <name>            # freeze the window; resumes where the last one ended
harnex session baseline diff [--from <a>] [--to <b>]   # rates across two windows, with each window's span
harnex session baseline trend [--project <dir>]        # every window of one scope, side by side

harnex lifecycle classify --kind K --path P
harnex lifecycle retire

harnex guard floor                                    # PreToolUse / PreSkillShellCommand:
                                                      # blocks hook-skipping git commands
                                                      # and protected-path writes
harnex guard deliver                                  # PreToolUse on Bash|Read|Edit|
                                                      # Write|MultiEdit: a subagent gets
                                                      # the path-scoped rules of a file it
                                                      # opens that did not load for it
                                                      # (never blocks)

harnex ask serve <page> <asks.json> [--within <min>]  # a decision page on 127.0.0.1: ends on
                 [--no-open] [--until-stdin-closes]   # an answer set, taken or stale, or time
harnex ask current <answered.json> <asks.json>        # which earlier answers still hold now
harnex ask words <locale>                             # every sentence serve may put on a page

harnex probe open [<commit>] [--no-prepare] [--raw]   # a copy of a commit to try an edit in
harnex probe close <path>                             # remove it, naming what goes with it

harnex export schema <target> [--raw]                 # every target: harnex export schema --help

harnex completions <bash|zsh|fish|powershell|elvish> [--raw]
```

`check --since` limits file-local checks to changed files. A changed or untracked
`harness.toml` revalidates every surface; cross-file checks, including evidence
references, run in full.

`index`, `facts` and `submissions` take the same window: `--since`, `--project`
and `--session`, in any combination. Each emits one JSON envelope carrying the
window's span, coverage, runtime versions and model mix, so a saved envelope is
self-describing — that is the export, and two of them are readable side by side
without the binary having to claim they measured the same work.

`context resolve` returns normalized `targets` and `required_instructions` to
read. Each target is answered by the repository holding the file it resolves
to — the innermost directory holding `.git` around it, a linked worktree or
submodule included — unless the call's project lies closer. That repository
gives its top `CLAUDE.md` and `.claude/CLAUDE.md`, its unconditional or
matching rules, and the `CLAUDE.md` files of the target's ancestors below its
top; `CLAUDE.local.md` follows memory in each directory. Where no `CLAUDE.md`,
`.claude/CLAUDE.md` or `CLAUDE.local.md` stands at that top or above it,
outside the repository too and the user's own `~/.claude/CLAUDE.md` aside,
`AGENTS.md` and `.claude/AGENTS.md` are read as Claude Code's default Project
instructions read them: at the top, and in each ancestor directory that holds
no CLAUDE file.

The call's project is the directory of the `harness.toml` found upward from the
working directory, and else the top of the repository it lies in. A
`harness.toml` at the top of the project or of a target's repository is
validated, its version pin included; without one, resolution reads Claude
Code's conventions alone. One file names the same instructions from any working
directory, except under a `harness.toml` that is not a repository's top: its
directory answers for its files only to a call made beneath it. Relative targets are relative
to the project, even from a nested working directory; absolute targets are
accepted, and future files too. Paths under the project are printed relative to
it, any other absolute. No targets asks for the project's foundation only. A
target symlink resolves rules and memories for its real target and, read from
the outermost directory on the named path that is the repository's top, for
the path it was named by when every directory it passes below that top stays in
the repository. Instruction paths
are canonical and deduplicated at their first occurrence. Ancestor traversal
visits canonical parent directories before their descendants.
A target that is not one file inside a repository — a directory or the
project root, a `..` segment, a path continuing below a file or through a link
pointing at nothing, one no repository holds, one holding or resolving to a
line terminator — is refused as `CONTEXT_TARGET_INVALID`, located at the target
as written, and a relative target or none where the working directory has no
project as `CONFIG_NOT_FOUND`. Instructions resolving outside their
repository's directory are refused too. Broken instruction links and malformed
rules fail instead of returning a partial instruction set. Rule
globs share their grammar with validation, and a glob with no `/` but a
trailing one matches at every depth. Claude Code's documentation does not say
whether a trailing `/**` is dropped before matching or whether case is folded,
and neither answer implies the other, so a rule is returned where any
pairing covers a target — the `/**` kept or dropped (dropped, `src/**` is a
`src` directory or file at every depth), case kept or folded — naming a rule
that may not load rather than leaving out one that does. A rule whose
`paths:` may be split, expanded or trimmed otherwise than its syntax says,
or holds a glob gitignore matchers read differently — the documentation does
not say which one Claude Code uses — one that can match nothing it spells, an escape of a letter, a digit, `\`, `/`,
`?` or whitespace other than a space, or a bracket expression beyond plain
characters and ascending ranges within one kind, fails resolution, and
`check` names a rewrite. `paths-reading-differs` names a rule or skill whose
`paths:` covers other project files with a trailing `/**` dropped than as
written, with case folded or kept alike on both sides, and a spelling every
reading takes alike. The result describes declared
scope, not Claude's runtime loading limits. This is not Claude's memory
runtime: imports, memory exclusions, user memory, output styles, a Project
instructions value other than the default, hooks and lifecycle orchestration
remain the caller's responsibility.

`context read` prints the text behind that list, for a host that loads no
path-scoped rule itself, such as Codex: given files, what reading them adds to
what a session starts with; given none, what it starts with. A file an
instruction imports comes with it, and `claudeMdExcludes` is honoured. Each page
holds at most 24,000 bytes, which neither host cuts from a command's output at
its default limit, says which page of how many it is, and names the next. An
instruction file that tells such a host to run `harnex context read --raw
<files>` to its last page before editing gives it the rules Claude Code would
have loaded.

`guard deliver` loads path-scoped rules where Claude Code does not. The runtime
matches a rule's `paths:` below the directory holding its `.claude`, so a
session working in a worktree that dispatches a subagent into a worktree of its
own gives it none of the rules that cover the files there. Wired as a PreToolUse
hook on `Bash|Read|Edit|Write|MultiEdit`, it takes the file the call opens, from
a shell line the files it gives `cat`, `sed`, `rg` and the like, resolves it as
`context resolve` does, reads the subagent's own transcript for what its context
already holds, and adds each path-scoped rule and nested memory file that has
not entered it, as Claude Code would load it. It arrives next to the call's
result, so a file read before it is edited is edited under its rules. The
runtime loads some subagents' rules itself and the event does not say which, so
a rule can arrive twice. One hook message carries 10,000 characters, so rules
longer than that arrive in parts, the narrowest rule first: each message goes on
from what the earlier ones and the calls beside it carried, names what is still
missing, and names `context read`, which prints it at once. The main thread is
left to the runtime, and so is what every session loads at launch. Adopting it
takes the binary and one settings entry, running `hooks/deliver-instructions.sh`
as every scaffold wires it, and no `harness.toml`. It never blocks a call: a
failure the operator can act on is a notice to them, and any other is silent.
`session facts` reports, under `delivery`, how many of the instructions that
load with each window's edited files had entered it before the edit, the main
thread and subagents apart.

`baseline save` records what the window was measured under as well as what it
measured: the build, the paragraph floor, and — where the window was scoped to
a git work tree — the commit the project's harness stood at and whether it had
uncommitted changes. `baseline diff` answers `harness_change` from those, so a
delta across an unchanged harness is not read as the effect of one. What counts
as the harness is what a session in the project loads from its repository —
each directory from the work tree's root down, read with the project's own
settings — an import or a linked `AGENTS.md` included, plus `[session]
harness_paths`, defaulting to where a scaffolded harness lands. Git answers for
these, so a file it ignores does not count, and neither does an import reaching
out of the repository. `baseline trend`
lays every window of one scope side by side, one series per metric, and
subtracts nothing — pairwise comparison, with its overlap and support guards,
stays with `diff`.

`ask serve` puts a decision to the person where a session would otherwise
assume it. The page is any HTML file that keeps the markup promise at the
head of [`script.js`](crates/harness-core/src/ask/script.js): a `fieldset` of
radios per ask, one slot whose content the send controls replace, and the
events the page's own script can hear, among them which asks a refused send is
about. The asks file (`export schema asks`) names what is asked, carries the
caller's version of what each ask shows, and lists the `sources` the page was
made from, read from the working directory.
The page's directory, apart from anything under a dot-name, is served on
127.0.0.1 under a random path, the address goes to stderr and the browser, and
the command ends on one answer set (exit 0), an answer set sent after a source
changed (`stale`, exit 1), or `--within` minutes (`unanswered`, exit 1). A
program that serves the page for its own use starts it with a pipe as standard
input and `--until-stdin-closes`: the page then ends `unanswered` with that
program, however it ends, rather than taking an answer nothing reads. Each
answer returns with the version, label and answers its ask showed, so
`ask current` can tell, when the answers are recorded, which still hold
against the asks as they read then. `serve` takes a set asked together whole
or not at all, so a record it writes is never `incomplete`; that comes from a
transport that saves answer by answer, and `awaited` names what its set still
waits on. A page that ships the answers that stand already checked asks only
for the rest. `ask words <locale>` prints, before any page is served, every
sentence the script or a refusal may put on a page in that locale. With the
labels, answers and ids the sentences name, `'` around and `, ` between the
labels of a set's unanswered asks, and digits for counts and the deadline
(`YYYY-MM-DD HH:MM`), that is every character harnex adds, so a page that
carries its own font subset can cover them. A sandboxed session on macOS
binds the port only with `sandbox.network.allowLocalBinding`, or with
`harnex ask serve:*` in `sandbox.excludedCommands`, which runs the command
outside the sandbox when nothing is chained to it; a bare `harnex ask serve`
there matches only the command with no arguments. On Linux the sandbox gives
the command a network of its own, where no browser reaches the page and the
wait runs out, so serve through `excludedCommands` there. On Linux the browser
also receives the address as a command-line argument, which other users of
the machine can read; on a shared host, serve with `--no-open` and open the
address from stderr.

By default every command emits one JSON envelope on stdout; the explicit raw
modes (`export schema --raw`, `completions --raw`) emit the bare artifact for
committing to disk. Exit code: 0 = success, 1 = a gating finding (blocker or
major) or a result that did not pass, 2 = runtime failure.

## What the oracle covers

The `harnex` binary covers the universal Claude Code harness patterns;
the plugin generates the project-native wiring that uses them. Universal
patterns covered out of the box:

- Claims in docs held to the tree — a rule citing an owner marks it, and the
  gate resolves every marker against the tree, so a rename fails CI instead of
  leaving a rule that points nowhere:

  ```
  [file: Cargo.toml]                                                the file exists
  [file: crates/harness-core/src/path_guard.rs :: fn write_atomic]  and spells that, once
  [file: .claude/rules/making-changes.md § Verification]            and spells that heading, once
  [file: crates/harness-core/src/path_guard.rs:81]                  and that line carries text
  ```

  The anchor is chosen for what it proves. A symbol and a heading are matched
  against what the file spells, so each fails on the rename that removes the
  spelling. A line proves only that the file is that long and the line is not
  blank, so it survives the edit that moved its subject onto another line —
  reserve it for a place inside a body that no name identifies.

- Permission profiles for Claude Code settings: two floors (`baseline` deny,
  `workspace` allow), the tool surfaces (`git-strict`, `gcp-strict`,
  `aws-strict`, `infra-strict`), and one `*-dev` toolchain profile per
  supported language
- Permission rules Claude Code accepts and never consults — a path rule for a
  tool the file permission checks skip, or one naming a tool's primary content
  field — refused at every boundary one can be written
- Claude Code spec compliance (rules / skills / agents / output-styles /
  settings frontmatter)
- `paths:` scope: a glob gitignore matchers read differently is refused,
  a rule or skill that covers other files of
  the project with its trailing `/**` dropped than as written is named with
  a spelling that reads alike both ways, and a rule's entry that matches no
  file of the project is named as loading the rule for nothing. Both advise,
  and `[validate] strict_paths` makes them gate
- A character budget over the files the repository puts into every session
  — memory files and their imports, rules whose `paths:` scope nothing, the
  selected output style, each skill, command and agent listing entry — read
  as the Claude Code documentation describes them, counting what may load
  where it is silent (`[validate.always_loaded] max_chars`); an import
  ending in `.` or `,`, which the documentation does not place, counts under
  both readings and is named with a spelling both take alike
- A character budget over what one read of a project file puts in a session
  — the always-loaded set plus the path-scoped rules and nested memory files
  the read brings in, counted alike (`[validate.rules] max_first_read_chars`)
  — one finding for all the files over it, naming the heaviest read, the
  largest contributors and how many project files each one reaches
- Growth alone, for a project already past either budget: with `[validate]
  budget_base = "origin/main"`, what was over where the work left that ref is
  advisory and only what has grown since gates. The instructions of that commit
  are judged over the files there are now, so a file added or moved under an
  unchanged rule is no growth
- A path-scoped rule longer, counted whole as `wc -m` counts it, than a
  200K-token session delivers whole
- Hook wiring integrity (`harnex audit --plugin-root`) — every
  `${CLAUDE_PROJECT_DIR}` path a hook names that is a scaffold destination
  resolves and the script it spawns directly is executable, so a generated
  handler cannot fail open while the harness reads as wired, and a generated
  hook wired for fewer tools than its template now covers is named, advisory;
  a hook the project wrote itself is its own to guard
- Generated-artifact integrity — edits inside a managed region, a `copy`
  artifact whose bytes drifted from its template, a fill marker the generating
  step left behind, a `.claude/settings.json` missing a deny rule its profiles
  declare or allowing what one denies
- The enforcement floor (`guard floor`, PreToolUse and PreSkillShellCommand)
  — a git command run through Bash, as a tool call or injected by a skill,
  that skips the hook stack: `--no-verify` and the prefixes git resolves to it, a
  `core.hooksPath` reroute through `-c` / `--config-env` / the `GIT_CONFIG_*`
  environment, a shell modifier in front of the git word, and any of those
  inside a `$(…)` the line runs or inside a heredoc body it feeds — a body is
  read twice, for what the shell expands into it and for the script its
  receiving program may run. Edit-tool writes to the enforcement surface
  itself are frozen, and a break-glass grant read live from the main checkout
  is how the operator opens them; a Bash write meets the same set in the
  sandbox, and `harnex check` names each path `[guard.floor]` declares that
  neither `sandbox.filesystem.denyWrite` nor the sandbox's own protection
  covers. It is a tripwire, not a boundary. These stay out of
  scope: a second shell handed its script as an argument (`sh -c`), a backtick
  body on the command line, a git alias, a `#` glued
  to the `)` of a process substitution or an array, which is read as a comment
  so the rest of the line goes unread (`<(true)#x; git commit --no-verify`),
  and a word the shell rewrites before git sees it — brace expansion
  (`--no-verify{,}`), a glob standing for the git path (`gi[t]`), and anything
  the check cannot evaluate without running it, so `--no-verify$(true)` and
  `$F` reach git as the flag and pass. The server-side re-run of the same
  gates is the backstop
- Decisions put to the person instead of assumed (`harnex ask`) — any HTML
  page served on 127.0.0.1 takes one answer set; each answer comes back with
  what its ask showed, and `ask current` tells, when it is recorded, whether
  it still holds and what a set asked together still waits on
- Retirement sweep for harness artifacts — stale, uncited
- Settings.json hook adapter (the documented hook events)
- Single-command CI gate

Project-specific lint (language ASTs, internal data models, design systems,
package allowlists, multi-phase spec orchestrators) is intentionally out of
scope — that belongs with the project's domain knowledge, not with harnex.

## Enterprise adoption

Organizations rolling harnex out across many repositories drive the plugin
through Claude Code's managed-settings surface so floors are set centrally
and individual repos cannot weaken them. The integration points:

- **Pin the marketplace.** Deploy a `managed-settings.json` with
  `strictKnownMarketplaces` set to `[{"source": "github", "repo":
  "junyeong-ai/harnex"}]` (or your fork). Combined with
  `blockedMarketplaces`, this prevents adoption of unreviewed plugins
  while still allowing harnex.
- **Pin enforced floors.** Set `allowManagedPermissionRulesOnly: true`
  in managed settings so ONLY managed-scope permission rules are honored —
  user / project / local permission rules are then ignored, not merged. To make
  the `baseline` deny a non-removable floor under this policy, DEPLOY that deny
  set in the managed settings itself; a deny shipped only in a project's
  `.claude/settings.json` under `permissions.deny` would be ignored. Without this
  policy, rules from all scopes merge and the project deny applies.
- **Pin behavioral guidance.** The managed `claudeMd` key carries the
  organization-wide instructions delivered before any project CLAUDE.md
  ("Always run `make lint` before committing", compliance reminders).
  This survives `claudeMdExcludes` at every other scope.
- **Check project customization before locking it.**
  `strictPluginOnlyCustomization: ["skills", "hooks"]` blocks user and
  project skills and hooks. The harnex plugin still loads, but the hooks and
  skills it generates into a target repository are project customization and
  are blocked. Deploy those controls through managed settings or an approved
  organization plugin before enabling this lock.
- **Disable skill shell injection.** Set `disableSkillShellExecution:
  true` in managed settings to neutralise `` !`<command>` `` substitution
  in user / project / plugin / additional-directory skills (bundled and
  managed skills are exempt). harnex's templates do not rely on
  shell-injection, so it remains fully functional under this policy.

See `https://code.claude.com/docs/en/managed-settings` for how managed
settings are delivered per OS (`managed-settings.d/`, plist, registry, Group
Policy) and `https://code.claude.com/docs/en/settings-reference` for the keys.

## Development

Use `rust-toolchain.toml` for the build toolchain; `Cargo.toml` declares the
minimum supported Rust version. `.github/workflows/ci.yml` defines the gates.

Browser tests live in `crates/harness-cli/tests/ask-page`. Use the Node
version in `.node-version`, build the CLI with `cargo build --locked`, then
run `npm ci`, `npx playwright install chromium firefox webkit`, and `npm test`
from that directory. The lockfile pins Playwright and its browser revisions.

## Operating context

Day-to-day operation is delegated to Claude Code. See `CLAUDE.md` and
`.claude/rules/` for the AI operating context. This README is the only
file written for humans; everything else under this repo is consumed
directly by Claude.

## License

MIT. See [`LICENSE`](LICENSE).
