## Why
The voice-only interaction path seals one 144000-sample sentence even when a valid reply contains multiple clauses. Real playback failed with TTS_SAMPLE_LIMIT.
## What Changes
Route segmented local replies through the existing one-slot narration pipeline with one task and one device receipt. Keep short replies and video isolated.
## Impact
Desktop local audiocpp voice-only sessions and the Windows private audition worker. No protocol change, hosted provider fanout, or automatic activation.
