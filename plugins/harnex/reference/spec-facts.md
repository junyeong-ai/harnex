# Claude Code facts a harness depends on

Each fact here is one whose wrong version still parses: the harness looks right
and does not work. The pages named in the headings, under
https://code.claude.com/docs, are the source and they change. Re-read the page
before a guard rests on a fact from it.

## Hooks (/en/hooks)

- **Events.** Claude Code ignores a name it does not know, as one before 2.1.335
  does `Interrupt`:
  <!-- harnex-managed:start spec-facts-hook-events -->
  SessionStart, SessionEnd, Setup, UserPromptSubmit, UserPromptExpansion,
  PreSkillShellCommand, PreToolUse, PostToolUse, PostToolUseFailure,
  PostToolBatch,
  PermissionRequest, PermissionDenied, Stop, StopFailure, Interrupt,
  SubagentStart, SubagentStop, Notification, MessageDisplay, PreCompact,
  PostCompact,
  PreModelSwitch, PostModelSwitch,
  InstructionsLoaded, ConfigChange, CwdChanged, DirectoryAdded, FileChanged,
  WorktreeCreate, WorktreeRemove, TaskCreated, TaskCompleted, TeammateIdle,
  Elicitation, ElicitationResult.
  <!-- harnex-managed:end spec-facts-hook-events -->
- **A hook blocks by exit 2 or by the decision in the JSON it prints, and only
  on an event that can be blocked.** Exit 1 and every other code report an error
  and let the action through, unless stdout is valid JSON output, whose fields
  then decide alone. After `PostToolUse` the tool has already run, so exit 2
  there only tells Claude, and on others, such as `Interrupt`, it does nothing:
  the page's table of exit code 2 per event says which. What a hook that exits 0
  writes to stderr goes to the debug log alone.
- **On `TaskCompleted`, `TeammateIdle`, `Stop` and `SubagentStop`, exit 2 blocks
  nothing when stdout is blank and stderr holds `No such file` or `can't open`.**
  Claude Code takes that for a missing script. A check that forwards the stderr
  of the tool it runs prints `decision: "block"` with a `reason` on stdout
  instead, and exits 0.
- **A hook that reaches its timeout blocks nothing**, except on
  `PreModelSwitch`, where it blocks the switch. The call goes ahead, so a guard
  that becomes slow enough stops guarding. `onFailure: "block"` (2.1.295)
  makes a failure or a timeout act as exit 2. It does nothing on `Stop`,
  `SubagentStop`, `TaskCompleted` and `TeammateIdle`, nor on an `async` hook,
  whose `timeout` Claude Code does not enforce.
- **`timeout` is in seconds.** The `timeout` inside a Bash tool call's input is
  in milliseconds.
- **Matchers.** One made of letters, digits, `_`, `-`, spaces, `,` and `|` is a
  list of exact names. Any other character makes the whole matcher an
  unanchored regex, so `Edit.*` also matches `NotebookEdit`. On `FileChanged`
  and `StopFailure` only `|` separates names. `mcp__<server>` is a name no tool
  has: write `mcp__<server>__.*`. On `PreToolUse` and `PermissionRequest`,
  `Bash` also matches what the Monitor tool runs, and it never matches a
  PowerShell call. The tool that starts a subagent is `Agent`,
  and the page does not say that a matcher with its old name, `Task`, still
  matches.
- **`SessionStart` sources.** A hook that injects context matches all of them,
  because after `compact`, `clear` and `fork` what it injected before is gone:
  <!-- harnex-managed:start spec-facts-session-start-sources -->
  startup, resume, clear, compact, fork.
  <!-- harnex-managed:end spec-facts-session-start-sources -->
- **On `Stop` and `SubagentStop`, three answers make Claude go on**: exit 2,
  `decision: "block"` and `additionalContext`. A hook that only informs exits 0
  with `systemMessage`.
- **Each channel has one reader.** `systemMessage` reaches the operator, and
  `hookSpecificOutput.additionalContext` reaches Claude. Plain stdout reaches
  Claude on `SessionStart`, `UserPromptSubmit`, `UserPromptExpansion` and
  `PostModelSwitch` alone. Past 10,000 characters, Claude gets a file path and
  the first 2,000.
- **`additionalContext` from `PreToolUse` arrives with the tool's result**, so
  it cannot change the call it fired on.
- **Write `additionalContext` as facts, not as instructions.** Text that reads
  like a system command can trigger Claude's defence against injected prompts,
  and Claude then shows it to the operator instead of using it.
- **`if` is evaluated on `PreToolUse`, `PostToolUse`, `PostToolUseFailure`,
  `PermissionRequest`, `PermissionDenied` and `PreSkillShellCommand`.** On any
  other event a hook that sets it never runs.
  `once` is ignored in a settings file.
- **A command that a skill injects as it loads** (`` !`cmd` ``) fires
  `PreSkillShellCommand` (2.1.332) and not `PreToolUse`. Wire a check on shell
  commands to both.
- **A child process keeps its hook open.** One started with `&` that inherits
  stdout and stderr holds the hook for up to 10 seconds, and blocks the call
  when the hook had printed an allow. Redirect both streams.
- **`WorktreeCreate` makes the worktree and does not announce it.** Claude Code
  reads the hook's stdout as the new path, and any non-zero exit fails the
  creation.
- **A hook starts in the session's current directory.** Name its script from
  `${CLAUDE_PROJECT_DIR}`, with `args`, so that a path holding a space stays one
  argument.

## Permissions (/en/permissions)

- **Order.** Deny comes first, then ask, then allow, over the lists of every
  settings file together. An allow lifts neither of the others.
- **File rules.** Claude Code checks files against `Read(path)` and
  `Edit(path)` alone. A path rule for another file tool is accepted and never
  read.
  `Edit(path)` covers:
  <!-- harnex-managed:start spec-facts-covered-by-edit-rules -->
  MultiEdit, NotebookEdit, Write.
  <!-- harnex-managed:end spec-facts-covered-by-edit-rules -->
  `Read(path)` covers:
  <!-- harnex-managed:start spec-facts-covered-by-read-rules -->
  Glob, Grep.
  <!-- harnex-managed:end spec-facts-covered-by-read-rules -->
- **What a file deny reaches.** A `Read` deny also blocks Edit and Write, and
  not NotebookEdit, so a path nothing may change needs the `Edit` deny. Both
  reach redirections and commands such as `cat`, `head`, `tail`, `sed` and
  `tee`. Only in a session the sandbox runs in do they reach a script that opens
  the file itself, and there within the wildcard limit the Sandbox section gives.
- **Paths.** In project settings `/path` starts at the project root and
  `//path` at the filesystem root, so `Edit(/etc/hosts)` guards a file of the
  project. A bare file name matches at any depth.
- **Bash matching.** `*` stands for any text, spaces included. `Bash(ls *)`
  does not match `lsof`, and `Bash(ls*)` does. `:*` is the same wildcard as
  ` *` and only at the end, so `Bash(pnpm gate:*)` never matches
  `pnpm gate:fast`. `npx`, `docker exec`, `mise exec` and `devbox run` are not
  looked through, so `Bash(npx *)` allows any program: write
  `Bash(npx <tool> *)`.
- **`Tool(param:value)`** matches one input parameter, in a deny or ask rule. A
  rule naming one of these is ignored:
  <!-- harnex-managed:start spec-facts-primary-content-fields -->
  Bash:command, Edit:file_path, Glob:path, Grep:path,
  NotebookEdit:notebook_path, PowerShell:command, Read:file_path,
  WebFetch:url, Write:file_path.
  <!-- harnex-managed:end spec-facts-primary-content-fields -->
- **PowerShell is a tool of its own**, which no `Bash` rule governs. The
  templates cover Bash alone, so a project that turns PowerShell on needs the
  deny rules again as `PowerShell(…)`.
- **Scope.** `.claude/settings.json` is ignored for some keys and values, such
  as `permissions.defaultMode` `auto` and `bypassPermissions` and the
  managed-only `allowManagedHooksOnly`. `harnex validate settings` names each.

## Sandbox (/en/sandbox-reference, /en/settings-reference)

- **`sandbox.filesystem.denyWrite` holds only in a session the sandbox runs
  in**, and there over every process a shell command starts. Edit and Write are
  not its concern.
- **Its paths are not permission paths.** In project settings `./x` and `x`
  start at the project root, and `/x` at the filesystem root.
- **On Linux and WSL2 the only wildcard is a trailing `/**`**, so `./src/*`
  covers nothing but a path named `*`, and an `Edit` deny such as `Edit(*.pem)`
  does not reach a sandboxed command.
- **A command still runs outside it** when `sandbox.excludedCommands` names it;
  when Claude retries it there, unasked in `bypassPermissions` mode, until
  `sandbox.allowUnsandboxedCommands` is `false`; and when the sandbox cannot
  start on the machine, until `sandbox.failIfUnavailable` is `true`. A
  developer's own `sandbox.filesystem.disabled` lifts every path limit.
- **Protected already.** The sandbox refuses a write to these, so they need no
  entry:
  <!-- harnex-managed:start spec-facts-sandbox-protected -->
  `.claude/settings.json`, `.claude/settings.local.json`, `.mcp.json`
  <!-- harnex-managed:end spec-facts-sandbox-protected -->

## Skills (/en/skills)

Claude Code ignores a frontmatter key outside this list without a word:

<!-- harnex-managed:start spec-facts-skill-keys -->
name, description, when_to_use, argument-hint, arguments,
disable-model-invocation, user-invocable, allowed-tools, disallowed-tools,
model, effort, context, agent, background, hooks, paths, shell, metadata,
license, compatibility.
<!-- harnex-managed:end spec-facts-skill-keys -->

## Rules (/en/memory)

- **A rule loads in every session** when it has no `paths:` and when its
  frontmatter is not valid YAML. A glob that starts with `*` is not, unless it
  is quoted.
- **`paths:` is a list of gitignore patterns.** The last pattern a path matches
  decides. A pattern with no inner `/` matches at every depth. `[…]` stands for
  one character, so the directory `app/[id]` is written `app/\[id\]`. Write
  `src/**/*` and not `src/**`, which may also cover a `src` deeper down.
