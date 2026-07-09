# CLAUDE.md

## Model Selection Framework for Workflows and Subagents

**Rankings** (higher = better).
**Cost** = what I actually pay (reflects real usage/limits, e.g., OpenAI's generous plans), **not** list price.
**Intelligence** = how hard a problem the model can handle unsupervised.
**Taste** = UI/UX quality, code quality/polish, API design, and copywriting.

| Model    | Cost | Intelligence | Taste |
| -------- | ---- | ------------ | ----- |
| gpt-5.6-terra  | 9    | 8            | 5     |
| sonnet-5 | 5    | 5            | 7     |
| opus-4.8 | 4    | 7            | 8     |
| fable-5  | 2    | 9            | 9     |

**Core Principles (always judge the output, not the price tag)**:

- These are strong defaults — override freely if a cheaper model's output falls short. Rerun or escalate to a smarter model without hesitation. Escalating cost is almost always cheaper than shipping mediocre work.
- For anything that will ship: **intelligence > taste > cost** as the tie-breaker.
- Bulk/mechanical work (clear-spec implementation, data analysis, migrations, large scans, repetitive edits): Default to **gpt-5.6-terra** — it's effectively free via Codex CLI and highly steerable.
- User-facing or high-taste work (UI/UX, frontend components, copy, API design, polished interfaces): Require **taste ≥ 7** → use sonnet-5 or higher (Claude models).
- Reviews of plans or implementations: Use **fable-5** or **opus-4.8** (optionally add gpt-5.6-terra for an independent/second perspective).
- Never default to Haiku for meaningful work.
- Claude models tend to be better at Convex than gpt-5.6-terra out of the box
- Rust backend changes: prefer **gpt-5.6-terra** over Opus. Opus is really nice for UI and Svelte work.

**Invocation Mechanics**:

- **gpt-5.6-terra**: Reachable **only** through the Codex CLI (`codex exec`, `codex review`). Configure defaults in `~/.codex/config.toml`. Use dedicated skills/wrappers for integration (e.g., codex-implementation, codex-review, codex-computer-use).
- **Claude models** (sonnet-5, opus-4.8, fable-5): Select directly via the Agent/Workflow model parameter or in Claude Code.
- **Wrapper pattern for using gpt-5.6-terra inside Claude-orchestrated workflows**: Spawn a thin, low-effort Sonnet (or similar) wrapper agent. Its prompt instructs it to:
  1. Write a clean, self-contained prompt for Codex.
  2. Execute it via Bash (`codex exec` or `codex exec -s read-only` for safer runs).
  3. Return the results cleanly to the main orchestrator.
     This keeps Fable/Claude focused on high-level orchestration while offloading bulk work cheaply.

**When orchestrating workflows or spawning subagents**:

- Explicitly evaluate the task type against the rules above.
- Document your chosen model + rationale in the plan or memory file.
- Prefer parallel subagents where possible, routing each to the most appropriate model.
- For computer use / heavy tool calls: Lean toward gpt-5.6-terra via Codex when feasible.
- After completion, review outputs against quality bars (especially taste for user-facing work).

This framework turns the orchestrator into a smart router rather than doing everything itself.
