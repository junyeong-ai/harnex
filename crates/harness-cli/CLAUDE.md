# harness-cli

Thin clap binary over `harness-core`: clap dispatch and envelope wrapping, no
business logic. `.claude/rules/envelope.md` owns what a command writes and the
commands that write something else.

## Exit codes

| Code | Meaning |
|---|---|
| `0` | Success (no findings, or only advisory `Minor`/`Info` findings) |
| `1` | At least one gating `Finding` (`Severity::fails_gate()` — `Blocker` or `Major`), or any failure a result without a severity reports |
| `2` | Runtime failure (config not found, IO failure, invalid arguments) |

The gate threshold is the single source of truth `Severity::fails_gate()`
(returns true for `Blocker | Major`). Every command that reports `Finding`s
decides exit 1 via
`findings.iter().any(|f| f.severity.fails_gate())` — keep it identical across
sites. To change the threshold, edit `fails_gate`, never the call sites. A
result that carries no severity — a `PermissionFinding` or a
version verdict — exits 1 on any failure it reports.

## Shell completions

`completions <shell>` delegates to `clap_complete::Shell::value_variants()` —
never hand-maintain the shell list.

## Adding a subcommand

1. Create `commands/<group>.rs` exposing a clap `enum SomeCommand` plus
   `pub fn run<W: Write>(cmd, out) -> Result<ExitCode>`.
2. Each match arm calls into `harness-core`, then `write_envelope_success`.
3. Register the group in `main.rs` `Cli::Command` enum.
4. For options that mirror a closed enum, use the enum's `ALL/as_str`:

   ```rust
   #[arg(long, value_parser = silence_state_values())]
   silence: String,
   ```

   Backed by a free fn returning `Vec<&'static str>` derived from the
   enum's `ALL`. Hardcoded string lists drift; this pattern doesn't.
