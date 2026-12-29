# 2026-12-25 — proposal: Phase 9 (*parisā*) — memory that knows who spoke, decisions that name their grounds

Phase 9's remaining three items (3.27, 3.28, 3.29), written down before any code, in the shape the two Phase 8 proposals used. Each item ends with the question it asks the owner and a recommendation.

**All three are built now.** The proposal text is kept as it was written on 2026-12-25; the *Shipped* line under each item, added 2026-12-29, says what `main` does and where that differs.

What existed on 2026-12-25, so the proposal is about joining it rather than inventing:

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

**Shipped** in 4.1.0 (#671); the consent step is on `main`, not released yet (#701). As recommended: both fields are stored with the memory, the default scope is `team`, and recall takes `--by` and `--scope`. Different: only the memory's owner approves a `personal` hit, never the operator for them. The owner names themselves with `bwoc chat --team <id> --as <name>`, sees the text and answers each time, and one yes covers one answer. See `notes/2026-12-26_memory-speaker.md` and `notes/2026-12-28_personal-memory-consent.md`.

## 3.28 — a decision names the words it rests on

**Proposal.** The council record gains two fields: `grounds` (a list of `{chat, message_index}` or `{doc, path}` references) and `kind` on every participant entry in `votes`/`dissent`. `propose` accepts `--grounds <ref>…`, and `resolve` refuses a decision with an empty `grounds` unless `--no-grounds` is passed explicitly. The record stays append-only; the reference list is fixed at propose time.

**What it buys.** A decision can be read back to the sentences that produced it, and a reader can see whether the people who voted were people. It also gives `bwoc council` (v3.18) something to render.

| Question | Recommendation |
|---|---|
| Reference shape | **(file, index) pairs**, not free text — a path plus a line or message index is checkable; a quote is not. |
| Are grounds mandatory? | **For a `council` decision, yes**; `--no-grounds` is the escape hatch for a decision made outside a conversation, and it is recorded as such. |
| Do votes need `kind`? | **Yes** — the same reason team chat does: a reader must be able to tell a person from an agent. |

**Shipped** in 4.1.0 (#672 for the plugin, #679 for `bwoc council`). As recommended: checkable references, mandatory grounds with a recorded `--no-grounds`, and a `kind` on every vote. Different: the flag is `--ground <path[:line]>`, repeatable; both reference shapes became one, `{path, index?}`; and a `dissent` entry carries no `kind`, so read it from that participant's vote. See `notes/2026-12-26_decision-grounds.md`.

## 3.29 — one visibility rule per team

**Proposal.** `modules/teams/<team>/visibility.toml` (or the team's existing `.bwoc/teams/<id>/` directory) declares the rule in three lines: what a participant sees (`own` + `shared` by default), whether `personal` memory is ever injected (`never` by default), and who may lift it (`operator`). Every surface that injects context — the turn's team-chat block, memory recall, a decision record — reads that file rather than deciding for itself.

**What it buys.** One place to answer "can agent A show agent B's person-private note to a human?", and one place to change the answer.

| Question | Recommendation |
|---|---|
| Default for a team with no file | **own + shared, `personal` never** — the safe reading, and no team is broken by the absence of the file. |
| Where does the file live | **The team directory**, beside `tasks.jsonl` and `chat.jsonl`: a team's rules travel with the team. |
| Who can change it | The operator; an agent may read it, never write it. |

**Shipped** on `main`, not released yet (#673). As recommended: the defaults are own + shared and `personal` never, and only the operator may lift the rule. Different: there is no `visibility.toml`. The rule is an optional `[visibility]` table (`see`, `personal`, `lift`) in the team's own file, `.bwoc/teams/<id>.toml`. `personal = "with-consent"` lets a session ask the memory's owner; it does not serve anything by itself. `see` is recorded and nothing reads it yet. See `notes/2026-12-26_team-visibility.md`.

## The order, and why

3.27 first (memory attribution is the data), then 3.28 (decision grounds reference messages, which exist), then 3.29 (the policy that governs both). Each is a separate PR; none needs the others to compile.

## Status / deferred

- Built: 3.27 and 3.28 in 4.1.0; 3.29 and the consent step of 3.27 are on `main`, for the release after 4.3.2. Phase 9 is defined in `docs/{en,th}/ROADMAP.*.md`; its first two items, 3.25/3.26, shipped in 4.0.0.
- Still open: nothing reads `see`.
- Sibling proposals: `notes/2026-12-25_skill-trust-proposal.md` (#659) and `notes/2026-12-25_facts-and-migrate-4-proposal.md` (#660), both merged and implemented in 4.0.0.
