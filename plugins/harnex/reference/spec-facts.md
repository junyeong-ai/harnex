# Claude Code spec facts (correctness oracle)

- [Hooks](#hooks-enhooks)
- [Settings and permissions](#settings-ensettings)
- [Skills](#skills-enskills)
- [Memory](#memory-enmemory)
- [Plugins](#plugins-enplugins)

The perishable knowledge harnex centralizes. Every generated artifact must
obey these. Re-verify against the live docs before a release; the upstream
surface evolves and freezing it is the failure mode harnex exists to prevent.
Sources: /en/hooks, /en/settings, /en/settings-reference, /en/permissions,
/en/skills, /en/memory, /en/plugins.

Re-verifying is reading every bullet of a surface, not re-deriving its
mirrored sets: the stamp's digest vouches for the sets and its date is the
only thing that speaks for the prose (`spec::SpecSurface`). A bullet states
what a page lists; where the page is silent, it says so and names the reading
harnex takes instead. `harnex session facts` reads transcripts of the runtime
at work, which can show either one wrong.

## Hooks (/en/hooks)

- **Event surface is a permissive superset, not a fixed count.** Treat the
  known-event list as a typo-catcher, never assert an exact number — the
  surface adds events upstream. Canonical SSoT is
  `crates/harness-core/src/validate/settings.rs::KNOWN_HOOK_EVENTS`; the
  mirror below is held in sync by the
  `spec_facts_hook_events_match_known_events` integration test (drift fails
  the build).
  <!-- harnex-managed:start spec-facts-hook-events -->
  SessionStart, SessionEnd, Setup, UserPromptSubmit, UserPromptExpansion,
  PreSkillShellCommand, PreToolUse, PostToolUse, PostToolUseFailure,
  PostToolBatch,
  PermissionRequest, PermissionDenied, Stop, StopFailure, SubagentStart,
  SubagentStop, Notification, MessageDisplay, PreCompact, PostCompact,
  PreModelSwitch, PostModelSwitch,
  InstructionsLoaded, ConfigChange, CwdChanged, DirectoryAdded, FileChanged,
  WorktreeCreate, WorktreeRemove, TaskCreated, TaskCompleted, TeammateIdle,
  Elicitation, ElicitationResult.
  <!-- harnex-managed:end spec-facts-hook-events -->
- **Matcher grammar.** On every event with matcher support but `FileChanged`
  and `StopFailure`, an exact-string matcher's charset is `[a-zA-Z0-9_|, -]`
  and it splits on `|` AND `,`, with tokens trimmed and empty alternatives
  dropped — `startup, resume` fires for both; those two take `[a-zA-Z0-9_|]`
  split on `|` only. A matcher outside its event's charset is an UNANCHORED
  regex over the query. A hyphen is inside the wide charset, so
  `mcp__claude-in-chrome` is an exact string that equals no tool — a no-op,
  not a regex. On PreToolUse and PermissionRequest a `Bash` matcher also
  matches Monitor commands (2.1.314+). The Task tool was renamed Agent, and
  "Existing `Task(...)` references in settings and agent definitions still
  work as aliases" (/en/sub-agents); the hooks page does not say a matcher
  token is one, so a matcher names `Agent`. The wide set's owner is
  `crates/harness-core/src/validate/settings.rs::KNOWN_MATCHER_EVENTS`, the
  page's matcher table less `FileChanged` and `StopFailure`, which "use a
  narrower exact-match set of letters, digits, `_`, and `|` only".
- **`SessionStart` matcher selects how the session started**, and three of the
  five sources are context-loss boundaries — after `compact`, `clear` or
  `fork` the model holds none of what the hook injected the first time. A
  matcher of `startup|resume` is well-formed and silent at exactly the moments
  its context is worth most, so a hook that injects session state matches all
  five. In a git repository the runtime gives each new context, a compacted one
  included, its own snapshot of the branch, the main branch, the status and the
  recent commits; a hook that prints them again pays twice. SSoT is
  `crates/harness-core/src/validate/settings.rs::KNOWN_SESSION_START_SOURCES`.
  <!-- harnex-managed:start spec-facts-session-start-sources -->
  startup, resume, clear, compact, fork.
  <!-- harnex-managed:end spec-facts-session-start-sources -->
- **Exit codes.** 0 = success: schema-valid stdout JSON applies, and plain
  stdout reaches Claude as context only for UserPromptSubmit,
  UserPromptExpansion, SessionStart and PostModelSwitch; stderr on exit 0 is
  never seen. 2 = blocking on an event that can block: stderr is the reason,
  unless the printed JSON makes a blocking decision, whose reason is used;
  schema-valid fields are still read but cannot override the block. Any other
  exit = non-blocking error whose notice carries the first line of stderr —
  but schema-valid JSON on stdout makes it a success the fields alone decide,
  and a handler with `onFailure: "block"` does what exit 2 does instead. Some
  events keep rules of their own (WorktreeCreate fails on any non-zero exit,
  and WorktreeRemove does where the directory still exists afterward;
  Elicitation and ElicitationResult apply their output only on exit 0); the
  page's per-event rules, not this summary, say what an exit does on an event.
- **Stop / SubagentStop exit 2 FORCES continuation** (prevents stopping → a
  re-stop loop), except with stdout empty and a stderr saying a file is
  missing, which is a non-blocking error. A Stop-class wrapper that only wants to surface findings must
  exit 0 and write `systemMessage`, never a non-zero exit as a generic "found
  something" signal — and neither `decision`, whose only value is `block`, nor
  `additionalContext`, which on Stop also continues the conversation. Exit 2
  cannot block on PostToolUse and PostToolUseFailure, which show its stderr to
  Claude after the tool ran, and the per-event table names the rest.
- **PreSkillShellCommand runs before a command a skill injects as it loads**
  (`` !`cmd` ``, in a skill or a command such as `/security-review`), which
  PreToolUse does not fire for. Its matcher compares the tool that runs the
  command (`Bash`, `PowerShell`), its input carries `tool_name` and
  `tool_input.command` as PreToolUse's does, and its JSON output is
  PreToolUse's. Exit 2, `permissionDecision: "deny"` or `decision: "block"`
  keeps the command from running and the skill loads without its output; the
  hook blocks a command and never approves or changes one. In auto mode a
  command that needs approval runs afterward as a tool call, which fires
  PreToolUse instead, so a check belongs on both events, as the scaffold's
  floor arm is. It requires v2.1.332: an earlier version runs injected
  commands without it and opens each interactive terminal session with an
  `Unknown hook event "PreSkillShellCommand" was ignored` warning dialog.
- **`timeout` is in SECONDS.** Defaults: 600 (command/http/mcp_tool), 30
  (prompt), 60 (agent); UserPromptSubmit, PreModelSwitch and PostModelSwitch
  lower the command, http and mcp_tool default to 30 — and a PreModelSwitch
  hook cancelled at its
  timeout BLOCKS the model switch (fail-closed), so a slow hook there breaks
  switching rather than degrading quietly. **PreToolUse goes the other way.**
  Claude Code cancels a hook at its timeout "discarding the hook's output",
  and there a timed-out `command`, `http` or `mcp_tool` hook "doesn't block
  the tool call, except for hooks whose failure blocks the action": "don't
  count on a stalled hook to act as a gate". So a gate wired there stops
  holding once it is slow enough, and the page names no channel that reports
  the cancellation. Budget a PreToolUse hook against its timeout as a
  correctness property, not a latency one, or set `onFailure: "block"`. The
  Bash *tool's* `tool_input.timeout` in PreToolUse stdin is
  milliseconds — a different field, opposite unit. Never emit a 4-digit "ms"
  timeout.
- **A hook does not end when its command returns.** A child started with `&`
  that inherits stdout and stderr keeps the hook open: "If you don't redirect
  them, a hook that isn't async takes up to 10 seconds to finish after its own
  process exits", so `&` does not detach. And "If your script prints an allow,
  then starts a background process without redirecting that process's stdout
  and stderr, Claude Code blocks the tool call" (`stdio went quiet`). Redirect
  the child (`>/dev/null 2>&1 &`), or declare the handler `async`.
- **`*` / `""` / an omitted matcher all match everything.** What the other
  spellings mean is the grammar above, whose tiers are owned by
  `KNOWN_MATCHER_EVENTS` — a second statement of the charset here is what
  made `startup, resume` read as a regex. An MCP server wildcard MUST be
  `mcp__<server>__.*` — bare `mcp__<server>` matches nothing.
- **Config shape:** `hooks → <EventName>[] → { matcher?, hooks[] → { type,
  command, args?, timeout?, ... } }`. Five `type`s: command, http, mcp_tool,
  prompt, agent. `command` is the safe deterministic default for a no-network
  harness. **Reference scripts by `${CLAUDE_PROJECT_DIR}/...` in exec form**
  (`command` = the script, `args` = an array) — a cwd-relative path breaks when
  Claude runs the hook from a subdirectory, and exec form passes each arg
  without shell tokenization (no quoting of spaces). `${CLAUDE_PROJECT_DIR}` /
  `${CLAUDE_PLUGIN_ROOT}` are exported to the spawned process.
- **Common handler fields** (all hook types): `type` (required), `if`
  (permission-rule-syntax predicate — evaluated only on tool events),
  `timeout`, `statusMessage` (shown during execution), `once` (honored in
  skill frontmatter only; ignored in settings files). Command-specific:
  `async` (non-blocking — and the runtime stops enforcing `timeout` on it, so a
  bound written beside `async` reads as one and is not), `asyncRewake`
  (non-blocking + rewake Claude on exit 2 with stderr/stdout as system
  reminder), `shell` (`"bash"` | `"powershell"`). Command and http:
  `onFailure` (2.1.295+) — `"block"` makes a hook that fails or times out do
  what exit 2 does on its event (deny, on PermissionRequest) instead of
  letting the action through, and does nothing on Stop, SubagentStop,
  TaskCompleted, TeammateIdle or an `async` or `asyncRewake` hook.
- **stdin** carries session_id, prompt_id, transcript_path,
  scratchpad_dir (2.1.257+), cwd, permission_mode, hook_event_name, effort
  (PreToolUse adds tool_name, tool_input, tool_use_id). Inside subagents: also
  agent_id, agent_type — a subagent's tool calls fire the same configured
  PreToolUse and PostToolUse hooks. The transcript "is written
  asynchronously and may lag the in-memory conversation". Whether
  `transcript_path` inside a subagent names the session's transcript or the
  subagent's, the page does not say; `guard deliver` reads either.
- **Transcript layout, as the runtime writes it** (2.1.352; no page documents
  it): a session at `<dir>/<session_id>.jsonl`, and each of its subagents, at
  every spawn depth, at `<dir>/<session_id>/subagents/agent-<agent_id>.jsonl`,
  its records carrying `agentId` and `isSidechain: true`. What reaches a
  subagent's window is recorded in its own file: a memory file the runtime
  attached (`nested_memory`, its text under `content.content`; `instructions`,
  one `files[]` entry per file), and a hook's output (`hook_additional_context`,
  one string per output in `content`). A rule's attached text is its body
  past the frontmatter and the blank line after it.
- **`additionalContext`** injects context on SessionStart, SubagentStart,
  UserPromptSubmit, UserPromptExpansion, the tool events (PreToolUse,
  PostToolUse, PostToolUseFailure, PostToolBatch), PostModelSwitch, and
  **Stop** and SubagentStop — where the conversation CONTINUES so Claude can
  act on it, under the same loop protections as `decision: "block"`
  (`stop_hook_active`, eight consecutive continuations), labelled `Stop hook
  feedback` rather than a hook error. Setup discards it. Write it as factual
  statements, not imperatives (imperative phrasing trips prompt-injection
  defenses). On the tool events, PreToolUse included, the model reads it next to
  the tool result, so it never informs the call it fired on.
- **A hook's `additionalContext`, `systemMessage` and plain stdout are each
  capped at 10,000 characters.** Past the cap the runtime saves the string to
  a file in the session directory and puts its path and a preview of the
  first 2,000 characters in its place, and "doesn't ask Claude to read the
  file, so keep anything Claude must always see within the cap". PreCompact
  stdout is the exception. `guard deliver` holds its delivery under it
  (`deliver::MAX_CONTEXT_CHARS`).
- **A hook's channels differ by reader, and Stop carries both.**
  `systemMessage` is the operator's and `hookSpecificOutput.additionalContext`
  is the model's, and on Stop each arrives. Pick by who must act: a
  configuration the operator has to repair is theirs, a finding the model can
  act on is the model's. Which events read each field is each event's section
  on the page: "Every event accepts them, but some events discard them or
  deliver `systemMessage` somewhere other than the transcript". In a
  transcript, read a field by
  the attachment **type**: the runtime moves each field into its own record
  (`hook_system_message`, `hook_additional_context`), so the
  `hook_success` record for the same hook carries empty `content` whichever
  channel was used, and reading that one alone reports every channel dead.

## Settings (/en/settings)

- **Precedence (high→low):** managed → `--settings` → local
  (.claude/settings.local.json) → project (.claude/settings.json) → user
  (~/.claude/settings.json). Other flags and environment variables are not
  levels; each key's reference entry says which of them overrides it.
- **Settings reload into the running session.** "Claude Code watches your
  settings files and reloads them when they change, so it applies most edits
  to the running session without a restart"; the page does not say whether
  an `env` entry reaches a process spawned afterwards. A gate that treats a
  settings entry as an operator grant must therefore read the FILE, not the
  process env: the env var is at best a copy of the entry, not a second
  witness, and only the file read makes revocation immediate whichever way
  `env` reloads (`guard::floor` is built on this).
- **The only deterministic bounds on subagent fan-out are two env entries**
  (/en/env-vars, /en/sub-agents). `CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH` is
  the "Number of subagent layers allowed below the main conversation
  (default: 3)": at the limit a subagent loses the `Agent` tool and does the
  work itself. `CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS` is "How many subagents
  can be running in one session before the Agent tool refuses to spawn
  another (default: at least 20)": past it a spawn fails with `Concurrent
  subagent limit reached`, though a resumed subagent takes a slot without
  checking and an ultracode session is exempt. Each takes a positive whole
  number, so either can be lowered and neither removed. Prose asking an agent
  to delegate sparingly is not a bound; it is the advisory tier, and these
  are the enforced one.
- **`.claude/settings.local.json` is read at the repository root, and a
  linked worktree's at the MAIN checkout's**: "If you start Claude Code in a
  subdirectory of a git repository, it reads and writes that file at the
  repository root", and "In a worktree, it uses the file at the main
  checkout's root" (/en/settings). `.claude/settings.json` is read from the
  session's primary working directory. The local file stays beside
  `.claude/settings.json` instead on Windows, at a root that is the home
  directory, and where the root or its `.git` or `.claude` is not the user's.
  `guard::floor`'s canonical-root resolution mirrors the root rule and not
  those cases, so in them a session started below the root or in a linked
  worktree has hook and engine reading different files.
- **The Bash sandbox is the only layer that bounds what a shell command
  writes** (/en/sandboxing). `sandbox.filesystem.denyWrite` is enforced by the
  OS on every process a sandboxed Bash, PowerShell or Monitor command starts;
  permission rules and hooks judge the command string before it runs. Every
  scope may set it and the arrays merge across scopes, so an entry in
  `.claude/settings.json` takes effect for any developer who turns the sandbox
  on anywhere, and does nothing while it is off. In project settings `./x` or
  a bare `x` resolves against the project root and `/x` is absolute (the
  permission-rule meaning of `/` does not apply); a trailing `/` or `/**` is
  stripped and a directory entry covers what is below it. Before 2.1.224 a
  trailing `/` was passed through, and paths under a `denyRead` or `denyWrite`
  entry written with one stayed readable and writable. On Linux and WSL2
  `denyWrite` and `allowWrite` take no wildcard but a trailing `/**`, so
  `./src/*` covers only a path named `*`; macOS reads `*`, `?` and `[` as
  patterns in every list. The sandbox also refuses,
  whatever `denyWrite` says, what configures a session in the working
  directory and each one above it, as the page's "Protected paths" names it
  (`guard::floor::sandbox::SANDBOX_PROTECTED`):
  <!-- harnex-managed:start spec-facts-sandbox-protected -->
  `.claude/settings.json`, `.claude/settings.local.json`, `.claude/skills`,
  `.claude/agents`, `.claude/commands`, `.claude/hooks`, `.mcp.json`,
  `.claude/workflows`, `.claude/scheduled_tasks.json`
  <!-- harnex-managed:end spec-facts-sandbox-protected -->
  The last two are the page's examples ("such as") of files Claude Code runs
  on its own. A floor path the page does not name is asked for a `denyWrite`
  entry, which holds on every build. Four exits stay open: an
  unsandboxed retry (`dangerouslyDisableSandbox`) goes through the permission
  flow, which a session skipping permission prompts passes unasked unless
  `sandbox.allowUnsandboxedCommands: false`; a command in `excludedCommands`
  runs outside it; `sandbox.filesystem.disabled`, which a developer's user
  settings or `--settings` may set unless managed settings configure
  `sandbox.filesystem`, and project settings never, drops filesystem isolation
  whole; and leaving project settings out with `--setting-sources` drops their
  `sandbox.filesystem` entries (2.1.246+). A sandboxed git that must rewrite a
  denied file fails with `unable to unlink old`. In `bypassPermissions` mode
  the unsandboxed retry "runs without a prompt"; with the retry disabled
  "Claude Code ignores the `dangerouslyDisableSandbox` parameter", and an Edit
  or Write of a floor path still meets the floor's PreToolUse freeze, which
  the sandbox does not judge.
- **A sandboxed command serving on a local port**:
  `sandbox.network.allowLocalBinding` lets "sandboxed commands on macOS listen
  on network ports", so there `harnex ask serve --no-open` run in a sandboxed
  session fails to bind with `EPERM` until it is `true`. "The key has no
  effect on Linux and WSL2, where each sandboxed command has its own loopback
  interface" (/en/settings-reference): the bind succeeds in a network nothing
  outside reaches. `excludedCommands` runs the command outside the
  sandbox on both, and an entry matches as a permission rule does — `x:*` or
  `x *` covers `x` with arguments, a bare `x` only `x` alone, and a command
  chained to another stays sandboxed unless every part matches.
- **A tool call its own validation rejects reaches no hook**: "Validation
  rejections are returned as `tool_use_error` results and happen before hooks
  run" (/en/hooks). The page does not say whether an Edit that would leave
  `.claude/settings.json` invalid is one, so the floor freezes the file
  either way.
- **Permissions evaluate deny > ask > allow, first-match-wins. Lists MERGE
  across files — they do not override** (`fallbackModel`, `modelPicker`,
  `availableModels` and `modelSettings` follow their own rules). An `allow` cannot
  loosen a higher-scope `deny`. With no matching rule, `default` mode PROMPTS
  (asks) — it is not a hard-deny; hard-deny is the opt-in `dontAsk` mode.
- **Which settings file a key takes effect from** is the Scope column of
  /en/settings-reference. A key scoped to managed or user settings, or to
  `~/.claude.json`, is ignored in `.claude/settings.json`, apart from the few a
  repository file can still switch off, whose Scope line says so; so are
  `permissions.defaultMode` `auto` and `bypassPermissions`, a
  `sandbox.credentials` `mask` entry and a `remoteControlAtStartup` `true`,
  which take effect only from user or managed settings. `harnex validate settings` holds the column
  (`validate::ScopeClass`), and a generated `.claude/settings.json` passes it.
- **Pattern syntax:** `Bash(npm run *)`, `Read(.env)`, `Read(./secrets/**)`,
  `Edit(...)`, `PowerShell(Get-ChildItem *)`, `WebFetch(domain:github.com)`,
  `Skill(name)`, `Agent(Explore)`.
  MCP uses double-underscore, NOT a parenthesized form:
  `mcp__<server>` (all its tools), `mcp__<server>__<tool>`, or `mcp__<server>__*`.
- **Bash matching:** a single `*` matches any run of characters *including
  spaces*, so one wildcard spans multiple args. The canonical wildcard is a
  space then `*` (`Bash(ls *)` matches `ls -la` but NOT `lsof` — word boundary);
  `Bash(ls*)` (no space) also matches `lsof`. The `:*` suffix is an *equivalent*
  trailing wildcard (`Bash(ls:*)` ≡ `Bash(ls *)`) recognized ONLY at the end —
  mid-pattern `:` is literal. It reads as a namespace glob and is not one:
  `Bash(pnpm gate:*)` never reaches `pnpm gate:fast`. The oracle flags the
  spelling (`harnex validate settings`) and refuses it in
  `[policy.permissions]` extras. Wildcards may appear at any position
  (`Bash(* --version)`). Wrappers `timeout/time/nice/nohup/stdbuf` (and bare
  `xargs`) are stripped before matching; env-runners (`npx`, `docker exec`,
  `devbox run`) are NOT — write `Bash(npx <tool> *)`, never bare `Bash(npx *)`.
- **`PowerShell` is a second shell tool, not a Windows detail.** It is enabled
  by default on Windows without Git Bash and opt-in elsewhere
  (`CLAUDE_CODE_USE_POWERSHELL_TOOL=1` + `pwsh` on PATH), so a `Bash`-only rule
  set leaves it ungoverned wherever it is on. Two consequences: a hook that
  inspects shell commands matches `Bash|PowerShell`, never `Bash` alone; and a
  deny floor that mirrors only Bash states a narrower boundary than it reads as.
  harnex's baseline deliberately stays Bash-only — the generated harness targets
  POSIX toolchains where the tool is off by default, and mirroring every rule
  for a tool no target project enables is cost without catch. A project that
  turns it on owns the mirror. The scaffold's own bypass tripwire matches
  `Bash` for that reason and one more: `FloorAuditor::evaluate` dispatches on
  the tool and has no PowerShell arm, so widening the matcher alone would
  print a skip notice on every PowerShell call rather than judge it — the
  mirror is the command-line reader, not the matcher.
- **Read-only built-ins run without a prompt in every mode** (`ls cat echo pwd
  head tail grep find wc which diff stat du cd` + read-only `git`), the set
  fixed. In Manual mode some forms still prompt — an unquoted glob on a command
  with write-capable flags such as `find` or `sed` among them — and
  `permissions.blockReadsOutsideWorkingDirectories` changes paths outside the
  working directories. An allow rule adds nothing to the plain forms — never
  emit one. To force a prompt, add an `ask`/`deny` rule.
- **File permission checks consult `Read(path)` and `Edit(path)` only**, and
  `Edit` covers every built-in tool that edits files. A path rule written for
  any tool below is accepted, merges across scopes, and is never read — it
  reads as a floor and enforces nothing. Claude Code warns at startup
  (`… is not matched by file permission checks`) for "a `Write`,
  `NotebookEdit`, `MultiEdit`, or `Glob` permission rule with a path"
  (/en/errors), so not for `Grep`. A deny or ask `Tool(param:value)` rule on
  one of them
  names a parameter, not a path, and is read; an allow rule of that shape is a
  path, and is not. Canonical SSoT is
  `crates/harness-core/src/policy/rule.rs`; the mirrors below are held in sync
  by the `spec_facts_*` integration tests, and both `harnex validate settings`
  and `harness.toml` load reject such a rule where it is written.
  Path rules `Edit(...)` owns:
  <!-- harnex-managed:start spec-facts-covered-by-edit-rules -->
  MultiEdit, NotebookEdit, Write.
  <!-- harnex-managed:end spec-facts-covered-by-edit-rules -->
  Path rules `Read(...)` owns:
  <!-- harnex-managed:start spec-facts-covered-by-read-rules -->
  Glob, Grep.
  <!-- harnex-managed:end spec-facts-covered-by-read-rules -->
  A bare tool-name rule with no path (`"Write"`) is a tool-level rule, matches
  everywhere, and is never warned about — `Tool(*)` is the same rule. A `Read`
  deny also blocks Edit and Write on that path, but NOT NotebookEdit, so a
  path no tool may change needs the `Edit` deny in its own right.
- **`Tool(param:value)` matches one top-level input parameter** on a deny/ask
  rule (`Agent(model:opus)`, `Bash(run_in_background:true)`); allow rules keep
  each tool's own specifier syntax. The value takes `*`; an omitted parameter
  never matches. Each tool's primary content field is refused — a content
  match is bypassable by a compound command — so a rule naming one is ignored
  and warned about:
  <!-- harnex-managed:start spec-facts-primary-content-fields -->
  Bash:command, Edit:file_path, Glob:path, Grep:path,
  NotebookEdit:notebook_path, PowerShell:command, Read:file_path,
  WebFetch:url, Write:file_path.
  <!-- harnex-managed:end spec-facts-primary-content-fields -->
- **Read/Edit denies extend to Bash file commands** `cat`/`head`/`tail`/`sed`/`tee`
  and to redirection targets, so `Read(.env)` deny already blocks `cat .env` —
  no `Bash(cat …)` mirror needed. They do NOT reach arbitrary subprocesses (a Python/Node script).
- **Read/Edit path anchors (gitignore semantics):** bare `path` or `./path` =
  cwd-relative; `/path` = the settings source's directory — the primary working
  directory for project and local settings, `~/.claude` for user settings, the
  file's own directory for `--settings`; `//path` = filesystem-absolute;
  `~/path` = home. A bare filename matches at any depth — `Read(.env)` ≡ `Read(**/.env)`,
  so the `**/` mirror is redundant. `*` = one path segment, `**` = recursive.
- **`skillOverrides` values** are `validate::KNOWN_SKILL_OVERRIDE_VALUES`, and
  an absent entry is `on` (/en/settings-reference). `autoMemoryEnabled`: bool,
  default true.
- Managed-scope enforcement: two distinct tiers, do not conflate.
  *Managed-ONLY floors* — `allowManagedPermissionRulesOnly`,
  `allowManagedHooksOnly`, `strictPluginOnlyCustomization` — are among the
  keys the Scope column gives the `Managed` class
  (`validate::ScopeClass::Managed`), which only managed settings honor; that
  class also holds `claudeMd`, managed-only memory content and no floor.
  *Strongest-from-managed* keys are `Any file`, such as `disableAllHooks` and
  `disableSkillShellExecution`: settable at every scope, and a managed value
  wins by precedence.

## Skills (/en/skills)

- **Frontmatter (all optional, only `description` recommended).** Canonical
  SSoT is `crates/harness-core/src/validate/skills.rs::KNOWN_SKILL_KEYS`;
  the mirror below is held in sync by the
  `spec_facts_skill_keys_match_known_keys` integration test (drift fails the
  build).
  <!-- harnex-managed:start spec-facts-skill-keys -->
  name, description, when_to_use, argument-hint, arguments,
  disable-model-invocation, user-invocable, allowed-tools, disallowed-tools,
  model, effort, context, agent, background, hooks, paths, shell, metadata,
  license, compatibility.
  <!-- harnex-managed:end spec-facts-skill-keys -->
  Constraints: the page lists what a name can't hold — a zero-width space or a
  control character, a private-use or unassigned character, a character that
  changes text direction, a blank other than one plain space between words,
  `<` or `>` — as "characters such as these", and states no length. harnex
  also refuses a name past 256 UTF-16 units and a fixed set of blank-looking
  code points, stricter than the page; it preserves emoji and script-specific
  joiners, whose shaping is the runtime's to judge.
  Effort (`low|medium|high|xhigh|max`),
  context (`fork`), background (bool, only with `context: fork`),
  metadata (a mapping — any other value is silently dropped). `license` and
  `compatibility` come from the Agent Skills standard: accepted, never acted on.
  A flag field takes `true`/`false`, `yes`/`no`, `on`/`off` or `1`/`0` in any
  letter case; any other value leaves the flag unset. harnex
  reads a number by the value the YAML parser yields: an integer by value, so
  `0x1` is `1`, and a float with its fraction, so `1.0` sets nothing. No page
  says which YAML version the runtime parses.
- **Location:** `.claude/skills/<name>/SKILL.md` (project/personal),
  `<plugin-root>/skills/<name>/SKILL.md` (plugin), or a bare
  `SKILL.md` at the plugin root with no `skills/` dir and no `skills` manifest
  field, which loads as a single-skill plugin (invocation name from frontmatter
  `name`, else directory basename). Plugin skills are namespaced `plugin:skill`.
- **`disable-model-invocation: true`** is the field that blocks programmatic
  (Claude-triggered) invocation and hides the description from context — use it
  for side-effect skills (generate/write/deploy). `user-invocable: false` only
  hides the menu and disables typed invocation; it does NOT block the Skill tool.
  A subagent's `skills:` injects each listed skill's full content at startup,
  drawn from the skills Claude can invoke — so one that sets
  `disable-model-invocation` is skipped, and a knowledge skill meant for an
  agent hides from the menu with `user-invocable: false` instead. A
  `context: fork` skill also loads its agent's startup context, which holds
  the "full content of any skill named in the agent's `skills` field"
  (/en/skills, /en/sub-agents), so one whose `agent:` preloads skills starts
  with them too.
- **`allowed-tools` GRANTS (pre-approves) tools for the invoking turn; it
  does NOT restrict.** `disallowed-tools` REMOVES tools from Claude's pool
  for the invoking turn (the inverse). Both tool changes clear on the next
  user message; skill hooks last for the session. To deny outright, use
  `permissions.deny`.
- Budgets: a listing entry is cut at 1,536 characters (§ Memory, "What loads
  every session from a repository", says what it holds and how it counts);
  SKILL.md ≤ 500 lines
  (move reference to supporting files, loaded on demand). After compaction,
  skill content keeps first 5 000 tokens/skill and 25 000 tokens combined
  (most-recent-first).
- **Dynamic context injection:** `` !`command` `` in SKILL.md body runs a shell
  command before content reaches Claude; output replaces the placeholder.
  Disabled per-project by `disableSkillShellExecution: true`.
- **Bundled-asset variables:** `${CLAUDE_SKILL_DIR}` — the directory holding
  this skill's `SKILL.md`; the documented, install-level-portable anchor for
  skill-bundled reference docs and templates (works whether installed
  personal / project / plugin). `${CLAUDE_PROJECT_DIR}` — the target repo root,
  where generated files are written. `${CLAUDE_PLUGIN_ROOT}` is the plugin-root
  anchor (equal to the skill dir for a single-skill-at-root plugin); prefer
  `${CLAUDE_SKILL_DIR}` for skill-owned files.

## Memory (/en/memory)

- **CLAUDE.md** loads broad→specific, concatenated (not overriding): managed →
  user → project (`./CLAUDE.md` and `./.claude/CLAUDE.md`) → local
  (`CLAUDE.local.md`). Within the project tree it walks ancestors from cwd
  upward, skipping the filesystem root, and orders them root→cwd (so the
  deepest, closest file is read last);
  within each directory `CLAUDE.local.md` is appended after `CLAUDE.md`.
  Subdir CLAUDE.md (below cwd) loads lazily when Claude reads files there,
  and so does its `AGENTS.md` where the session reads `AGENTS.md` and that
  directory holds no `CLAUDE.md`, `.claude/CLAUDE.md` or `CLAUDE.local.md`.
- **The rest of the harness walks up too**: a session in a subdirectory
  reads the skills, agents and output styles of each directory above it up to
  the repository root, as their pages say, and harnex counts the rules and
  commands there too. Project settings "aren't inherited from parent
  directories" (large-codebases), so a root `outputStyle` or
  `claudeMdExcludes` does not reach a package's session, while the package's
  own reaches every level. An agent or output style defined at two levels is
  the nearest one's. The skills page keeps a nested skill of another's name
  available and says of a skill and a command of one name only which runs, so
  harnex lists every skill and command at every level, a skill waiting on
  `paths:` included. The home directory's `.claude/` is the user's and is
  not counted.
- **Target ≤ 200 lines** per file; longer reduces adherence. A `CLAUDE.md`
  over 4 MiB is skipped whole rather than truncated, and so is an `AGENTS.md`
  read in its place, which the page says differs from one only in
  `InstructionsLoaded` hooks, `--add-dir` loading and external-import
  approval.
- **A file that loads on demand is cut** (2.1.309+): a subdirectory
  `CLAUDE.md`, or a rules file that loads on demand, past 40,000 characters at
  a 200K-token context window (at 1M, 200,000 on Claude Opus 4.6 and Sonnet
  4.6 and 150,000 on later models). Claude gets the start and a note to Read
  the rest. The page counts a file's characters with `wc -m`. `harnex
  validate rules` reports a path-scoped rule whose whole file passes the 200K
  cut, `validate::rules::ON_DEMAND_CUT`, counted the same way.
- **Path-scoped rules:** `.claude/rules/**/*.md`; with `paths:` frontmatter (glob,
  brace expansion) they load only on matching files; without `paths:` they load
  every session. One "loads when Claude uses the Read, Write, or Edit tool on a
  matching file", and on a Bash command that counts as a read, such as `cat` of
  a single file. A project rule's patterns are relative to the directory holding
  its `.claude`, so a session in one worktree loads none for a file in a sibling
  worktree. "A subagent in its own worktree takes the instruction files it
  starts with from your main conversation", and under `.claude/worktrees/` it
  loads neither the `CLAUDE.md` nor the `.claude/rules/` at that worktree's root
  (/en/worktrees). The page says nothing of a `paths:` that scopes nothing, so
  harnex reads one whose globs, each with a trailing `/**` removed, leave
  nothing or only `**` as no `paths:` at all — the reading that counts and
  judges such a rule as always-loaded — while `["**", "src/**"]` waits for a
  match. A harness names the
  rules that intentionally omit `paths:` in `[validate.rules]
  always_loaded_slugs`.
- **A `paths:` value is one gitignore list** (skills use the same format).
  Each entry is split at every comma outside braces — inside `[...]` too —
  and trimmed, and brace groups are expanded. The page's table says what five
  globs match and not whether a trailing `/**` reaches the matcher or whether
  case is folded, and neither answer implies the other. `context resolve`
  returns a rule any pairing covers: one trailing `/**` kept or dropped from
  each glob, case kept or folded. The last glob a
  path matches decides, so a `!` glob narrows only the globs before it, and a
  file under a matched directory stays matched whatever a later `!` glob
  says. A glob whose only `/` is a trailing one matches at every depth —
  `*.md` is `**/*.md` — and a leading or inner `/` anchors at the root
  (`/*.toml`). `[...]` is one character, so a route directory such as
  `app/[id]` is written `app/\[id\]`. With the drop, `src/**` is a `src`
  directory or file at every depth, and no `!` glob re-includes a file under
  it: write `src/**/*`, the memory page's own form, for the root `src`, and
  `**/src/**/*` for every depth — both read alike with the drop and without it.
- **Some globs read differently across gitignore matchers** — releases of
  the `ignore` package, and git — and the page does not say which one Claude
  Code uses.
  `rule-paths-invalid` and `skill-paths-invalid` name each one with a spelling
  every matcher reads alike. Among them are every escape of a letter or digit,
  since `ignore` reads some as regex syntax (`\d` as any digit); an escaped
  `\`, `/`, `?` or whitespace other than a space, which it rewrites in some
  context; and a bracket expression beyond plain characters and ascending
  ranges within one kind, whose members it hands to a JavaScript regex. Any
  other escape, as in `\.github/**`, reads as its character.
- **A `paths:` list is bounded before it is matched.** Brace groups multiply,
  and the whole list shares one budget of 1,000 expanded patterns and 4 MiB
  (brace-free patterns do not count against it). The page names neither the
  unit nor whether an intermediate expansion counts, so harnex counts UTF-8
  bytes, never fewer than UTF-16 units, and every intermediate. A pattern that
  would exceed the budget is used UNEXPANDED, so its literal braces match
  nothing. A pattern "with a `[` that can't be read as a bracket expression
  ... is invalid: it matches nothing, and the rule's other patterns keep
  working" (escape it: `photos \[2024/**`); harnex refuses an escaped `\`
  before a `/**/` too, which `ignore` cannot compile (match it with `?`).
  These failures are silent: nothing loads the rule for that pattern, and
  nothing says so.
- **`@path` import:** relative to the importing file's own directory (a
  link's target, when the file is reached through one), four hops deep, and
  loads alongside the CLAUDE.md that imports it. The page says nothing of a
  rule's imports, of an imported file's own `paths:`, or of a file reached
  along two routes: harnex counts every file an import reaches, whatever its
  `paths:` says, and each file once. Import parsing skips code spans and
  fenced code blocks, so backticks mention a path without importing it, and a
  path wrapped in quotes imports nothing. The page says nothing of the
  character before the `@` or of comments and indented code, so harnex counts
  the token after any other `@` — `a@x`, one in a comment or indented code —
  wherever it names a file. Nor does it say whether a `,` or `.` right after
  the path ends the sentence or the path, so `harnex validate always-loaded`
  counts every reading of such a path that names a file — for a budget the
  over-count is the safe direction — and names the import
  (`always-loaded-import-punctuated`): whitespace between the path and the
  punctuation, or backticks around a mention, reads alike either way. The page names no file type an import refuses, so harnex
  counts every file an import names, read as any memory file is; a build
  that leaves a binary file out loads less.
- **`claudeMdExcludes`:** glob patterns to skip memory files — CLAUDE.md,
  rules and imports alike. Matched against the ABSOLUTE path, so a relative
  pattern such as `docs/x.md` excludes nothing; write `**/docs/x.md`.
  A rule reached through a link is matched at its path under `.claude/rules/`
  and at its target (2.1.239+). Merges across settings layers. Managed-policy
  files cannot be excluded. The pages show literal paths, `*` within a segment
  and `**` across segments, dot-named ones included: `**/packages/web/**`
  skips the rules under that package's `.claude/`. harnex reads that dialect
  and no more, and where the pages are silent it excludes less: `*` takes no
  segment that begins with `.`. A pattern holding `?`, a bracket or brace
  expression, an extglob, a backslash or a leading `!` excludes nothing in the
  budget, and `harnex validate settings` names it (`settings-exclude-unread`).
- **Frontmatter is YAML between `---` markers at the top of the file**; an
  opening `---` that is not the first line leaves the whole file body. YAML
  that does not parse sets no field: a rule loads as if it had no `paths:` (so
  `paths: **/*.ts`, an alias to YAML, loads it every session), a skill and an
  output style load with every field unset, and a project agent is skipped. A
  `CLAUDE.md` over 4 MiB is skipped, and an `AGENTS.md` read in its place; the
  page's "skips a file over 4 MiB" does not say which other files, and no page
  names a limit for a skill,
  command, agent or output style, so harnex counts every other file whatever
  its size.
  No page says where the closing `---` falls or how a file is decoded. harnex
  closes the block at the next `---` wherever it falls, mid-line included —
  no close is safe for every check, since a mid-line one counts more body and
  a shorter listed description than a line fence — and decodes UTF-8 with
  invalid bytes replaced.
- **Block-level HTML comments in CLAUDE.md files are stripped before
  injection** (free for notes); comments inside code blocks are preserved.
  harnex strips the comments of a top-level HTML block that opens with one in
  a `CLAUDE.md` or `AGENTS.md`, keeping the text around them, and counts every
  other comment: one in a rule, an import or an output style, an inline one,
  and one inside a list or a quote. The page names no other file or form whose
  comments go, nor what becomes of the blank lines; transcripts of 2.1.341
  show a block that held only comments leaving with the blank lines after it,
  and harnex reads it so.
- **What loads every session from a repository** (`harnex validate
  always-loaded` counts this set):
  - `CLAUDE.md` and `.claude/CLAUDE.md` both. `AGENTS.md` and
    `.claude/AGENTS.md` load in their place, at every level, only when no
    level from the session's directory up, the filesystem root excepted,
    holds a `CLAUDE.md`, `.claude/CLAUDE.md` or a developer's
    `CLAUDE.local.md`, as the built-in plugin `cc-plugin-agents-md@builtin`
    decides it; the counted set leaves the developer's file out. The page
    says Claude Code skips the filesystem root when it checks parent
    directories for `CLAUDE.md`, and harnex skips it in this check too.
    Another Project instructions value is chosen under `pluginConfigs`, which
    only user and managed settings carry.
  - The rules that scope nothing, and every file an import reaches from a
    memory file or a rule, whatever it says in `paths:`; a file reached along
    two routes counts once.
  - Each file without frontmatter and trimmed.
  - The body of the output style `outputStyle` names: frontmatter `name`, or
    the file name of a style declaring none.
  - One listing entry per skill and command: `description`, else the first
    non-empty body line, whole (`Skill` or `Custom command` for an empty
    body), plus ` - when_to_use`, cut to 1,536 characters or the
    `skillListingMaxDescChars` setting, with `<` and `>` shown as `&lt;` and
    `&gt;`. The page names no unit for the cut; harnex cuts in code points and
    escapes after the cut, which counts no less than any other order or unit,
    and `skill-description-over-budget` counts the escaped text in UTF-16
    code units, which flags no later. None under `disable-model-invocation`, or where
    `skillOverrides` names it `off` or `user-invocable-only`; `name-only`
    lists the name alone. A skill is listed whatever its `paths:` says.
    Overrides use a skill directory's name, independently of its frontmatter
    display alias; commands use their path below `.claude/commands/` with `:`
    between parts, and a file reached twice is listed once.
  - One entry per agent `name`, its `description`.
  - When the whole listing outgrows a budget that scales with the context
    window, some entries are sent as a name alone.
- **CLAUDE.md / rules / auto-memory are ADVISORY** — "no guarantee of strict
  compliance." Only hooks and `permissions.deny` are client-enforced.

## Plugins (/en/plugins)

- Manifest `.claude-plugin/plugin.json`; only `name` required, or omit the
  manifest entirely. Components live at plugin root: `skills/`, `commands/`,
  `agents/`, `workflows/`, `output-styles/`, `hooks/hooks.json`, `.mcp.json`,
  `.lsp.json`, `bin/`, plus the experimental `themes/` and
  `monitors/monitors.json`. Beyond the metadata fields, the manifest carries
  `userConfig` (typed values an installer supplies, `sensitive` ones through
  secure storage), `dependencies` (other plugins, optional semver), `channels`,
  and `defaultEnabled`. A plugin root CLAUDE.md is NOT loaded as context —
  ship instructions in a skill.
- **A plugin agent is namespaced `plugin:agent`, like a skill.** Verified by
  installing with `--plugin-dir` and asking a running session: an agent whose
  frontmatter says `name: session-judge` resolves as `harnex:session-judge`,
  and the bare name resolves to nothing. A command that dispatches the bare
  name fails at the point it dispatches and nowhere earlier.
- **`claude plugin details <name>` reports what the runtime actually
  discovered** — component counts and a projected always-on token cost — and
  counts `commands/` entries alongside `skills/` in that inventory. It is the
  cheapest check that a plugin's assets are found at all, and it needs the
  top-level `--plugin-dir` flag rather than a subcommand option.
- **`workflows/` is a distinct component class from `skills/`.** A skill is
  instructions a model follows; a workflow is a script the runtime executes
  over many subagents, invoked as a slash command. The two are not
  substitutes: a workflow earns its place where one charge runs identically
  over many items whose defects are independent, and where no step needs
  operator input mid-run.
- **Omit `version`** for an internal fast-iterating tool: the commit SHA then
  drives updates (every commit is a new version). Set `version` only for
  stable releases users opt into.
- A plugin's own `hooks/hooks.json` runs while the plugin is enabled; it does
  NOT install hooks into a consuming project. harnex therefore does not use
  plugin hooks — it WRITES project-native hook files into `${CLAUDE_PROJECT_DIR}`.
- Install scopes: user / project / local / managed. Distribution via git-hosted
  marketplace (`owner/repo`, any git URL, local path) or `--plugin-dir` for dev.
