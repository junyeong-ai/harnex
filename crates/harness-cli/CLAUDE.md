# harness-cli

Clap dispatch and envelope wrapping; business logic goes to `harness-core`.
`.claude/rules/envelope.md` owns what a command writes.

Decide exit 1 by `findings.iter().any(|f| f.severity.fails_gate())` in every
command that reports `Finding`s, and change the threshold only in
`Severity::fails_gate`. A result that carries no severity — a
`PermissionFinding`, a version verdict — exits 1 on any failure it reports. A
runtime failure, invalid arguments included, exits 2.

Derive the values of an option that mirrors a closed enum from that enum's `ALL`
(`value_parser = silence_state_values()`), never from string literals, which
keep parsing after the enum moves.
