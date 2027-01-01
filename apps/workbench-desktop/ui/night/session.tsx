// Live session state shared by the night-studio shell and its pages.
// Command contracts are unchanged from the single-engine voice workbench: the UI
// only reorganises how operators reach them.
import { createContext, useCallback, useContext, useEffect, useRef, useState } from 'react';
import { AuditionEvent, invoke, LiveEvent as Event, LiveKind as Kind, type CommandName } from './api';
import {
    AUDIO_LIVE_FALLBACK, idle, message, monotonicNow, native, prepared, repeatDecision,
    safetyInvoke,
} from './core';
import { elapsedSeconds } from './core';
import { usePolling } from './usePolling';
import { TIMING } from './timing';

export type VisualView = {
    model_dir: string | null;
    manual: boolean;
    checks: { label: string; error: string | null }[] | null;
    portraits: { id: string; name: string }[];
    previews: { id: string; name: string; image: string | null }[];
    selected: string | null;
    preview: string | null;
    applied: boolean;
    face_ratio: number;
    blocker: string | null;
};
export type VisualRequest = { action: 'read' | 'choose_model' }
    | { action: 'check' | 'apply'; model_dir: string | null }
    | { action: 'import_portrait'; authorized: boolean }
    | { action: 'select_portrait'; id: string }
    | { action: 'set_crop'; face_ratio: number };

const visualErrors: Record<string, string> = {
    PORTRAIT_INVALID: '请选择不超过 8 MiB 的 JPG 图片。',
    PORTRAIT_CHANGED: '肖像文件与导入时不一致，请重新导入。',
    PORTRAIT_LIMIT: '肖像库最多保存 64 张。',
    PORTRAIT_LIBRARY_IO: '无法读取或保存本机肖像。',
    VIDEO_SETTINGS_IO: '无法读取或保存视频模型设置。',
    IMPORT_CONFIRM_REQUIRED: '请先确认拥有该肖像的使用权。',
};

export type TrialResult = { answer: string; status: string; samples?: number; timing?: AuditionEvent['timing'] };
export type LogEntry = { at: string; title: string; detail: string };
export type SafetyState = {
    muted: boolean;
    takeover: boolean;
    autoSpeak?: boolean;
    smartReview?: boolean;
    notice: string;
    alert: boolean;
    busy: boolean;
};
export type SafetyAction = 'mute' | 'takeover' | 'resume';

export type NightSession = {
    view: Event;
    script: string;
    setScript: (value: string) => void;
    segments: string[];
    segmentIndex: number;
    setSegmentIndex: (value: number) => void;
    segment: string;
    applyScene: (script: string, started: boolean) => void;
    error: string;
    preparedText: string;
    setPreparedText: (value: string) => void;
    question: string;
    setQuestion: (value: string) => void;
    participant: string;
    setParticipant: (value: string) => void;
    trial?: number;
    trialResult?: TrialResult;
    setTrialResult: (value?: TrialResult) => void;
    enterTrial: () => Promise<void>;
    closeTrial: () => void;
    visual?: VisualView;
    visualBusy: boolean;
    visualNotice: string;
    visualError: boolean;
    authorizedPortrait: boolean;
    setAuthorizedPortrait: (value: boolean) => void;
    crop: number;
    setCrop: (value: number) => void;
    updateVisual: (request: VisualRequest) => Promise<void>;
    setupIssues: string[] | null;
    checkingSetup: boolean;
    checkSetup: () => Promise<void>;
    safety: SafetyState;
    applySafety: (action: SafetyAction) => Promise<void>;
    applySafetyEnd: () => Promise<void>;
    audioFallback: string;
    obs: boolean;
    setObs: (value: boolean) => void;
    repeat: boolean;
    setRepeat: (value: boolean) => void;
    looping: boolean;
    rounds: number;
    ready: boolean;
    contentReady: (playText: string) => boolean;
    status: string;
    sayState: string;
    voiceOnly: boolean;
    obsAddress: string;
    obsStatus: string;
    canAsk: boolean;
    act: (name: CommandName, args?: Record<string, unknown>) => Promise<void>;
    oneClick: (playText: string) => void;
    playPrepared: (playText: string) => void;
    refresh: () => Promise<void>;
    logs: LogEntry[];
    toast: (text: string) => void;
    toastText: string;
};

const SessionContext = createContext<NightSession | null>(null);

export function useSession(): NightSession {
    const value = useContext(SessionContext);
    if (!value) throw Error('NightSession provider missing');
    return value;
}

export function splitScript(script: string): string[] {
    const parts = script.split(/\r?\n+/).map(line => line.trim()).filter(Boolean);
    return parts.length ? parts : [''];
}

export function formatClock(seconds: number) {
    const safe = Math.max(0, Math.floor(seconds));
    const minutes = Math.floor(safe / 60), rest = safe % 60;
    return String(minutes).padStart(2, '0') + ':' + String(rest).padStart(2, '0');
}

export function useNightSession(): { session: NightSession; Provider: typeof SessionContext.Provider } {
    const [view, setView] = useState(idle);
    const [error, setErrorText] = useState('');
    const [script, setScriptState] = useState('你好，这是数字人直播。');
    const [segmentIndex, setSegmentIndexState] = useState(0);
    const segments = splitScript(script);
    const safeSegmentIndex = Math.min(segmentIndex, segments.length - 1);
    const segment = segments[safeSegmentIndex] ?? '';
    const [preparedText, setPreparedText] = useState('');
    const [question, setQuestion] = useState('');
    const [participant, setParticipant] = useState('');
    const [trial, setTrial] = useState<number>();
    const [trialResult, setTrialResult] = useState<TrialResult>();
    const [visual, setVisual] = useState<VisualView>();
    const [visualBusy, setVisualBusy] = useState(false);
    const [visualNotice, setVisualNotice] = useState('');
    const [visualError, setVisualError] = useState(false);
    const [authorizedPortrait, setAuthorizedPortrait] = useState(false);
    const [crop, setCrop] = useState(2);
    const [setupIssues, setSetupIssues] = useState<string[] | null>(null);
    const [checkingSetup, setCheckingSetup] = useState(false);
    const [audioFallback, setAudioFallback] = useState('');
    const [obs, setObs] = useState(false);
    const [repeat, setRepeat] = useState(false);
    const [looping, setLooping] = useState(false);
    const [rounds, setRounds] = useState(0);
    const [safetyState, setSafetyState] = useState<SafetyState>({
        muted: false, takeover: false, notice: '', alert: false, busy: false,
    });
    const [logs, setLogs] = useState<LogEntry[]>([]);
    const [toastText, setToastText] = useState('');
    const toastTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
    const alive = useRef(true), ticket = useRef(0);
    const oneClickRef = useRef(false), oneClickText = useRef('');
    const loop = useRef<{ text: string; after: bigint } | null>(null);
    const safetyActionRef = useRef<(action: SafetyAction) => Promise<void>>(async () => {});

    function setError(value: string) { setErrorText(value); }
    function setScript(value: string) {
        setScriptState(value);
        const next = splitScript(value);
        if (next.length <= segmentIndex) setSegmentIndexState(Math.max(0, next.length - 1));
    }
    function setSegmentIndex(value: number) {
        setSegmentIndexState(Math.max(0, Math.min(value, segments.length - 1)));
    }
    function pushLog(title: string, detail: string) {
        const at = new Date().toLocaleTimeString('zh-CN', { hour12: false });
        setLogs(previous => [{ at, title, detail }, ...previous].slice(0, 150));
    }
    const toast = useCallback((text: string) => {
        setToastText(text);
        if (toastTimer.current) clearTimeout(toastTimer.current);
        toastTimer.current = setTimeout(() => setToastText(''), TIMING.toast);
    }, []);
    useEffect(() => () => { if (toastTimer.current) clearTimeout(toastTimer.current); }, []);

    function endLoop() { loop.current = null; setLooping(false); setRounds(0); }

    async function checkSetup() {
        if (!native) return;
        setCheckingSetup(true);
        setSetupIssues(null);
        try {
            const issues = await invoke<string[]>('live_setup_checks');
            if (alive.current) setSetupIssues(issues);
        } catch (code) {
            if (alive.current) setSetupIssues([String(code)]);
        } finally {
            if (alive.current) setCheckingSetup(false);
        }
    }

    async function refresh() {
        if (!native) return;
        const own = ticket.current;
        try {
            const bytes = await invoke<number[]>('live_status');
            const next = Event.decode(Uint8Array.from(bytes));
            if (next.version !== 1 || next.kind < 1 || next.kind > 10 || next.code.length > 64) throw Error('PROTOCOL');
            if (alive.current && own === ticket.current) {
                setView(next);
                if (oneClickRef.current) {
                    if (next.kind === Kind.KIND_FAILED && AUDIO_LIVE_FALLBACK.includes(next.code)) {
                        oneClickRef.current = false;
                        setError('');
                        setAudioFallback(`画面准备失败（${message(next.code)}），已切换纯语音直播（无画面）。讲稿播报与弹幕互动见「实时互动」区。`);
                        void act('live_begin_audio', { text: oneClickText.current });
                    } else if (next.kind !== Kind.KIND_PREPARING && next.kind !== Kind.KIND_UNPREPARED) {
                        oneClickRef.current = false;
                    }
                }
                const current = loop.current;
                const decision = repeatDecision(current?.after ?? null, next);
                if (decision === 'stop') endLoop();
                else if (current && decision === 'play') {
                    current.after = BigInt(next.requestSequence);
                    setRounds(count => count + 1);
                    void act('live_play_prepared', { text: current.text });
                }
            }
        } catch (reason) {
            if (alive.current && own === ticket.current) {
                endLoop();
                setError(message(reason));
            }
        }
    }

    usePolling(refresh, { intervalMs: TIMING.liveStatus });
    // Backfill safety latches from the host inbox status, so a mute/takeover
    // triggered elsewhere (or before this page mounted) is never shown as clear.
    async function refreshSafetyStatus() {
        if (!native || !alive.current) return;
        try {
            const status = await invoke<{muted?: boolean; takeover?: boolean; auto_speak?: boolean; smart_review?: boolean}>('live_inbox', {action: 'status'});
            if (!alive.current) return;
            setSafetyState(prev => ({
                ...prev,
                muted: status.muted === true,
                takeover: status.takeover === true,
                autoSpeak: status.auto_speak === true,
                smartReview: status.smart_review === true,
            }));
        } catch {
            // Transient BUSY / timeout: keep the last observed receipt.
        }
    }
    usePolling(refreshSafetyStatus, { intervalMs: TIMING.safetyStatus });
    useEffect(() => {
        alive.current = true;
        void updateVisual({ action: 'read' });
        void checkSetup();
        return () => {
            alive.current = false;
            void native?.core.invoke('live_stop').catch(() => {});
        };
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, []);

    useEffect(() => {
        const onKeyDown = (event: KeyboardEvent) => {
            if (!event.altKey || event.repeat) return;
            if (event.key.toLowerCase() !== 'm' && event.code !== 'KeyM') return;
            event.preventDefault();
            event.stopPropagation();
            void safetyActionRef.current('mute');
        };
        window.addEventListener('keydown', onKeyDown, true);
        return () => window.removeEventListener('keydown', onKeyDown, true);
    }, []);

    async function act(name: CommandName, args?: Record<string, unknown>) {
        if (!native) return;
        if (name !== 'live_play_prepared' && name !== 'live_ask') endLoop();
        const own = ++ticket.current;
        setError('');
        try {
            await invoke(name, args);
            pushLog(name, typeof args?.text === 'string' ? String(args.text).slice(0, 48) : JSON.stringify(args ?? {}).slice(0, 64));
        } catch (reason) {
            pushLog(name + ' · 失败', message(reason));
            if (alive.current && own === ticket.current) {
                if (name !== 'live_ask' || args?.confirmedFaq !== true) endLoop();
                setError(message(reason));
            }
        } finally {
            await refresh();
        }
    }

    async function enterTrial() {
        if (!native) { toast('网页预览不会调用模型，请使用原生工作台。'); return; }
        try {
            const epoch = await invoke<number>('trial_enter');
            endLoop();
            setTrialResult(undefined);
            setTrial(epoch);
            pushLog('进入私有彩排', 'epoch ' + epoch);
        } catch (code) {
            setError(message(code));
        }
    }
    function closeTrial() { setTrial(undefined); }

    function applyScene(nextScript: string, started: boolean) {
        setScript(nextScript);
        if (started) { setPreparedText(nextScript); void refresh(); }
    }

    async function applySafety(action: SafetyAction) {
        const label = action === 'mute' ? '静音' : action === 'takeover' ? '接管' : '恢复自动';
        if (!native) {
            setSafetyState(prev => ({ ...prev, busy: false, alert: true, notice: `未收到${label}回执，状态未知。` }));
            return;
        }
        setSafetyState(prev => ({ ...prev, busy: true, alert: false, notice: `正在执行${label}…` }));
        try {
            const receipt = await safetyInvoke(native.core.invoke<{ muted: boolean; takeover: boolean }>('live_safety', { action }));
            const autoOn = !receipt.muted && !receipt.takeover
                && safetyState.autoSpeak === true && safetyState.smartReview === true;
            setSafetyState(prev => ({
                ...prev,
                muted: receipt.muted, takeover: receipt.takeover, busy: false, alert: false,
                notice: action === 'mute'
                    ? '已静音：输出已停止，自动播报暂停；点击「恢复自动」可解除静音与接管。'
                    : action === 'takeover'
                        ? '已接管：自动播报暂停，由人工接管；点击「恢复自动」可解除静音与接管。'
                        : autoOn
                            ? '已解除静音与人工接管，自动播报继续。'
                            : '已解除静音与人工接管；自动播报未开启，可在「实时互动」重新开启。',
            }));
            pushLog(label, action === 'mute' ? '输出已静音' : action === 'takeover' ? '人工接管' : '解除安全闭锁');
            await refresh();
            await refreshSafetyStatus();
        } catch (reason) {
            setSafetyState(prev => ({
                ...prev, busy: false, alert: true,
                notice: reason === 'SAFETY_NO_RECEIPT'
                    ? `未收到${label}回执，状态未知，请重试或点击结束。`
                    : `未收到${label}回执，状态未知（${message(reason)}）。`,
            }));
        }
    }

    async function applySafetyEnd() {
        endLoop();
        if (!native) {
            setSafetyState(prev => ({ ...prev, busy: false, alert: true, notice: '未收到结束回执，状态未知。' }));
            return;
        }
        setSafetyState(prev => ({ ...prev, busy: true, alert: false, notice: '正在结束…' }));
        try {
            await safetyInvoke(native.core.invoke('live_stop'));
            setSafetyState(prev => ({ ...prev, busy: false, alert: false, notice: '已结束本场输出与接收。' }));
            pushLog('结束本场', '已停止输出与接收');
            await refresh();
        } catch (reason) {
            setSafetyState(prev => ({
                ...prev, busy: false, alert: true,
                notice: reason === 'SAFETY_NO_RECEIPT'
                    ? '未收到结束回执，状态未知，请重试。'
                    : `未收到结束回执，状态未知（${message(reason)}）。`,
            }));
        }
    }
    safetyActionRef.current = applySafety;

    async function updateVisual(request: VisualRequest) {
        if (!native) return;
        setVisualBusy(true);
        setVisualNotice('');
        setVisualError(false);
        try {
            const result = await invoke<VisualView>('live_default_config', { request });
            setVisual(result);
            setCrop(result.face_ratio);
            if (request.action === 'import_portrait') setAuthorizedPortrait(false);
            if (result.blocker) {
                setVisualError(true);
                setVisualNotice(`资源不足，已阻断：${visualErrors[result.blocker] ?? message(result.blocker)}`);
            } else if (request.action === 'apply' && result.checks?.every(item => !item.error)) {
                setVisualNotice(result.applied ? '视频模型已保存并应用。' : '视频模型已保存。到直播工作台选择肖像后即可装配会话。');
            } else if (request.action === 'select_portrait') {
                setVisualNotice(result.applied ? '已切换本场肖像。' : '本场肖像已选。请到视频模型页保存设置。');
            } else if (request.action === 'set_crop') {
                setVisualNotice(result.applied ? `裁剪比例已保存并应用到本场（${result.face_ratio.toFixed(1)}）。` : `裁剪比例已保存（${result.face_ratio.toFixed(1)}），资源不足时尚未应用。`);
            }
            if (result.applied) await refresh();
            if (request.action !== 'read') pushLog('视频与肖像配置', request.action);
        } catch (reason) {
            setVisualError(true);
            setVisualNotice(visualErrors[String(reason)] ?? message(reason));
        } finally {
            setVisualBusy(false);
        }
    }

    const ready = prepared(view);
    const contentReady = (playText: string) => view.contentPrepared && preparedText === playText;

    function oneClick(playText: string) {
        if (!native || view.busy || !playText.trim()) return;
        oneClickText.current = playText;
        oneClickRef.current = true;
        setAudioFallback('');
        setPreparedText(playText);
        pushLog('一键开播', playText.slice(0, 48));
        void act('live_begin_local', { text: playText });
    }

    function playPrepared(playText: string) {
        if (loop.current || !contentReady(playText) || view.busy) return;
        if (repeat && !obs) {
            loop.current = { text: playText, after: BigInt(view.requestSequence) };
            setLooping(true);
            setRounds(0);
        }
        void act('live_play_prepared', { text: playText, obs: obs && view.obsPort !== undefined });
    }

    const canAsk = view.busy && ['PLAYING_PREPARED', 'REPLY_ANSWER_PLAYED'].includes(view.code);
    const status = view.code === 'REPLY_ANSWER_PLAYED' ? '回答已播完，正在续播原稿。' : view.code === 'VISUAL_UNAVAILABLE' ? message(view.code) : view.kind === Kind.KIND_CONTENT_PREPARING ? '正在准备完整音画，准备期间不会播放声音；可随时停止。' : view.kind === Kind.KIND_CONTENT_PREPARED ? '内容已准备，可重复播放；修改正文或参考素材后需要重新准备。' : view.kind === Kind.KIND_PREPARING ? (view.code === 'TTS_PREPARING' ? '正在静音预热语音服务，不会播放声音；可随时停止。' : '语音已预热，正在加载并准备画面；可随时停止。') : view.kind === Kind.KIND_STARTING ? (view.code === 'REPLY_TEXT' ? '正在准备或播放已确认答案，随后继续原稿。' : view.code === 'GENERATING_ANSWER' ? '正在生成回答或播放回答，完成后自动回到被打断的句子；可随时停止。' : view.code === 'PLAYING_PREPARED' ? '正在播放已备内容，本次不会调用模型；可随时停止。' : '正在本机生成或播放音画，首次声音需要等待数秒；可随时停止，不会自动重试。') : view.kind === Kind.KIND_STOPPING ? '正在清退当前操作…' : view.kind === Kind.KIND_COMPLETED ? (view.code === 'REPLY_COMPLETED' ? '回答已播放，原稿已归位并播完。' : '本段讲解已完成，设备样本已核对。') : view.kind === Kind.KIND_STOPPED ? '当前操作已停止，不会自动继续。' : view.kind === Kind.KIND_FAILED ? message(view.code) : ready ? '语音和画面已准备，可开始讲解。' : '尚未准备数字人。';
    const sayState = safetyState.muted ? '紧急静音' : safetyState.takeover ? '人工接管' : view.kind === Kind.KIND_FAILED ? '故障待处理' : view.kind === Kind.KIND_STOPPED ? '已停止' : view.kind === Kind.KIND_COMPLETED ? '本段完成' : view.busy ? '本机运行中' : ready ? '已准备' : '待准备';
    const voiceOnly = view.code === 'VIDEO_CONFIG_REQUIRED';
    const obsAddress = view.obsPort === undefined ? '' : 'udp://127.0.0.1:' + view.obsPort;
    const obsStatus = view.code === 'PLAYING_PREPARED_OBS' ? '正在发送本机音画。' : view.code === 'OBS_OUTPUT_COMPLETED' ? '发送已结束。' : view.code === 'OBS_OUTPUT_FAILED' ? '独立输出未完成，本机讲解已结束。' : '等待播放。';

    const session: NightSession = {
        view, script, setScript, segments, segmentIndex: safeSegmentIndex, setSegmentIndex, segment, applyScene,
        error, preparedText, setPreparedText, question, setQuestion, participant, setParticipant,
        trial, trialResult, setTrialResult, enterTrial, closeTrial,
        visual, visualBusy, visualNotice, visualError, authorizedPortrait, setAuthorizedPortrait, crop, setCrop, updateVisual,
        setupIssues, checkingSetup, checkSetup,
        safety: safetyState, applySafety, applySafetyEnd,
        audioFallback, obs, setObs, repeat, setRepeat, looping, rounds,
        ready, contentReady, status, sayState, voiceOnly, obsAddress, obsStatus, canAsk,
        act, oneClick, playPrepared, refresh, logs, toast, toastText,
    };
    return { session, Provider: SessionContext.Provider };
}

/** Monotonic session clock: only advances while the engine reports busy). */
export function ElapsedClock({ active }: { active: boolean }) {
    const [started, setStarted] = useState<number | null>(null);
    const [seconds, setSeconds] = useState(0);
    useEffect(() => {
        if (!active) { setStarted(null); setSeconds(0); return; }
        setStarted(monotonicNow());
        setSeconds(0);
    }, [active]);
    useEffect(() => {
        if (started === null) return;
        const timer = setInterval(() => setSeconds(elapsedSeconds(started, monotonicNow())), TIMING.clockTick);
        return () => clearInterval(timer);
    }, [started]);
    return <span aria-live="off">{formatClock(seconds)}</span>;
}
