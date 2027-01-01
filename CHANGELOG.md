# Changelog

All notable changes to ai-wire are listed here.

## Round 4

- Added shared `RequestOptions`, `chat_request_body` and `ReplyState` helpers
  in `src/request.rs` (request options, OpenAI request bodies, stop filtering,
  usage and finish-reason state) with unit tests.
- Rusk completes its adoption of ai-wire: duplicate request, stop, usage and
  SSE helpers are dropped from rusk, and rusk keeps its provider, network and
  UI code.
- README adds a short "Use this in 3 steps" adoption guide with exact commands.

## Round 3

- Added the provider capability model (`ProviderCapabilities`, `Capability`,
  `ProviderAccess`) and capability-aware provider selection helpers.
- Rusk uses the model for "chat only" labels and skips chat-only providers in
  the agent loop; glint advertises capabilities on `/v1/status` and `/v1/models`.

## Round 2

- Added tool/function-call types and `ToolCallAccumulator`.
- Added retry helpers (`WireError`, `RetryPolicy`, Retry-After parsing).
- Added provider fallback helpers (`FallbackChain`, `ProviderSpec`, notices) and
  model list parsing/selection.
- Added CI for tests, clippy and formatting, plus README and STATE.

## Round 1

- Initial shared OpenAI-compatible wire crate: messages, stop parsing,
  max-token handling, `StopFilter`, finish reason, `Usage`, SSE decoding and
  stream chunk parsing.
