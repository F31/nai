## Context
The workbench uses an embedded executable and a CosyVoice runtime protocol. Source video folders remain under user control.
## Goals / Non-Goals
Allow multiple working voice profiles. Generic new TTS protocols require separate playback adapters.
## Decisions
Trust explicitly selected embedded self paths, retain existing voice configuration compatibility, and scan referenced directories without copying media or following links.
## Risks / Trade-offs
The directory scan is bounded. Disconnected references are reported.
