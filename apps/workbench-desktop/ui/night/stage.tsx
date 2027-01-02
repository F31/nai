// Stage mirror: the live output picture the engine publishes into the
// desktop-owned shared-memory channel, the standalone stage window, and the
// state bridge from the main workbench window to that window.
import { useEffect, useState } from 'react';
import { native } from './core';
import { TIMING } from './timing';

export const STAGE_FRAME_URL = 'http://stage.localhost/frame';

export type MirrorState = {
    script: string;
    segment: string;
    segmentIndex: number;
    segments: number;
    busy: boolean;
    ratio: string;
    preview: string | null;
    label: string;
    seconds: number;
};

const EMPTY_MIRROR: MirrorState = {
    script: '', segment: '', segmentIndex: 0, segments: 0,
    busy: false, ratio: '16:9', preview: null, label: '待机', seconds: 0,
};

/** Newest JPEG still from the engine mirror; `null` while no session paints. */
export function useLiveFrame(enabled: boolean) {
    const [frame, setFrame] = useState<string | null>(null);
    useEffect(() => {
        if (!enabled) { setFrame(null); return; }
        let alive = true;
        const tick = () => {
            const probe = new Image();
            probe.onload = () => { if (alive) setFrame(probe.src); };
            probe.onerror = () => { if (alive) setFrame(null); };
            probe.src = STAGE_FRAME_URL + '?t=' + Date.now();
        };
        tick();
        const timer = setInterval(tick, TIMING.stageFramePoll);
        return () => { alive = false; clearInterval(timer); };
    }, [enabled]);
    return frame;
}

/** Broadcast the workbench stage state to the standalone stage window. */
export function publishMirrorState(state: MirrorState) {
    if (!native?.event?.emit) return;
    void native.event.emit('stage-mirror', state);
}

type StageWindowApi = new (label: string, options?: Record<string, unknown>) => object;

/**
 * Show (or create) the standalone stage window showing the live output.
 * Returns `null` on success or a user-facing reason for the toast:
 * 1. the pre-created window via `WebviewWindow.getByLabel('stage').show()`;
 * 2. the desktop-side `stage-show` event, which shows the same window from
 *    Rust even when the JS window API cannot resolve it;
 * 3. as a last resort, a JS-created window (known to fail on WebView2 with
 *    a running browser process, kept for other platforms).
 */
export async function openStageWindow(): Promise<string | null> {
    const show = (native as unknown as {
        webviewWindow?: {
            WebviewWindow?: {
                getByLabel?(label: string): unknown;
                new (label: string, options?: Record<string, unknown>): StageWindowApi & {show?(): Promise<void>};
            };
        };
    })?.webviewWindow?.WebviewWindow;
    if (!show) {
        if (await showViaEvent()) return null;
        return '独立舞台窗口接口不可用，请重启工作台后重试。';
    }
    const existing = show.getByLabel?.('stage');
    if (existing) {
        try {
            await (existing as {show(): Promise<void>}).show();
            return null;
        } catch (error) {
            if (await showViaEvent()) return null;
            return `独立舞台窗口无法显示（${String(error).slice(0, 60)}），请重启工作台后重试。`;
        }
    }
    const Window = show;
    try {
        const instance = new Window('stage', {
            url: 'workbench.html#mirror',
            title: 'nai · 独立舞台',
            width: 480,
            height: 560,
            minWidth: 240,
            minHeight: 200,
        });
        const typed = instance as {once?(event: string, handler: (payload?: unknown) => void): void};
        typed.once?.('tauri://error', () => { void showViaEvent(); });
        return null;
    } catch {
        if (await showViaEvent()) return null;
        return '独立舞台窗口不可用，请重启工作台后重试。';
    }
}

/** Desktop-side fallback: the Rust setup listener shows the pre-created window. */
async function showViaEvent(): Promise<boolean> {
    if (!native?.event?.emit) return false;
    try {
        await native.event.emit('stage-show', {});
        return true;
    } catch {
        return false;
    }
}

/** The standalone stage window content: live picture + caption + status. */
export function StageMirror() {
    const [state, setState] = useState<MirrorState>(EMPTY_MIRROR);
    useEffect(() => {
        const bridge = native?.event;
        if (!bridge?.listen) return;
        const stop = bridge.listen('stage-mirror', event => {
            const payload = (event as {payload?: MirrorState})?.payload;
            if (payload) setState(payload);
        });
        return () => { void stop.then(off => off()); };
    }, []);
    useEffect(() => {
        // The page title doubles as a readiness signal for automated checks:
        // "就绪" once mounted, the mirrored status once state arrives.
        document.title = state === EMPTY_MIRROR
            ? '独立舞台 · 就绪'
            : `独立舞台 · ${state.label || '待机'}`;
    }, [state]);
    const frame = useLiveFrame(true);
    const picture = frame
        ? <img className="mirrorFrame" alt="独立舞台实时画面" src={frame} />
        : state.preview
            ? <img className="mirrorFrame" alt="本场数字人形象预览" src={state.preview} />
            : <div className="audioStage"><strong>{state.label || '等待主舞台同步…'}</strong></div>;
    return <div className="mirror" data-ratio={state.ratio} aria-label="独立舞台">
        <div className={'mirrorStage' + (state.ratio === '9:16' ? ' portrait' : '')}>{picture}</div>
        <div className="mirrorFoot">
            <div className="row">
                <b>{state.label || '待机'}</b>
                <small>{String(Math.floor(state.seconds / 60)).padStart(2, '0')}:{String(state.seconds % 60).padStart(2, '0')}</small>
                {state.segments > 0 && <small>第 {Math.min(state.segmentIndex + 1, state.segments)} / {state.segments} 段</small>}
            </div>
            <p className="mirrorCaption">{state.busy ? state.segment : ''}</p>
        </div>
    </div>;
}
