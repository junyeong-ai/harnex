---
paths:
  - "crates/harness-core/src/audit/**"
governs:
  concept: the harness-engineering compliance gate
  live_truth:
    - crates/harness-core/src/audit
---

# audit — harness-engineering compliance gate

Each `audit/<name>.rs` argues what it refuses to judge.

**Judge values and structure, never a stand-in for behaviour.** A filename, a
script's name, or any other stand-in for what a verifier's body does is a guess
dressed as a check: it flags the correct spelling it does not recognize and
passes the incorrect one it does. Where an invariant is decidable only at
generation, the template enforces it and this auditor stays silent. An audit
false positive costs the operator's trust in every other finding. A numeric
threshold ships as a `Minor` advisory.

**Coverage is not a finding.** A destination the project declined and one never
generated produce the same absence, and the manifest cannot tell them apart, so
an absent artifact leaves the exit code 0 and `findings` empty.

**Where an example of a marker goes.** The managed sentinel, the fill marker and
the evidence `file:` claim are each an exact-match token, so writing one
literally in prose that a scan reaches makes that file a finding. The claim
reader skips a fenced block and an HTML comment, so an example of a claim goes
in one. The two sentinel readers read raw text, so an example of a sentinel or a
fill marker is paraphrased.
