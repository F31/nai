## Why
A 96000-sample profile passed startup and spent GPU and TTS warmup time before the 96-frame playback limit rejected it.
## What Changes
Use the playback frame budget at profile admission before expensive preparation.
## Impact
Windows native live controller and stream output only. No default or protocol change.
