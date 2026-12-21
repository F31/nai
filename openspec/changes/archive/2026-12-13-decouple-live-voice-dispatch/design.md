Keep one asynchronous review cycle at a time with a bounded completion signal. While waiting, check ready speech every 200 ms and immediately on completion. Never start parallel playback or bypass the existing confirmation path. Use monotonic review and queue durations and existing child timing fields. Missing observations stay unknown.

Amdahl bound for an idle answer with one avoidable second in 9508 ms is 9508 / 8508 = 1.118x at best. This is a theoretical bound for that delay alone, not a measured result.
