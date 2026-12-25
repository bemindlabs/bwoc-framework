# 2026-12-25 — proposal: Phase 9 (*parisā*) — memory that knows who spoke, decisions that name their grounds

Phase 9's remaining three items (3.27, 3.28, 3.29), written down before any code, in the shape the two Phase 8 proposals used. **Nothing here is implemented.** Each item ends with the question it asks the owner and a recommendation.

What exists, so the proposal is about joining it rather than inventing:

- **Communication.** `TeamChatMessage { from, text, ts, kind }` — `kind` is `agent` (default, omitted when written) or `human` (4.0.0), and `bwoc team say --as <name>` lets a person post.
- **Memory.** `bwoc-core::deep_memory` is a shell-interface `DeepMemory` (`wake-up`, `search`, `mine`) over an agent's Tier-2 store, plus the file-based `memories/`.
- **Decisions.** `modules/plugins/council/council-sangha-7` already records a decision as JSON: append-only rounds and votes, quorum, `outcome`, `dissent`, no tie-break by design.

## 3.27 — memory keeps its speaker

**Proposal.** A memory write records `speaker` (a participant id) and `scope` (`team` | `participant` | `personal`), as two fields on whatever `mine` produces today — the deep-memory command already receives a path and a mode, so the shape is a front-matter/JSON field, not a new store. Recall gains `--by <participant>` and `--scope <scope>`; a `personal` hit is served only when that participant (or the operator) approves it for this call, the same per-instance approval shape Mind's `I-6` states.

**What it buys.** "What did Kla decide about the SLA?" becomes answerable without reading everyone's notes, and a person can see their own memory attributed instead of anonymous prose.

| Question | Recommendation |
|---|---|
| Where do `speaker`/`scope` live? | **In the memory record**, produced by `mine`; the store stays the backend's. |
| Who may write `personal`? | The participant, or an agent acting in a turn that participant started. |
| What is the default scope? | `team` — memory is shared unless someone marks it otherwise. |

## 3.28 — a decision names the words it rests on

**Proposal.** The council record gains two fields: `grounds` (a list of `{chat, message_index}` or `{doc, path}` references) and `kind` on every participant entry in `votes`/`dissent`. `propose` accepts `--grounds <ref>…`, and `resolve` refuses a decision with an empty `grounds` unless `--no-grounds` is passed explicitly. The record stays append-only; the reference list is fixed at propose time.

**What it buys.** A decision can be read back to the sentences that produced it, and a reader can see whether the people who voted were people. It also gives `bwoc council` (v3.18) something to render.

| Question | Recommendation |
|---|---|
| Reference shape | **(file, index) pairs**, not free text — a path plus a line or message index is checkable; a quote is not. |
| Are grounds mandatory? | **For a `council` decision, yes**; `--no-grounds` is the escape hatch for a decision made outside a conversation, and it is recorded as such. |
| Do votes need `kind`? | **Yes** — the same reason team chat does: a reader must be able to tell a person from an agent. |

## 3.29 — one visibility rule per team

**Proposal.** `modules/teams/<team>/visibility.toml` (or the team's existing `.bwoc/teams/<id>/` directory) declares the rule in three lines: what a participant sees (`own` + `shared` by default), whether `personal` memory is ever injected (`never` by default), and who may lift it (`operator`). Every surface that injects context — the turn's team-chat block, memory recall, a decision record — reads that file rather than deciding for itself.

**What it buys.** One place to answer "can agent A show agent B's person-private note to a human?", and one place to change the answer.

| Question | Recommendation |
|---|---|
| Default for a team with no file | **own + shared, `personal` never** — the safe reading, and no team is broken by the absence of the file. |
| Where does the file live | **The team directory**, beside `tasks.jsonl` and `chat.jsonl`: a team's rules travel with the team. |
| Who can change it | The operator; an agent may read it, never write it. |

## The order, and why

3.27 first (memory attribution is the data), then 3.28 (decision grounds reference messages, which exist), then 3.29 (the policy that governs both). Each is a separate PR; none needs the others to compile.

## Status / deferred

- Not started. Phase 9 is defined in `docs/{en,th}/ROADMAP.*.md`; 3.25/3.26 shipped in 4.0.0.
- Sibling proposals: `notes/2026-12-25_skill-trust-proposal.md` (#659) and `notes/2026-12-25_facts-and-migrate-4-proposal.md` (#660), both merged and implemented in 4.0.0.
