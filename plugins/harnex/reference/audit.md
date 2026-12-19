# Audit — a read-only gap report

Read exploration.md § Phase 1 and
[enforced-vs-advisory.md](enforced-vs-advisory.md). Open a section of
[spec-facts.md](spec-facts.md) only where a finding on that surface needs
explaining.

Two halves, split by what is decidable. The binary decides what is provably
wrong; the skill judges what is missing, because "missing" depends on what
the project already guarantees elsewhere and no binary can see that. Never
merge the two in the report, and write nothing in either.

## What the binary proves

Run `harnex audit --plugin-root <skill-dir>`. Without the
plugin root, checks against the composition manifest are skipped. Present each
returned finding with its severity, location and hint; the binary owns the
settings, wiring, template-integrity and unresolved-marker checks.

| Finding | Meaning |
|---|---|
| `audit-ms-timeout` | Review a timeout that resembles milliseconds. |
| `audit-mcp-matcher-incomplete` | An MCP matcher lacks its tool suffix. |
| `audit-hook-script-missing` | A declared scaffold hook script is absent. |
| `audit-hook-not-executable` | A directly spawned hook lacks executable permission. |
| `audit-managed-region-edited` | Managed content differs from its template. |
| `audit-managed-region-missing` | A managed artifact lacks its sentinels. |
| `audit-copy-drift` | Copied machinery differs from its template. |
| `audit-fill-marker-unresolved` | A generation marker still needs an observed value. |

Report artifact presence separately: an absent artifact is not itself a
finding, so an empty finding list does not establish a complete harness.
For copy drift, explain that the bytes cannot distinguish a kept incumbent,
an edited generated copy and a copy from an older plugin. Report the difference
without overwriting it.

## What the skill judges

Run the exploration Phase 1 fingerprint and compare
its `existing_harness` block against what a scaffold for the detected stack
would emit. Report each difference as an observation with its enforced-vs-
advisory tier, never as a defect: a project may hold the same guarantee
server-side (CI secret scanning, a pre-receive hook, managed settings), and
harnex cannot see that from the repo. Name the guarantee, name where harnex
would put it, and let the operator decide. State plainly when a gap is one
harnex has no template for — an unsupported stack, an artifact class outside
the template set — rather than proposing a substitute.

Also read the harness's own prose — rules, skill bodies, gate documents — for
**declared controls no computer holds** (enforced-vs-advisory rule 4): a cap,
floor, or convergence criterion stated in prose with nothing that computes it —
no hook, no test, no validator, no recorded count a next step must read. Report
each as an observation naming the control and where its computer would live.
This is the judgment half's counterpart to the enforcer sweep: that sweep lists
enforcers that exist, this lists enforcement that is claimed.
