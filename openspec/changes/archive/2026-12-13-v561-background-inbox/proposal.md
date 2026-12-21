## Why
WebView timers stalled while the Windows operator window was covered. A connected stream stopped showing fresh rows and the smart review clock depended on the same timer.
## What Changes
Move the clock to Rust, signal bounded snapshot refreshes, expose stream health and recover on focus.
## Impact
Windows voice workbench only. No change to danmaku v1, playback authorization or the ACC registry.
