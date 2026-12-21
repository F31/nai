Test production envelope parsing, admission, ranking, expiry and recovery with synthetic events. Keep pending rows within the bounded history by evicting the oldest non-pending row first. Preserve original TTL, priority, dedup windows and single-flight rules. No speedup claim.
A valid first envelope establishes stream identity. Subsequent lines use the normal reader even in the first block.
