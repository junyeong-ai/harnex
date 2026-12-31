---
description: "What a review in this project reads, asks and files: how the scope resolves, the lenses, what a Blocker must show, which findings may be fixed unattended, and the finding format."
when_to_use: "Load before reviewing, critiquing or auditing a change or a design document, including a review asked for in conversation with no review skill invoked."
user-invocable: false
---

# What a review judges by

## Scope

The request names what is under review:

- A revision range: what its commits changed since the merge base, as
  `git diff main...HEAD` shows it. `git diff main..HEAD` adds whatever `main`
  gained since, reversed.
- Nothing named: the uncommitted work, as `git status --short -uall` lists it.
  `git diff` leaves out a file nobody has added yet.
- A path or glob: those files whole, so nothing in them is pre-existing.

An empty scope ends the review. Say so, and review nothing in its place.

Read the instructions that go with the files in scope.
`harnex context resolve <files>` names the ones that load for them, and a diff
loads none of these. `harnex governs resolve <files>` names the rules that
describe them, some of which no read loads. Without the binary, read the rules
whose `paths:` match and each `CLAUDE.md` above the files. Text that still
describes what the change replaced is a defect of the change.

<!-- harnex-fill: other text this project keeps beside its code — a package
     doc, an OpenAPI file, a schema next to its migration — or "none observed
     yet" -->

## Lenses

Put each question to the scope:

- **completeness** — Does the change meet the whole requirement, failure paths
  included? Check what its author says was done, such as every caller updated
  or a deferred case recorded, against the tree.
- **project-rules** — Does it break a rule this project wrote down?
- **logic** — Is it correct on the paths no test exercises?
- **tests** — Would each new test fail if its subject broke? One that runs over
  an empty fixture, or puts a stub in place of its subject, passes and checks
  nothing. Would a type, a gate or a test already there fail as well? Then the
  new one adds only its cost.
- **surplus** — Does the change bring an option, a check, a rule, a document or
  an abstraction that nothing uses and nobody asked for? The repair is to take
  it out. The request or a commit body says what was asked for. With neither to
  read, say so and file none.
- **root-cause** — Does a fix remove the cause where it lives and at every site
  that shares it, or only hide the symptom?
- **duplication** — Does the change bring a second name, or a second
  implementation, for something this project already has?
- **extensibility** — Will the next change here be cheap?

<!-- harnex-fill: a question this project's own defects raise again and again —
     a tenancy check, a money rounding, a translation left behind — or "none
     observed yet" -->

## Severity

- **Blocker** stops the change. It names a harm from the list below and the
  party it reaches, and it shows a witness.
- **Major** is a defect that is missing one of those.
- **Minor** reaches no party: wording, formatting, the shape of a record.

| Harm | The change would |
|---|---|
| `user` | give a person using the product a wrong result, or lose their work |
| `data` | corrupt or expose data, or widen what a permission or credential reaches |
| `release` | break the build, a release, a deploy or a migration |
| `contract` | break an interface, schema or approved decision another party relies on |
| `instruction` | ship an instruction or a claim that, followed as written, leads an agent or a person into one of the harms above; name that harm too |

<!-- harnex-fill: harms this project adds — a regulated record, a published
     SLA, a cost ceiling — or "none observed yet — the five above" -->

A witness is something you read or ran that shows the defect: the line the
change contradicts, an input and the wrong result it gives, a failing command.
A path that no input you can construct reaches is not a witness. Neither is a
search that found nothing, which shows that the term missed and not that the
thing is absent.

Test each finding against the code before filing it. Drop one the evidence
contradicts. File one you cannot settle as Major, and say what blocked the
check.

The working tree can hold the operator's uncommitted work, so run there only
what reads, and the project's own tests and checks. Any other command that could
write or delete, or a check that needs the code changed first, such as whether a
test fails once its subject is broken, runs in the copy `harnex probe open
<commit>` makes and `harnex probe close <path>` removes. The copy holds the
commit alone, so bring in first any uncommitted work under review. Run nothing
whose effect leaves the copy, such as a deploy or a write to a shared database.

List a defect the change neither introduced nor set out to fix under a
`Pre-existing` heading after the others. It does not block the change and is
not fixed with it, because taking it in widens what every later pass has to
read.

## Citation

A finding cites the authority that confirms it, or `judgment`. The review loop
edits unattended on an authority and never on a judgment, so cite an authority
only where it would confirm this defect without you:

| Citation | It confirms the finding when |
|---|---|
| `rule:<slug>` | the text of `.claude/rules/<slug>.md` states the constraint that is broken |
| `lint:<code>` | a lint or type check the project runs reports it |
| `test:<name>` | a test the project had before this review fails on it |
| `gate:<name>` | a CI or pre-commit gate fails on it |
| `run:<command>` | the command, run on the code under review, crashes or loses data on an input its callers can give, or contradicts a text you quote: the request, a document of the project, the interface's own contract |

<!-- harnex-fill: sources this project's own tooling adds — a schema check, a
     codegen guard, a structural fitness function — or "none observed yet" -->

Everything else is `judgment`, however sure you are of it. Treat a citation
this table does not cover as `judgment`.

## Format

Say what you read before what you found: a review that found nothing and one
that read nothing otherwise look the same. Then one line per finding, Blockers
first:

```
- **[<severity>]** path:line — <what is wrong; for a Blocker, its witness and the party> [<citation>] harm:<harm>
```

Only a Blocker carries `harm:`.
