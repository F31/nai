import type { MemoryResponse } from './panels-memory';
// V61 functional panels (model config, inbox/bridge, knowledge, media, memory, safety, evidence).
// Relocated from the retired two-page voice workbench without changing their command contracts.
import { useEffect, useState } from 'react';
import { invoke } from './api';
import { native, message } from './core';





import { datetimeLocalToMs, formatDateTime, msToDatetimeLocal, storyGates } from './studio-model';
import { TIMING } from './timing';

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
            setResponse(await invoke<StoryResponse>('story_skill', {request}));
            const memory = await invoke<MemoryResponse>('memory', {request: {action: 'status'}});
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
        const timer = setInterval(() => setNow(Date.now()), TIMING.storyClock);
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

