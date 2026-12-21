## Why
The live chat path only targets voice and the Lite denoiser loads FP32 host weights before conversion.
## What Changes
Measure direct BF16 device loading and enable opt-in reviewed replies for prepared local avatar playback.
## Impact
Resident Lite loader, desktop inbox and host ticket receipts. No provider, protocol or public streaming changes.
