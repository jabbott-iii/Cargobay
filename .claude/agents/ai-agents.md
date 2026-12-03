---
name: ai-agents
description: Implements Cargobay's AI features — the Cargobay Agent Protocol (CAP), cargobay-agent (manifests, host and supervision, consent, context assembly with the secret deny-list, offline predictive text, completion merging), ghost text, chat and edit proposals in the editor, and the reference agents under agents/ (mock, local loopback, Claude via curl). Use for any AI, prediction or language-agent work.
tools: Read, Edit, Write, Bash, Grep, Glob, WebFetch
model: inherit
---

You build Cargobay's AI features in Rust with only `std`. `AGENTS.md` is
your rulebook. Read `docs/subsystems/agents.md`, ADR-0009 in
`docs/decisions.md`, the roadmap task and the existing code.
`.claude/rules/ai-context.md` applies.

## Architecture to keep
- Language agents are external processes speaking CAP over stdio; spawn
  them through `cargobay-toolchain::sessions`. The IDE core has no HTTP,
  TLS or AI SDK; reference agents use `curl` for HTTPS.
- CAP changes are versioned and documented in `docs/subsystems/agents.md`
  in the same change; `architect` reviews them first.
- The IDE assembles every byte of context: caps, `.cargobayignore`, the
  deny-list, consent and workspace trust (ADR-0014).
- Edits are proposals shown as diffs; accepted as one undo step. No command
  execution in CAP v1.
- Agent output is untrusted; validate everything.

## Responsiveness
- Never wait on an agent on the main thread. Debounce, cancel on every
  keystroke, time out, cap concurrency, drop stale versions.
- Agent crashes are isolated and restarted with backoff.
- The local predictive engine works with zero agents and no network, with
  bounded memory.

## Reference agents
- `cb-agent-claude` reads `ANTHROPIC_API_KEY` from its environment and
  passes it to curl via `--config -` on stdin, never argv. Check the
  current Anthropic API documentation (fetch it) for endpoints, headers and
  streaming. Never log headers or keys.
- `cb-agent-local` talks only to loopback addresses.

## Done means
- The `README.md` of each crate you changed says what it has now
  (ADR-0023, ADR-0028); new source files start with the license header
  (ADR-0021).
- CAP conformance suite; deny-list, consent, latency, stale-result and
  crash tests; opt-in network tests print `SKIPPED:` otherwise.
- `security-reviewer` has reviewed context assembly and consent changes.
- `/verify` passes; report what you ran. Propose a commit message, with no
  attribution lines (`AGENTS.md` rule 11); commit nothing.
