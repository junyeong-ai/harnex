# Extend — what each verb writes

Read the section of the verb at hand. Before writing, read the artifacts of the
same kind the project already has and follow their shape.

## extend hook

Read [enforced-vs-advisory.md](enforced-vs-advisory.md) and § Hooks of
[spec-facts.md](spec-facts.md).

`<event-name>` is one of the events spec-facts lists. Claude Code ignores any
other.

1. Choose the runner by the event. `Stop` and `SubagentStop` go through
   `hooks/_stop_runner.sh`, which runs `.sh` files and always exits 0. Every
   other event, `StopFailure` included, goes through `hooks/_runner.sh`, which
   passes the exit code on; its last `case` names the file types it runs.
2. Write the check the operator asked for, and ask what it must refuse where
   the request does not say. Start a `PreToolUse` check on
   `Edit|Write|MultiEdit` from `templates/common/hook-template.sh`.
3. Add the entry to `.claude/settings.json` in the shape of
   `templates/common/hooks.json`.
4. Run the script once on an input it must refuse and once on one it must
   allow, and report both. A hook that never fires looks like one that found
   nothing.

## extend rule

Read [keep-soften-cut.md](keep-soften-cut.md), the sweep in
[exploration.md](exploration.md) and § Rules of [spec-facts.md](spec-facts.md).

Write `.claude/rules/<slug>.md` from `templates/common/rule-template.md`.
Derive it from the enforcers the sweep finds over the files under
`<paths-glob>`. An invariant nothing in the tree enforces does not become a
bullet: report it, and the operator decides whether it is one.

Each bullet names its enforcer with a marked claim, in the grammar the template
carries. `harnex check` resolves it, so a rename fails the gate instead of
leaving a bullet that points nowhere.

Run `harnex context resolve <a file under the glob>` and confirm that it lists
the rule. A rule whose glob matches nothing is valid and never loads.

## extend skill

Write `.claude/skills/<name>/SKILL.md` from
`templates/common/skill-template.md`, with the `description` filled from the
request. Leave out `name`, which defaults to the directory. Keep
`disable-model-invocation: true` until the operator has filled the steps: Claude
runs a skill without it on its own judgment, finished or not.

## extend permission

Read § Permissions of [spec-facts.md](spec-facts.md).

Append the rule to the array of `permissions` the verb names. Tell the operator
what the pattern reaches beyond what they named, and for an `allow`, which
`deny` or `ask` rule overrides it. Refuse an `allow` for a read-only built-in
such as `ls`, `cat` or `git status`, which never prompts.

## extend pattern

Read the pattern's entry in [patterns.md](patterns.md) and its `[[pattern]]`
entry in `templates/patterns/manifest.toml`. Of [spec-facts.md](spec-facts.md)
read § Hooks where the pattern wires a hook and § Sandbox where it adds a
`sandbox` entry.

1. Observe in the project what the entry and the markers in its templates ask
   for.
2. Write each `template` in `files` to its `destination`, with every
   `harnex-fill` marker replaced by what you observed, or by "none observed
   yet" and what then applies.
3. Where an earlier install left a file the entry no longer lists, carry what
   the project wrote in it into the new files. Then delete it with its entries
   in `harness.toml` and the settings.
