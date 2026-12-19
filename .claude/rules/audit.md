---
paths:
  - "crates/harness-core/src/audit/**"
governs:
  concept: the harness-engineering compliance gate
  live_truth:
    - crates/harness-core/src/audit
---

# audit — harness-engineering compliance gate

`AuditCheckKind` says what each check asks, and each `audit/<name>.rs` argues
what it refuses to judge.

Adding a sub-auditor:
1. Add one documented `Variant => "…"` line to the `AuditCheckKind` `wire_enum!`
   block; the compiler then names the arm `ProjectAuditor::run` lacks.
2. Implement it in `audit/<name>.rs` with visibility `pub(crate)` — only
   `ProjectAuditor` exposes a public entry.
3. Add its slugs to `AuditFindingSlug` and explain each in the plugin's audit
   mode (`audit_slug_sync`).

**Judge values and structure, never a stand-in for behaviour.** A filename, a
script's name, or any other stand-in for what a verifier's body does is a guess
dressed as a check: it flags the correct spelling it does not recognize and
passes the incorrect one it does. Where an invariant is decidable only at
generation, it is enforced in the template and this auditor stays silent. The
cost of an audit false positive is operator distrust; the benefit is detecting a
class of defects validators do not, and anything short of that ratio belongs in
`validate`. Per `keep-soften-cut`, a numeric threshold ships as a `Minor`
advisory.

**Coverage is not a finding.** A destination the project declined and one never
generated produce the same absence, and the manifest cannot tell them apart, so
an absent artifact leaves the exit code 0 and `findings` empty. An upgrade reads
`coverage` for `present: false`.

**Where an example of a marker goes.** Three reserved grammars exist — the
managed sentinel, the fill marker, and the evidence `file:` claim — and each is
an exact-match token, so writing one literally in prose that a scan reaches
makes that file a finding. The claim reader skips a fenced block and an HTML
comment, so an example of a claim goes in one; the two sentinel readers read raw
text, so an example of a sentinel or a fill marker is paraphrased.
