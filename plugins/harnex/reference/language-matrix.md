# Language matrix — which stacks get which templates

## Detection

Match every row whose signal is present, per workspace member in a monorepo. A
lockfile shows that a stack is here and never that it is the only one, so two
signals mean two language tiers.

| Signal | Templates |
|---|---|
| `package.json` with any of `pnpm-lock.yaml`, `package-lock.json`, `yarn.lock` | `typescript` |
| `pyproject.toml` | `python` |
| `Cargo.toml` | `rust` |
| `settings.gradle{,.kts}`, `build.gradle{,.kts}` or `pom.xml` | `jvm` |

A stack in no row gets the foundation tier alone. Never give it a neighbour's
profile: a wrong formatter rewrites its source, and an absent one changes
nothing. A project on Bun is such a stack, because the `typescript` hook reads
its input with `node`, which that project need not have.

## Gate runner

A project whose gates run through `just`, `make`, `poe`, `task` or another
runner prompts on every gate until `permissions.allow` holds
`Bash(<runner> *)`. Add that rule where the project's documents, task files or
CI call the runner by its own name. Add none where a rule already covers the
call, as `Bash(uv *)` covers `uv run poe lint`, and none for a runner the
project does not declare.
