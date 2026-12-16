---
title: Agent Memory System
aliases:
  - Memory
tags:
  - group/agents
  - type/memory
  - meta/template
---

# Agent Memory System

> [!abstract] Two-tier persistent memory — keeps context across sessions without re-discovery.

## Architecture

```
Tier 1 (file-based; the index is read at session start)
  MEMORY.md              — index, ≤ 200 lines
  memories/*.md          — individual memory files

Tier 2 (deep backend, optional)
  deepMemoryCmd          — command in config.manifest.json, when one is set
```

## Memory Types

| Type | Purpose | When to Save |
|---|---|---|
| `user` | Who you work with | Role, preferences, expertise level |
| `feedback` | How to approach work | Corrections AND confirmations |
| `project` | What is happening | Goals, decisions, blockers, deadlines |
| `reference` | Where to find things | External URLs, dashboards, ticket boards |

## File Format

```markdown
---
name: descriptive-slug
description: one-line hook for relevance decisions
type: user | feedback | project | reference
created: 2026-05-22
updated: 2026-05-22
---

<content>

**Why:** <motivation>
**How to apply:** <when/where this applies>
```

## Rules

- **Verify before acting** — a memory naming a file or function is a past claim. Grep before trusting.
- **Save from success AND failure** — corrections are easy to notice; confirmed approaches are quieter but equally important.
- **Convert relative dates** — "Thursday" → `2026-05-22`.
- **Cap at 200 lines** — `MEMORY.md` index. Forces quality over volume.
- **Do not save** — code patterns (derivable from code), git history (use `git log`), anything in `AGENTS.md`.

## When to Read and Write

`AGENTS.md` has the steps: section 8.1 for session start and end, 7.2 for Tier 2. They are not repeated here, so that the two cannot drift apart.
