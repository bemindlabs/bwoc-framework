# 2026-12-25 — Agent `baseUrl` needs trust

An agent's `config.manifest.json` could choose where the operator's provider key
was sent. A remote `baseUrl` now needs the operator's trust.

## Decisions

- One check, `Manifest::endpoint`, used by every path that starts a harness.
- Loopback is always allowed: the key does not leave the machine, and it is the
  usual setup for local models. Only exact host names count as loopback.
- Refuse rather than fall back to the default provider, so an agent never runs
  somewhere its author did not intend.
- Listing a workspace covers `<workspace>/agents/<name>`, not other directories.
