# 2026-12-26 — SSE lines split across network chunks

A chat turn against a hosted model sometimes ended with ``SSE parse error on `{"id":"` ``. In one check, two of five sessions stopped that way.

## What changed

- `provider::LineBuffer` joins network chunks into whole lines. It works on bytes, so a character split between two chunks is not decoded until it is complete.
- The OpenAI-compatible client uses it. Before, it split every chunk into lines on its own and parsed the halves.
- The Anthropic client already joined lines but decoded each chunk first, which turned a split Thai character into `�`. It uses the same buffer.

## Decisions

- **The end of the stream is read too.** A complete last line without a newline counts. A line the connection cut short is an error, so a lost reply is not mistaken for a finished one.

## Verified

- New tests on a loopback server: a line cut inside the prefix, the JSON, a Thai character and before the closing brace; a last line without a newline; a last line cut short.
