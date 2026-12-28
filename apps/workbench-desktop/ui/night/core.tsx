// Shared live-session pure helpers and local elapsed timer.
// The native bridge, error catalog and command surface live in ./api.
import { useEffect, useRef, useState } from 'react';
import { LiveEvent as Event, LiveKind as Kind } from './api';
import { TIMING } from './timing';
export { native, invoke, errors, message, safetyInvoke, AUDIO_LIVE_FALLBACK } from './api';
export { COMMANDS } from './api';
export type { Native, CommandName } from './api';

export const idle = Event.create({ version: 1, kind: Kind.KIND_UNPREPARED });

export function prepared(view: Pick<Event, 'visualPrepared' | 'ttsPrepared'>) { return view.visualPrepared && view.ttsPrepared; }
export function repeatDecision(after: bigint | null, next: Event) {
    if (after === null || next.busy) return 'wait';
    if (!next.contentPrepared || !prepared(next) || next.kind === Kind.KIND_FAILED || next.kind === Kind.KIND_STOPPED) return 'stop';
    if (BigInt(next.requestSequence) <= after) return 'wait';
    return next.kind === Kind.KIND_COMPLETED && ['COMPLETED', 'REPLY_COMPLETED'].includes(next.code) ? 'play' : 'stop';
}
export function localGenerationActive(view: Pick<Event, 'kind' | 'code' | 'busy'>) {
    return view.busy && view.kind === Kind.KIND_STARTING && ['PLAYING', 'GENERATING_ANSWER'].includes(view.code);
}
/** Repeat is a standing behaviour, not one shot: an unattended loop must say so and say how far it went. */
export function loopStatus(looping: boolean, rounds: number) {
    if (!looping) return '';
    return rounds > 0 ? `循环播放已启用（已重播 ${rounds} 次）。` : '循环播放已启用。';
}
export function elapsedSeconds(started: number, now: number) {
    return Number.isFinite(started) && Number.isFinite(now) ? Math.floor(Math.max(0, now - started) / 1000) : 0;
}
export const monotonicNow = () => performance.now();
export function LocalElapsed({ now = monotonicNow }: { now?: () => number }) {
    const started = useRef<number | null>(null);
    if (started.current === null) started.current = now();
    const [seconds, setSeconds] = useState(0);
    useEffect(() => {
        const timer = setInterval(() => setSeconds(elapsedSeconds(started.current!, now())), TIMING.clockTick);
        return () => clearInterval(timer);
    }, [now]);
    return <p aria-live="off">本次已用 {seconds} 秒（含生成与播放），不是剩余时间。需要结束可随时点击停止。</p>;
}

