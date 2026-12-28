// V61 functional panels (model config, inbox/bridge, knowledge, media, memory, safety, evidence).
// Relocated from the retired two-page voice workbench without changing their command contracts.
import { useEffect, useRef, useState } from 'react';
import { DEFAULT_BRIDGE_ADDRESS, invoke, AuditionEvent, AuditionKind } from './api';
import { message, monotonicNow } from './core';
import { usePolling } from './usePolling';
import { TIMING } from './timing';










type TrialResult = {answer: string; status: string; samples?: number; timing?: AuditionEvent['timing']};
export function AuditionTiming({timing}: {timing: AuditionEvent['timing']}) {
    const duration = (value: string | undefined) => value === undefined ? '未采样' : value + ' ms';
    return <>
        <dt>获接受的语音请求 → TTS 首 PCM</dt><dd>{duration(timing?.ttsFirstPcmMs)}</dd>
        <dt>播报启动 → 首次观察到设备已播放</dt><dd>{duration(timing?.deviceFirstObservedMs)}</dd>
        <dt>播报启动 → 子进程终结回执</dt><dd>{duration(timing?.terminalMs)}</dd>
    </>;
}
export function PrivateTrial({epoch, close, draft, onResult}: {
    epoch: number; close: () => void; draft: string; onResult: (result: TrialResult) => void;
}) {
    const [candidate, setCandidate] = useState<{id: number; revision: number; answer: string; source: string; decision?: string}>();
    type BridgeStatus = {address?: string; running: boolean; comments: {id: number; nick: string; content: string}[]};
    const [bridge, setBridge] = useState<BridgeStatus>({running: false, comments: []});
    const [bridgeBusy, setBridgeBusy] = useState(false);
    const [reviewing, setReviewing] = useState(false);
    const [timeline, setTimeline] = useState<{input: number; decision?: number; timing?: AuditionEvent['timing']}>();
    const activeReply = useRef<string | null>(null);
    const revision = useRef(0);
    const [script, setScript] = useState(draft.slice(0, 256));
    const [question, setQuestion] = useState('');
    const [participant, setParticipant] = useState('');
    const [matching, setMatching] = useState(false);
    const [match, setMatch] = useState<{input: string; question: string; answer: string}>();
    const [answer, setAnswer] = useState<{id: number; text: string}>();
    const [pending, setPending] = useState(false);
    const [audition, setAudition] = useState<AuditionEvent>();
    const [starting, setStarting] = useState(false);
    const [error, setError] = useState('');
    const request = useRef(0);
    const control = (action: string, args: Record<string, unknown> = {}) =>
        invoke<string>('trial_control', {epoch, action, ...args});
    usePolling(async () => {
        const scope = revision.current;
        const bytes = await invoke<number[]>('trial_status', {epoch});
        if (scope !== revision.current) return;
        const event = AuditionEvent.decode(Uint8Array.from(bytes));
        if (event.version !== 1) return;
        setAudition(event);
        if (activeReply.current) {
            if (event.timing) setTimeline(old => old && ({...old, timing: event.timing}));
            const terminal = event.kind === AuditionKind.KIND_COMPLETED
                || event.kind === AuditionKind.KIND_CANCELLED || event.kind === AuditionKind.KIND_FAILED;
            if (!event.busy && terminal) {
                const completed = event.kind === AuditionKind.KIND_COMPLETED && event.code === 'COMPLETED'
                    && BigInt(event.samples ?? 0) > 0n && event.playedSamples === event.samples;
                onResult({answer: activeReply.current, status: completed ? '设备已完播' : '播报未完成',
                    samples: completed ? Number(event.playedSamples) : undefined, timing: event.timing});
                activeReply.current = null;
            }
        }
        if (event.kind !== AuditionKind.KIND_IDLE) setStarting(false);
    }, { intervalMs: TIMING.trialStatus });
    useEffect(() => {
        if (!answer) return;
        void control('displayed', {request: answer.id})
            .catch(code => setError(message(code)))
            .finally(() => setPending(false));
    }, [answer]);
    async function run(action: 'speak' | 'stop' | 'mute' | 'leave') {
        setError('');
        if (action !== 'speak') { revision.current++; setCandidate(undefined); setReviewing(false); }
        try {
            await control(action, action === 'speak' ? {text: script} : {});
            if (action !== 'speak') setBridge({running: false, comments: []});
            if (action === 'leave') {
                if (activeReply.current) onResult({answer: activeReply.current, status: '已结束彩排'});
                activeReply.current = null;
                close();
            }
            if (action === 'speak') setStarting(true);
        } catch (code) { setError(message(code)); }
    }
    usePolling(async () => {
        const raw = await control('bridge_status');
        setBridge(JSON.parse(raw));
    }, { intervalMs: TIMING.bridgeStatus, enabled: bridge.running });

    async function toggleBridge() {
        setBridgeBusy(true);
        setError('');
        try {
            await control(bridge.running ? 'bridge_stop' : 'bridge_start');
            if (bridge.running) {
                revision.current++;
                setCandidate(undefined);
                setReviewing(false);
                setBridge({running: false, comments: []});
            } else {
                setBridge(JSON.parse(await control('bridge_status')));
            }
        } catch (reason) { setError(message(reason)); }
        finally { setBridgeBusy(false); }
    }
    async function previewFaq(comment?: number) {
        setCandidate(undefined);
        setError('');
        setReviewing(true);
        const scope = ++revision.current;
        const input = monotonicNow();
        setTimeline({input});
        try {
            const result = comment === undefined
                ? await control('preview_faq', {text: question, participant})
                : await control('bridge_preview', {request: comment});
            if (scope !== revision.current) return;
            setCandidate(JSON.parse(result));
            setTimeline({input, decision: monotonicNow()});
        } catch (code) {
            if (scope === revision.current) setError(message(code));
        } finally {
            if (scope === revision.current) setReviewing(false);
        }
    }
    async function confirmFaq() {
        if (!candidate || reviewing) return;
        setCandidate(undefined);
        setReviewing(true);
        const scope = ++revision.current;
        setError('');
        try {
            await control('confirm_faq', {request: candidate.id});
            if (scope !== revision.current) return;
            setAudition(undefined);
            setStarting(true);
            setReviewing(false);
            revision.current++;
            activeReply.current = candidate.answer;
        } catch (code) {
            if (scope === revision.current) setError(message(code));
        } finally {
            if (scope === revision.current) setReviewing(false);
        }
    }
    async function ask() {
        setPending(true);
        setError('');
        const id = ++request.current;
        try {
            const text = await control('ask', {text: question, request: id});
            setAnswer({id, text});
            setQuestion('');
        } catch (code) {
            setError(message(code));
            setPending(false);
        }
    }
    async function findFaq() {
        const input = question;
        setError('');
        setMatch(undefined);
        setMatching(true);
        try {
            const result = await invoke<{question: string; answer: string} | null>(
                'trial_semantic', {epoch, question: input});
            if (result) setMatch({input, ...result});
            else setError(message('FAQ_NO_MATCH'));
        } catch (code) { setError(message(code)); }
        finally { setMatching(false); }
    }
    const speaking = starting || audition?.busy === true;
    const statusText: Record<string, string> = {
        STARTING: '正在准备本机试听…', PREPARING: '正在合成朗读音频…',
        TTS_PCM_READY: '语音已生成，正在连接本机播放设备…',
        STREAMING: '试听进行中。', PLAYING: '正在本机播放。',
        COMPLETED: '试听完成，设备样本已核对。',
        STOP_REQUESTED: '正在停止试听…', SOFTWARE_STOPPED: '试听软件任务已停止。',
        CANCELLED: '试听任务已取消。',
    };
    const code = audition?.code ?? '';
    const terminalFailure = audition?.kind === AuditionKind.KIND_FAILED;
    const failureDetails: Record<string, string> = {
        TTS_SAMPLE_LIMIT: '生成的语音超过本机彩排上限。请检查答复长度。',
        TTS_IO_FAILED: '启动语音传输失败。',
        TTS_SEALED_BUFFER_LIMIT: '语音超过彩排缓存上限，请缩短答复。',
        AUDIO_PLAYBACK_IO_FAILED: '语音已生成，但本机音频进程或设备未完成交接。',
        AUDIO_PLAYBACK_CAPACITY: '本机播放缓冲容量不足，未收到设备完播回执。',
    };
    const safeCode = /^[A-Z0-9_]{1,64}$/.test(code) ? code : '';
    const status = starting ? statusText.STARTING
        : terminalFailure ? `试听未完成${safeCode ? `（${safeCode}）` : ''}。${failureDetails[code] ?? '请检查语音服务或本机音频设备。'}`
        : audition?.busy && code === 'COMPLETED' ? '正在核对试听结束状态…'
        : code ? statusText[code] ?? message(code) : '';
    return <section className="card" aria-label="私有试播">
        <h1>语音彩排</h1><div className="trial-controls actions"><button onClick={() => void run('stop')}>打断</button><button onClick={() => void run('mute')}>静音</button><button onClick={() => void run('leave')}>结束彩排</button></div>
        <p>朗读使用本机默认声音设备。提问使用本次练习资料，答案在这里显示。</p>
        <label htmlFor="trial-script">朗读文本</label>
        <textarea id="trial-script" value={script} maxLength={256} onChange={e => setScript(e.target.value)}/>
        <div className="actions">
            <button disabled={speaking || !script.trim()} onClick={() => void run('speak')}>朗读一句</button>

        </div>
        <p role="status">{status}{!speaking && audition?.kind === AuditionKind.KIND_COMPLETED && audition.samples !== undefined
            && audition.playedSamples === audition.samples && ` 已播放 ${audition.playedSamples}/${audition.samples} 个样本。`}</p>
        <label htmlFor="trial-question">提问</label>
        <input id="trial-question" value={question} maxLength={256} disabled={reviewing} onChange={e => {setQuestion(e.target.value); setCandidate(undefined);}}/>
        <p>试试先问「A 款有什么规格？」，再问「它能放洗碗机吗？」。</p>
        <button disabled={pending || !question.trim()} onClick={() => void ask()}>提问一句</button>
        <label htmlFor="trial-participant">参与者标识（语音追问时使用）</label>
        <input id="trial-participant" value={participant} maxLength={64} disabled={reviewing} onChange={e => {setParticipant(e.target.value); setCandidate(undefined);}}/>
        <button disabled={reviewing || speaking || !question.trim()} onClick={() => void previewFaq()}>查看 FAQ 回复候选</button>
        <section aria-label="本机弹幕桥">
            <h2>本机弹幕桥</h2>
            <p>转发地址：<code>{bridge.address ?? DEFAULT_BRIDGE_ADDRESS}</code>。地址在「设置 → 直播平台」统一维护。仅在本机审核后播报。精确匹配失败时，审核会将评论正文和 FAQ 问题发送给已配置的文本模型。</p>
            <button disabled={bridgeBusy || !bridge.running && reviewing} onClick={() => void toggleBridge()}>{bridge.running ? '关闭接收' : '开启接收'}</button>
            {bridge.running && (bridge.comments.length ? <ul>{bridge.comments.map(comment => <li key={comment.id}>
                {comment.nick ? comment.nick + '：' : ''}{comment.content}
                <button disabled={reviewing || speaking} onClick={() => void previewFaq(comment.id)}>审核这条评论</button>
            </li>)}</ul> : <p role="status">等待抖音评论…</p>)}
        </section>
        {candidate && <section aria-label="当前回复候选">
            <h2>回复候选</h2><p>来源：{candidate.source === 'danmaku' ? '本机 danmaku 转发' : '人工输入'} · {candidate.decision === 'semantic_faq' ? '模型语义匹配' : '已确认 FAQ'}（修订 {candidate.revision}）</p>
            <p>{candidate.answer}</p>
            <button disabled={reviewing || speaking} onClick={() => void confirmFaq()}>确认本机播报</button>
        </section>}
        {timeline && <dl className="trial-timeline">
            <dt>收到输入</dt><dd>起点</dd>
            <dt>收到决策结果</dt><dd>{timeline.decision === undefined ? '未确认' : Math.round(timeline.decision - timeline.input) + ' ms'}</dd>
            <dt>视频首帧</dt><dd>不适用</dd>
            <AuditionTiming timing={timeline.timing}/>
        </dl>}
        <button disabled={matching || speaking || !question.trim()} onClick={() => void findFaq()}>用模型匹配 FAQ</button>
        {match?.input === question && <div>
            <p>匹配到「{match.question}」</p><p>{match.answer}</p>
            <button onClick={() => { setQuestion(match.question); setMatch(undefined); }}>使用这条 FAQ</button>
        </div>}
        {answer && <p role="status">{answer.text}</p>}
        {error && <p role="alert" className="error">{error}</p>}

    </section>;
}

