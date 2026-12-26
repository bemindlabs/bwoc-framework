# BWOC Framework — Buddhist Way of Coding

Environmental intelligence infrastructure for AI agents: programs they can run, memory they keep, and messages they can check. One `AGENTS.md` runs on twenty-two backends; one CLI incarnates those agents, starts and stops them, and retires them.

[![GitHub stars](https://img.shields.io/github/stars/bemindlabs/bwoc-framework?style=flat&logo=github)](https://github.com/bemindlabs/bwoc-framework/stargazers)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.85%2B-orange.svg)](https://www.rust-lang.org/)
[![Platforms](https://img.shields.io/badge/platforms-macOS%20%7C%20Linux%20%7C%20Windows-lightgrey.svg)](#tech-stack)
[![Docs](https://img.shields.io/badge/docs-EN%20%7C%20TH-blue.svg)](docs/en/)
[![Status](https://img.shields.io/badge/status-4.1%20%C2%B7%20Phase%209%20paris%C4%81-green.svg)](#status)
[![PRs Welcome](https://img.shields.io/badge/PRs-welcome-brightgreen.svg)](CONTRIBUTING.md)

Buddhist principles are used here as **engineering thinking aids** — not religious interpretation. Pali terms are section names; the content is technical.

> [Philosophy](modules/agent-template/docs/en/PHILOSOPHY.en.md) · [Vision](VISION.md) · [Docs, English and Thai](docs/en/) · [Compatibility contract](docs/en/COMPATIBILITY.en.md) · [Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md)

![BWOC — one agent at the centre, ringed by the runtime, memory, trust, team and models it works in](assets/cover.png)

## What It Is

- **One file per agent.** `AGENTS.md` is the single source of truth; every backend reads it through a symlink (`CLAUDE.md`, `CODEX.md`, `KIMI.md`, …). No backend is favoured.
- **Backend-neutral.** Twenty-two declared backends: Claude, Antigravity, Codex, Kimi, Copilot, Grok, Pi, Oh My Pi, Devin, Droid, OpenCode, Kilo, Hermes, Qoder, Qwen Code, Cursor, Mastra Code, Anthropic, Ollama, any OpenAI-compatible endpoint, OpenRouter, LiteLLM.
- **A runtime when you want one.** `bwoc-harness` runs the agent loop itself — tools, permission policy, OS sandbox, checkpoints, OpenTelemetry — so self-hosted and private models get the same guardrails as a vendor CLI.
- **Memory you can read.** Plain files, an index capped at 200 lines, and from 4.1 a record of who said what.
- **A fleet, not a folder of scripts.** Teams with one shared task list, signed messages between agents, and per-task git worktrees so two agents never write the same file.

## What 4.x Changed

| Release | Change |
| --- | --- |
| 4.0.0 | A skill that claims operations must be a program: `bwoc check` fails a `[contract].exposes` skill with no `[runtime]`. `bwoc migrate <workspace> --to 4` writes a stub to start from. `bwoc skill trust` pins the exact bytes that may run, and `bwoc skill run` calls one without a model. The 3.2/3.4 entry points are gone — see the removal table in [`COMPATIBILITY.en.md`](docs/en/COMPATIBILITY.en.md#removed-in-400). |
| 4.1.0 | Memory keeps its speaker and scope, and a `personal` memory stays out of every session that does not ask for it. A council decision must name its grounds (`--ground`), or record that it has none (`--no-grounds`). Team-chat lines say whether a person or an agent spoke. |

Still on 3.x? One command moves a workspace forward, keeping a backup:

```bash
bwoc migrate <workspace> --to 4 --yes
```

## Install

**Homebrew** (macOS and Linux, pre-built — no Rust toolchain):

```bash
brew tap bemindlabs/bwoc https://github.com/bemindlabs/bwoc-framework
brew trust bemindlabs/bwoc   # Homebrew 6.x+ refuses formulae from untrusted third-party taps
brew install bwoc
```

Installs all three binaries: `bwoc`, `bwoc-agent`, `bwoc-harness`. On Windows, download the `.zip` from [Releases](https://github.com/bemindlabs/bwoc-framework/releases/latest).

**From source** (needs a [Rust toolchain](https://rustup.rs/); Rust 1.85 or newer):

```bash
./scripts/install.sh
```

**CLI only**, without the daemon or the harness:

```bash
cargo install --path crates/bwoc-cli --locked --force
```

## Quick Start — a session in any repository

```bash
cd any-repo
bwoc auth set anthropic   # or export ANTHROPIC_API_KEY, or just have Ollama running
bwoc                      # a coding session right here, no workspace and no agent
```

On a terminal, bare `bwoc` opens a full-screen chat on `bwoc-harness` in the current directory. The prompt carries the environment (working directory, OS, date, git state) and every `AGENTS.md` / `CLAUDE.md` from the git root down. Pick the provider with `--backend` / `--model`, or `BWOC_BACKEND` / `BWOC_MODEL`, or a `[runtime]` table in `.bwoc/config.toml`. On a Claude Code, Codex, Antigravity, Kimi, Copilot or Grok subscription, `bwoc --backend claude` (or `codex`, `agy`, `kimi`, `copilot`, `grok`) hands the session to that CLI on its own login, with no API key. In a pipe, bare `bwoc` prints the banner instead; `bwoc about` shows it on demand. Details: [`HARNESS.en.md` §Quick start](docs/en/HARNESS.en.md#quick-start-bwoc-in-any-repository).

## An Agent in a Workspace

```bash
mkdir my-workspace && cd my-workspace
bwoc init                  # .bwoc/workspace.toml, agents/, projects/, notes/
bwoc new alpha             # prompts for role, backend and model; stack-detected gates
bwoc start alpha           # mark active and spawn `bwoc-agent --serve`
bwoc list                  # liveness, backend, inbox count, path
bwoc status alpha          # identity, trust profile, runtime state
```

`bwoc new` asks for what it cannot infer. In a script, pass it: `--role`, `--backend`, `--primary-model`, and the four gate commands (`--lint-cmd`, `--format-cmd`, `--test-cmd`, `--build-cmd`). `bwoc start`, `bwoc stop` and `bwoc retire` ask for confirmation unless you add `--yes`.

```bash
bwoc send alpha "please refactor src/lib.rs"
bwoc inbox alpha --watch     # tail the inbox; Ctrl-C to stop

bwoc team create crew --members alpha,beta
bwoc task add crew "split the parser"
bwoc team say crew "starting on the parser" --as mali   # a person, recorded as kind: human

bwoc stop alpha              # pause; files stay
bwoc retire alpha            # remove from the registry and delete the directory (--keep-files / --keep-memory)
```

`bwoc help` lists twelve in-binary topics (getting-started, backends, workspace, manifest, arc, lifecycle, daemon, messaging, persona, memory, doctor, script). The full walkthrough is [`INCARNATION.en.md`](docs/en/INCARNATION.en.md).

## Runtime Skills

A skill whose manifest names operations must be a program, and a program runs only after you approve its exact content:

```bash
bwoc check --all                          # a prose-only skill is a violation
bwoc skill trust p95                      # SHA-256 over the script, its schema and its runtime settings
bwoc skill run p95 --args '{"ms":[120,980,310]}'
```

`bwoc skill run` executes the script in its own jailed process with a timeout and no model turn; a failing skill exits non-zero with the reason on stderr. Edit the script and the trust entry stops matching. Reference: [`SKILLS.en.md`](docs/en/SKILLS.en.md#runtime-skills).

## Why Buddhist Frameworks

Western engineering frameworks (DDD, Clean Architecture, SOLID) are thorough on structure and thin on what a system *is* over time: state impermanence, failure tracing, inter-agent trust, and what an agent should refuse by default. BWOC takes those four from Buddhist analysis and maps them to concrete engineering artifacts.

| Engineering problem | Framework | Where it shows |
| --- | --- | --- |
| Problem solving | Ariyasacca 4 | The plan → act → verify loop |
| Architecture | Khandha 5 | Crates and layer boundaries |
| Impermanence | Tilakkhaṇa | Schema markers, `bwoc migrate` |
| Failure analysis | Paṭiccasamuppāda | Refusals logged with their condition |
| Audit | Kamma 3 | Append-only records: inbox, decisions, votes |
| Observability | Satipaṭṭhāna 4 | Per-turn metrics, OpenTelemetry |
| Agent lifecycle | Bhāvanā 4 | `uppāda` · `ṭhiti` · `vaya` commands |
| Inter-agent trust | Kalyāṇamitta 7 | Signed envelopes, `requiredTrust`, trust gate |
| Threat modeling | Taṇhā 3 | The permission pipeline |
| Baseline security | Sīla 5 | Five non-negotiable rules |
| Fleet governance | Aparihāniya-dhamma 7 | `bwoc fleet health` |

## The 22 Frameworks

Grouped in six: **Process** (Ariyasacca 4, Magga 8, Khandha 5) · **State** (Tilakkhaṇa, Paṭiccasamuppāda, Kamma 3) · **Growth** (Iddhipāda 4, Bhāvanā 4, Paññā 3, Ariya-dhana 7) · **Relational** (Sappurisadhamma 7, Saṅgahavatthu 4, Sāraṇīyadhamma 6, Brahmavihāra 4, Kalyāṇamitta 7) · **Discipline** (Yoniso Manasikāra, Acinteyya 4, Satipaṭṭhāna 4, Padhāna 4) · **Governance** (Aparihāniya-dhamma 7, Taṇhā 3, Sīla 5).

Each maps to a section of the agent template and to code; [`PHILOSOPHY.en.md`](modules/agent-template/docs/en/PHILOSOPHY.en.md) has the full mapping and the stack diagram.

## Five Principles to Know First

1. **Yoniso Manasikāra — verify before act.** Memory is a past claim; check the present state before acting on it.
2. **Mattaññutā — right amount.** `MEMORY.md` stops at 200 lines; the smaller specification beats the more complete one.
3. **Anattā — non-clinging.** Done → remove the worktree, delete the branch, prune the memory.
4. **Samānattatā — equal treatment.** Every backend gets the same features, including this CLI.
5. **Sīla-sāmaññatā — communal convention.** One `conventions.md` and one neutrality check for every agent.

## What Ships

| Crate | Binary | What it does |
| --- | --- | --- |
| `bwoc-core` | lib | Shared types: manifest, workspace and agent registry, schema versions, trust labels, chat protocol, env scrubbing. Lean by design — `serde`, `serde_json`, `toml`, `thiserror`. |
| `bwoc-cli` | `bwoc` | The operator CLI: `init` · `new` · `list` · `start`/`stop`/`retire` · `chat` · `run` · `send`/`inbox` · `team`/`task`/`council` · `check` · `migrate` · `skill`/`plugin` · `fleet` · `loop`. |
| `bwoc-agent` | `bwoc-agent` | The per-agent daemon: control socket, inbox polling, task watch, trust gate. |
| `bwoc-harness` | `bwoc-harness` | The self-hosted run loop: tools, capability gate → guardrails → permissions → sandbox, checkpoints, OpenTelemetry, `--lead` workers, `--chat`, runtime skills. |
| `bwoc-tui` | lib | The ratatui chat behind `bwoc chat --tui` and the fleet view (`--fleet`). |
| `bwoc-loop-tui` | lib | The `bwoc loop` control centre: watch a team drive to its definition of done. |
| `bwoc-signing` | lib | ed25519 signing over RFC 8785 canonical bytes. |
| `bwoc-a2a` | bin + lib | Agent-to-agent transport: agent cards, JSON-RPC, cross-workspace identity. |
| `bwoc-connect` | bin + lib | Chat connectors (Telegram, Discord, LINE, iMessage), supervised out of process. |
| `bwoc-mqtt` | bin + lib | MQTT routing between workspaces. |
| `bwoc-deep-memory` | bin + lib | Tier-2 recall: mine past sessions into a searchable SQLite store. Talks over a CLI contract, so it does not depend on `bwoc-core`. |

Companion apps, outside this repository: **bwoc-chat** (native desktop chat for one agent or a whole team, an egui frontend over the harness stream) and **bwoc-penlee-sc01-plus** (hardware fleet display).

## Repository and Workspace Layout

Two different trees. **(A)** is this repository. **(B)** is what `bwoc init` makes on a user's machine.

### A. This repository

```
bwoc-framework/
├── crates/                  Rust workspace — eleven crates (table above)
├── modules/
│   ├── agent-template/      the cloneable agent: AGENTS.md, persona/, mindsets/, skills/, docs/
│   ├── plugins/ · skills/   framework plugins and skills that ship installed
│   ├── plugin-template/ · skill-template/
├── docs/{en,th}/            twenty-one framework docs, English canonical, Thai in step
├── examples/                howto · showcases · usecases
├── Formula/                 Homebrew formula
├── scripts/                 install · bump-version · bump-formula · next-tag · queue-bump · check-deferred-fence
├── notes/                   one development log per session
├── assets/                  the cover image
└── README · VISION · VERSION · CHANGELOG · CONTRIBUTING · SECURITY · CODE_OF_CONDUCT · CLAUDE.md
```

### B. A workspace

```
<workspace>/
├── .bwoc/
│   ├── workspace.toml       name and defaults (backend, language)
│   ├── agents.toml          agent index, maintained by `bwoc new` and `bwoc retire`
│   ├── memory/              workspace-level memory
│   └── teams/<id>/          one task list and chat log per team
├── agents/<agent>/          one clone of the template per agent
├── projects/                the work the agents help build
├── notes/                   implementation logs
└── .gitignore
```

Per user, independent of any workspace: `~/.bwoc/` holds the defaults, the shared memory, `trusted-dirs`, `trusted-values.jsonl`, `trusted-skills`, `unattended.toml` and the provider keys. Resolution order for the workspace: `--workspace` → `BWOC_WORKSPACE` → the nearest ancestor with `.bwoc/` → exit 2 with a hint. Full spec: [`WORKSPACE.en.md`](docs/en/WORKSPACE.en.md).

## Environment Variables

| Variable | Purpose |
| --- | --- |
| `BWOC_WORKSPACE` | Workspace path, after `--workspace` and before the ancestor walk. |
| `BWOC_LANG` | CLI language: `en` or `th`, after `--lang` and before `$LANG`. |
| `BWOC_BACKEND` · `BWOC_MODEL` · `BWOC_ENDPOINT` | Provider for a bare `bwoc` session, under the flags and over `[runtime]` defaults. |
| `BWOC_TEMPLATE` | Template directory for `bwoc new`. |
| `BWOC_HOME` | Base directory for `trusted-dirs`, `trusted-values.jsonl`, `trusted-skills` and `unattended.toml`. Default `~/.bwoc`. |
| `BWOC_TRUST_GATING` | The daemon's Kalyāṇamitta gate: `enforce` (default), `warn`, or `0`. |
| `BWOC_TRUST_WORKDIR=1` | Treat this process's working directories as trusted. A directory's own policy can then widen permissions instead of only tightening them — set it only where you wrote the files. A lead's workers inherit it. |
| `BWOC_TRUST_SKILL=1` | Run a runtime skill without a recorded trust entry, for this process only (CI, eval fixtures). |
| `BWOC_SIGNING_MODE` | Envelope verification in the daemon: `enforce` (default), `warn`, or `off`. |
| `BWOC_TASK_POLL_SECS` | How often `bwoc-agent --serve` rescans team task lists. Default 2, minimum 1. |
| `BWOC_TASK_WAKEUP` · `BWOC_AUTO_CLAIM` · `BWOC_WARM` | Opt in to waking an agent's tmux session on a new task, claiming it automatically, or running it in a resident harness instead. |
| `BWOC_DISABLE_TMUX_WAKEUP` | Suppress wake-up pings from `bwoc send` (CI). |
| `BWOC_NO_WHATSNEW` · `BWOC_NO_UPDATE_CHECK` | Silence the upgrade notice, or the startup check for a newer release. |

## Infrastructure and Datastores

- **Native binaries, no runtime.** No Node, JVM, Docker or VM to incarnate or run an agent. The harness sandboxes with Landlock and seccomp on Linux, `sandbox-exec` on macOS.
- **Local-first state.** Plain files: `workspace.toml`, `agents.toml`, `inbox.jsonl`, `inbox.refusals.jsonl`, `teams/`. The daemon speaks over a Unix socket or a Windows named pipe. No database server.
- **Network only where you enable it.** `bwoc a2a serve` (loopback by default), `bwoc-mqtt`, the chat connectors and `bwoc-deep-memory` (embedded SQLite) are separate binaries you start on purpose.

## Security Rules (Sīla 5)

- No `rm -rf` of a repository root.
- No secrets committed.
- No spoofed agent identity.
- No bypassing verification gates.
- No undeclared side effects.

Threat model: [`THREAT-MODEL.en.md`](modules/agent-template/docs/en/THREAT-MODEL.en.md). Trust boundary between machines: [`SIGNING.en.md`](docs/en/SIGNING.en.md).

## FAQ

**Do I need to know Buddhism?** No. Pali words are labels; the content is engineering.

**Does this replace DDD, Clean Architecture or SOLID?** No. It covers what they leave out — impermanence, failure tracing, inter-agent trust, refusal by default.

**Can I use it without the Buddhist framing?** Yes. Keep the skeleton and drop the vocabulary.

More: [`FAQ.en.md`](docs/en/FAQ.en.md).

## Tech Stack

| Surface | Stack | Platforms |
| --- | --- | --- |
| Specification | Markdown, two tiers: plain for `AGENTS.md`, Obsidian-flavoured elsewhere | — |
| `bwoc`, `bwoc-agent`, `bwoc-harness` | Rust 1.85+, one static binary each | macOS · Linux · Windows |
| CLI output | Project Fluent (`.ftl` per locale) | English · Thai |
| Backends | Twenty-two declared: seventeen vendor CLIs as subprocesses, five through `bwoc-harness` | Whatever the backend supports |
| Distribution | Release binaries with SHA-256, Homebrew tap, `cargo install` | — |
| License | MIT | — |

No runtime dependency beyond `libc` / Win32.

## Status

**Current phase:** Phase 9 — _parisā_ (humans, memory, decisions). 3.25–3.28 shipped in 4.1.0; 3.29 (a team's visibility rule) is open. Phase 8 — _āyatana_ (the environment as the agent's ground) shipped in 4.0.0, Phase 7 _anicca_ delivered 3.0 and its compatibility contract, and Phases 1–6 are signed off. Per-phase detail: [`ROADMAP.en.md`](docs/en/ROADMAP.en.md).

**Latest release:** [`v2026.12.26-3`](https://github.com/bemindlabs/bwoc-framework/releases/tag/v2026.12.26-3) (4.3.1) — a program or provider address named by a trusted directory's files is not used if it changed since, until you run `bwoc workspace trust`. Before it, 4.3.0 let the directories you list in `~/.bwoc/unattended.toml` run without approval prompts. Older releases are in [`CHANGELOG.md`](CHANGELOG.md).

| Area | Status |
| --- | --- |
| Specification 3.0 (Philosophy, PRD, SRS, Threat) — validated by `bwoc check` | Ready |
| Compatibility contract — schema markers, `bwoc migrate`, enforced `[plugin].compat` | Ready — [`COMPATIBILITY.en.md`](docs/en/COMPATIBILITY.en.md) |
| `bwoc` CLI + `bwoc-agent` daemon, CI on macOS, Linux and Windows | Ready |
| Kalyāṇamitta-7 trust, signed envelopes, trust gate on by default | Ready |
| `bwoc-harness` runtime: `--chat`, sandbox, permissions, `--lead`, eval | Ready |
| Runtime skills: `bwoc skill trust` and `bwoc skill run` | Ready |
| Interconnect (A2A, MQTT) and chat connectors | Ready |
| Fleet view (`bwoc fleet`, `bwoc chat <agent> --tui --fleet`) | Ready |
| Loop engineering: goal (L1) and monitor/digest (L3) | **L1 ✓ · L3 ✓ · L2 partial** — [`LOOP-ENGINEERING.en.md`](docs/en/LOOP-ENGINEERING.en.md) |
| Phase 9 item 3.29 — one visibility rule per team | Open |

## Contributing

See [`CONTRIBUTING.md`](CONTRIBUTING.md) for the workflow, the commit style and the PR checklist. New here? Read [`VISION.md`](VISION.md), then [`PHILOSOPHY.en.md`](modules/agent-template/docs/en/PHILOSOPHY.en.md).

## Security

Found a vulnerability? **Do not open a public issue.** Email **info@bemind.tech** as described in [`SECURITY.md`](SECURITY.md).

## Code of Conduct

[`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) — Sīla 5 for prohibited conduct, Brahmavihāra 4 for the expected disposition.

## License

[MIT](LICENSE).
