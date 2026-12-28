// Shared polling hook: visibility pause, overlap guard, error backoff and cleanup.
// Used by live-status and panel status readers so polling behaviour is defined once.
import { useEffect, useRef } from 'react';
import { TIMING } from './timing';

export type PollingOptions = {
    intervalMs: number;
    enabled?: boolean;
    pauseWhenHidden?: boolean;
    maxBackoffMs?: number;
};

export function usePolling(task: () => void | Promise<unknown>, options: PollingOptions): void {
    const { intervalMs, enabled = true, pauseWhenHidden = true, maxBackoffMs = TIMING.pollMaxBackoff } = options;
    const taskRef = useRef(task);
    taskRef.current = task;

    useEffect(() => {
        if (!enabled) return;
        let cancelled = false;
        let timer: number | undefined;
        let inFlight = false;
        let failures = 0;

        const schedule = (delay: number) => {
            if (cancelled) return;
            clearTimeout(timer);
            timer = window.setTimeout(() => void tick(), delay);
        };
        const tick = async () => {
            if (cancelled) return;
            if (inFlight) { schedule(intervalMs); return; }
            if (pauseWhenHidden && document.visibilityState === 'hidden') {
                schedule(intervalMs);
                return;
            }
            inFlight = true;
            try {
                await taskRef.current();
                failures = 0;
                schedule(intervalMs);
            } catch {
                failures += 1;
                schedule(Math.min(intervalMs * 2 ** Math.min(failures, 6), maxBackoffMs));
            } finally {
                inFlight = false;
            }
        };
        const onVisibility = () => {
            if (document.visibilityState === 'visible') {
                failures = 0;
                schedule(0);
            }
        };

        void tick();
        if (pauseWhenHidden) document.addEventListener('visibilitychange', onVisibility);
        return () => {
            cancelled = true;
            clearTimeout(timer);
            if (pauseWhenHidden) document.removeEventListener('visibilitychange', onVisibility);
        };
    }, [intervalMs, enabled, pauseWhenHidden, maxBackoffMs]);
}
