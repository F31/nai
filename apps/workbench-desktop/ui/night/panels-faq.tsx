// V61 functional panels (model config, inbox/bridge, knowledge, media, memory, safety, evidence).
// Relocated from the retired two-page voice workbench without changing their command contracts.
import { useEffect, useRef, useState } from 'react';
import timedReplayExample from '../../../../tests/acceptance/fixtures/douyin-timed-replay.json';
import { invoke } from './api';
import { native, message } from './core';
import { usePolling } from './usePolling';
import { useDraftGuard } from './guard';
import { TIMING } from './timing';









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
            const next = await invoke<Catalog>('confirmed_faq_catalog', {request});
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
            const id = await invoke<string>('live_import_knowledge', { source, authorized });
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
export function SavedScene({script, disabled, apply, onBaseline}: {
    script: string; disabled: boolean; apply: (script: string, started: boolean) => void;
    onBaseline?: (script: string, slot: number, title: string) => void;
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
        void native?.core.invoke<Response>('local_scene', {request: {action: 'list'}})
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
            const {draft, selected} = await invoke<Response>('local_scene', { request });
            if (!draft || selected === null) {
                setFeedback(message('SCENE_NOT_SAVED'));
                return;
            }
            setSlot(selected);
            setTitle(draft.title);
            setScenes(items => [...items.filter(item => item.slot !== selected), {slot: selected, title: draft.title}].sort((a, b) => a.slot - b.slot));
            onBaseline?.(action === 'save' ? script : draft.script, selected, draft.title);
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
            const result = await invoke<Preview>('faq_preview', {question, participant});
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
            setRows(await invoke<Outcome[]>('faq_replay', {raw}));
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

    async function refresh() {
        const own = serial.current;
        try {
            const next = await invoke<Status>('faq_drill', {request: {action: 'status'}});
            if (own !== serial.current) return;
            setState(previous => next.enabled && next.pending_event === null
                && previous?.pending_event === null && previous.generation === next.generation
                && previous.last_event === next.last_event ? {...next, decision: previous.decision} : next);
        } catch (code) {
            if (own === serial.current) setError(message(code));
        }
    }
    useEffect(() => { if (native && !busy) void refresh(); }, [busy]);
    usePolling(refresh, { intervalMs: TIMING.faqStatus, enabled: Boolean(native) && !busy && Boolean(state?.enabled) });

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
            setState(await invoke<Status>('faq_drill', {request}));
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
