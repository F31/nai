// V61 functional panels (model config, inbox/bridge, knowledge, media, memory, safety, evidence).
// Relocated from the retired two-page voice workbench without changing their command contracts.
import { useEffect, useRef, useState, type FormEvent } from 'react';
import { Event as AuditionEvent, Kind as AuditionKind } from '../../../../packages/contracts-ts/src/generated/studio/audition_control';
import timedReplayExample from '../../../../tests/v561/fixtures/douyin-timed-replay.json';
import { native, message, monotonicNow } from './core';
import { useDraftGuard, useLeave } from './guard';
import { useGo } from './nav';
import { Modal } from './ui';
import { diffGift, diffPrefs } from './policy-trial-model';
import { GIFT_TRIAL_KINDS, trialGiftDraft, validateGiftPolicy } from './gift-trial-model';
import type { GiftPolicyLike, GiftTrialKind } from './gift-trial-model';
import { splitBlockedWords, trialPersonaDraft, validatePersonaDraft } from './persona-trial-model';
import type { PersonaTrialResult } from './persona-trial-model';
import {
    datetimeLocalToMs, formatDateTime, libraryNextStep, msToDatetimeLocal, pendingExceptionRemaining,
    storyGates, type NarrativeCatalog,
} from './studio-model';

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
    const polling = useRef(false);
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
        native!.core.invoke<string>('v561_trial_control', {epoch, action, ...args});
    useEffect(() => {
        let active = true;
        const timer = setInterval(() => {
            if (polling.current) return;
            polling.current = true;
            const scope = revision.current;
            void native!.core.invoke<number[]>('v561_trial_status', {epoch}).then(bytes => {
                if (!active || scope !== revision.current) return;
                const event = AuditionEvent.decode(Uint8Array.from(bytes));
                if (event.version === 1) {
                    setAudition(event);
                    if (activeReply.current) {
                        if (event.timing) {
                            setTimeline(old => old && ({...old, timing: event.timing}));
                        }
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
                }
            }).catch(() => {}).finally(() => { polling.current = false; });
        }, 250);
        return () => { active = false; clearInterval(timer); };
    }, [epoch]);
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
    useEffect(() => {
        if (!bridge.running) return;
        let active = true;
        let reading = false;
        const timer = setInterval(() => {
            if (reading) return;
            reading = true;
            void control('bridge_status')
                .then(raw => { if (active) setBridge(JSON.parse(raw)); })
                .catch(() => {})
                .finally(() => { reading = false; });
        }, 400);
        return () => { active = false; clearInterval(timer); };
    }, [epoch, bridge.running]);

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
            const result = await native!.core.invoke<{question: string; answer: string} | null>(
                'v561_trial_semantic', {epoch, question: input});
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
            <p>转发地址：<code>{bridge.address ?? 'http://127.0.0.1:8796'}</code>。地址在「设置 → 直播平台」统一维护。仅在本机审核后播报。精确匹配失败时，审核会将评论正文和 FAQ 问题发送给已配置的文本模型。</p>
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

export function TtsSettings() {
    type Voice = {model: string; voice: string; language: string};
    type Provider = {audiocpp: Voice} | {qwen: Voice};
    const defaultAudiocpp = {model: 'cosyvoice3', voice: '', language: 'chinese'};
    const defaultQwen = {model: 'qwen3-tts-1.7b-customvoice', voice: 'vivian', language: 'chinese'};
    const empty = {endpoint: 'http://127.0.0.1:50000/v1', provider: {audiocpp: defaultAudiocpp} as Provider | null};
    type Draft = typeof empty;
    type Catalog = {active: string | null; models: Record<string, Draft>};
    const [catalog, setCatalog] = useState<Catalog>({active: null, models: {}});
    const [name, setName] = useState('');
    const [draft, setDraft] = useState(empty);
    const [baseline, setBaseline] = useState<{name: string; draft: Draft}>({name: '', draft: empty});
    const [busy, setBusy] = useState(false);
    const [feedback, setFeedback] = useState<{text: string; failed: boolean}>();
    const [voiceChoices, setVoiceChoices] = useState<string[] | null>(null);
    const [voicesBusy, setVoicesBusy] = useState(false);
    const [libraryOpen, setLibraryOpen] = useState(false);
    const errorText = (error: unknown) => error === 'TTS_CONFIG_INVALID'
        ? '请核对本机服务地址与模型、音色、语言。'
        : error === 'TTS_CONFIG_INCOMPLETE' ? '请完整填写语音服务配置。'
        : error === 'TTS_QWEN_CHECK_FAILED' ? '无法发现 Qwen3-TTS 服务、模型或音色，请核对配置。'
        : error === 'TTS_AUDIOCPP_CHECK_FAILED' ? '无法连接 audiocpp 语音服务，或所选音色不可用；请核对配置。'
        : error === 'TTS_MODEL_NAME_INVALID' ? '请输入 1–40 个字符的配置名称，最多保存 8 项。'
        : error === 'TTS_CONFIG_IO' ? '无法读取或保存语音配置。' : message(error);

    function edit(next: string, models = catalog.models) {
        const loaded = Object.hasOwn(models, next) ? models[next] : empty;
        setName(next);
        setDraft(loaded);
        setBaseline({name: next, draft: loaded});
        setFeedback(undefined);
        setVoiceChoices(null);
    }

    async function loadVoices(target?: Draft) {
        const source = target ?? draft;
        if (!native || voicesBusy || !source.provider || !('audiocpp' in source.provider)) return;
        setVoicesBusy(true);
        try {
            const list = await native.core.invoke<string[]>('v561_tts_voices', {
                request: {endpoint: source.endpoint, provider: source.provider},
            });
            setVoiceChoices(list);
        } catch (error) {
            setVoiceChoices(null);
            setFeedback({text: errorText(error), failed: true});
        } finally {
            setVoicesBusy(false);
        }
    }

    useEffect(() => {
        let active = true;
        if (!native) return;
        setBusy(true);
        void native.core.invoke<Catalog>('v561_tts_settings', {request: {action: 'read'}})
            .then(value => {
                if (!active) return;
                setCatalog(value);
                edit(value.active ?? '', value.models);
                const selected = value.active ? value.models[value.active] : undefined;
                if (selected?.provider && 'audiocpp' in selected.provider) void loadVoices(selected);
            })
            .catch(error => { if (active) setFeedback({text: errorText(error), failed: true}); })
            .finally(() => { if (active) setBusy(false); });
        return () => { active = false; };
    }, []);

    async function apply(action: 'check' | 'save' | 'activate'): Promise<{ok: boolean; error?: string}> {
        if (!native || busy) return {ok: false, error: '当前不可保存，请稍后重试。'};
        setBusy(true);
        setFeedback(undefined);
        try {
            const value = await native.core.invoke<Catalog>('v561_tts_settings', {
                request: action === 'activate' ? {action, name} : action === 'check' ? {action, draft} : {action, name, draft},
            });
            if (action !== 'check') setCatalog(value);
            if (action === 'save') {
                const savedName = name.trim();
                setName(savedName);
                setBaseline({name: savedName, draft});
            }
            setFeedback({failed: false, text: action === 'save' ? '语音配置已保存。'
                : action === 'activate' ? '已选为默认语音配置，重启工作台或重新应用音画设置后生效。'
                : draft.provider && 'qwen' in draft.provider ? '已发现所选 Qwen3-TTS 模型和音色。' : '语音服务可连接且当前空闲。'});
            if (action === 'check') void loadVoices();
            return {ok: true};
        } catch (error) {
            const text = errorText(error);
            setFeedback({text, failed: true});
            return {ok: false, error: text};
        } finally { setBusy(false); }
    }
    const disabled = !native || busy;
    const voice = draft.provider ? ('qwen' in draft.provider ? draft.provider.qwen : draft.provider.audiocpp) : null;
    const incomplete = !draft.endpoint.trim() || !voice || !voice.model.trim() || !voice.language.trim()
        || (draft.provider !== null && 'qwen' in draft.provider && !voice.voice.trim());
    const saved = Object.hasOwn(catalog.models, name) ? catalog.models[name] : undefined;
    const dirty = JSON.stringify({name, draft}) !== JSON.stringify(baseline);
    useDraftGuard('语音模型配置', dirty, () => apply('save'));
    return <section className="card" aria-label="语音模型配置">
        <h2>语音模型配置</h2>
        <p>默认配置：{catalog.active ?? '随本机音画设置'}。</p>
        <label htmlFor="tts-profile">已保存的配置</label>
        <select id="tts-profile" value={saved ? name : ''} disabled={disabled} onChange={event => edit(event.target.value)}>
            <option value="">新建配置</option>
            {Object.keys(catalog.models).map(model => <option key={model}>{model}</option>)}
        </select>
        <label htmlFor="tts-profile-name">配置名称</label>
        <input id="tts-profile-name" value={name} maxLength={40} disabled={disabled} onChange={event => setName(event.target.value)}/>
        <label htmlFor="tts-provider">语音服务类型</label>
        <select id="tts-provider" value={draft.provider && 'qwen' in draft.provider ? 'qwen' : 'audiocpp'} disabled={disabled}
            onChange={event => {
                setVoiceChoices(null);
                const next = event.target.value === 'qwen'
                    ? {...empty, endpoint: 'http://127.0.0.1:8000/v1', provider: {qwen: defaultQwen} as Provider}
                    : {...empty, endpoint: 'http://127.0.0.1:50000/v1', provider: {audiocpp: defaultAudiocpp} as Provider};
                setDraft(next);
                if ('audiocpp' in (next.provider ?? {})) void loadVoices(next);
            }}>
            <option value="audiocpp">audiocpp（CosyVoice3 GGUF）· 整句返回</option>
            <option value="qwen">Qwen3-TTS · 整句返回</option>
        </select>
        <label htmlFor="tts-endpoint">本机服务地址</label>
        <input id="tts-endpoint" value={draft.endpoint} maxLength={256} disabled={disabled}
            onChange={event => { setVoiceChoices(null); setDraft({...draft, endpoint: event.target.value}); }}/>
        {voice && ([['model', '模型名称'], ['voice', '音色'], ['language', '语言']] as const).map(([key, label]) => <div key={key}>
            <label htmlFor={'tts-voice-' + key}>{label}</label>
            {key === 'voice' && draft.provider && 'audiocpp' in draft.provider && voiceChoices !== null
                ? <select id="tts-voice-voice" value={voice.voice} disabled={disabled}
                    onChange={event => {
                        setDraft({...draft, provider: {audiocpp: {...voice, voice: event.target.value}}});
                        setFeedback(undefined);
                    }}>
                    <option value="">服务端默认音色</option>
                    {voiceChoices.map(choice => <option key={choice} value={choice}>{choice}</option>)}
                    {voice.voice && !voiceChoices.includes(voice.voice) &&
                        <option value={voice.voice}>{voice.voice}（不在服务端列表）</option>}
                </select>
                : <input id={'tts-voice-' + key} value={voice[key]} maxLength={128} disabled={disabled}
                onChange={event => {
                    const next = {...voice, [key]: event.target.value};
                    setDraft({...draft, provider: draft.provider && 'qwen' in draft.provider ? {qwen: next} : {audiocpp: next}});
                    setFeedback(undefined);
                }}/>}
            {key === 'voice' && draft.provider && 'audiocpp' in draft.provider && <>
                <p>留空使用服务端默认音色（由 audiocpp 配置的音色预设决定）。</p>
                <button type="button" disabled={disabled || voicesBusy || incomplete}
                    onClick={() => void loadVoices()}>{voicesBusy ? '正在读取…' : voiceChoices === null ? '读取可选音色' : '刷新音色列表'}</button>
                <button type="button" disabled={disabled} onClick={() => setLibraryOpen(true)}>音色库</button>
            </>}
        </div>)}
        <div className="actions">
            <button disabled={disabled || incomplete} onClick={() => void apply('check')}>检查语音服务</button>
            <button disabled={disabled || incomplete || !name.trim()} onClick={() => void apply('save')}>保存语音配置</button>
            <button disabled={disabled || !saved || catalog.active === name || JSON.stringify(saved) !== JSON.stringify(draft)}
                onClick={() => void apply('activate')}>设为默认</button>
        </div>
        {feedback && <p role={feedback.failed ? 'alert' : 'status'}>{feedback.text}</p>}
        {libraryOpen && <>
            <div className="drawer-backdrop" onClick={() => setLibraryOpen(false)}/>
            <aside className="drawer" aria-label="音色库">
                <div className="drawer-head">
                    <h2>音色库</h2>
                    <button type="button" onClick={() => setLibraryOpen(false)}>关闭</button>
                </div>
                <VoiceLibrary onChanged={id => {
                    void loadVoices();
                    if (id && draft.provider && 'audiocpp' in draft.provider) {
                        setDraft({...draft, provider: {audiocpp: {...draft.provider.audiocpp, voice: id}}});
                        setFeedback({failed: false, text: '已选中新音色，保存语音配置后生效。'});
                    }
                }}/>
            </aside>
        </>}
    </section>;
}

type VoiceEntry = {
    id: string; name: string; origin: 'upload' | 'record'; reference_text: string;
    sha256: string; duration_ms: number; sample_rate: number;
    rights_confirmed_at: number; state: 'pending' | 'active';
};
type VoiceManage = {config_path: string; endpoint: string; restart: string[]};
type VoiceLibraryView = {entries: VoiceEntry[]; manage: VoiceManage; outcome?: {id?: string; state: string; detail: string}};

export function VoiceLibrary({onChanged}: {onChanged?: (id?: string) => void}) {
    const [view, setView] = useState<VoiceLibraryView>({entries: [], manage: {config_path: '', endpoint: '', restart: []}});
    const [name, setName] = useState('');
    const [referenceText, setReferenceText] = useState('');
    const [rights, setRights] = useState(false);
    const [busy, setBusy] = useState<string | null>(null);
    const [feedback, setFeedback] = useState<{text: string; failed: boolean}>();
    const [confirmDelete, setConfirmDelete] = useState<string | null>(null);
    const [manageOpen, setManageOpen] = useState(false);
    const [managePath, setManagePath] = useState('');
    const [manageEndpoint, setManageEndpoint] = useState('');
    const [manageProgram, setManageProgram] = useState('');
    const [manageArgs, setManageArgs] = useState('');
    const [recording, setRecording] = useState(false);
    const [recorded, setRecorded] = useState<{url: string; duration_ms: number; overflowed: boolean} | null>(null);
    const recordTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
    const outcomeText: Record<string, string> = {
        VOICE_STORED: '已入库。注册到语音服务并生效后，可在上方音色下拉中选择。',
        VOICE_PENDING_NO_MANAGE: '已保存为「待重启」：在下方配置语音服务管理信息后可一键注册；或手工把预设加入 audiocpp 配置并重启。',
        VOICE_PENDING_MANUAL_RESTART: '预设已写入语音服务配置；重启语音服务后生效，之后点击「注册」确认状态。',
        VOICE_REGISTERED: '音色已生效，可在上方语音配置点「刷新音色列表」后选择。',
        VOICE_DELETED: '音色已删除，服务端预设已移除并生效。',
    };
    const errorText = (error: unknown) => error === 'VOICE_RIGHTS_REQUIRED' ? '请确认拥有该声音的使用权后再上传。'
        : error === 'VOICE_NAME_INVALID' ? '请输入 1–40 个字符的音色名称。'
        : error === 'VOICE_TEXT_INVALID' ? '请填写 2–200 字的参考文本，内容应与音频一致。'
        : error === 'VOICE_INVALID' ? '请选择本机 WAV 音频文件。'
        : error === 'VOICE_SIZE' ? '音频文件需在 20 MiB 以内。'
        : error === 'VOICE_FORMAT' ? '仅支持 PCM 16-bit、8–48kHz、单/双声道的 WAV 文件。'
        : error === 'VOICE_DURATION' ? '参考音频时长需在 2–60 秒之间。'
        : error === 'VOICE_DUPLICATE' ? '相同内容的音频已在音色库中。'
        : error === 'VOICE_LIMIT' ? '音色库最多 16 条，请先删除不再使用的音色。'
        : error === 'VOICE_NOT_FOUND' ? '音色不存在或已被删除。'
        : error === 'VOICE_MANAGE_INVALID' ? '服务管理配置无效：配置文件需完整路径，地址以 http:// 或 https:// 开头。'
        : error === 'VOICE_SERVICE_CONFIG_IO' ? '无法读写语音服务配置文件，请核对路径与权限。'
        : error === 'VOICE_SERVICE_CONFIG_INVALID' ? '语音服务配置文件不是有效的 JSON 对象。'
        : error === 'VOICE_SERVICE_PRESET_LIMIT' ? '服务端音色预设已达上限。'
        : error === 'VOICE_RESTART_FAILED' ? '服务重启命令执行失败；音色保持「待重启」，配置已写入。'
        : error === 'VOICE_RESTART_TIMEOUT' ? '等待服务生效超时；音色保持「待重启」，确认服务状态后可重新注册。'
        : error === 'VOICE_MANAGE_INCOMPLETE' ? '请先填写语音服务管理信息。'
        : error === 'VOICE_RECORD_UNAVAILABLE' ? '没有可用的录音设备，或设备被占用。'
        : error === 'VOICE_RECORD_NOT_STARTED' ? '没有正在进行的录制，请先录制。'
        : error === 'VOICE_RECORD_TOO_SHORT' ? '录制太短（不足 2 秒），请重试。'
        : message(error);

    function adopt(value: VoiceLibraryView) {
        setView(value);
        setManagePath(value.manage.config_path);
        setManageEndpoint(value.manage.endpoint);
        setManageProgram(value.manage.restart[0] ?? '');
        setManageArgs(value.manage.restart.slice(1).join(' '));
    }

    useEffect(() => {
        let active = true;
        if (!native) return;
        void native.core.invoke<VoiceLibraryView>('v561_voice_library', {request: {action: 'list'}})
            .then(value => { if (active) adopt(value); })
            .catch(() => {});
        return () => { active = false; };
    }, []);

    async function apply(request: Record<string, unknown>, busyLabel: string) {
        if (!native || busy) return;
        setBusy(busyLabel);
        setFeedback(undefined);
        try {
            const value = await native.core.invoke<VoiceLibraryView>('v561_voice_library', {request});
            adopt(value);
            if (value.outcome) {
                setFeedback({failed: false, text: outcomeText[value.outcome.detail] ?? value.outcome.detail});
                onChanged?.(value.outcome.id);
            }
            setConfirmDelete(null);
        } catch (error) {
            if (error === 'VOICE_IN_USE' && request.action === 'delete') {
                setConfirmDelete(String(request.id));
            } else {
                setFeedback({text: errorText(error), failed: true});
            }
        } finally { setBusy(null); }
    }

    const disabled = !native || busy !== null;

    async function recordStart() {
        if (!native || disabled || recording) return;
        setFeedback(undefined);
        try {
            await native.core.invoke('v561_voice_record', {action: 'start'});
            setRecorded(null);
            setRecording(true);
            recordTimer.current = setTimeout(() => void recordStop(), 60000);
        } catch (error) {
            setFeedback({text: errorText(error), failed: true});
        }
    }

    async function recordStop() {
        if (!native || !recording) return;
        if (recordTimer.current) { clearTimeout(recordTimer.current); recordTimer.current = null; }
        setRecording(false);
        try {
            const result = await native.core.invoke<{duration_ms: number; overflowed: boolean; audio: string}>(
                'v561_voice_record', {action: 'stop'});
            setRecorded({url: 'data:audio/wav;base64,' + result.audio, duration_ms: result.duration_ms, overflowed: result.overflowed});
        } catch (error) {
            setFeedback({text: errorText(error), failed: true});
        }
    }

    return <section className="card voice-library-card" aria-label="音色库">
        <p>上传或录制 2–60 秒的参考音频，注册为语音服务的具名音色。仅上传本人或已获授权的声音；音频只保存在本机。</p>
        {view.entries.length > 0 && <table className="voice-table">
            <thead><tr><th>名称</th><th>来源</th><th>时长</th><th>状态</th><th>操作</th></tr></thead>
            <tbody>{view.entries.map(entry => <tr key={entry.id}>
                <td>{entry.name}</td>
                <td>{entry.origin === 'record' ? '录制' : '上传'}</td>
                <td>{Math.round(entry.duration_ms / 100) / 10} 秒</td>
                <td>{entry.state === 'active' ? '已生效' : '待重启'}</td>
                <td>
                    {entry.state !== 'active' &&
                        <button type="button" disabled={disabled} onClick={() => void apply({action: 'register', id: entry.id}, entry.id)}>
                            {busy === entry.id ? '正在注册…' : '注册'}</button>}
                    {confirmDelete === entry.id
                        ? <>
                            <span>正被语音配置引用，确认删除？</span>
                            <button type="button" disabled={disabled} onClick={() => void apply({action: 'delete', id: entry.id, force: true}, entry.id)}>确认删除</button>
                            <button type="button" disabled={disabled} onClick={() => setConfirmDelete(null)}>取消</button>
                        </>
                        : <button type="button" disabled={disabled} onClick={() => void apply({action: 'delete', id: entry.id}, entry.id)}>删除</button>}
                </td>
            </tr>)}</tbody>
        </table>}
        <label htmlFor="voice-clone-name">音色名称</label>
        <input id="voice-clone-name" value={name} maxLength={40} disabled={disabled} onChange={event => setName(event.target.value)}/>
        <label htmlFor="voice-clone-text">参考文本（与音频内容一致）</label>
        <input id="voice-clone-text" value={referenceText} maxLength={200} disabled={disabled}
            placeholder="例如：你好，这是数字人直播。" onChange={event => setReferenceText(event.target.value)}/>
        <label><input type="checkbox" checked={rights} disabled={disabled} onChange={event => setRights(event.target.checked)}/>
            我确认拥有该声音的使用权（本人声音或已获书面授权）</label>
        <div className="actions">
            <button disabled={disabled || !rights || !name.trim() || referenceText.trim().length < 2}
                onClick={() => void apply({action: 'upload', name, reference_text: referenceText, rights}, 'upload')}>
                {busy === 'upload' ? '正在上传…' : '上传音频并入库'}</button>
            {recording
                ? <button type="button" onClick={() => void recordStop()}>停止录制（最长 60 秒）</button>
                : <button type="button" disabled={disabled} onClick={() => void recordStart()}>录制参考音频</button>}
            {recorded && !recording &&
                <button disabled={disabled || !rights || !name.trim() || referenceText.trim().length < 2}
                    onClick={() => void apply({action: 'save_recording', name, reference_text: referenceText, rights}, 'upload')}>
                    {busy === 'upload' ? '正在保存…' : '保存录制为音色'}</button>}
        </div>
        {recorded && !recording && <>
            <p>录制完成（{Math.round(recorded.duration_ms / 100) / 10} 秒{recorded.overflowed ? '，设备中断了部分采样，请试听确认' : ''}），试听满意后保存：</p>
            <audio controls src={recorded.url}/>
        </>}
        {recording && <p role="status">正在录制，最长 60 秒；请朗读上方参考文本。</p>}
        <details open={manageOpen} onToggle={event => setManageOpen(event.currentTarget.open)}>
            <summary>语音服务管理（自动注册到 audiocpp）</summary>
            <p>填写 audiocpp 配置文件路径与重启命令后，注册会自动合并音色预设、重启服务并确认生效。留空则只入库，给出手工步骤。</p>
            <label htmlFor="voice-manage-path">audiocpp 配置文件路径</label>
            <input id="voice-manage-path" value={managePath} maxLength={1024} disabled={disabled}
                placeholder="例如 C:\\nai\\audiocpp\\cosyvoice3.json" onChange={event => setManagePath(event.target.value)}/>
            <label htmlFor="voice-manage-endpoint">服务地址</label>
            <input id="voice-manage-endpoint" value={manageEndpoint} maxLength={512} disabled={disabled}
                placeholder="http://127.0.0.1:50000/v1" onChange={event => setManageEndpoint(event.target.value)}/>
            <label htmlFor="voice-manage-program">重启命令程序（可选）</label>
            <input id="voice-manage-program" value={manageProgram} maxLength={1024} disabled={disabled}
                placeholder="例如 powershell" onChange={event => setManageProgram(event.target.value)}/>
            <label htmlFor="voice-manage-args">重启命令参数（空格分隔，可选）</label>
            <input id="voice-manage-args" value={manageArgs} maxLength={1024} disabled={disabled}
                placeholder="-File C:\\nai\\restart-audiocpp.ps1" onChange={event => setManageArgs(event.target.value)}/>
            <div className="actions">
                <button disabled={disabled} onClick={() => {
                    const program = manageProgram.trim();
                    const restart = program ? [program, ...manageArgs.split(' ').filter(Boolean)] : [];
                    void apply({action: 'manage_save', config_path: managePath, endpoint: manageEndpoint, restart}, 'manage');
                }}>{busy === 'manage' ? '正在保存…' : '保存管理信息'}</button>
            </div>
        </details>
        {feedback && <p role={feedback.failed ? 'alert' : 'status'}>{feedback.text}</p>}
    </section>;
}

export function SemanticSettings() {
    type Config = {base_url: string; model: string; deadline_ms: number};
    type Catalog = {active: string | null; models: Record<string, Config>};
    const presets = {
        custom: {label: '自定义', url: '', model: ''},
        deepseek: {label: 'DeepSeek', url: 'https://api.deepseek.com', model: 'deepseek-flash'},
        qwen: {label: '通义千问（北京）', url: 'https://dashscope.aliyuncs.com/compatible-mode/v1', model: ''},
        openai: {label: 'OpenAI', url: 'https://api.openai.com/v1', model: ''},
    };
    const [catalog, setCatalog] = useState<Catalog>({active: null, models: {}});
    const [selection, setSelection] = useState<string | null>(null);
    const [name, setName] = useState('');
    const [preset, setPreset] = useState<keyof typeof presets>('custom');
    const [config, setConfig] = useState<Config>({base_url: '', model: '', deadline_ms: 15000});
    const [baseline, setBaseline] = useState<{name: string; config: Config}>({name: '', config: {base_url: '', model: '', deadline_ms: 15000}});
    const [secretTouched, setSecretTouched] = useState(false);
    const [busy, setBusy] = useState(false);
    const [feedback, setFeedback] = useState('');
    const [failed, setFailed] = useState(false);
    const secretInput = useRef<HTMLInputElement>(null);
    const fieldErrors: Record<string, string> = {
        LLM_URL_INVALID: '服务地址格式无效。远程服务使用 HTTPS，本机服务可使用 HTTP。',
        LLM_URL_NEEDS_BASE: '只填写 API 基础地址，去掉末尾的 /chat/completions。',
        LLM_MODEL_INVALID: '请填写服务商提供的模型 ID。',
        LLM_CREDENTIAL_UNAVAILABLE: '无法读取已保存的 API Key。请在下方重新输入并保存。',
        LLM_SECRET_INVALID: 'API Key 为空、过长或含空白。请核对后重新输入。',
        LLM_CREDENTIAL_STORE_FAILED: '无法保护并保存 API Key，请检查 Windows 用户凭据服务。',
        LLM_SECRET_REQUIRED: '新增模型或更改服务地址、模型 ID 时，请填写 API Key。',
        LLM_MODEL_NOT_FOUND: '服务返回 404，请检查 API 基础地址和模型 ID。',
        LLM_CONFIG_INVALID: '模型设置格式无效，请重新核对配置。',
        LLM_CONFIG_IO: '无法读取或保存本机模型配置。',
        MODEL_DB_IO: '无法读取或写入本机模型设置数据库。',
        MODEL_SETTINGS_CHANGED: '模型列表已在另一窗口更新，请重新打开设置后再保存。',
        LLM_MODEL_NAME_INVALID: '请输入最多 40 字的模型显示名称。',
        LLM_MODEL_NAME_EXISTS: '显示名称已存在，请更换名称或选中该模型编辑。',
        LLM_MODEL_LIMIT: '最多可保存 16 个文本模型。',
    };
    const errorText = (error: unknown) => fieldErrors[String(error)] ?? message(error);
    function editModel(value: Catalog, selected: string | null) {
        if (secretInput.current) secretInput.current.value = '';
        const nextConfig = selected ? value.models[selected] : {base_url: '', model: '', deadline_ms: 15000};
        setSelection(selected);
        setName(selected ?? '');
        setPreset('custom');
        setConfig(nextConfig);
        setBaseline({name: selected ?? '', config: nextConfig});
        setSecretTouched(false);
        setFeedback('');
    }
    useEffect(() => {
        if (!native) return;
        let active = true;
        setBusy(true);
        void native.core.invoke<Catalog>('v561_semantic_settings', {request: {action: 'read'}})
             .then(value => {
                if (!active) return;
                setCatalog(value);
                editModel(value, value.active);
            })
            .catch(error => { if (active) {setFailed(true); setFeedback(errorText(error));} })
            .finally(() => { if (active) setBusy(false); });
        return () => { active = false; };
    }, []);
    async function apply(action: 'check' | 'save' | 'test_model' | 'activate'): Promise<{ok: boolean; error?: string}> {
        if (!native || busy) return {ok: false, error: '当前不可保存，请稍后重试。'};
        setBusy(true); setFailed(false); setFeedback('');
        const clean = {...config, base_url: config.base_url.trim(), model: config.model.trim()};
        try {
            if (action === 'save') {
                const input = secretInput.current;
                const secret = input?.value || undefined;
                if (input) input.value = '';
                const savedName = name.trim();
                const persisted = await native.core.invoke<Catalog>('v561_semantic_settings',
                    {request: {action, name: savedName, original: selection, config: clean, secret}});
                setCatalog(persisted);
                editModel(persisted, savedName);
                setFeedback(secret ? '模型设置与加密后的 API Key 已写入数据库。'
                    : '模型设置已写入数据库，已保留原有密钥。');
            } else if (action === 'activate') {
                const persisted = await native.core.invoke<Catalog>('v561_semantic_settings',
                    {request: {action, name: selection}});
                setCatalog(persisted);
                setFeedback('已设为默认模型。音画会话重载后使用该模型。');
            } else {
                await native.core.invoke('v561_semantic_settings', {request: {action, name: selection}});
                setFeedback(action === 'test_model' ? '模型请求成功。' : '已保存的 API Key 可读取。');
            }
            return {ok: true};
        } catch (error) {
            const text = errorText(error);
            setFailed(true);
            setFeedback(text);
            return {ok: false, error: text};
        }
        finally { setBusy(false); }
    }
    const fields = [
        ['base_url', '服务地址', 2048, 'http://127.0.0.1:11434/v1'],
        ['model', '模型名称', 128, ''],
    ] as const;
    const disabled = !native || busy;
    const incomplete = fields.some(([key]) => !config[key].trim());
    const dirty = name !== baseline.name || JSON.stringify(config) !== JSON.stringify(baseline.config) || secretTouched;
    useDraftGuard('LLM 文本模型配置', dirty, () => apply('save'));
    return <section className="card" aria-label="LLM 文本模型配置">
        <div className="actions">
            <label htmlFor="llm-saved-model">已保存模型</label>
            <select id="llm-saved-model" value={selection ?? ''} disabled={disabled}
                onChange={event => editModel(catalog, event.target.value || null)}>
                <option value="">新增模型</option>
                {Object.keys(catalog.models).map(model => <option key={model} value={model}>
                    {model}{model === catalog.active ? '（默认）' : ''}
                </option>)}
            </select>
            <button disabled={disabled || !selection || selection === catalog.active}
                onClick={() => void apply('activate')}>设为默认</button>
        </div>
        {!selection && <div>
            <label htmlFor="llm-provider-preset">服务预设</label>
            <select id="llm-provider-preset" value={preset} disabled={disabled} onChange={event => {
                const key = event.target.value as keyof typeof presets;
                const selected = presets[key];
                setPreset(key);
                setName(key === 'custom' ? '' : selected.label);
                setConfig({...config, base_url: selected.url, model: selected.model});
                setFeedback('');
            }}>
                {Object.entries(presets).map(([key, provider]) => <option key={key} value={key}>{provider.label}</option>)}
            </select>
        </div>}
        <div>
            <label htmlFor="llm-profile-name">显示名称</label>
            <input id="llm-profile-name" value={name} maxLength={40} disabled={disabled}
                onChange={event => setName(event.target.value)}/>
        </div>
        {fields.map(([key, label, length, placeholder]) => <div key={key}>
            <label htmlFor={`semantic-${key}`}>{label}</label>
            <input id={`semantic-${key}`} value={config[key]} maxLength={length} placeholder={placeholder}
                disabled={disabled} onChange={event => {
                    setConfig({...config, [key]: event.target.value}); setFeedback('');
                }}/>
        </div>)}
        <div>
            <label htmlFor="semantic-secret">API Key{selection ? '（保留原密钥可留空）' : ''}</label>
            <input id="semantic-secret" ref={secretInput} type="password" autoComplete="new-password"
                maxLength={4096} disabled={disabled} onChange={() => setSecretTouched(true)}/>
        </div>
        <div className="actions">
            <button disabled={disabled || !selection} onClick={() => void apply('check')}>检查凭据</button>
            <button disabled={disabled || !selection} onClick={() => void apply('test_model')}>测试模型连接</button>
            <button disabled={disabled || incomplete || !name.trim()} onClick={() => void apply('save')}>保存模型设置</button>
        </div>
        <p>检查凭据和测试连接使用已保存的模型。测试连接会发送一次简短请求。</p>
        {feedback && <p role={failed ? 'alert' : 'status'}>{feedback}</p>}
    </section>;
}

const conversationModeOptions = [['business', '业务问答'], ['chat', '闲聊'], ['mixed', '混合']] as const;
const streamKindLabels: Record<string, string> = {Chat: '评论', EnterRoom: '进房', Join: '进房', Gift: '礼物',
    SendGift: '礼物', Like: '点赞', Follow: '关注', Share: '分享'};
const streamKindLabel = (kind: string) => streamKindLabels[kind] ?? kind;
type ConversationMode = typeof conversationModeOptions[number][0];
type ConversationPreferences = {mode: ConversationMode; persona: string; remember_gifters?: boolean;
    rules?: string; blocked_words?: string[]; max_reply_chars?: number | null; refusal?: string; speak_refusal?: boolean};

const COMPLIANCE_BASELINE = '合规基线（内置，不可关闭）：回复须遵守法律法规与平台规则；不生成或附和违法违规、政治敏感、色情低俗、暴力恐怖、毒品赌博、诈骗引流、歧视辱骂、侵犯隐私、虚假宣传、功效或收益承诺的内容；不提供站外联系方式、二维码、外链或口令；广告、刷屏、引战不回应；敏感或拿不准的转人工。';

function ReplyRulesDrawer({prefs, revision, close, onSaved, onStale}: {
    prefs?: ConversationPreferences; revision: number; close: () => void;
    onSaved: (next: ConversationPreferences, revision: number) => void;
    onStale: () => void;
}) {
    const [draft, setDraft] = useState<ConversationPreferences>({mode: 'business', persona: '', ...prefs});
    const [words, setWords] = useState((prefs?.blocked_words ?? []).join('\n'));
    const [busy, setBusy] = useState(false);
    const [feedback, setFeedback] = useState('');
    const [failed, setFailed] = useState(false);
    async function save() {
        if (!native) return;
        setBusy(true);
        try {
            const blocked_words = words.split(/[\n、，,]/).map(word => word.trim()).filter(Boolean);
            const result = await native.core.invoke<{conversation_preferences: ConversationPreferences; conversation_revision?: number}>('v561_live_inbox', {
                action: 'configure_conversation',
                conversationPreferences: {...draft, blocked_words},
                expectedRevision: revision,
            });
            const nextRevision = typeof result.conversation_revision === 'number' ? result.conversation_revision : revision;
            setDraft(result.conversation_preferences);
            setWords((result.conversation_preferences.blocked_words ?? []).join('\n'));
            setFailed(false);
            setFeedback(`回复规则已保存为修订 ${nextRevision}，对下一条评论立即生效。`);
            onSaved(result.conversation_preferences, nextRevision);
        } catch (error) {
            if (String(error) === 'POLICY_REVISION_STALE') onStale();
            setFailed(true);
            setFeedback(message(error));
        } finally {
            setBusy(false);
        }
    }
    return <>
        <div className="drawer-backdrop" onClick={close}/>
        <aside className="drawer" aria-label="回复规则">
            <div className="drawer-head"><h2>回复规则</h2><button onClick={close}>关闭</button></div>
            <p>适用于智能处理自动生成的闲聊/混合回复；已确认 FAQ 答案与礼物进房话术为操作员内容，不经此守门。</p>
            <div className="compliance-baseline" role="note">{COMPLIANCE_BASELINE}</div>
            <label htmlFor="reply-rules">自定义回复规则（在合规基线之内生效，冲突以基线为准）</label>
            <textarea id="reply-rules" maxLength={480} rows={4} disabled={busy}
                placeholder="例如：不比较竞对；不涉及发货时效承诺；优惠活动以店铺页面为准。"
                value={draft.rules ?? ''} onChange={event => setDraft({...draft, rules: event.target.value})}/>
            <label htmlFor="reply-blocked-words">屏蔽词（每行一个；评论命中直接跳过不回应，回复命中不播报）</label>
            <textarea id="reply-blocked-words" rows={3} disabled={busy} placeholder={'例如：\n加微信\n刷单'}
                value={words} onChange={event => setWords(event.target.value)}/>
            <label htmlFor="reply-max-chars">单条回复字数上限（16–96，默认 96）</label>
            <input id="reply-max-chars" type="number" min={16} max={96} step={1} disabled={busy}
                value={draft.max_reply_chars ?? ''} placeholder="96"
                onChange={event => setDraft({...draft, max_reply_chars: event.target.value === '' ? null : Number(event.target.value)})}/>
            <label><input type="checkbox" checked={!!draft.speak_refusal} disabled={busy}
                onChange={event => setDraft({...draft, speak_refusal: event.target.checked})}/> 需人工或文本模型不可用时自动播报拒答话术（避免进入「需人工」）</label>
            <label htmlFor="reply-refusal">拒答话术（留空用默认：这个话题不方便回应，我们聊点别的。）</label>
            <input id="reply-refusal" maxLength={96} disabled={busy || !draft.speak_refusal}
                value={draft.refusal ?? ''} onChange={event => setDraft({...draft, refusal: event.target.value})}/>
            <div className="actions">
                <button className="primary" disabled={!native || busy} onClick={() => void save()}>保存回复规则</button>
            </div>
            {feedback && <p role={failed ? 'alert' : 'status'} className={failed ? 'error' : ''}>{feedback}</p>}
        </aside>
    </>;
}

export function LiveInbox({canAsk}: {canAsk: boolean}) {
    type Inbox = {address?: string; direct?: boolean; listening: boolean; stream_connected?: boolean; stream_reconnecting?: boolean; last_stream_event_ms?: number; stream_port?: number; voice_mode: boolean; avatar_auto?: boolean; conversation?: boolean; mixed?: boolean; smart_review?: boolean; auto_speak?: boolean; auto_gifts?: boolean; auto_welcome?: boolean; auto_follow?: boolean; auto_like?: boolean; queued_reviews?: number; review_queue_full?: boolean; narration?: {position?: number; total: number; failure?: string; story?: boolean}; voice?: {busy: boolean; completed: boolean; code: string}; room_live?: boolean | null; room_name?: string | null;
        last_timing?: {event_id: number; pending_ms: number | null; review_ms: number; queue_ms: number; tts_pcm_ms: number | null; device_ms: number | null; terminal_ms: number | null} | null;
        visual_clock?: {round: number; epoch: number; request_sequence: number} | null;
        muted?: boolean; takeover?: boolean;
        stream_stats?: {lines: number; parsed: number; connects: number; parse_errors: number; duplicate_ids: number; stale_generation: number; viewer_duplicate: number; raw_gifts: number; settled_gifts: number; dropped: number; dropped_chat: number; dropped_social: number; repeated_chat: number; grouped_chat: number; displaced_chat: number; filtered: number; live_updates: number};
        stream_caps?: {chat: boolean; gift: boolean; gift_raw: boolean; enter: boolean; follow: boolean; like: boolean; subscribe: boolean; super_chat: boolean};
        comments: {
        id: number; nick: string; content: string; kind?: 'join' | 'gift' | 'follow' | 'like'; gift_item?: string; gift_num?: number; gift_value?: number; gift_group?: string; count?: number;
        display?: {platform: string; kind: string; nick?: string; uid?: string; body: string};
        received_at_ms: number | null; expired: boolean; state: 'avatar_submitted' | 'avatar_unconfirmed' | 'chat_grouped' | 'chat_displaced' | 'chat_full' | 'chat_repeat' | 'invalid_json' | 'invalid_fields' | 'invalid_text' | 'invalid_reference' | 'invalid_response' | 'reply_blocked' | 'pending' | 'submitted' | 'expired' | 'review_expired' | 'rule_blocked' | 'received' | 'candidate' | 'queued_review' | 'needs_clarification' | 'needs_human' | 'speaking' | 'answered' | 'model_answered' | 'human_fallback' | 'model_fallback' | 'playback_stopped' | 'playback_failed' | 'skipped' | 'thanked' | 'welcomed' | 'no_material';
        previous_activity?: {comments: number; joins: number; gifts: number; gift_units: number};
    }[]; review?: {id: number; comment_id: number; revision: number; answer: string; semantic_question?: string; gift?: boolean; welcome?: boolean; follow?: boolean; like?: boolean; conversation?: boolean}};
    type InboxWithPreferences = Inbox & {conversation_preferences?: ConversationPreferences; conversation_revision?: number; gift_revision?: number};
    const [inbox, setInbox] = useState<InboxWithPreferences>({listening: false, voice_mode: false, comments: []});
    const [modeDraft, setModeDraft] = useState<ConversationMode>();
    const [pending, setPending] = useState(false);
    const [error, setError] = useState('');
    const [submitted, setSubmitted] = useState(false);
    const [rulesOpen, setRulesOpen] = useState(false);
    const [syncError, setSyncError] = useState(false);
    const [pushFailed, setPushFailed] = useState(false);
    const request = useRef(0);
    const actionSequence = useRef(0);
    type Action = 'start' | 'start_voice' | 'start_chat' | 'start_mixed' | 'stop' | 'preview' | 'preview_gift' | 'preview_welcome' | 'preview_follow' | 'preview_like' | 'confirm' |
        'enable_avatar' | 'enable_smart' | 'disable_smart' | 'enable_auto_speak' | 'disable_auto_speak' | 'enable_auto_gifts' | 'disable_auto_gifts' | 'enable_auto_welcome' | 'disable_auto_welcome' |
        'enable_auto_follow' | 'disable_auto_follow' | 'enable_auto_likes' | 'disable_auto_likes';
    async function read(action: Action | 'tick', id?: number) {
        const host = native;
        if (!host) return;
        const sequence = action === 'tick' ? request.current : ++request.current;
        try {
            const next = await host.core.invoke<InboxWithPreferences>('v561_live_inbox', {action, id});
            if (sequence !== request.current) return;
            if (action !== 'tick') request.current++;
            setSyncError(false);
            setInbox(next);
            if (action === 'start_voice' || action === 'start_chat' || action === 'start_mixed' || action === 'stop') {
                setModeDraft(undefined);
            }
            if (action !== 'tick') setError('');
            if (action === 'confirm') setSubmitted(true);
        } catch (reason) {
            if (sequence !== request.current) return;
            if (action === 'tick') {
                setSyncError(true);
                return;
            }
            setError(reason === 'LIVE_VOICE_ACTIVE' ? '请先关闭纯语音接收并等待设备停止。' : reason === 'LIVE_REVIEW_STALE' ? '候选已失效，请重新预览。' : message(reason));
        }
    }
    useEffect(() => {
        if (!native) return;
        let disposed = false;
        let reading = false;
        let dirty = false;
        let unlisten: (() => void) | undefined;
        async function refresh() {
            if (disposed || document.hidden) return;
            if (reading) {
                dirty = true;
                return;
            }
            reading = true;
            const watchdog = window.setTimeout(() => {
                if (!disposed) setSyncError(true);
            }, 4000);
            try {
                await read('tick');
            } finally {
                window.clearTimeout(watchdog);
                reading = false;
                if (dirty && !disposed) {
                    dirty = false;
                    void refresh();
                }
            }
        }
        if (native.event) {
            void native.event.listen('nai-inbox-dirty', refresh).then(stop => {
                if (disposed) stop();
                else unlisten = stop;
            }).catch(() => { if (!disposed) setPushFailed(true); });
        } else setPushFailed(true);
        window.addEventListener('focus', refresh);
        document.addEventListener('visibilitychange', refresh);
        void refresh();
        const timer = window.setInterval(refresh, 3000);
        return () => {
            disposed = true;
            request.current++;
            window.clearInterval(timer);
            window.removeEventListener('focus', refresh);
            document.removeEventListener('visibilitychange', refresh);
            unlisten?.();
        };
    }, []);
    async function perform(action: Action, id?: number) {
        const current = ++actionSequence.current;
        setPending(true);
        setError('');
        setSubmitted(false);
        await read(action, id);
        if (current === actionSequence.current) setPending(false);
    }
    const canReview = inbox.voice_mode ? !inbox.voice?.busy : canAsk;
    const voiceStatus = inbox.voice && (inbox.voice.completed ? '设备已完整播报'
        : inbox.voice.code === 'STOP_REQUESTED' ? '正在停止语音'
        : inbox.voice.code === 'SOFTWARE_STOPPED' ? '语音任务已停止'
        : inbox.voice.busy ? '正在合成或播报'
        : inbox.voice.code === 'COMPLETED' ? '未收到完整设备回执'
        : ['TTS_SAMPLE_LIMIT', 'TTS_SEALED_BUFFER_LIMIT'].includes(inbox.voice.code) ? '本次语音超过播放上限，未播报。请缩短回复。'
        : message(inbox.voice.code));
    const activeMode = inbox.mixed ? 'mixed' : inbox.conversation ? 'chat' : 'business';
    const mode = modeDraft ?? (inbox.voice_mode ? activeMode : inbox.conversation_preferences?.mode ?? 'business');
    const startForMode = {business: 'start_voice', chat: 'start_chat', mixed: 'start_mixed'} as const;
    return <section className="card inbox-card" aria-label="实时弹幕">
        <div className="inbox-fill">
        <div className="inbox-head"><h2>实时弹幕</h2>
            <button disabled={!native} onClick={() => setRulesOpen(true)}>回复规则</button></div>
        {rulesOpen && <ReplyRulesDrawer prefs={inbox.conversation_preferences}
            revision={inbox.conversation_revision ?? 0} close={() => setRulesOpen(false)}
            onStale={() => void read('tick')}
            onSaved={(prefs, revision) => setInbox(prev => ({
                ...prev, conversation_preferences: prefs, conversation_revision: revision,
            }))}/>}
        <p>接入配置见「设置 → 直播平台 → 本机弹幕桥」。</p>
        <button disabled={!native || (pending && !inbox.listening)} onClick={() => void perform(inbox.listening ? 'stop' : 'start')}>{inbox.listening ? '关闭弹幕接收' : '开启弹幕接收'}</button>
        <label htmlFor="live-conversation-mode">纯语音互动模式</label>
        <select id="live-conversation-mode" value={mode} disabled={pending}
            onChange={event => setModeDraft(event.target.value as ConversationMode)}>
            {conversationModeOptions.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
        </select>
        <button disabled={!native || pending || !!inbox.voice?.busy || (inbox.voice_mode && mode === activeMode)}
            onClick={() => void perform(startForMode[mode])}>{inbox.voice_mode ? '切换互动模式' : '开启纯语音互动'}</button>
        <p role="status">{inbox.listening
            ? inbox.direct
                ? inbox.stream_connected ? `danmaku 事件流在线${inbox.stream_port ? ` · 端口 ${inbox.stream_port}` : ''} · ${inbox.comments.length} 条近期事件`
                    : inbox.stream_reconnecting ? 'danmaku 连接中断 · 正在自动重连' : '等待连接 danmaku 事件流 · 自动重试'
                : inbox.comments.length ? `本机监听中 · ${inbox.comments.length} 条近期事件` : 'HTTP 接收中 · 等待 danmaku 转发'
            : '接收未开启'} · {inbox.voice_mode
                ? inbox.smart_review && inbox.auto_speak ? '纯语音 · 自动回复中' : '纯语音 · 审核后播'
                : inbox.avatar_auto ? '音画 · 本轮自动回复中' : canAsk ? '可审核 FAQ' : '等待讲解进入可插问状态'}</p>
        {syncError && <p role="alert" className="error">列表同步异常，当前显示上次快照。正在恢复同步。</p>}
        {pushFailed && <p role="status">实时通知不可用，已切换为每 3 秒刷新。</p>}
        {inbox.listening && inbox.last_timing && <details className="hint">
            <summary>最近一次智能播报耗时 · #{inbox.last_timing.event_id}（毫秒）</summary>
            <p>待审 {inbox.last_timing.pending_ms ?? '未知'} · 审核 {inbox.last_timing.review_ms} · 待播 {inbox.last_timing.queue_ms}</p>
            <p>语音请求至首段音频 {inbox.last_timing.tts_pcm_ms ?? '未知'} · 合成开始至设备首播 {inbox.last_timing.device_ms ?? '未知'} · 合成开始至结束 {inbox.last_timing.terminal_ms ?? '未知'}</p>
        </details>}
        {inbox.listening && <p className="hint">待处理评论 {inbox.comments.filter(row => row.state === 'pending').length} · 待播队列 {inbox.queued_reviews ?? 0}</p>}
        {inbox.direct && !!inbox.last_stream_event_ms &&
            <p>最近收到事件 {new Date(inbox.last_stream_event_ms).toLocaleTimeString('zh-CN', {hour12: false})}</p>}
        {inbox.listening && inbox.direct && !inbox.voice_mode && <div>
            <button disabled={!native || pending || (!inbox.avatar_auto && !canAsk)}
                onClick={() => void perform(inbox.avatar_auto ? 'disable_smart' : 'enable_avatar')}>
                {inbox.avatar_auto ? '停止音画自动回复' : '开启本轮音画自动回复'}</button>
            {inbox.visual_clock && <p role="status">音画任务已绑定 · 轮次 {inbox.visual_clock.round} · 代次 {inbox.visual_clock.epoch} · 请求 {inbox.visual_clock.request_sequence}</p>}
            <p className="hint">本机讲解开始后可开启。新评论将交给已配置的模型审核，结合 FAQ 和闲聊规则插播回答。本轮结束自动关闭，不切换到纯语音。</p>
        </div>}
        {inbox.voice_mode && <p>{inbox.mixed
            ? '混合模式先查精确 FAQ，再由已配置文本模型区分闲聊或业务问题。'
            : inbox.conversation
            ? '闲聊使用已配置的文本模型，发送评论正文及近期已播回复。无需 FAQ。'
            : '精确匹配失败时，审核会将评论正文和候选 FAQ 问题发送给已配置的文本模型。'}</p>}
        {inbox.voice_mode && inbox.listening && <div className="actions">
            <label><input type="checkbox" checked={!!inbox.smart_review} disabled={!native || pending}
                onChange={event => void perform(event.target.checked ? 'enable_smart' : 'disable_smart')}/> 智能处理新评论（按回复规则）</label>
            <label><input type="checkbox" checked={!!inbox.auto_speak} disabled={!native || pending || !inbox.smart_review}
                onChange={event => void perform(event.target.checked ? 'enable_auto_speak' : 'disable_auto_speak')}/> {inbox.mixed ? '自动播报混合回复' : inbox.conversation ? '自动播报闲聊回复' : '自动播报已确认 FAQ'}</label>
            <label title="只对 danmaku 的 settled 结算礼物致谢；连击过程只显示不感谢。">
                <input type="checkbox" checked={!!inbox.auto_gifts} disabled={!native || pending || (!!inbox.stream_caps && !inbox.stream_caps.gift)}
                onChange={event => void perform(event.target.checked ? 'enable_auto_gifts' : 'disable_auto_gifts')}/> 空闲时自动感谢礼物（仅结算）</label>
            <label><input type="checkbox" checked={!!inbox.auto_welcome} disabled={!native || pending}
                onChange={event => void perform(event.target.checked ? 'enable_auto_welcome' : 'disable_auto_welcome')}/> 空闲时自动问候进房观众</label>
            <label><input type="checkbox" checked={!!inbox.auto_follow} disabled={!native || pending}
                onChange={event => void perform(event.target.checked ? 'enable_auto_follow' : 'disable_auto_follow')}/> 空闲时自动感谢关注</label>
            <label><input type="checkbox" checked={!!inbox.auto_like} disabled={!native || pending}
                onChange={event => void perform(event.target.checked ? 'enable_auto_likes' : 'disable_auto_likes')}/> 点赞攒够或超时后致谢</label>
        </div>}
        {inbox.voice_mode && inbox.smart_review && !!inbox.auto_speak &&
            <p className="hint">智能处理与自动播报已开启：新评论按回复规则自动处理，无需逐条审批；优先处理带问号的评论，等待满 10 秒后按先后处理。审核间隔随负载调整（空闲积压 2 秒、通常 5 秒、待播积压 8 秒），列表用于监督，异常评论会以「需澄清 / 需人工」标出。</p>}
        {inbox.voice_mode && inbox.listening && !inbox.smart_review &&
            <p className="hint">当前为人工逐条审核。评论较多时建议开启「智能处理新评论」与「自动播报」，只处理被标记的例外。</p>}
        {inbox.voice_mode && inbox.listening && inbox.direct && <p className="hint">直连事件流按 danmaku v1 契约消费：礼物只对 settled 结算事件致谢，连击过程只更新列表；关注/进房/点赞按窗口限流致谢。</p>}
        {inbox.direct && inbox.smart_review && <p className="hint">10 秒内同场的相同待处理提问合并审核。收件队列满时，带问号的提问可替换等待不足 10 秒的普通待审评论。</p>}
        {inbox.direct && inbox.stream_stats && <p className="hint">事件流 · 累计接收 {inbox.stream_stats.lines} · 解析 {inbox.stream_stats.parsed} · 重连 {Math.max(0, inbox.stream_stats.connects - 1)} · 重复事件 {inbox.stream_stats.duplicate_ids} · 重复评论 {inbox.stream_stats.repeated_chat} · 合并提问 {inbox.stream_stats.grouped_chat} · 让位 {inbox.stream_stats.displaced_chat} · 旧代次 {inbox.stream_stats.stale_generation} · 原始礼物 {inbox.stream_stats.raw_gifts} · 结算礼物 {inbox.stream_stats.settled_gifts}{inbox.stream_stats.dropped ? ` · 队列丢弃 ${inbox.stream_stats.dropped}（评论 ${inbox.stream_stats.dropped_chat}，社交 ${inbox.stream_stats.dropped_social}）` : ''}{inbox.stream_stats.parse_errors ? ` · 坏行 ${inbox.stream_stats.parse_errors}` : ''}</p>}
        {inbox.room_live != null && <p role="status">{inbox.room_live ? `直播间开播中${inbox.room_name ? ` · ${inbox.room_name}` : ''}` : '直播间已下播'}</p>}
        {inbox.review_queue_full && <p role="status">自动回复候选已满 4 条，暂停新审核，队列腾出后继续处理有效评论。</p>}
        {voiceStatus && <p role="status">{voiceStatus}</p>}
        {inbox.narration && <div className="actions">
            <span role="status">{inbox.narration.failure
                ? `讲稿播报已终止：${message(inbox.narration.failure)}（未自动重试；停止后可重新开播）`
                : inbox.narration.story
                    ? `故事播报中 · ${inbox.narration.position ? `第 ${inbox.narration.position}/${inbox.narration.total} 句` : '准备首句'} · 播完自动记入已播历史`
                    : `讲稿播报中 · ${inbox.narration.position ? `第 ${inbox.narration.position}/${inbox.narration.total} 句` : '准备首句'} · 循环 · 弹幕回复优先`}</span>
            <button disabled={!native || pending} onClick={() => void perform('stop')}>停止纯语音直播</button>
        </div>}
        {submitted && !inbox.voice_mode && <p role="status">已提交播报，播放结果见讲解状态。</p>}
        {inbox.review && !inbox.avatar_auto && <div>
            <p>评论 · {inbox.comments.find(comment => comment.id === inbox.review?.comment_id)?.content}</p>
            {inbox.review.semantic_question && <p>语义匹配 · {inbox.review.semantic_question}</p>}
            <p>{inbox.review.welcome ? '进房问候候选' : inbox.review.gift ? '礼物感谢候选' : inbox.review.follow ? '关注感谢候选' : inbox.review.like ? '点赞致谢候选' : inbox.review.conversation ? '闲聊候选' : '已确认 FAQ（修订 ' + inbox.review.revision + '）'} · {inbox.review.answer}</p>
            <button disabled={!native || pending || !canReview}
                onClick={() => void perform('confirm', inbox.review?.id)}>{inbox.voice_mode ? '确认语音播报' : '确认插问播报'}</button>
        </div>}
        {error && <p role="alert" className="error">{error}</p>}
        <div className="live-event-list">
            <table aria-label="弹幕收件列表">
                <thead><tr><th scope="col">时间</th>{inbox.direct && <th scope="col">平台</th>}<th scope="col">类型</th>
                    <th scope="col">观众</th>
                    <th scope="col">内容</th><th scope="col">状态</th><th scope="col">操作</th></tr></thead>
                <tbody>{inbox.comments.length === 0 ? <tr><td colSpan={inbox.direct ? 7 : 6}>
                    {inbox.listening ? '等待弹幕事件…' : '开启接收后，弹幕会显示在这里。'}
                </td></tr> : [...inbox.comments].reverse().map(comment =>
                    <tr key={comment.id}>
                        <td>{comment.received_at_ms === null ? '—'
                            : new Date(comment.received_at_ms).toLocaleTimeString('zh-CN', {hour12: false})}</td>
                        {inbox.direct && <td>{comment.display?.platform || '—'}</td>}
                        <td>{comment.display ? streamKindLabel(comment.display.kind)
                            : comment.kind === 'join' ? '进房' : comment.kind === 'gift' ? '礼物'
                            : comment.kind === 'follow' ? '关注' : comment.kind === 'like' ? '点赞' : '评论'}</td>
                        <td>{(inbox.direct ? comment.display?.nick || comment.display?.uid : comment.nick) || '—'}</td>
                        <td>{comment.display?.body ?? (comment.kind === 'join' ? '进入直播间'
                            : comment.kind === 'gift' ? `送出 ${comment.gift_item} × ${comment.gift_num}`
                            : comment.kind === 'follow' ? '关注了主播'
                            : comment.kind === 'like' ? `点赞 × ${comment.count ?? 1}`
                            : comment.content)}
                            {comment.previous_activity && <small> · 此前 {[
                                comment.previous_activity.comments && `评论 ${comment.previous_activity.comments} 次`,
                                comment.previous_activity.joins && `进房 ${comment.previous_activity.joins} 次`,
                                comment.previous_activity.gifts && `送礼 ${comment.previous_activity.gifts} 笔（${comment.previous_activity.gift_units} 件）`,
                            ].filter(Boolean).join('、')}</small>}
                        </td>
                        <td>{{avatar_submitted: '音画已提交', avatar_unconfirmed: '音画未确认完播', pending: inbox.smart_review ? (inbox.review_queue_full ? '等待队列空位' : '等待智能审核') : '待审核', submitted: '已提交', expired: '已过期', review_expired: '待播超时', rule_blocked: '屏蔽词拦截',
                            received: (comment.kind === 'gift' && inbox.auto_gifts)
                                || (comment.kind === 'follow' && inbox.auto_follow)
                                || (comment.kind === 'like' && inbox.auto_like)
                                || (comment.kind === 'join' && inbox.auto_welcome) ? '等待空闲' : '已接收',
                            candidate: inbox.smart_review && inbox.auto_speak ? '即将播报' : '待确认播报',
                            queued_review: inbox.smart_review ? '已排入自动回复' : '已审核 · 排队中',
                            chat_grouped: '相同提问 · 已合并', chat_displaced: '已让位给提问',
                            chat_full: '队列已满 · 未入队', chat_repeat: '重复评论 · 未入队', invalid_json: '模型 JSON 无效', invalid_fields: '模型字段异常', invalid_text: '模型回复文本无效',
                            invalid_reference: '业务引用无效', invalid_response: '模型响应异常', reply_blocked: '回复规则拦截',
                            needs_clarification: '需澄清', needs_human: '需人工',
                            speaking: '正在处理语音', answered: 'FAQ 已回答', model_answered: '模型已回答',
                            human_fallback: '需人工 · 已播兜底', model_fallback: '模型异常 · 已播兜底',
                            playback_stopped: '播报已停止', playback_failed: '播报失败', skipped: '模型跳过', thanked: '已感谢', welcomed: '已问候', no_material: '无资料'}[comment.state]}{comment.state === 'needs_clarification' && comment.expired && ' · 已过期'}</td>
                        <td>{comment.state === 'pending' && !inbox.conversation && !inbox.smart_review && <button disabled={!native || pending || !canReview}
                            onClick={() => void perform('preview', comment.id)}>预览 FAQ</button>}
                            {comment.kind === 'gift' && comment.state === 'received' && inbox.voice_mode &&
                                <button disabled={!native || pending || !!inbox.review || !canReview}
                                    onClick={() => void perform('preview_gift', comment.id)}>预览感谢</button>}
                            {comment.kind === 'join' && comment.state === 'received' && inbox.voice_mode &&
                                <button disabled={!native || pending || !!inbox.review || !canReview}
                                    onClick={() => void perform('preview_welcome', comment.id)}>预览问候</button>}
                            {comment.kind === 'follow' && comment.state === 'received' && inbox.voice_mode &&
                                <button disabled={!native || pending || !!inbox.review || !canReview}
                                    onClick={() => void perform('preview_follow', comment.id)}>预览感谢</button>}
                            {comment.kind === 'like' && comment.state === 'received' && inbox.voice_mode &&
                                <button disabled={!native || pending || !!inbox.review || !canReview}
                                    onClick={() => void perform('preview_like', comment.id)}>预览致谢</button>}</td>
                    </tr>)}</tbody>
            </table>
        </div>
        </div>
    </section>;
}

export function ConversationSettings() {
    const [prefs, setPrefs] = useState<ConversationPreferences>();
    const [baseline, setBaseline] = useState<ConversationPreferences>();
    const [words, setWords] = useState('');
    const [revision, setRevision] = useState(0);
    const [busy, setBusy] = useState(false);
    const [feedback, setFeedback] = useState('');
    const [failed, setFailed] = useState(false);
    const [trialComment, setTrialComment] = useState('你好，今天播什么？');
    const [trialReply, setTrialReply] = useState('');
    const [trial, setTrial] = useState<PersonaTrialResult>();
    async function update(saveFlag: boolean): Promise<{ok: boolean; error?: string}> {
        if (!native || (saveFlag && !prefs)) return {ok: false, error: '当前不可保存，请稍后重试。'};
        setBusy(true);
        try {
            const result = await native.core.invoke<{conversation_preferences: ConversationPreferences; conversation_revision?: number}>('v561_live_inbox', {
                action: saveFlag ? 'configure_conversation' : 'status',
                conversationPreferences: saveFlag && prefs ? {...prefs, blocked_words: splitBlockedWords(words)} : undefined,
                expectedRevision: saveFlag ? revision : undefined,
            });
            const nextRevision = typeof result.conversation_revision === 'number' ? result.conversation_revision : revision;
            setPrefs(result.conversation_preferences);
            setWords((result.conversation_preferences.blocked_words ?? []).join('\n'));
            setBaseline(result.conversation_preferences);
            setRevision(nextRevision);
            setFailed(false);
            setFeedback(saveFlag ? `互动设置已保存为修订 ${nextRevision}。生效点：下一次回复判定起。` : '');
            return {ok: true};
        } catch (error) {
            const text = message(error);
            if (saveFlag && String(error) === 'POLICY_REVISION_STALE') {
                // Stale drafts never overwrite the newer value: reload the applied
                // baseline + revision, keep the operator's draft for re-confirmation.
                try {
                    const latest = await native.core.invoke<{conversation_preferences: ConversationPreferences; conversation_revision?: number}>('v561_live_inbox', {action: 'status'});
                    setBaseline(latest.conversation_preferences);
                    if (typeof latest.conversation_revision === 'number') setRevision(latest.conversation_revision);
                } catch { /* keep the current baseline; the guard still refuses to leave */ }
            }
            setFailed(true);
            setFeedback(text);
            return {ok: false, error: text};
        } finally {
            setBusy(false);
        }
    }
    const draftPrefs = prefs ? {...prefs, blocked_words: splitBlockedWords(words)} : undefined;
    const dirty = !!draftPrefs && !!baseline && JSON.stringify(draftPrefs) !== JSON.stringify(baseline);
    const changes = draftPrefs && baseline ? diffPrefs(baseline, draftPrefs) : [];
    const trialDraft = {
        mode: prefs?.mode ?? 'mixed',
        persona: prefs?.persona ?? '',
        rules: prefs?.rules ?? '',
        blockedWords: words,
        maxReplyChars: prefs?.max_reply_chars ?? null,
        refusal: prefs?.refusal ?? '',
        speakRefusal: prefs?.speak_refusal !== false,
    };
    const draftProblems = prefs ? validatePersonaDraft(trialDraft) : [];
    // Any draft or trial-input edit invalidates the previous trial output.
    useEffect(() => { setTrial(undefined); }, [prefs, words, trialComment, trialReply]);
    function runTrial() {
        if (!prefs || draftProblems.length > 0 || !trialComment.trim()) return;
        setTrial(trialPersonaDraft(trialDraft, trialComment, trialReply));
    }
    useDraftGuard('评论互动设置', dirty, () => update(true));
    useEffect(() => { void update(false); }, []);
    return <section className="card" aria-label="评论互动">
        <h2>评论互动</h2>
        <label htmlFor="conversation-default">默认纯语音互动模式</label>
        <select id="conversation-default" value={prefs?.mode ?? 'mixed'} disabled={!prefs || busy}
            onChange={event => prefs && setPrefs({...prefs, mode: event.target.value as ConversationMode})}>
            {conversationModeOptions.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
        </select>
        <p>业务问答只回答已发布 FAQ；混合先查 FAQ，未命中由文本模型按回复规则回答；闲聊不使用 FAQ。默认混合。</p>
        <label htmlFor="conversation-persona">主播表达风格</label>
        <textarea id="conversation-persona" maxLength={240} value={prefs?.persona ?? ''} disabled={!prefs || busy}
            placeholder="例如：用简短、友好的口语回应，尽量不用重复称呼。"
            onChange={event => prefs && setPrefs({...prefs, persona: event.target.value})}/>
        <p>用于闲聊及混合模式的闲聊回复。直播中修改风格后，请重新开启智能处理。</p>
        <label htmlFor="conversation-rules">自定义回复规则（在合规基线之内生效，冲突以基线为准）</label>
        <textarea id="conversation-rules" maxLength={480} rows={3} value={prefs?.rules ?? ''} disabled={!prefs || busy}
            placeholder="例如：不比较竞对；不涉及发货时效承诺；优惠活动以店铺页面为准。"
            onChange={event => prefs && setPrefs({...prefs, rules: event.target.value})}/>
        <div className="compliance-baseline" role="note">{COMPLIANCE_BASELINE}</div>
        <label htmlFor="conversation-blocked-words">屏蔽词（每行一个；评论命中直接跳过不回应，回复命中不播报）</label>
        <textarea id="conversation-blocked-words" rows={2} value={words} disabled={!prefs || busy}
            placeholder={'例如：\n加微信\n刷单'}
            onChange={event => setWords(event.target.value)}/>
        <label htmlFor="conversation-max-chars">单条回复字数上限（16–96，默认 96）</label>
        <input id="conversation-max-chars" type="number" min={16} max={96} step={1} disabled={!prefs || busy}
            value={prefs?.max_reply_chars ?? ''} placeholder="96"
            onChange={event => prefs && setPrefs({...prefs, max_reply_chars: event.target.value === '' ? null : Number(event.target.value)})}/>
        <label><input type="checkbox" checked={prefs?.speak_refusal !== false} disabled={!prefs || busy}
            onChange={event => prefs && setPrefs({...prefs, speak_refusal: event.target.checked})}/> 需人工或文本模型不可用时自动播报拒答话术（避免进入「需人工」）</label>
        <label htmlFor="conversation-refusal">拒答话术（留空用默认：这个话题不方便回应，我们聊点别的。）</label>
        <input id="conversation-refusal" maxLength={96} disabled={!prefs || busy || prefs.speak_refusal === false}
            value={prefs?.refusal ?? ''} onChange={event => prefs && setPrefs({...prefs, refusal: event.target.value})}/>
        <label><input type="checkbox" checked={!!prefs?.remember_gifters} disabled={!prefs || busy}
            onChange={event => prefs && setPrefs({...prefs, remember_gifters: event.target.checked})}/>
            跨场记住送礼互动，用于同一房间的回访问候</label>
        <p>只记录伪名标识和最近结算时间，有效期 30 天，最多 256 位观众。</p>
        {changes.length > 0 && <div className="policy-diff" aria-label="待应用修改">
            <p>待应用修改 {changes.length} 项（修订 {revision} → {revision + 1}；保存后立即替换本场已应用设置）：</p>
            <ul>{changes.map(change => <li key={change.label}><b>{change.label}</b>：{change.before} → {change.after}</li>)}</ul>
        </div>}
        {prefs && <div className="policy-draft" aria-label="角色试读草稿">
            <label htmlFor="persona-trial-comment">试读草稿：模拟观众评论</label>
            <textarea id="persona-trial-comment" rows={2} maxLength={256} value={trialComment} disabled={busy}
                onChange={event => setTrialComment(event.target.value)}/>
            <label htmlFor="persona-trial-reply">模拟模型回复（可选，用于检查出口守门）</label>
            <textarea id="persona-trial-reply" rows={2} maxLength={256} value={trialReply} disabled={busy}
                placeholder="留空则只检查评论准入与分流走向"
                onChange={event => setTrialReply(event.target.value)}/>
            {draftProblems.length > 0 && <div className="policy-diff" role="alert" aria-label="角色试读校验">
                <p>当前草稿有 {draftProblems.length} 项校验问题（保存将被拒绝，请先修正）：</p>
                <ul>{draftProblems.map((problem, index) => <li key={index}>{problem}</li>)}</ul>
            </div>}
            {!trialComment.trim() && <p className="hint">请先填写模拟评论后再试读。</p>}
            <div className="actions">
                <button type="button" id="persona-trial-run" disabled={busy || draftProblems.length > 0 || !trialComment.trim()}
                    onClick={() => runTrial()}>试读当前草稿</button>
            </div>
            <p className="hint">按当前草稿试读一条模拟评论（可附模拟模型回复）：只检查确定性规则——屏蔽词（禁区）、回复字数上限、拒答与分流走向；不调用模型、不保存、不播报、不修改已应用修订 {revision}。回复风格只影响称呼、语气与措辞，回复规则仅在合规基线与分流规则之内生效，冲突以基线为准；实际回复文本由文本模型在判定时生成。</p>
            {trial && <div className="note" role="status" aria-label="角色试读结果">
                <p><b>试读结论：</b>{trial.headline}</p>
                {trial.details.map((line, index) => <p key={index}>{line}</p>)}
                <p><b>分流走向：</b>{trial.route}</p>
                <p><b>拒答与兜底：</b>{trial.refusal}</p>
                <p>草稿尚未生效：仅为试读，不保存、不播报、不修改已应用修订 {revision}。</p>
            </div>}
        </div>}
        <p className="hint">当前已应用修订 {revision}；保存后立即应用为修订 {revision + 1}，生效点：下一次回复判定起（不中断当前在途播放）。撤权、静音与停止立即生效。语音互动会话中修改默认模式自下一次回复判定起生效，已判定候选与在途播报保持不变；音画自动回复沿用混合路由。语音互动中修改主播表达风格会停用智能处理并清空最近聊天，需重新开启智能处理。</p>
        <button type="button" disabled={!prefs || busy} onClick={() => void update(true)}>保存评论互动设置</button>
        {feedback && <p role={failed ? 'alert' : 'status'}>{feedback}</p>}
    </section>;
}

export function GiftThanksSettings() {
    type Policy = {priority_gifts: string[]; ordinary: string; priority: string; merge_secs: number; merged: string; welcome: string; welcome_secs: number;
        follow: string; follow_secs: number; like: string; like_min: number; like_secs: number};
    const [policy, setPolicy] = useState<Policy>();
    const [labels, setLabels] = useState('');
    const [baseline, setBaseline] = useState<{policy: Policy; labels: string}>();
    const [revision, setRevision] = useState(0);
    const [busy, setBusy] = useState(false);
    const [feedback, setFeedback] = useState('');
    const [failed, setFailed] = useState(false);
    const [trialKind, setTrialKind] = useState<GiftTrialKind>('gift');
    const [trialNick, setTrialNick] = useState('观众');
    const [trialItem, setTrialItem] = useState('鲜花');
    const [trialCount, setTrialCount] = useState('1');
    const [trial, setTrial] = useState<{rule: string; text: string; note?: string}>();
    const [trialError, setTrialError] = useState('');

    async function update(saveFlag: boolean): Promise<{ok: boolean; error?: string}> {
        if (!native || (saveFlag && !policy)) return {ok: false, error: '当前不可保存，请稍后重试。'};
        setBusy(true);
        try {
            const result = await native.core.invoke<{gift_policy: Policy; gift_revision?: number}>('v561_live_inbox', {
                action: saveFlag ? 'configure_gifts' : 'status',
                giftPolicy: saveFlag ? {...policy, priority_gifts: [...new Set(labels.split(/[、，,\n]/).map(label => label.trim()).filter(Boolean))]} : undefined,
                expectedRevision: saveFlag ? revision : undefined,
            });
            const nextLabels = result.gift_policy.priority_gifts.join('、');
            const nextRevision = typeof result.gift_revision === 'number' ? result.gift_revision : revision;
            setPolicy(result.gift_policy);
            setLabels(nextLabels);
            setBaseline({policy: result.gift_policy, labels: nextLabels});
            setRevision(nextRevision);
            setFailed(false);
            setFeedback(saveFlag ? `感谢策略已保存为修订 ${nextRevision}。生效点：下一次致谢判定起。` : '');
            return {ok: true};
        } catch (error) {
            const text = message(error);
            if (saveFlag && String(error) === 'POLICY_REVISION_STALE') {
                // Keep the draft; load the newly applied baseline so the operator
                // can review the remaining diff before saving again.
                try {
                    const latest = await native.core.invoke<{gift_policy: Policy; gift_revision?: number}>('v561_live_inbox', {action: 'status'});
                    const latestLabels = latest.gift_policy.priority_gifts.join('、');
                    setBaseline({policy: latest.gift_policy, labels: latestLabels});
                    if (typeof latest.gift_revision === 'number') setRevision(latest.gift_revision);
                } catch { /* keep the current baseline; the guard still refuses to leave */ }
            }
            setFailed(true);
            setFeedback(text);
            return {ok: false, error: text};
        } finally {
            setBusy(false);
        }
    }

    const dirty = !!policy && !!baseline && (labels !== baseline.labels || JSON.stringify(policy) !== JSON.stringify(baseline.policy));
    const changes = policy && baseline ? diffGift(baseline.policy, baseline.labels, policy, labels) : [];
    const problems = policy ? validateGiftPolicy(policy as GiftPolicyLike, labels) : [];
    const trialCountLabel = GIFT_TRIAL_KINDS.find(kind => kind.value === trialKind)?.countLabel ?? '数量';
    // Any draft or trial-input edit invalidates the previous trial output.
    useEffect(() => { setTrial(undefined); setTrialError(''); }, [policy, labels, trialKind, trialNick, trialItem, trialCount]);
    function runTrial() {
        if (!policy || problems.length > 0) return;
        const result = trialGiftDraft(policy as GiftPolicyLike, labels, {
            kind: trialKind, nick: trialNick, item: trialItem, count: Number(trialCount),
        });
        if (result.ok) {
            setTrial({rule: result.rule, text: result.text, note: result.note});
            setTrialError('');
        } else {
            setTrial(undefined);
            setTrialError(result.error);
        }
    }
    useDraftGuard('互动致谢策略', dirty, () => update(true));
    useEffect(() => { void update(false); }, []);
    return <section className="card" aria-label="互动致谢">
        <h2>互动致谢</h2>
        <p>纯语音直播收到结算礼物、关注、进房或点赞时，可在列表预览并确认，或开启空闲自动致谢。话术可使用 {'{昵称}'}、{'{礼物}'}、{'{数量}'}。</p>
        <label htmlFor="gift-priority-names">重点礼物名称</label>
        <input id="gift-priority-names" maxLength={528} placeholder="用顿号分隔" value={labels}
            disabled={busy || !policy} onChange={event => setLabels(event.target.value)}/>
        <label htmlFor="gift-ordinary-text">普通礼物话术</label>
        <input id="gift-ordinary-text" maxLength={96} value={policy?.ordinary ?? ''} disabled={busy || !policy}
            onChange={event => policy && setPolicy({...policy, ordinary: event.target.value})}/>
        <label htmlFor="gift-priority-text">重点礼物话术</label>
        <input id="gift-priority-text" maxLength={96} value={policy?.priority ?? ''} disabled={busy || !policy}
            onChange={event => policy && setPolicy({...policy, priority: event.target.value})}/>
        <label htmlFor="gift-merge-window">普通礼物合并窗口（秒，0 为关闭）</label>
        <input id="gift-merge-window" type="number" min={0} max={10} step={1} value={policy?.merge_secs ?? ''}
            disabled={busy || !policy} onChange={event => policy && setPolicy({...policy, merge_secs: Number(event.target.value)})}/>
        <label htmlFor="gift-merged-text">普通礼物合并话术</label>
        <input id="gift-merged-text" maxLength={96} value={policy?.merged ?? ''} disabled={busy || !policy}
            onChange={event => policy && setPolicy({...policy, merged: event.target.value})}/>
        <label htmlFor="welcome-window">进房问候合并窗口（秒，0 为关闭）</label>
        <input id="welcome-window" type="number" min={0} max={10} step={1} value={policy?.welcome_secs ?? ''}
            disabled={busy || !policy} onChange={event => policy && setPolicy({...policy, welcome_secs: Number(event.target.value)})}/>
        <label htmlFor="welcome-text">进房问候话术（支持昵称、数量）</label>
        <input id="welcome-text" maxLength={96} value={policy?.welcome ?? ''} disabled={busy || !policy}
            onChange={event => policy && setPolicy({...policy, welcome: event.target.value})}/>
        <label htmlFor="follow-window">关注感谢合并窗口（秒，最多 4 人一句）</label>
        <input id="follow-window" type="number" min={0} max={25} step={1} value={policy?.follow_secs ?? ''}
            disabled={busy || !policy} onChange={event => policy && setPolicy({...policy, follow_secs: Number(event.target.value)})}/>
        <label htmlFor="follow-text">关注感谢话术（支持昵称、数量）</label>
        <input id="follow-text" maxLength={96} value={policy?.follow ?? ''} disabled={busy || !policy}
            onChange={event => policy && setPolicy({...policy, follow: event.target.value})}/>
        <label htmlFor="like-threshold">点赞致谢阈值（累计点赞数）</label>
        <input id="like-threshold" type="number" min={1} max={100000} step={1} value={policy?.like_min ?? ''}
            disabled={busy || !policy} onChange={event => policy && setPolicy({...policy, like_min: Number(event.target.value)})}/>
        <label htmlFor="like-window">点赞致谢窗口（秒，攒不够也到期致谢一次；不超过 25）</label>
        <input id="like-window" type="number" min={1} max={25} step={1} value={policy?.like_secs ?? ''}
            disabled={busy || !policy} onChange={event => policy && setPolicy({...policy, like_secs: Number(event.target.value)})}/>
        <label htmlFor="like-text">点赞致谢话术（必须包含 {'{数量}'}）</label>
        <input id="like-text" maxLength={96} value={policy?.like ?? ''} disabled={busy || !policy}
            onChange={event => policy && setPolicy({...policy, like: event.target.value})}/>
        {changes.length > 0 && <div className="policy-diff" aria-label="待应用修改">
            <p>待应用修改 {changes.length} 项（修订 {revision} → {revision + 1}；保存后立即替换本场已应用设置）：</p>
            <ul>{changes.map(change => <li key={change.label}><b>{change.label}</b>：{change.before} → {change.after}</li>)}</ul>
        </div>}
        {policy && <div className="policy-draft" aria-label="致谢试算草稿">
            <label htmlFor="gift-trial-kind">试算草稿：模拟互动</label>
            <select id="gift-trial-kind" value={trialKind} disabled={busy}
                onChange={event => setTrialKind(event.target.value as GiftTrialKind)}>
                {GIFT_TRIAL_KINDS.map(kind => <option key={kind.value} value={kind.value}>{kind.label}</option>)}
            </select>
            {(trialKind === 'gift' || trialKind === 'welcome' || trialKind === 'follow') && <>
                <label htmlFor="gift-trial-nick">模拟昵称</label>
                <input id="gift-trial-nick" maxLength={32} value={trialNick} disabled={busy}
                    onChange={event => setTrialNick(event.target.value)}/>
            </>}
            {(trialKind === 'gift' || trialKind === 'merged') && <>
                <label htmlFor="gift-trial-item">模拟礼物名称</label>
                <input id="gift-trial-item" maxLength={32} value={trialItem} disabled={busy}
                    onChange={event => setTrialItem(event.target.value)}/>
            </>}
            <label htmlFor="gift-trial-count">{trialCountLabel}</label>
            <input id="gift-trial-count" type="number" min={1} max={100000} step={1} value={trialCount} disabled={busy}
                onChange={event => setTrialCount(event.target.value)}/>
            {problems.length > 0 && <div className="policy-diff" role="alert" aria-label="致谢草稿校验">
                <p>当前草稿有 {problems.length} 项校验问题（保存将被拒绝，请先修正）：</p>
                <ul>{problems.map((problem, index) => <li key={index}>{problem}</li>)}</ul>
            </div>}
            <div className="actions">
                <button type="button" id="gift-trial-run" disabled={busy || problems.length > 0}
                    onClick={() => runTrial()}>试算草稿</button>
            </div>
            <p className="hint">按当前草稿话术试算一次模拟互动；草稿尚未生效：试算不保存、不播报、不修改已应用策略。点击「保存互动致谢策略」才应用为修订 {revision + 1}，生效点：下一次致谢判定起。</p>
            {trial && <div className="note" role="status" aria-label="致谢试算结果">
                <p><b>命中规则：</b>{trial.rule}</p>
                <p><b>试算输出：</b>{trial.text}</p>
                {trial.note && <p><b>说明：</b>{trial.note}</p>}
                <p>草稿尚未生效：仅为试算，不保存、不播报、不修改已应用策略。</p>
            </div>}
            {trialError && <p role="alert" aria-label="致谢试算错误">{trialError}</p>}
        </div>}
        <p className="hint">当前已应用修订 {revision}；保存后立即应用为修订 {revision + 1}，生效点：下一次致谢判定起（不中断当前在途播放）。若当前有待确认的礼物、进房、关注或点赞致谢预览，该预览会被清除。撤权、静音与停止立即生效。</p>
        <button type="button" disabled={busy || !policy} onClick={() => void update(true)}>保存互动致谢策略</button>
        {feedback && <p role={failed ? 'alert' : 'status'}>{feedback}</p>}
    </section>;
}

export function DanmakuBridgeSettings() {
    const [address, setAddress] = useState('');
    const [baseline, setBaseline] = useState('');
    const [busy, setBusy] = useState(false);
    const [feedback, setFeedback] = useState('');
    const [failed, setFailed] = useState(false);

    async function update(action: 'status' | 'configure_address', nextAddress = address): Promise<{ok: boolean; error?: string}> {
        if (!native) return {ok: false, error: '当前不可保存，请使用原生工作台。'};
        setBusy(true);
        try {
            const result = await native.core.invoke<{address: string}>('v561_live_inbox', {
                action, address: action === 'configure_address' ? nextAddress : undefined,
            });
            setAddress(result.address);
            setBaseline(result.address);
            setFailed(false);
            setFeedback(action === 'configure_address' ? '已保存，直播与语音彩排共用。' : '');
            return {ok: true};
        } catch (error) {
            const text = message(error);
            setFailed(true);
            setFeedback(text);
            return {ok: false, error: text};
        } finally {
            setBusy(false);
        }
    }

    const dirty = address !== baseline;
    useDraftGuard('本机弹幕桥接收地址', dirty, () => update('configure_address'));
    useEffect(() => { void update('status'); }, []);

    return <section className="card" aria-label="本机弹幕桥设置">
        <h2>本机弹幕桥</h2>
        <label htmlFor="danmaku-bridge-address">本机接收地址</label>
        <input id="danmaku-bridge-address" type="url" maxLength={64}
            value={address} disabled={!native || busy} onChange={event => setAddress(event.target.value)}/>
        <button type="button" disabled={!native || busy || !address.trim()} onClick={() => void update('configure_address')}>
            保存接收地址
        </button>
        <button type="button" disabled={!native || busy || address === 'http://127.0.0.1:8796'}
            onClick={() => void update('configure_address', 'http://127.0.0.1:8796')}>
            使用默认自动接入
        </button>
        <p>默认使用 <code>127.0.0.1:8796</code> 直连 danmaku 的事件流，接收抖音评论。请先开启 danmaku 的事件端口。</p>
        <p>直连事件流会自动接收评论、进房、关注、点赞与结算礼物，无需在 danmaku 配置转发；仍保留 <code>/api/danmaku</code> 接收自建 <code>nai_v1</code> 转发（用于其它采集端）。</p>
        {feedback && <p role={failed ? 'alert' : 'status'}>{feedback}</p>}
    </section>;
}

export function ChatConnections() {
    const platforms = {
        douyin: {name: '抖音', primary: '直播间 ID', secondary: '本机采集器 WebSocket 地址（可选）', hint: '采集器默认使用 ws://127.0.0.1:1089。'},
        bilibili: {name: '哔哩哔哩（B站）', primary: '直播间 ID', secondary: '', hint: '如需登录 Cookie，请在 danmaku 中配置。'},
        youtube: {name: 'YouTube', primary: '直播视频 ID', secondary: '频道 ID 或 @频道标识', hint: '填写直播视频 ID，或填写频道以便 danmaku 查找直播。'},
        wechat: {name: '微信视频号', primary: '本机浏览器调试端口（CDP）', secondary: '', hint: '默认端口为 9223，需与 danmaku 使用的浏览器一致。'},
        kuaishou: {name: '快手', primary: '直播用户 ID', secondary: '', hint: '填入直播链接 /u/ 后的用户 ID，登录 Cookie 在 danmaku 中配置。'},
    };
    type Platform = keyof typeof platforms;
    type Draft = {platform: Platform; room_id?: string; collector_url?: string; video_id?: string;
        channel?: string; cdp_port?: number; user_id?: string; application?: string};
    const [platform, setPlatform] = useState<Platform>('douyin');
    const [application, setApplication] = useState('');
    const [channel, setChannel] = useState('');
    const [baseline, setBaseline] = useState({application: '', channel: ''});
    const [busy, setBusy] = useState(false);
    const [feedback, setFeedback] = useState('');
    const [failed, setFailed] = useState(false);
    const [saved, setSaved] = useState(false);
    const leave = useLeave();
    const fields = platforms[platform];
    const ready = !!application.trim() || (platform === 'youtube' && !!channel.trim());

    function restore(draft: Draft) {
        const nextApplication = draft.room_id ?? draft.video_id ?? draft.user_id ??
            (draft.cdp_port !== undefined ? String(draft.cdp_port) :
                draft.platform === 'douyin' ? draft.channel ?? '' : '');
        const nextChannel = draft.platform === 'youtube' ? draft.channel ?? '' : draft.collector_url ?? '';
        setApplication(nextApplication);
        setChannel(nextChannel);
        setBaseline({application: nextApplication, channel: nextChannel});
    }

    function currentDraft(): Draft {
        const first = application.trim();
        const second = channel.trim();
        switch (platform) {
            case 'douyin': return {platform, room_id: first, collector_url: second || undefined};
            case 'bilibili': return {platform, room_id: first};
            case 'youtube': return {platform, video_id: first || undefined, channel: second || undefined};
            case 'wechat': return {platform, cdp_port: /^\d{1,5}$/.test(first) ? Number(first) : 0};
            case 'kuaishou': return {platform, user_id: first};
        }
    }

    const errorText = (code: unknown) => code === 'CHAT_CONFIG_INVALID'
        ? '请按字段提示填写采集参数。账号或房间标识可用字母、数字、下划线和短横线。'
        : code === 'CHAT_CONFIG_IO' || code === 'MODEL_DB_IO' ? '无法读取或保存本机平台草稿。'
        : code === 'MODEL_SETTINGS_CHANGED' ? '草稿已在另一窗口更新，请重新打开设置。' : message(code);

    useEffect(() => {
        let active = true;
        const initial = platform === 'wechat' ? '9223' : '';
        setApplication(initial); setChannel(''); setSaved(false); setFeedback('');
        setBaseline({application: initial, channel: ''});
        if (!native) return;
        setBusy(true);
        void native.core.invoke<Draft | null>('v561_chat_config', {request: {action: 'read', platform}})
            .then(draft => {
                if (!active || !draft) return;
                restore(draft);
                setSaved(true);
            })
            .catch(code => { if (active) { setFailed(true); setFeedback(errorText(code)); } })
            .finally(() => { if (active) setBusy(false); });
        return () => { active = false; };
    }, [platform]);

    async function apply(action: 'check' | 'save'): Promise<{ok: boolean; error?: string}> {
        if (!native || busy) return {ok: false, error: '当前不可保存，请稍后重试。'};
        setBusy(true); setFailed(false); setFeedback('');
        try {
            const draft = await native.core.invoke<Draft>('v561_chat_config', {request: {
                action, draft: currentDraft()
            }});
            if (action === 'save') {
                restore(draft);
                setSaved(true);
            }
            setFeedback(action === 'save' ? '平台草稿已保存到本机数据库。' : '配置格式有效。');
            return {ok: true};
        } catch (code) {
            const text = errorText(code);
            setFailed(true);
            setFeedback(text);
            return {ok: false, error: text};
        }
        finally { setBusy(false); }
    }
    const dirty = application !== baseline.application || channel !== baseline.channel;
    useDraftGuard('直播平台接入配置', dirty, () => apply('save'));

    return <section className="card" aria-label="直播弹幕接入">
        <h2>直播弹幕接入</h2>
        <label htmlFor="chat-platform">直播平台</label>
        <select id="chat-platform" value={platform} disabled={busy}
            onChange={e => {
                const next = e.target.value as Platform;
                if (next !== platform) leave(() => setPlatform(next));
            }}>
            {Object.entries(platforms).map(([id, item]) => <option key={id} value={id}>{item.name}</option>)}
        </select>
        <label htmlFor="chat-target">{fields.primary}</label>
        <input id="chat-target" maxLength={platform === 'wechat' ? 5 : 128}
            inputMode={platform === 'wechat' ? 'numeric' : undefined}
            value={application} disabled={busy || !native}
            onChange={e => {setApplication(e.target.value); setSaved(false); setFeedback('');}}/>
        {fields.secondary && <>
            <label htmlFor="chat-secondary">{fields.secondary}</label>
            <input id="chat-secondary" maxLength={128} value={channel} disabled={busy || !native}
                onChange={e => {setChannel(e.target.value); setSaved(false); setFeedback('');}}/>
        </>}
        <p>{fields.hint}</p>
        <p>此处保存 NAI 本机配置。直播间采集请在 danmaku 配置并启动。</p>
        <div className="actions">
            <button disabled={!native || busy || !ready} onClick={() => void apply('check')}>检查配置</button>
            <button disabled={!native || busy || !ready} onClick={() => void apply('save')}>保存配置</button>
        </div>
        <p>{saved ? '配置已保存' : '当前配置未保存'} · 授权未验证 · 未连接</p>
        {feedback && <p role={failed ? 'alert' : 'status'}>{feedback}</p>}
    </section>;
}

export function ConfirmedFaqSettings() {
    type Entry = {question: string; answer: string; confirmed: true; subject?: string; follow_up?: string};
    type Catalog = {edit_version: number; published_revision: number | null; has_draft: boolean; entries: Entry[]};
    const [catalog, setCatalog] = useState<Catalog>();
    const [entries, setEntries] = useState<Entry[]>([]);
    const [dirty, setDirty] = useState(false);
    const [pending, setPending] = useState(false);
    const [feedback, setFeedback] = useState('');
    const [failed, setFailed] = useState(false);

    async function update(action: 'read' | 'save' | 'publish'): Promise<{ok: boolean; error?: string}> {
        if (!native || (action !== 'read' && !catalog)) return {ok: false, error: '当前不可保存，请稍后重试。'};
        setPending(true);
        try {
            const request = action === 'read' ? {action} : {action, expected: catalog?.edit_version,
                ...(action === 'save' ? {entries} : {})};
            const next = await native.core.invoke<Catalog>('v561_confirmed_faq_catalog', {request});
            setCatalog(next);
            setEntries(next.entries);
            setDirty(false);
            setFailed(false);
            setFeedback(action === 'read' ? '' : action === 'save' ? '草稿已保存。' : 'FAQ 已发布。');
            return {ok: true};
        } catch (error) {
            setFailed(true);
            const code = String(error);
            const errors: Record<string, string> = {
                FAQ_CONFIG_CHANGED: '另一窗口已更新。请重新读取后再编辑。',
                FAQ_CONFIG_INVALID: '请检查答案是否为空、问题是否重复，或内容是否超长。',
                FAQ_PUBLISH_ACTIVE: '请先停止讲解与弹幕接收，并离开语音彩排，再发布 FAQ。',
            };
            const text = errors[code] ?? message(error);
            setFeedback(text);
            return {ok: false, error: text};
        } finally {
            setPending(false);
        }
    }

    function edit(index: number, field: 'question' | 'answer', text: string) {
        setEntries(current => current.map((entry, i) => i === index ? {...entry, [field]: text} : entry));
        setDirty(true);
    }

    useDraftGuard('已确认 FAQ 草稿', dirty, () => update('save'));
    useEffect(() => { void update('read'); }, []);
    return <section className="card" aria-label="已确认 FAQ">
        <h2>已确认 FAQ</h2>
        <p>{catalog?.published_revision ? '当前发布版本 ' + catalog.published_revision : '暂无发布版本'}
            {dirty ? ' · 有未保存编辑' : catalog?.has_draft ? ' · 草稿待发布' : ''}</p>
        <p>已发布答案用于直播业务问答。每次最多维护 16 条。</p>
        {entries.map((entry, index) => <fieldset key={index} disabled={pending}>
            <legend>问题 {index + 1}</legend>
            <label htmlFor={'faq-question-' + index}>提问</label>
            <input id={'faq-question-' + index} value={entry.question} maxLength={128}
                onChange={event => edit(index, 'question', event.target.value)}/>
            <label htmlFor={'faq-answer-' + index}>已确认答案</label>
            <textarea id={'faq-answer-' + index} value={entry.answer} maxLength={256}
                onChange={event => edit(index, 'answer', event.target.value)}/>
            <button type="button" onClick={() => {setEntries(items => items.filter((_, i) => i !== index)); setDirty(true);}}>从草稿移除</button>
        </fieldset>)}
        <div className="actions">
            <button type="button" disabled={!catalog || pending || entries.length >= 16}
                onClick={() => {setEntries(items => [...items, {question: '', answer: '', confirmed: true}]); setDirty(true);}}>添加问答</button>
            <button type="button" disabled={!catalog || pending || !dirty || entries.some(entry => !entry.question.trim() || !entry.answer.trim())}
                onClick={() => void update('save')}>保存草稿</button>
            <button type="button" disabled={pending || dirty || !catalog?.has_draft} onClick={() => void update('publish')}>发布 FAQ</button>
            {failed && <button type="button" disabled={pending} onClick={() => void update('read')}>重新读取</button>}
        </div>
        {feedback && <p role={failed ? 'alert' : 'status'}>{feedback}</p>}
    </section>;
}

export function KnowledgeImport() {
    const [source, setSource] = useState('');
    const [authorized, setAuthorized] = useState(false);
    const [running, setRunning] = useState(false);
    const [feedback, setFeedback] = useState<{ text: string; error: boolean }>();

    async function submit(event: React.FormEvent<HTMLFormElement>) {
        event.preventDefault();
        if (!native || running || !source.trim() || !authorized) return;
        setRunning(true);
        setFeedback(undefined);
        try {
            const id = await native.core.invoke<string>('v561_live_import_knowledge', { source, authorized });
            setFeedback({ text: `文档已保存，素材编号 ${id}。`, error: false });
            setSource('');
            setAuthorized(false);
        } catch (code) {
            setFeedback({ text: message(code), error: true });
        } finally {
            setRunning(false);
        }
    }

    return <section className="card">
        <h2>导入知识文档</h2>
        <form onSubmit={event => void submit(event)}>
            <label htmlFor="knowledge-source">本机文档完整路径</label>
            <input id="knowledge-source" value={source} maxLength={4096} disabled={!native || running}
                onChange={event => {
                    setSource(event.target.value);
                    setAuthorized(false);
                    setFeedback(undefined);
                }}/>
            <p>支持 .txt 和 .md，文档将复制到本机素材库。</p>
            <label><input type="checkbox" checked={authorized} disabled={!native || running}
                onChange={event => setAuthorized(event.target.checked)}/>我有权使用此文档</label>
            <div className="actions"><button type="submit" disabled={!native || running || !source.trim() || !authorized}>
                {running ? '正在导入…' : '导入文档'}
            </button></div>
        </form>
        {feedback && <p role={feedback.error ? 'alert' : 'status'}>{feedback.text}</p>}
    </section>;
}
export function SavedScene({script, disabled, apply}: {
    script: string; disabled: boolean; apply: (script: string, started: boolean) => void;
}) {
    type Scene = {slot: number; title: string};
    type Response = {scenes: Scene[]; selected: number | null; draft: {title: string; script: string} | null};
    const [title, setTitle] = useState('');
    const [slot, setSlot] = useState(0);
    const [scenes, setScenes] = useState<Scene[]>([]);
    const [listed, setListed] = useState(false);
    const [pending, setPending] = useState(!!native);
    const [feedback, setFeedback] = useState('');
    useEffect(() => {
        let active = true;
        void native?.core.invoke<Response>('v561_local_scene', {request: {action: 'list'}})
            .then(({scenes}) => { if (active) { setScenes(scenes); setListed(true); } })
            .catch((code) => { if (active) setFeedback(message(code)); })
            .finally(() => { if (active) setPending(false); });
        return () => { active = false; };
    }, []);
    async function useScene(action: 'read' | 'save' | 'start' | 'copy', target = slot) {
        if (!native || pending || disabled || !listed) return;
        setPending(true);
        setFeedback('');
        try {
            const request = action === 'save' ? { action, slot: target, title, script } : { action, slot: target };
            const {draft, selected} = await native.core.invoke<Response>('v561_local_scene', { request });
            if (!draft || selected === null) {
                setFeedback(message('SCENE_NOT_SAVED'));
                return;
            }
            setSlot(selected);
            setTitle(draft.title);
            setScenes(items => [...items.filter(item => item.slot !== selected), {slot: selected, title: draft.title}].sort((a, b) => a.slot - b.slot));
            if (action !== 'save') apply(draft.script, action === 'start');
            setFeedback(action === 'save' ? '场次已保存。' : action === 'copy' ? '副本已保存，可以独立编辑。' : action === 'read' ? '已读取保存的讲稿。' : '');
        } catch (code) {
            setFeedback(message(code));
        } finally {
            setPending(false);
        }
    }
    const unavailable = !native || pending || disabled || !listed;
    return <details>
        <summary>保存和复用场次</summary>
        {scenes.length > 0 && <><label htmlFor="scene-slot">已保存场次</label>
            <select id="scene-slot" value={slot} disabled={unavailable} onChange={e => void useScene('read', Number(e.target.value))}>
                {!scenes.some(scene => scene.slot === slot) && <option value={slot}>选择场次</option>}
                {scenes.map(scene => <option key={scene.slot} value={scene.slot}>{scene.title}（{scene.slot}）</option>)}
            </select></>}
        <label htmlFor="scene-title">场次名称</label>
        <input id="scene-title" value={title} maxLength={64} disabled={unavailable} onChange={e => setTitle(e.target.value)}/>
        <div className="actions">
            <button disabled={unavailable || (!slot && scenes.length > 0) || !title.trim() || !script.trim()} onClick={() => void useScene('save', slot || 1)}>保存当前场次</button>
            <button disabled={unavailable || !slot} onClick={() => void useScene('read')}>读取已保存场次</button>
            <button disabled={unavailable || !slot} onClick={() => void useScene('start')}>开始已保存场次</button>
            <button disabled={unavailable || !scenes.some(scene => scene.slot === slot) || scenes.length >= 8} onClick={() => void useScene('copy')}>复制已保存场次</button>
        </div>
        {feedback && <p role="status">{feedback}</p>}
    </details>;
}
export function FaqPreview({question, participant, scope}: {question: string; participant: string; scope: string}) {
    type Preview = {outcome: 'answer' | 'clarify' | 'handoff'; rule: string; revision: number | null; answer: string | null};
    const [pending, setPending] = useState(false);
    const [result, setResult] = useState<{question: string; participant: string; scope: string; text: string}>();
    async function preview() {
        if (!native || pending || !question.trim()) return;
        setPending(true);
        setResult(undefined);
        try {
            const result = await native.core.invoke<Preview>('v561_faq_preview', {question, participant});
            const outcome = result.outcome === 'answer'
                ? (result.rule === 'same_participant_topic' ? '沿用本场主题，可回答' : '命中已确认 FAQ，可回答')
                : message(result.outcome === 'clarify' ? 'FAQ_CLARIFY' : 'FAQ_NO_MATCH');
            const source = result.revision === null ? '' : ` · FAQ 修订 ${result.revision}`;
            setResult({question, participant, scope, text: `${outcome}${source}${result.answer ? `。候选答案为“${result.answer}”` : ''}`});
        } catch (code) {
            setResult({question, participant, scope, text: message(code)});
        } finally {
            setPending(false);
        }
    }
    return <>
        <button disabled={!native || pending || !question.trim()} onClick={() => void preview()}>预判 FAQ</button>
        {result?.question === question && result.participant === participant && result.scope === scope
            && <p role="status">{result.text}</p>}
    </>;
}
export function DouyinReplay() {
    type Outcome = {event_id: string; skipped: string | null; decision: {outcome: string; rule: string; answer: string | null} | null};
    const skipText: Record<string, string> = {duplicate: '重复，已跳过', disconnected: '连接已断开', old_connection: '连接代次不匹配', wrong_room: '房间不匹配', revoked: '连接权限已撤销',
        expired_event: '事件超过 30 秒窗口', future_event: '事件时间晚于回放时钟', out_of_order: '同一参与者的旧消息晚到'};
    const [raw, setRaw] = useState('');
    const [rows, setRows] = useState<Outcome[]>();
    const [pending, setPending] = useState(false);
    const [error, setError] = useState('');
    async function replay() {
        if (!native || pending) return;
        setPending(true);
        setError('');
        setRows(undefined);
        try {
            setRows(await native.core.invoke<Outcome[]>('v561_faq_replay', {raw}));
        } catch (code) {
            setError(code === 'FIXTURE_INVALID' ? '合成评论格式无效，请粘贴规范化后的数组。' : message(code));
        } finally {
            setPending(false);
        }
    }
    return <details>
        <summary>抖音合成评论回放</summary>
        <label htmlFor="douyin-fixture">合成评论数组或连接演练 JSON</label>
        <textarea id="douyin-fixture" maxLength={65536} value={raw} disabled={pending}
            onChange={e => {setRaw(e.target.value); setRows(undefined); setError('');}}/>
        <button disabled={pending} onClick={() => {setRaw(JSON.stringify(timedReplayExample, null, 2)); setRows(undefined); setError('');}}>加载计时与撤权示例</button>
        <button disabled={!native || pending || !raw.trim()} onClick={() => void replay()}>静默回放</button>
        {error && <p role="alert">{error}</p>}
        {rows?.length === 0 && <p role="status">批次没有评论。</p>}
        {!!rows?.length && <ol>{rows.map(({event_id, decision}, index) => <li key={index}>
            {event_id} · {!decision ? (skipText[rows[index].skipped ?? ''] ?? '已跳过') : decision.outcome !== 'answer'
                ? message(decision.outcome === 'clarify' ? 'FAQ_CLARIFY' : 'FAQ_NO_MATCH')
                : `${decision.rule === 'same_participant_topic' ? '同人追问' : '命中 FAQ'} · ${decision.answer}`}
        </li>)}</ol>}
    </details>;
}

export function FaqDrill({question, participant, canPlay}: {question: string; participant: string; canPlay: boolean}) {
    type Status = {
        enabled: boolean; playback: boolean; generation: number; last_event: number; pending_event: number | null;
        decision: {outcome: 'answer' | 'clarify' | 'handoff'; answer: string | null} | null;
    };
    const [state, setState] = useState<Status>();
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');
    const serial = useRef(0);

    useEffect(() => {
        if (!native || busy) return;
        let active = true;
        async function refresh() {
            const own = serial.current;
            try {
                const next = await native!.core.invoke<Status>('v561_faq_drill', {request: {action: 'status'}});
                if (!active || own !== serial.current) return;
                setState(previous => next.enabled && next.pending_event === null
                    && previous?.pending_event === null && previous.generation === next.generation
                    && previous.last_event === next.last_event ? {...next, decision: previous.decision} : next);
            } catch (code) {
                if (active && own === serial.current) setError(message(code));
            }
        }
        void refresh();
        if (!state?.enabled) return () => { active = false; };
        const timer = setInterval(() => void refresh(), 1000);
        return () => { active = false; clearInterval(timer); };
    }, [busy, state?.enabled]);

    async function control(action: 'enable' | 'enable_playback' | 'disable' | 'event') {
        if (!native || busy) return;
        if (action === 'event' && !state?.enabled) return;
        ++serial.current;
        setBusy(true);
        setError('');
        try {
            const request = action === 'event' && state ? {
                action, generation: state.generation, id: state.last_event + 1, question, participant
            } : {action};
            setState(await native.core.invoke<Status>('v561_faq_drill', {request}));
        } catch (code) {
            setError(message(code));
        } finally {
            setBusy(false);
        }
    }
    return <details>
        <summary>自动回复演练</summary>
        <button disabled={!native || busy} onClick={() => void control(state?.enabled ? 'disable' : 'enable')}>
            {state?.enabled ? '关闭演练并撤销答复' : '授权静默演练'}
        </button>
        {!state?.enabled && <button disabled={!native || busy || !canPlay} onClick={() => void control('enable_playback')}>授权本机播报演练</button>}
        <button disabled={!native || busy || !state?.enabled || (state.playback && !canPlay) || state.pending_event !== null || !question.trim()} onClick={() => void control('event')}>提交模拟事件</button>
        {state?.decision && <p role="status">{state.decision.outcome === 'answer'
            ? `${state.playback ? '已请求本机播报' : '候选已暂存'}。答案为“${state.decision.answer}”`
            : message(state.decision.outcome === 'clarify' ? 'FAQ_CLARIFY' : 'FAQ_NO_MATCH')}</p>}
        {error && <p role="alert">{error}</p>}
    </details>;
}
type VideoCategory = {name: string; videos: {name: string; bytes: number}[]};
type VideoReference = {path: string; status: string | null; entries: {relative: string; bytes: number | null}[]};
type VideoCatalog = {categories: VideoCategory[]; references: VideoReference[]};
type VideoRequest = {action: 'list' | 'add-reference'}
    | {action: 'create-category' | 'import'; category: string}
    | {action: 'remove-reference'; path: string};

function VideoRows({rows}: {rows: {name: string; bytes: number | null}[]}) {
    return <div className="video-table-wrap"><table className="video-table">
        <thead><tr><th>名称 / 相对路径</th><th>类型</th><th>大小</th></tr></thead>
        <tbody>{rows.map(row => <tr key={row.name}><td>{row.name}</td>
            <td>{row.bytes === null ? '目录' : '视频文件'}</td>
            <td>{row.bytes === null ? '—' : new Intl.NumberFormat('zh-CN').format(row.bytes) + ' 字节'}</td>
        </tr>)}</tbody>
    </table></div>;
}

const videoErrors: Record<string, string> = {
    BUSY: '正在处理其他素材，请稍后重试。',
    VIDEO_CATEGORY_INVALID: '请输入 1–40 个字符，可使用文字、数字、空格、下划线和连字符。',
    VIDEO_CATEGORY_EXISTS: '该分类已存在。',
    VIDEO_CATEGORY_LIMIT: '最多可保存 64 个分类。',
    VIDEO_FILE_EXISTS: '分类中已有同名视频，原文件已保留。',
    VIDEO_FILE_SIZE: '视频为空、超过 512 MB，或在导入期间发生变化。',
    VIDEO_FILE_INVALID: '请选择普通的 MP4、MOV、MKV 或 WebM 文件。',
    VIDEO_FILE_LIMIT: '每个分类最多保存 256 个文件。',
    VIDEO_REFERENCE_UNAVAILABLE: '目录不可访问，或部分子目录读取失败。',
    VIDEO_REFERENCE_LIMIT: '最多保存 8 个本地引用目录。',
    VIDEO_REFERENCE_SCAN_LIMIT: '目录扫描达到数量或层级上限，仅显示已读取的条目。',
    VIDEO_LIBRARY_PATH_REJECTED: '视频库位置不可用，请检查分类目录。',
};

export function VideoLibrary() {
    const [catalog, setCatalog] = useState<VideoCatalog>({categories: [], references: []});
    const {categories, references} = catalog;
    const [selected, setSelected] = useState('');
    const [name, setName] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');
    const category = categories.find(entry => entry.name === selected) ?? categories[0];

    async function operate(request: VideoRequest) {
        if (!native) return;
        setBusy(true);
        setError('');
        try {
            const entries = await native.core.invoke<VideoCatalog>('v561_video_catalog', {request});
            setCatalog(entries);
            if (request.action === 'create-category') {
                setSelected(request.category);
                setName('');
            }
        } catch (reason) {
            setError(videoErrors[String(reason)] ?? '无法读取或更新本机视频库。');
        } finally {
            setBusy(false);
        }
    }

    useEffect(() => { void operate({action: 'list'}); }, []);

    return <div className="card">
        <form onSubmit={event => { event.preventDefault(); void operate({action: 'create-category', category: name.trim()}); }}>
            <label htmlFor="video-category-name">新建分类</label>
            <div className="actions video-library-actions">
                <input id="video-category-name" value={name} maxLength={40}
                    onChange={event => setName(event.target.value)}/>
                <button disabled={!native || busy || !name.trim()}>新建分类</button>
            </div>
        </form>
        <label htmlFor="video-category-select">视频分类目录</label>
        <select id="video-category-select" value={category?.name ?? ''} disabled={busy || !categories.length}
            onChange={event => setSelected(event.target.value)}>
            {!categories.length && <option value="">暂无分类</option>}
            {categories.map(entry => <option key={entry.name}>{entry.name}</option>)}
        </select>
        <div className="actions video-library-actions">
            <button type="button" disabled={!native || busy || !category}
                onClick={() => category && void operate({action: 'import', category: category.name})}>导入视频</button>
            <button type="button" disabled={!native || busy} onClick={() => void operate({action: 'list'})}>刷新</button>
        </div>
        {busy && <p role="status">正在处理视频库…</p>}
        {error && <p role="alert" className="error">{error}</p>}
        {category && (category.videos.length ? <VideoRows rows={category.videos}/>
            : <p>这个分类还没有视频。</p>)}
        <p>本机导入会复制原文件。支持 MP4、MOV、MKV、WebM，单个文件最大 512 MiB。</p>
        <section>
            <h2>本地引用目录</h2>
            <button type="button" disabled={!native || busy} onClick={() => void operate({action: 'add-reference'})}>选择本地目录</button>
            <p>引用保留原文件位置，自动读取子目录。刷新可查看目录中的变化。</p>
            {references.map(reference => <details key={reference.path} open>
                <summary>{reference.path.replace(/^\\\\\?\\/, '')}</summary>
                <button type="button" disabled={!native || busy}
                    onClick={() => void operate({action: 'remove-reference', path: reference.path})}>取消引用</button>
                {reference.status && <p role="status">{videoErrors[reference.status]}</p>}
                {reference.entries.length ? <VideoRows rows={reference.entries.map(entry => ({name: entry.relative, bytes: entry.bytes}))}/>
                    : <p>没有可显示的目录或视频文件。</p>}
            </details>)}
        </section>
    </div>;
}


const narrativeStatus: Record<string, string> = {
    NARRATIVE_REFERENCE_UNAVAILABLE: '目录失效，请重定位或重新授权',
    NARRATIVE_UNAUTHORIZED: '授权已撤权或过期',
    NARRATIVE_SCAN_LIMIT: '超出扫描上限',
    NARRATIVE_FILE_TOO_LARGE: '含超限文件',
};

export function NarrativeLibraryPanel() {
    const go = useGo();
    const [catalog, setCatalog] = useState<NarrativeCatalog | null>(null);
    const [path, setPath] = useState('');
    const [until, setUntil] = useState('');
    const [relocateFrom, setRelocateFrom] = useState('');
    const [relocateTo, setRelocateTo] = useState('');
    const [revoking, setRevoking] = useState<string | null>(null);
    const [cleared, setCleared] = useState(false);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');
    const pathInput = useRef<HTMLInputElement>(null);

    async function apply(request: Record<string, unknown>): Promise<boolean> {
        if (!native) return false;
        setBusy(true);
        setError('');
        try {
            setCatalog(await native.core.invoke<NarrativeCatalog>('v561_narrative_library', {request}));
            return true;
        } catch (reason) {
            setError(message(reason));
            return false;
        } finally {
            setBusy(false);
        }
    }

    useEffect(() => { void apply({action: 'list'}); }, []);

    function addReference(event: FormEvent) {
        event.preventDefault();
        const raw = until.trim();
        const untilMs = raw ? datetimeLocalToMs(raw) : null;
        if (raw && untilMs === null) {
            setError('授权截止时间格式无效，请重新选择。');
            return;
        }
        void apply({action: 'add-reference', path: path.trim(), authorized_until_ms: untilMs}).then(ok => {
            if (!ok) return;
            setPath('');
            setUntil('');
            setCleared(false);
        });
    }

    const config = catalog?.config ?? {selection: 'random_without_replacement', on_exhaustion: 'rotate', default_weight: 1};
    const nextStep = libraryNextStep(catalog, cleared);
    return <div className="card">
        <h2>授权内容库</h2>
        <p className="hint">仅索引显式授权的 TXT/Markdown 目录，同文多路径按稳定内容身份去重；不复制目录，不影响手输讲稿的纯语音入口。</p>
        <form onSubmit={addReference}>
            <label htmlFor="narrative-path">授权目录绝对路径</label>
            <input id="narrative-path" ref={pathInput} value={path} onChange={e => setPath(e.target.value)} placeholder="D://stories" disabled={busy}/>
            <label htmlFor="narrative-until">授权截止时间（可选，留空为长期有效）</label>
            <input id="narrative-until" type="datetime-local" value={until} onChange={e => setUntil(e.target.value)} disabled={busy}/>
            <div className="actions">
                <button type="submit" disabled={!native || busy || !path.trim()}>添加授权目录</button>
                <button type="button" disabled={!native || busy} onClick={() => void apply({action: 'refresh'})}>复检并重建索引</button>
            </div>
        </form>
        {catalog && <>
            <div className="actions">
                <label htmlFor="narrative-selection">选材策略</label>
                <select id="narrative-selection" value={config.selection} disabled={busy}
                    onChange={e => void apply({action: 'set-config', config: {...config, selection: e.target.value}})}>
                    <option value="random_without_replacement">随机无放回</option>
                    <option value="sequential">顺序</option>
                    <option value="interest_weighted">兴趣加权</option>
                </select>
                <label htmlFor="narrative-exhaustion">耗尽策略</label>
                <select id="narrative-exhaustion" value={config.on_exhaustion} disabled={busy}
                    onChange={e => void apply({action: 'set-config', config: {...config, on_exhaustion: e.target.value}})}>
                    <option value="rotate">换轮继续</option>
                    <option value="end">有界结束</option>
                </select>
                <label htmlFor="narrative-weight">默认权重</label>
                <input id="narrative-weight" type="number" min={1} max={100} value={config.default_weight} disabled={busy}
                    onChange={e => void apply({action: 'set-config', config: {...config, default_weight: Number(e.target.value)}})}/>
            </div>
            <p role="status">有效条目 {catalog.entries} · 第 {catalog.round} 轮 · 本轮已播 {catalog.used_in_round} · 剩余 {catalog.remaining_in_round} · 已提交句 {catalog.history}</p>
            {catalog.checkpoint && <p role="status">断点 {catalog.checkpoint.content_id.slice(0, 12)} · 第 {catalog.checkpoint.sentence_index + 1} 句
                {catalog.checkpoint.pending ? ' · 待提交' : ''}{catalog.checkpoint.unknown ? ' · 位置未知，已禁止自动续播' : ''}</p>}
            <ul>
                {catalog.references.map(reference => <li key={reference.path}>
                    <span>{reference.path} · {reference.files} 个文件 · {reference.authorized_until_ms === null ? '长期有效' : '授权至 ' + formatDateTime(reference.authorized_until_ms)}
                        {reference.status ? ` · ${narrativeStatus[reference.status] ?? message(reference.status)}` : ''}</span>
                    <button type="button" disabled={!native || busy}
                        onClick={() => { setRelocateFrom(reference.path); setRelocateTo(reference.path); }}>重定位</button>
                    <button type="button" disabled={!native || busy}
                        onClick={() => setRevoking(reference.path)}>撤权移除</button>
                </li>)}
            </ul>
            {nextStep && <div className="note" role="status">
                <p>{nextStep.text}</p>
                {nextStep.kind === 'reauthorize' && <button type="button" className="link" disabled={busy}
                    onClick={() => pathInput.current?.focus()}>填写授权目录</button>}
                {nextStep.kind !== 'clear' && <button type="button" className="link" onClick={() => go(0)}>前往直播工作台</button>}
            </div>}
            {relocateFrom && <div className="actions">
                <label htmlFor="narrative-relocate">重定位到新目录</label>
                <input id="narrative-relocate" value={relocateTo} onChange={e => setRelocateTo(e.target.value)} disabled={busy}/>
                <button type="button" disabled={!native || busy || !relocateTo.trim()}
                    onClick={() => void apply({action: 'relocate-reference', from: relocateFrom, to: relocateTo.trim()})
                        .then(ok => { if (ok) { setRelocateFrom(''); setRelocateTo(''); } })}>确认重定位</button>
                <button type="button" disabled={busy} onClick={() => setRelocateFrom('')}>取消</button>
            </div>}
            <div className="actions">
                <button type="button" disabled={!native || busy} onClick={() => void apply({action: 'rollback'})}>回滚上一份配置</button>
                <button type="button" disabled={!native || busy || !catalog.checkpoint?.unknown}
                    onClick={() => void apply({action: 'clear-unknown'}).then(ok => { if (ok) setCleared(true); })}>清除未知位置</button>
                <button type="button" className="primary" disabled={!native || busy || catalog.entries === 0}
                    onClick={() => void apply({action: 'list'})}>刷新状态</button>
            </div>
        </>}
        {error && <p role="alert">{error}</p>}
        {revoking && <Modal title="确认撤权移除" onClose={() => { if (!busy) setRevoking(null); }}>
            <p>将撤权并移除授权目录：<code>{revoking}</code></p>
            <p className="hint">撤权后该目录立即退出选材索引，不会删除原文件。若当前正在讲述其中内容，当前句完播后会报「授权已撤权」（NARRATIVE_UNAUTHORIZED），播放位置被标为未知；后续需要重新授权并清除未知位置，才能继续从内容库开播。</p>
            <div className="actions">
                <button type="button" className="danger" disabled={!native || busy}
                    onClick={() => { const target = revoking; void apply({action: 'remove-reference', path: target}).then(ok => { if (ok) setRevoking(null); }); }}>确认撤权</button>
                <button type="button" disabled={busy} onClick={() => setRevoking(null)}>取消</button>
            </div>
        </Modal>}
    </div>;
}

type StoryBranch = {
    id: string; version: number; origin: string; outline: string[];
    paragraphs: {index: number; sentences: string[]; duration_secs: number}[];
    revoked: boolean;
};
type StoryView = {
    topic: string; version: number; active_branch: string | null; branches: StoryBranch[];
    votes: {platform: string; room: string; uid: string; branch_id: string; at_ms: number}[];
    vote_round: number; vote_closes_at_ms: number | null;
    prefetch: {branch_id: string; version: number; paragraph_index: number; duration_secs: number} | null;
    in_flight_count: number; history_len: number; last_failure: string | null;
};
type StoryResponse = {
    view: StoryView; outcome: string | null; sentences: string[] | null;
    generator_ready: boolean; permit_open: boolean;
};

const storyStatus: Record<string, string> = {
    STORY_GENERATION_FAILED: '文本模型未授权或生成失败，可转授权备用内容或收尾',
    STORY_QUOTA_EXHAUSTED: '创作额度或输出上限耗尽，仅可转授权备用内容或收尾',
    STORY_OUTLINE_INVALID: '大纲格式不符合守门要求',
    STORY_SENTENCE_OUT_OF_RANGE: '语义句长度超出 3-8 秒目标',
    STORY_PARAGRAPH_OUT_OF_RANGE: '段落总长超出 20-40 秒目标',
    STORY_STALE_BRANCH: '分支版本已变更，旧预取与在途结果已作废',
    STORY_VOTE_IDENTITY_MISSING: '平台、房间与 UID 齐备才可计票',
    STORY_VOTE_CLOSED: '本轮投票已截止',
    STORY_VOTE_OPEN: '投票尚未截止，暂不能结算',
    STORY_VOTE_NOT_OPEN: '当前没有进行中的投票轮',
    STORY_VOTE_WINDOW_INVALID: '投票截止时间必须晚于当前时间',
    STORY_NOT_STARTED: '尚未建立主题与分支',
    STORY_NOT_FOUND: '没有找到对应分支',
    STORY_POSITION_INVALID: '播放位置无效',
    STORY_NO_ROLLBACK: '没有可回滚的上一份状态',
    STORY_PARAGRAPH_LIMIT: '已达到本分支的段落上限',
};

export function StorySkillPanel() {
    const [response, setResponse] = useState<StoryResponse | null>(null);
    const [topic, setTopic] = useState('');
    const [prompt, setPrompt] = useState('');
    const [platform, setPlatform] = useState('douyin');
    const [room, setRoom] = useState('');
    const [uid, setUid] = useState('');
    const [closesAt, setClosesAt] = useState(() => msToDatetimeLocal(Date.now() + 60_000));
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');
    const [prefetchEpoch, setPrefetchEpoch] = useState<number | null>(null);
    const [now, setNow] = useState(() => Date.now());

    async function apply(request: Record<string, unknown>): Promise<boolean> {
        if (!native) return false;
        setBusy(true);
        setError('');
        try {
            setResponse(await native.core.invoke<StoryResponse>('v561_story_skill', {request}));
            const memory = await native.core.invoke<MemoryResponse>('v561_memory', {request: {action: 'status'}});
            setPrefetchEpoch(memory.view.prefetch_epoch);
            return true;
        } catch (reason) {
            setError(String(reason));
            return false;
        } finally {
            setBusy(false);
        }
    }

    useEffect(() => { void apply({action: 'status'}); }, []);
    useEffect(() => {
        const timer = setInterval(() => setNow(Date.now()), 1000);
        return () => clearInterval(timer);
    }, []);
    const view = response?.view;
    const candidates = (view?.branches ?? []).filter(branch => !branch.revoked);
    const gates = storyGates(view ?? null, now, datetimeLocalToMs(closesAt), {platform, room, uid});
    const voteHint = !view ? '' : view.vote_closes_at_ms === null
        ? '当前没有进行中的投票轮；选择截止时间后点击「开启投票轮」。'
        : gates.voteEnded
            ? '本轮投票已截止：先执行「截止结算」，结算前不能继续投票。'
            : `本轮投票进行中，剩余 ${gates.voteRemainingSec} 秒；${gates.castVote.disabled ? '平台、房间与可靠 UID 尚未填齐。' : '可对候选分支投票。'}`;

    return <div className="card">
        <h2>AI 创作（点题与分支守门）</h2>
        <p className="hint">按主题、大纲、段落与语义句逐段守门（段 20-40 秒、句 3-8 秒）。点题投票按同一平台房间可靠 UID 计最后一票，不按金额加权；平票或超时沿原分支。旧分支预取与在途结果在版本递增后一律作废；故事文本不进入 FAQ 与记忆。</p>
        <p role="status">文本模型：{response?.generator_ready ? '已授权' : '未授权，生成动作禁用'} · 主线许可：{response?.permit_open ? '可申请' : '占用或静音'}</p>
        <form onSubmit={event => { event.preventDefault(); void apply({action: 'start-topic', topic: topic.trim()})
            .then(ok => { if (ok) setTopic(''); }); }}>
            <label htmlFor="story-topic">故事主题</label>
            <input id="story-topic" value={topic} onChange={e => setTopic(e.target.value)} placeholder="夜航电台主题" disabled={busy || !response?.generator_ready}/>
            <button type="submit" disabled={!native || busy || !response?.generator_ready || !topic.trim()}>建立大纲与首分支</button>
        </form>
        {view && <>
            <p role="status">版本 {view.version} · 活跃分支 {view.active_branch ?? '无'} · 已提交句 {view.history_len}
                {view.in_flight_count ? ` · 在途 ${view.in_flight_count}` : ''}
                {view.vote_closes_at_ms ? ` · 投票截止 ${formatDateTime(view.vote_closes_at_ms)}` : ''}</p>
            <p className="hint">已提交句由故事段设备完播回执逐句自动提交；被拒绝或未完整播出的句子不会计入，无需手工补记。</p>
            {view.last_failure && <p role="status">{storyStatus[view.last_failure] ?? message(view.last_failure)}</p>}
            {response.outcome && <p role="status">处置：{response.outcome}</p>}
            <ul>
                {candidates.map(branch => <li key={branch.id}>
                    <span>{branch.id} · {branch.origin} · 段 {branch.paragraphs.length} · 大纲 {branch.outline.length}{branch.id === view.active_branch ? ' · 活跃' : ''}</span>
                    <button type="button" disabled={!native || busy || gates.castVote.disabled}
                        title={gates.castVote.reason || '按同一平台房间可靠 UID 计票；同身份改票覆盖旧票'}
                        onClick={() => void apply({action: 'cast-vote', platform: platform.trim(), room: room.trim(),
                            uid: uid.trim(), branch_id: branch.id})}>投此分支</button>
                    <button type="button" disabled={!native || busy || branch.id === view.active_branch}
                        onClick={() => void apply({action: 'revoke-branch', branch_id: branch.id})}>撤销分支</button>
                </li>)}
            </ul>
            <details><summary>查看活跃分支大纲与段落</summary>
                {(view.branches.find(branch => branch.id === view.active_branch)?.outline ?? []).map((item, index) => <p key={index}>{index + 1}. {item}</p>)}
                {(view.branches.find(branch => branch.id === view.active_branch)?.paragraphs ?? []).map(paragraph =>
                    <p key={paragraph.index}>第 {paragraph.index + 1} 段 · {paragraph.duration_secs} 秒 · {paragraph.sentences.length} 句</p>)}
            </details>
            <div className="actions">
                <label htmlFor="story-prompt">点题候选</label>
                <input id="story-prompt" value={prompt} onChange={e => setPrompt(e.target.value)} placeholder="观众点题方向" disabled={busy || !response.generator_ready}/>
                <button type="button" disabled={!native || busy || !response.generator_ready || !prompt.trim()}
                    onClick={() => void apply({action: 'propose-prompt', prompt: prompt.trim()}).then(ok => { if (ok) setPrompt(''); })}>生成候选分支</button>
            </div>
            <div className="actions">
                <label htmlFor="story-platform">平台</label>
                <input id="story-platform" value={platform} onChange={e => setPlatform(e.target.value)} disabled={busy}/>
                <label htmlFor="story-room">房间</label>
                <input id="story-room" value={room} onChange={e => setRoom(e.target.value)} disabled={busy}/>
                <label htmlFor="story-uid">可靠 UID</label>
                <input id="story-uid" value={uid} onChange={e => setUid(e.target.value)} disabled={busy}/>
                <label htmlFor="story-closes">投票截止时间</label>
                <input id="story-closes" type="datetime-local" value={closesAt} disabled={busy}
                    onChange={e => { setClosesAt(e.target.value); setNow(Date.now()); }}/>
                <button type="button" disabled={busy} onClick={() => { setClosesAt(msToDatetimeLocal(Date.now() + 60_000)); setNow(Date.now()); }}>设为 60 秒后</button>
                <button type="button" disabled={!native || busy || gates.beginVote.disabled}
                    title={gates.beginVote.reason || '开启新一轮点题投票'}
                    onClick={() => { const closes = datetimeLocalToMs(closesAt); if (closes !== null) void apply({action: 'begin-vote-round', closes_at_ms: closes}); }}>开启投票轮</button>
                <button type="button" disabled={!native || busy || gates.resolveVote.disabled}
                    title={gates.resolveVote.reason || '按票数采纳最高分支；平票或空票保留原分支'}
                    onClick={() => void apply({action: 'resolve-vote'})}>截止结算</button>
            </div>
            {voteHint && <p className="hint" role="status">{voteHint}</p>}
            <div className="actions">
                <button type="button" disabled={!native || busy || !response.generator_ready || !view.active_branch}
                    onClick={() => void apply({action: 'generate-paragraph'})}>生成并审查下一段</button>
                <button type="button" disabled={!native || busy || view.branches.find(b => b.id === view.active_branch)?.paragraphs.length === 0}
                    onClick={() => void apply({action: 'prepare-prefetch'})}>绑定版本预取</button>
                <button type="button" disabled={!native || busy || !view.prefetch}
                    onClick={() => view.prefetch && void apply({action: 'take-prefetch', branch_id: view.prefetch.branch_id, version: view.prefetch.version,
                        prefetch_epoch: prefetchEpoch})}>复检取出预取</button>
                <button type="button" disabled={!native || busy || !view.prefetch || !response.permit_open}
                    onClick={() => view.prefetch && void apply({action: 'play-paragraph', branch_id: view.prefetch.branch_id, version: view.prefetch.version})}>播报当前段（单一许可）</button>
                <button type="button" disabled={!native || busy}
                    onClick={() => { setNow(Date.now()); void apply({action: 'status'}); }}>刷新创作状态</button>
                <button type="button" disabled={!native || busy || !view.active_branch}
                    onClick={() => void apply({action: 'revoke-active'})}>撤销活跃分支</button>
                <button type="button" disabled={!native || busy}
                    onClick={() => void apply({action: 'rollback'})}>回滚上一份状态</button>
            </div>
            {response.sentences && <details open><summary>审查通过的语义句</summary>
                {response.sentences.map((sentence, index) => <p key={index}>{sentence}</p>)}
            </details>}
            <div className="actions">
                <button type="button" disabled={!native || busy || gates.quotaFallback.disabled}
                    title={gates.quotaFallback.reason || '额度耗尽时转入已授权备用内容'}
                    onClick={() => void apply({action: 'fallback', reason: 'STORY_QUOTA_EXHAUSTED', has_authorized_fallback: true})}>额度耗尽时转授权备用</button>
                <button type="button" disabled={!native || busy || gates.generationFallback.disabled}
                    title={gates.generationFallback.reason || '生成失败时按有界收尾'}
                    onClick={() => void apply({action: 'fallback', reason: 'STORY_GENERATION_FAILED', has_authorized_fallback: false})}>生成失败时有界收尾</button>
            </div>
            <p className="hint">上次失败：{view.last_failure ? (storyStatus[view.last_failure] ?? message(view.last_failure)) : '无'}；仅当上次生成为额度耗尽或生成失败时，对应出口才可用。</p>
        </>}
        {error && <p role="alert">{storyStatus[error] ?? message(error)}</p>}
    </div>;
}

interface MemoryResponse {
    view: {
        schema_version: number;
        domains: string[];
        entries: Array<{
            key: string;
            domain: string;
            subject: {platform: string; room: string; uid: string};
            logical_key: string;
            source: string;
            version: number;
            expires_at_ms: number | null;
            usable_scope: string;
            content: string;
        }>;
        tombstone_count: number;
        temp_context_count: number;
        played_fact_count: number;
        history_len: number;
        resume: {
            program_id: string;
            branch_id: string;
            version: number;
            sample_offset: number;
            sentence_index: number;
            source: string;
            at_ms: number;
        } | null;
        prefetch_epoch: number;
    };
    prefetch_valid: boolean;
    matches?: unknown[];
}

interface CheckpointResponse {
    view: {
        active: Array<{
            task_id: string;
            epoch: number;
            expected_samples: number;
            last_played_sample: number;
            state: string;
            synthesized: boolean;
            prefetch_cancelled: boolean;
        }>;
        cleared: unknown[];
        dispositions: unknown[];
        committed_tx_count: number;
        restart_epoch: number;
    };
    state: string | null;
}

export function SevenDomainMemoryPanel() {
    const [memory, setMemory] = useState<MemoryResponse | null>(null);
    const [checkpoint, setCheckpoint] = useState<CheckpointResponse | null>(null);
    const [domain, setDomain] = useState('audience');
    const [scope, setScope] = useState('decision');
    const [platform, setPlatform] = useState('douyin');
    const [room, setRoom] = useState('');
    const [uid, setUid] = useState('');
    const [logicalKey, setLogicalKey] = useState('');
    const [source, setSource] = useState('operator:ui');
    const [content, setContent] = useState('');
    const [expiresAt, setExpiresAt] = useState('');
    const [ttlMs, setTtlMs] = useState('60000');
    const [programId, setProgramId] = useState('');
    const [branchId, setBranchId] = useState('');
    const [version, setVersion] = useState('1');
    const [sampleOffset, setSampleOffset] = useState('4800');
    const [playbackState, setPlaybackState] = useState('Complete');
    const [checkedEpoch, setCheckedEpoch] = useState('');
    const [taskId, setTaskId] = useState('');
    const [taskEpoch, setTaskEpoch] = useState('1');
    const [expectedSamples, setExpectedSamples] = useState('4800');
    const [confirmedSamples, setConfirmedSamples] = useState('4800');
    const [crashPoint, setCrashPoint] = useState('after-first-sample');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');

    async function applyMemory(request: Record<string, unknown>) {
        if (!native) return;
        setBusy(true);
        setError('');
        try {
            setMemory(await native.core.invoke<MemoryResponse>('v561_memory', {request}));
        } catch (reason) {
            setError(message(reason));
        } finally {
            setBusy(false);
        }
    }

    async function applyCheckpoint(request: Record<string, unknown>) {
        if (!native) return;
        setBusy(true);
        setError('');
        try {
            setCheckpoint(await native.core.invoke<CheckpointResponse>('v561_playback_checkpoint_command', {request}));
        } catch (reason) {
            setError(message(reason));
        } finally {
            setBusy(false);
        }
    }

    useEffect(() => {
        void applyMemory({action: 'status'});
        void applyCheckpoint({action: 'status'});
    }, []);

    const view = memory?.view;
    const cp = checkpoint?.view;
    const entryFields = {
        domain, platform: platform.trim(), room: room.trim(), uid: uid.trim(),
        logical_key: logicalKey.trim(), source: source.trim(), scope,
        content: content.trim(), expires_at_ms: expiresAt.trim() ? Number(expiresAt.trim()) : null,
    };

    return <div className="card">
        <h2>七域记忆与提交前断点</h2>
        <p className="hint">工作、会话、观众、节目、剧情、运营、人设七域严格隔离；观众按平台、房间与可靠 UID 隔离，禁止按昵称合并。纠错、遗忘与过期均使旧预取代次失效，已播出事实只追加不改写。续讲游标仅由设备 Complete 推进；部分与未知禁止自动续播。</p>
        <p role="status">记忆代次：{view?.prefetch_epoch ?? '-'} · 条目 {view?.entries.length ?? 0} · 临时上下文 {view?.temp_context_count ?? 0} · 已播事实 {view?.played_fact_count ?? 0} · 墓碑 {view?.tombstone_count ?? 0}</p>
        {view?.resume && <p role="status">续讲断点：{view.resume.program_id} / {view.resume.branch_id} · 版本 {view.resume.version} · 采样 {view.resume.sample_offset} · 第 {view.resume.sentence_index + 1} 句</p>}
        <div className="actions">
            <label htmlFor="mem-domain">域</label>
            <select id="mem-domain" value={domain} onChange={e => setDomain(e.target.value)} disabled={busy}>
                {['work', 'session', 'audience', 'program', 'story', 'operations', 'persona'].map(item => <option key={item} value={item}>{item}</option>)}
            </select>
            <label htmlFor="mem-scope">可用范围</label>
            <select id="mem-scope" value={scope} onChange={e => setScope(e.target.value)} disabled={busy}>
                {['decision', 'summary', 'prefetch', 'playback'].map(item => <option key={item} value={item}>{item}</option>)}
            </select>
            <label htmlFor="mem-platform">平台</label>
            <input id="mem-platform" value={platform} onChange={e => setPlatform(e.target.value)} disabled={busy}/>
            <label htmlFor="mem-room">房间</label>
            <input id="mem-room" value={room} onChange={e => setRoom(e.target.value)} disabled={busy}/>
            <label htmlFor="mem-uid">UID</label>
            <input id="mem-uid" value={uid} onChange={e => setUid(e.target.value)} disabled={busy}/>
            <label htmlFor="mem-key">逻辑键</label>
            <input id="mem-key" value={logicalKey} onChange={e => setLogicalKey(e.target.value)} disabled={busy}/>
            <label htmlFor="mem-source">来源</label>
            <input id="mem-source" value={source} onChange={e => setSource(e.target.value)} disabled={busy}/>
            <label htmlFor="mem-content">内容</label>
            <input id="mem-content" value={content} onChange={e => setContent(e.target.value)} disabled={busy}/>
            <label htmlFor="mem-expires">过期毫秒时间戳</label>
            <input id="mem-expires" value={expiresAt} onChange={e => setExpiresAt(e.target.value)} placeholder="留空=不过期" disabled={busy}/>
        </div>
        <div className="actions">
            <button type="button" disabled={!native || busy || !logicalKey.trim() || !content.trim()}
                onClick={() => void applyMemory({action: 'remember', ...entryFields}).then(() => { setContent(''); })}>写入记忆</button>
            <button type="button" disabled={!native || busy || !logicalKey.trim() || !content.trim()}
                onClick={() => void applyMemory({action: 'correct', ...entryFields}).then(() => { setContent(''); })}>纠错（新版本）</button>
            <button type="button" disabled={!native || busy || !logicalKey.trim()}
                onClick={() => void applyMemory({action: 'forget', domain, platform: platform.trim(), room: room.trim(), uid: uid.trim(), logical_key: logicalKey.trim()})}>遗忘</button>
            <button type="button" disabled={!native || busy}
                onClick={() => void applyMemory({action: 'query', domain, platform: platform.trim(), room: room.trim(), uid: uid.trim(), scope})}>按身份检索</button>
            <button type="button" disabled={!native || busy}
                onClick={() => void applyMemory({action: 'summary', scope})}>跨场摘要</button>
            <button type="button" disabled={!native || busy} onClick={() => void applyMemory({action: 'purge-expired'})}>清理过期</button>
            <button type="button" disabled={!native || busy} onClick={() => void applyMemory({action: 'rollback'})}>回滚上一份状态</button>
        </div>
        {memory?.matches && <details><summary>检索 / 摘要结果（{memory.matches.length}）</summary>
            <pre>{JSON.stringify(memory.matches, null, 2)}</pre>
        </details>}
        <div className="actions">
            <label htmlFor="mem-check-epoch">核验预取代次</label>
            <input id="mem-check-epoch" value={checkedEpoch} onChange={e => setCheckedEpoch(e.target.value)} placeholder="旧代次" disabled={busy}/>
            <button type="button" disabled={!native || busy || !checkedEpoch.trim()}
                onClick={() => void applyMemory({action: 'check-prefetch', epoch: Number(checkedEpoch.trim())})}>核验</button>
            {checkedEpoch.trim() && memory && <span role="status">{memory.prefetch_valid ? '预取仍有效' : '预取已失效，旧内容禁止出声'}</span>}
            <label htmlFor="mem-ttl">无 UID 临时上下文 TTL 毫秒</label>
            <input id="mem-ttl" value={ttlMs} onChange={e => setTtlMs(e.target.value)} disabled={busy}/>
            <button type="button" disabled={!native || busy || !content.trim()}
                onClick={() => void applyMemory({action: 'temporary-context', platform: platform.trim(), room: room.trim(), source: source.trim(), content: content.trim(), ttl_ms: Number(ttlMs.trim())}).then(() => { setContent(''); })}>仅存临时上下文</button>
        </div>
        <div className="actions">
            <label htmlFor="mem-program">节目 ID</label>
            <input id="mem-program" value={programId} onChange={e => setProgramId(e.target.value)} disabled={busy}/>
            <label htmlFor="mem-branch">分支 ID</label>
            <input id="mem-branch" value={branchId} onChange={e => setBranchId(e.target.value)} disabled={busy}/>
            <label htmlFor="mem-version">版本</label>
            <input id="mem-version" value={version} onChange={e => setVersion(e.target.value)} disabled={busy}/>
            <label htmlFor="mem-offset">采样偏移</label>
            <input id="mem-offset" value={sampleOffset} onChange={e => setSampleOffset(e.target.value)} disabled={busy}/>
            <label htmlFor="mem-playback">设备回执</label>
            <select id="mem-playback" value={playbackState} onChange={e => setPlaybackState(e.target.value)} disabled={busy}>
                {['Complete', 'Partial', 'Unknown'].map(item => <option key={item} value={item}>{item}</option>)}
            </select>
            <button type="button" disabled={!native || busy || !programId.trim() || !branchId.trim()}
                onClick={() => void applyMemory({action: 'commit-resume', program_id: programId.trim(), branch_id: branchId.trim(),
                    version: Number(version.trim()), sample_offset: Number(sampleOffset.trim()), sentence_index: 0,
                    playback_state: playbackState, source: 'device:complete'})}>提交续讲游标</button>
        </div>
        <h3>D03 提交前崩溃与去重事务</h3>
        <p role="status">活跃任务 {cp?.active.length ?? 0} · 已提交事务 {cp?.committed_tx_count ?? 0} · 重启代次 {cp?.restart_epoch ?? 0} · 显式处置 {cp?.dispositions.length ?? 0}</p>
        <div className="actions">
            <label htmlFor="cp-task">任务 ID</label>
            <input id="cp-task" value={taskId} onChange={e => setTaskId(e.target.value)} disabled={busy}/>
            <label htmlFor="cp-epoch">导演 epoch</label>
            <input id="cp-epoch" value={taskEpoch} onChange={e => setTaskEpoch(e.target.value)} disabled={busy}/>
            <label htmlFor="cp-expected">预期采样</label>
            <input id="cp-expected" value={expectedSamples} onChange={e => setExpectedSamples(e.target.value)} disabled={busy}/>
            <label htmlFor="cp-confirmed">设备确认采样</label>
            <input id="cp-confirmed" value={confirmedSamples} onChange={e => setConfirmedSamples(e.target.value)} disabled={busy}/>
            <label htmlFor="cp-crash">崩溃点</label>
            <select id="cp-crash" value={crashPoint} onChange={e => setCrashPoint(e.target.value)} disabled={busy}>
                {['pending-synthesis', 'synthesized-not-played', 'after-first-sample', 'after-last-sample-before-commit'].map(item => <option key={item} value={item}>{item}</option>)}
            </select>
        </div>
        <div className="actions">
            <button type="button" disabled={!native || busy || !taskId.trim()}
                onClick={() => void applyCheckpoint({action: 'prepare', task_id: taskId.trim(), epoch: Number(taskEpoch.trim()), expected_samples: Number(expectedSamples.trim())})}>登记任务</button>
            <button type="button" disabled={!native || busy || !taskId.trim()}
                onClick={() => void applyCheckpoint({action: 'synthesized', task_id: taskId.trim(), epoch: Number(taskEpoch.trim())})}>合成完成</button>
            <button type="button" disabled={!native || busy || !taskId.trim()}
                onClick={() => void applyCheckpoint({action: 'sample', task_id: taskId.trim(), epoch: Number(taskEpoch.trim()), sample_offset: 960})}>首采样</button>
            <button type="button" disabled={!native || busy || !taskId.trim()}
                onClick={() => void applyCheckpoint({action: 'sample', task_id: taskId.trim(), epoch: Number(taskEpoch.trim()), sample_offset: Number(expectedSamples.trim())})}>末采样</button>
            <button type="button" disabled={!native || busy || !taskId.trim()}
                onClick={() => void applyCheckpoint({action: 'device-complete', task_id: taskId.trim(), epoch: Number(taskEpoch.trim()), confirmed_samples: Number(confirmedSamples.trim())})}>设备终态回执</button>
            <button type="button" disabled={!native || busy || !taskId.trim()}
                onClick={() => void applyCheckpoint({action: 'crash', task_id: taskId.trim(), point: crashPoint})}>注入崩溃</button>
            <button type="button" disabled={!native || busy} onClick={() => void applyCheckpoint({action: 'restart'})}>重启恢复</button>
            <button type="button" disabled={!native || busy || !taskId.trim()}
                onClick={() => void applyCheckpoint({action: 'resolve-unknown', task_id: taskId.trim(), disposition: 'explicit-discard', verified_samples: null})}>未知显式丢弃</button>
            <button type="button" disabled={!native || busy || !taskId.trim()}
                onClick={() => void applyCheckpoint({action: 'resolve-unknown', task_id: taskId.trim(), disposition: 'explicit-complete-after-verification', verified_samples: Number(confirmedSamples.trim())})}>核实后显式完播</button>
            <button type="button" disabled={!native || busy || !taskId.trim()}
                onClick={() => void applyCheckpoint({action: 'cancel', task_id: taskId.trim()})}>取消任务</button>
        </div>
        {cp?.active.map(record => <p key={record.task_id} role="status">任务 {record.task_id} · epoch {record.epoch} · {record.state} · 已播采样 {record.last_played_sample}/{record.expected_samples}{record.prefetch_cancelled ? ' · 预取已取消' : ''}</p>)}
        {error && <p role="alert">{error}</p>}
    </div>;
}

interface SafetyView {
    schema_version?: number;
    lifecycle: string | null;
    session_id: string | null;
    policy: {
        call_cap: number; media_lease_ms: number; fault_grace_ms: number; human_exception_timeout_ms: number;
        on_timeout?: string; on_budget_exhausted?: string; batch_authorized?: boolean;
    } | null;
    started_at_ms: number | null;
    hard_deadline_at_ms: number | null;
    preflight: {checked_at_ms: number; passed: Record<string, boolean>; blocked: string[]} | null;
    output: string;
    lease_expires_at_ms: number | null;
    lease_epoch: number;
    recovery: string;
    active_fault: string | null;
    silences: Array<{cause: string; due_at_ms: number; applied_at_ms: number; latency_ms: number}>;
    max_silence_latency_ms: number;
    pending_exception: {opened_at_ms: number; deadline_at_ms: number} | null;
    outcomes: Array<{trigger: string; action: string; at_ms: number}>;
    last_outcome: {trigger: string; action: string; at_ms: number} | null;
    calls_used: number;
    calls_failed: number;
    calls_unknown_cost: number;
    calls: Array<{
        call_id: number; purpose: string; kind: string; status: string;
        known_cost_micros: number | null; opened_at_ms: number; finished_at_ms: number | null;
    }>;
    batch_authorized: boolean;
}

interface SafetyResponse {
    view: SafetyView;
    call_id?: number;
}

const SAFETY_PREFLIGHT_LABELS: Record<string, string> = {
    clock: '时间有效', route: '路线就绪', authorized: '已授权', content: '内容可用', 'call-cap': '调用余量',
};

export function UnattendedSafetyPanel() {
    const [safety, setSafety] = useState<SafetyResponse | null>(null);
    const [sessionId, setSessionId] = useState('');
    const [deadlineSec, setDeadlineSec] = useState('60');
    const [leaseMs, setLeaseMs] = useState('2000');
    const [graceMs, setGraceMs] = useState('1500');
    const [exceptionMs, setExceptionMs] = useState('30000');
    const [callCap, setCallCap] = useState('200');
    const [onTimeout, setOnTimeout] = useState('skip');
    const [onBudget, setOnBudget] = useState('fallback');
    const [batchAuthorized, setBatchAuthorized] = useState(false);
    const [clockValid, setClockValid] = useState(true);
    const [routeReady, setRouteReady] = useState(true);
    const [authorized, setAuthorized] = useState(true);
    const [contentAvailable, setContentAvailable] = useState(true);
    const [capRemaining, setCapRemaining] = useState('200');
    const [faultKind, setFaultKind] = useState('model-hung');
    const [recoverEpoch, setRecoverEpoch] = useState('');
    const [purpose, setPurpose] = useState('reply');
    const [callKind, setCallKind] = useState('single');
    const [retryOf, setRetryOf] = useState('');
    const [callId, setCallId] = useState('');
    const [callStatus, setCallStatus] = useState('completed');
    const [knownCost, setKnownCost] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');
    const [now, setNow] = useState(() => Date.now());
    const busyRef = useRef(false);
    const aliveRef = useRef(true);

    async function applySafety(request: Record<string, unknown>) {
        if (!native) return;
        busyRef.current = true;
        setBusy(true);
        setError('');
        try {
            const result = await native.core.invoke<SafetyResponse>('v561_unattended_safety', {request});
            if (aliveRef.current) {
                setSafety(previous => ({view: result.view, call_id: result.call_id ?? previous?.call_id}));
            }
        } catch (reason) {
            if (aliveRef.current) setError(message(reason));
        } finally {
            busyRef.current = false;
            if (aliveRef.current) setBusy(false);
        }
    }

    useEffect(() => { void applySafety({action: 'status'}); }, []);
    useEffect(() => {
        aliveRef.current = true;
        const timer = setInterval(() => {
            setNow(Date.now());
            if (!native || busyRef.current) return;
            void native.core.invoke<SafetyResponse>('v561_unattended_safety', {request: {action: 'status'}})
                .then(result => {
                    if (aliveRef.current) {
                        setSafety(previous => ({view: result.view, call_id: result.call_id ?? previous?.call_id}));
                    }
                })
                .catch(() => {});
        }, 1000);
        return () => { aliveRef.current = false; clearInterval(timer); };
    }, []);
    const view = safety?.view;
    const exceptionLeft = pendingExceptionRemaining(view?.pending_exception?.deadline_at_ms, now);
    const preflight = {clock_valid: clockValid, route_ready: routeReady, authorized,
        content_available: contentAvailable, call_cap_remaining: Number(capRemaining.trim() || 0)};

    return <div className="card">
        <h2>无人值守（S01 独立静音与恢复重检）</h2>
        <p className="hint">启动前五项校验缺一不可；硬截止与媒体租约只认注入时钟，不等待 UI、数据库或模型。静音后恢复必须重检全部前提与 epoch，核验通过仍保持静音，必须显式武装才会恢复公开输出。</p>
        <h3>启动前校验</h3>
        <div className="actions">
            <label htmlFor="safety-session">场次 ID</label>
            <input id="safety-session" value={sessionId} onChange={e => setSessionId(e.target.value)} disabled={busy}/>
            <label htmlFor="safety-clock"><input id="safety-clock" type="checkbox" checked={clockValid} onChange={e => setClockValid(e.target.checked)} disabled={busy}/> 时间有效</label>
            <label htmlFor="safety-route"><input id="safety-route" type="checkbox" checked={routeReady} onChange={e => setRouteReady(e.target.checked)} disabled={busy}/> 路线就绪</label>
            <label htmlFor="safety-auth"><input id="safety-auth" type="checkbox" checked={authorized} onChange={e => setAuthorized(e.target.checked)} disabled={busy}/> 已授权</label>
            <label htmlFor="safety-content"><input id="safety-content" type="checkbox" checked={contentAvailable} onChange={e => setContentAvailable(e.target.checked)} disabled={busy}/> 内容可用</label>
            <label htmlFor="safety-cap-remaining">调用上限余量</label>
            <input id="safety-cap-remaining" value={capRemaining} onChange={e => setCapRemaining(e.target.value)} disabled={busy}/>
        </div>
        <div className="actions">
            <label htmlFor="safety-deadline">硬截止秒数</label>
            <input id="safety-deadline" value={deadlineSec} onChange={e => setDeadlineSec(e.target.value)} disabled={busy}/>
            <label htmlFor="safety-lease">租约毫秒</label>
            <input id="safety-lease" value={leaseMs} onChange={e => setLeaseMs(e.target.value)} disabled={busy}/>
            <label htmlFor="safety-grace">故障宽限毫秒</label>
            <input id="safety-grace" value={graceMs} onChange={e => setGraceMs(e.target.value)} disabled={busy}/>
            <label htmlFor="safety-exception">人工例外超时毫秒</label>
            <input id="safety-exception" value={exceptionMs} onChange={e => setExceptionMs(e.target.value)} disabled={busy}/>
            <label htmlFor="safety-cap">调用上限</label>
            <input id="safety-cap" value={callCap} onChange={e => setCallCap(e.target.value)} disabled={busy}/>
        </div>
        <div className="actions">
            <label htmlFor="safety-timeout-preset">超时出口</label>
            <select id="safety-timeout-preset" value={onTimeout} onChange={e => setOnTimeout(e.target.value)} disabled={busy}>
                {['skip', 'fallback', 'end'].map(item => <option key={item} value={item}>{item}</option>)}
            </select>
            <label htmlFor="safety-budget-preset">预算耗尽出口</label>
            <select id="safety-budget-preset" value={onBudget} onChange={e => setOnBudget(e.target.value)} disabled={busy}>
                {['skip', 'fallback', 'end'].map(item => <option key={item} value={item}>{item}</option>)}
            </select>
            <label htmlFor="safety-batch"><input id="safety-batch" type="checkbox" checked={batchAuthorized} onChange={e => setBatchAuthorized(e.target.checked)} disabled={busy}/> 本场明确授权批量调用</label>
        </div>
        <div className="actions">
            <button type="button" disabled={!native || busy || !sessionId.trim()}
                onClick={() => void applySafety({action: 'begin', session_id: sessionId.trim(),
                    hard_deadline_ms: Date.now() + Number(deadlineSec.trim()) * 1000,
                    media_lease_ms: Number(leaseMs.trim()), fault_grace_ms: Number(graceMs.trim()),
                    human_exception_timeout_ms: Number(exceptionMs.trim()), call_cap: Number(callCap.trim()),
                    on_timeout: onTimeout, on_budget_exhausted: onBudget, batch_authorized: batchAuthorized,
                    ...preflight})}>开始会话</button>
            <button type="button" disabled={!native || busy}
                onClick={() => void applySafety({action: 'arm', ...preflight})}>核验并显式武装</button>
            <button type="button" disabled={!native || busy}
                onClick={() => void applySafety({action: 'heartbeat'})}>刷新租约心跳</button>
            <button type="button" disabled={!native || busy}
                onClick={() => void applySafety({action: 'tick'})}>推进时钟</button>
            <button type="button" disabled={!native || busy || !!view?.pending_exception}
                title={view?.pending_exception ? '已有待决人工例外；先等待超时由「推进时钟」结算出口' : '发起人工例外并开始超时计时'}
                onClick={() => void applySafety({action: 'open-exception'})}>发起人工例外</button>
        </div>
        <h3>故障注入与恢复</h3>
        <div className="actions">
            <label htmlFor="safety-fault">故障类型</label>
            <select id="safety-fault" value={faultKind} onChange={e => setFaultKind(e.target.value)} disabled={busy}>
                {['clock-stopped', 'model-hung', 'database-locked', 'media-lost', 'no-response'].map(item => <option key={item} value={item}>{item}</option>)}
            </select>
            <button type="button" disabled={!native || busy}
                onClick={() => void applySafety({action: 'fault', kind: faultKind})}>注入故障</button>
            <label htmlFor="safety-recover-epoch">恢复 epoch</label>
            <input id="safety-recover-epoch" value={recoverEpoch} onChange={e => setRecoverEpoch(e.target.value)} placeholder={String(view?.lease_epoch ?? '')} disabled={busy}/>
            <button type="button" disabled={!native || busy || !recoverEpoch.trim()}
                onClick={() => void applySafety({action: 'recover', epoch: Number(recoverEpoch.trim()), ...preflight})}>重新核验恢复</button>
        </div>
        <h3>调用预算与结果</h3>
        <div className="actions">
            <label htmlFor="safety-purpose">用途</label>
            <input id="safety-purpose" value={purpose} onChange={e => setPurpose(e.target.value)} disabled={busy}/>
            <label htmlFor="safety-call-kind">调用类型</label>
            <select id="safety-call-kind" value={callKind} onChange={e => setCallKind(e.target.value)} disabled={busy}>
                {['single', 'batch'].map(item => <option key={item} value={item}>{item}</option>)}
            </select>
            <label htmlFor="safety-retry-of">重试原调用（自动付费重试禁用）</label>
            <input id="safety-retry-of" value={retryOf} onChange={e => setRetryOf(e.target.value)} placeholder="留空" disabled={busy}/>
            <button type="button" disabled={!native || busy || !purpose.trim()}
                onClick={() => void applySafety({action: 'spend-call', purpose: purpose.trim(), kind: callKind,
                    retry_of: retryOf.trim() ? Number(retryOf.trim()) : null})}>申请调用预算</button>
        </div>
        <div className="actions">
            <label htmlFor="safety-call-id">调用 ID</label>
            <input id="safety-call-id" value={callId} onChange={e => setCallId(e.target.value)} placeholder={safety?.call_id !== undefined ? String(safety.call_id) : '申请后回填'} disabled={busy}/>
            <label htmlFor="safety-call-status">结果</label>
            <select id="safety-call-status" value={callStatus} onChange={e => setCallStatus(e.target.value)} disabled={busy}>
                {['completed', 'failed'].map(item => <option key={item} value={item}>{item}</option>)}
            </select>
            <label htmlFor="safety-known-cost">已知费用（微元，留空为未知）</label>
            <input id="safety-known-cost" value={knownCost} onChange={e => setKnownCost(e.target.value)} disabled={busy}/>
            <button type="button" disabled={!native || busy || !callId.trim()}
                onClick={() => void applySafety({action: 'finish-call', call_id: Number(callId.trim()), status: callStatus,
                    known_cost_micros: knownCost.trim() ? Number(knownCost.trim()) : null})}>归集调用结果</button>
        </div>
        {view && <>
            <p role="status">生命周期 {view.lifecycle ?? '未开始'} · 输出 {view.output} · 恢复 {view.recovery} · epoch {view.lease_epoch}
                {view.hard_deadline_at_ms ? ` · 硬截止 ${formatDateTime(view.hard_deadline_at_ms)}` : ''}
                {view.lease_expires_at_ms ? ` · 租约到期 ${formatDateTime(view.lease_expires_at_ms)}` : ''}</p>
            <p role="status">场次 {view.session_id ?? '未开始'} · 开始 {formatDateTime(view.started_at_ms)} · 当前故障 {view.active_fault ?? '无'} · 最近出口 {view.last_outcome ? `${view.last_outcome.trigger} → ${view.last_outcome.action}（${formatDateTime(view.last_outcome.at_ms)}）` : '无'}</p>
            {view.policy && <p role="status">策略：租约 {view.policy.media_lease_ms} ms · 故障宽限 {view.policy.fault_grace_ms} ms · 人工例外超时 {view.policy.human_exception_timeout_ms} ms · 超时出口 {view.policy.on_timeout ?? '—'} · 预算耗尽出口 {view.policy.on_budget_exhausted ?? '—'}</p>}
            {view.pending_exception && <p role="alert">待决人工例外：发起 {formatDateTime(view.pending_exception.opened_at_ms)} · 截止 {formatDateTime(view.pending_exception.deadline_at_ms)} · {exceptionLeft !== null && exceptionLeft > 0 ? `剩余 ${exceptionLeft} 秒` : '已到期，点击「推进时钟」结算出口'}</p>}
            {view.preflight && <div>
                <p role="status">启动前校验（{formatDateTime(view.preflight.checked_at_ms)}）：{Object.entries(view.preflight.passed).map(([key, passed]) => `${SAFETY_PREFLIGHT_LABELS[key] ?? key} ${passed ? '通过' : '未通过'}`).join('、') || '无记录'}</p>
                {view.preflight.blocked.length > 0 && <p role="alert">阻断项：{view.preflight.blocked.map(code => `${message(code)}（${code}）`).join('；')}</p>}
            </div>}
            <p role="status">调用已用 {view.calls_used}{view.policy ? `/${view.policy.call_cap}` : ''} · 失败 {view.calls_failed} · 未知费用 {view.calls_unknown_cost} · 批量授权 {view.batch_authorized ? '是' : '否'}</p>
            <p role="status">最大静音延迟 {view.max_silence_latency_ms} 毫秒 · 静音记录 {view.silences.length} 条</p>
            {view.calls.length > 0 && <details><summary>调用记录（{view.calls.length}）</summary>
                {view.calls.map(call => <p key={call.call_id} role="status">调用 {call.call_id} · {call.purpose} · {call.kind} · {call.status} · 费用 {call.known_cost_micros === null ? '未知' : `${call.known_cost_micros} 微元`} · 申请 {formatDateTime(call.opened_at_ms)}{call.finished_at_ms === null ? '' : ` · 归集 ${formatDateTime(call.finished_at_ms)}`}</p>)}
            </details>}
            {view.silences.map((record, index) => <p key={index} role="status">{record.cause} · 到期 {formatDateTime(record.due_at_ms)} · 执行 {formatDateTime(record.applied_at_ms)} · 延迟 {record.latency_ms} 毫秒</p>)}
            {view.outcomes.map((record, index) => <p key={index} role="status">出口 {record.trigger} → {record.action}（{formatDateTime(record.at_ms)}）</p>)}
        </>}
        {error && <p role="alert">{error}</p>}
    </div>;
}

interface EvidenceView {
    session: {session_id: string; policy_version: number; started_at_ms: number; terminated_reason: string | null} | null;
    layers: Array<{layer: string; received: number; returned: number; failed: number; certified: boolean}>;
    confirmed_layers: string[];
    call_summary: {total: number; completed: number; failed: number; unknown_cost_count: number};
    cost_display: string;
    event_count: number;
    request_ids: string[];
    termination_reason: string | null;
}

interface EvidenceResponse {
    view: EvidenceView;
    trace?: unknown;
    export?: unknown;
}

export function SessionEvidencePanel() {
    const [response, setResponse] = useState<EvidenceResponse | null>(null);
    const [sessionId, setSessionId] = useState('');
    const [policyVersion, setPolicyVersion] = useState('1');
    const [reason, setReason] = useState('operator-stop');
    const [requestId, setRequestId] = useState('');
    const [stage, setStage] = useState('received');
    const [layer, setLayer] = useState('local');
    const [decision, setDecision] = useState('reply');
    const [detail, setDetail] = useState('danmaku:v1:1');
    const [samples, setSamples] = useState('');
    const [failedAt, setFailedAt] = useState('');
    const [actorUid, setActorUid] = useState('');
    const [nickname, setNickname] = useState('');
    const [comment, setComment] = useState('');
    const [callRequest, setCallRequest] = useState('');
    const [callLayer, setCallLayer] = useState('local');
    const [callStatus, setCallStatus] = useState('completed');
    const [callCost, setCallCost] = useState('');
    const [traceRequest, setTraceRequest] = useState('');
    const [salt, setSalt] = useState('');
    const [exportRequest, setExportRequest] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');

    async function applyEvidence(request: Record<string, unknown>) {
        if (!native) return;
        setBusy(true);
        setError('');
        try {
            setResponse(await native.core.invoke<EvidenceResponse>('v561_session_evidence', {request}));
        } catch (reason) {
            setError(message(reason));
        } finally {
            setBusy(false);
        }
    }

    useEffect(() => { void applyEvidence({action: 'status'}); }, []);
    const view = response?.view;

    return <div className="card">
        <h2>复盘证据（S02 关联、追踪与脱敏导出）</h2>
        <p className="hint">证据按模拟、本机、OBS、平台、观众端五层标记；仅本机完播不会标记更高层。调用与失败分别计数，存在未知费用时以未知形态显示，不显示为零。导出前对身份加盐伪名化并脱敏评论正文。</p>
        <div className="actions">
            <label htmlFor="evidence-session">场次 ID</label>
            <input id="evidence-session" value={sessionId} onChange={e => setSessionId(e.target.value)} disabled={busy}/>
            <label htmlFor="evidence-policy">策略版本</label>
            <input id="evidence-policy" value={policyVersion} onChange={e => setPolicyVersion(e.target.value)} disabled={busy}/>
            <button type="button" disabled={!native || busy || !sessionId.trim()}
                onClick={() => void applyEvidence({action: 'start-session', session_id: sessionId.trim(), policy_version: Number(policyVersion.trim())})}>开始场次台账</button>
            <label htmlFor="evidence-reason">终止原因</label>
            <input id="evidence-reason" value={reason} onChange={e => setReason(e.target.value)} disabled={busy}/>
            <button type="button" disabled={!native || busy || !reason.trim()}
                onClick={() => void applyEvidence({action: 'terminate', reason: reason.trim()})}>记录终止原因</button>
        </div>
        <h3>记录阶段事件</h3>
        <div className="actions">
            <label htmlFor="evidence-request">请求 ID</label>
            <input id="evidence-request" value={requestId} onChange={e => setRequestId(e.target.value)} disabled={busy}/>
            <label htmlFor="evidence-stage">阶段</label>
            <select id="evidence-stage" value={stage} onChange={e => setStage(e.target.value)} disabled={busy}>
                {['received', 'decided', 'permitted', 'sampled', 'returned', 'failed'].map(item => <option key={item} value={item}>{item}</option>)}
            </select>
            <label htmlFor="evidence-layer">证据层</label>
            <select id="evidence-layer" value={layer} onChange={e => setLayer(e.target.value)} disabled={busy}>
                {['simulated', 'local', 'obs', 'platform', 'audience'].map(item => <option key={item} value={item}>{item}</option>)}
            </select>
            <label htmlFor="evidence-decision">判断</label>
            <input id="evidence-decision" value={decision} onChange={e => setDecision(e.target.value)} disabled={busy}/>
            <label htmlFor="evidence-detail">系统详情</label>
            <input id="evidence-detail" value={detail} onChange={e => setDetail(e.target.value)} disabled={busy}/>
            <label htmlFor="evidence-samples">设备采样数</label>
            <input id="evidence-samples" value={samples} onChange={e => setSamples(e.target.value)} placeholder="留空" disabled={busy}/>
            <label htmlFor="evidence-failed-at">失败所在阶段</label>
            <select id="evidence-failed-at" value={failedAt} onChange={e => setFailedAt(e.target.value)} disabled={busy}>
                {['', 'received', 'decided', 'permitted', 'sampled'].map(item => <option key={item} value={item}>{item || '不适用'}</option>)}
            </select>
        </div>
        <div className="actions">
            <label htmlFor="evidence-uid">观众 UID（内部保存，导出脱敏）</label>
            <input id="evidence-uid" value={actorUid} onChange={e => setActorUid(e.target.value)} disabled={busy}/>
            <label htmlFor="evidence-nick">观众昵称（内部保存，导出脱敏）</label>
            <input id="evidence-nick" value={nickname} onChange={e => setNickname(e.target.value)} disabled={busy}/>
            <label htmlFor="evidence-comment">评论正文（内部保存，导出脱敏）</label>
            <input id="evidence-comment" value={comment} onChange={e => setComment(e.target.value)} disabled={busy}/>
            <button type="button" disabled={!native || busy || !requestId.trim()}
                onClick={() => void applyEvidence({action: 'record-event', request_id: requestId.trim(), stage, layer,
                    decision: decision.trim() || null, detail, device_samples: samples.trim() ? Number(samples.trim()) : null,
                    failed_at: failedAt || null, actor_uid: actorUid.trim() || null, actor_nickname: nickname.trim() || null,
                    comment_text: comment.trim() || null})}>记录事件</button>
        </div>
        <h3>调用与导出</h3>
        <div className="actions">
            <label htmlFor="evidence-call-request">调用请求 ID</label>
            <input id="evidence-call-request" value={callRequest} onChange={e => setCallRequest(e.target.value)} disabled={busy}/>
            <label htmlFor="evidence-call-layer">调用层</label>
            <select id="evidence-call-layer" value={callLayer} onChange={e => setCallLayer(e.target.value)} disabled={busy}>
                {['simulated', 'local', 'obs', 'platform', 'audience'].map(item => <option key={item} value={item}>{item}</option>)}
            </select>
            <label htmlFor="evidence-call-status">调用结果</label>
            <select id="evidence-call-status" value={callStatus} onChange={e => setCallStatus(e.target.value)} disabled={busy}>
                {['completed', 'failed'].map(item => <option key={item} value={item}>{item}</option>)}
            </select>
            <label htmlFor="evidence-call-cost">已知费用（微元，留空为未知）</label>
            <input id="evidence-call-cost" value={callCost} onChange={e => setCallCost(e.target.value)} disabled={busy}/>
            <button type="button" disabled={!native || busy || !callRequest.trim()}
                onClick={() => void applyEvidence({action: 'record-call', request_id: callRequest.trim(), layer: callLayer,
                    status: callStatus, known_cost_micros: callCost.trim() ? Number(callCost.trim()) : null})}>记录调用</button>
        </div>
        <div className="actions">
            <label htmlFor="evidence-trace">追踪请求 ID</label>
            <input id="evidence-trace" value={traceRequest} onChange={e => setTraceRequest(e.target.value)} disabled={busy}/>
            <button type="button" disabled={!native || busy || !traceRequest.trim()}
                onClick={() => void applyEvidence({action: 'trace', request_id: traceRequest.trim()})}>追踪收件到归位或失败</button>
            <label htmlFor="evidence-salt">脱敏盐</label>
            <input id="evidence-salt" value={salt} onChange={e => setSalt(e.target.value)} disabled={busy}/>
            <label htmlFor="evidence-export-request">导出附带追踪（可选）</label>
            <input id="evidence-export-request" value={exportRequest} onChange={e => setExportRequest(e.target.value)} disabled={busy}/>
            <button type="button" disabled={!native || busy || !salt.trim()}
                onClick={() => void applyEvidence({action: 'export-redacted', salt: salt.trim(), request_id: exportRequest.trim() || null})}>脱敏导出</button>
        </div>
        {view && <>
            <p role="status">场次 {view.session?.session_id ?? '未开始'} · 策略版本 {view.session?.policy_version ?? '-'} · 事件 {view.event_count} · 终止原因 {view.termination_reason ?? '进行中'}</p>
            <p role="status">调用 {view.call_summary.total}（完成 {view.call_summary.completed} / 失败 {view.call_summary.failed}）· 费用 {view.cost_display}</p>
            <p role="status">已确认层 {view.confirmed_layers.length ? view.confirmed_layers.join('、') : '无'}</p>
            <ul>
                {view.layers.map(status => <li key={status.layer}>{status.layer} · 收件 {status.received} · 归位 {status.returned} · 失败 {status.failed} · {status.certified ? '已确认' : '未确认'}</li>)}
            </ul>
            {view.request_ids.length > 0 && <p role="status">可追踪请求：{view.request_ids.join('、')}</p>}
        </>}
        {response?.trace !== undefined && <details open><summary>追踪结果</summary><pre>{JSON.stringify(response.trace, null, 2)}</pre></details>}
        {response?.export !== undefined && <details open><summary>脱敏导出</summary><pre>{JSON.stringify(response.export, null, 2)}</pre></details>}
        {error && <p role="alert">{error}</p>}
    </div>;
}

