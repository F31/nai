// Policy trial bench (自主直播策略 / 策略试验台): preview the applied
// conversation rules for one simulated comment and an explicit draft-mode trial
// that can be applied as a new revision. Reads only existing local commands;
// drafting never submits a task, queues a reply or changes the session, and the
// only write is the explicit "apply draft" button using the versioned inbox
// command with the revision the snapshot was read at.
import { useEffect, useState } from 'react';
import { message, native } from './core';
import { MODE_LABELS, appliedRows, buildSnapshot, draftChanged, draftPrefs, draftSnapshot, normalizePrefs, trialVerdict } from './policy-trial-model';
import type { ConversationMode, FaqPreview, TrialSnapshot } from './policy-trial-model';
import { Card, Line, Note } from './ui';

type InboxStatus = Record<string, unknown>;
type ModelCatalog = {active?: string | null; models?: Record<string, unknown>};
type FaqCatalog = {published_revision?: number | null; has_draft?: boolean; entries?: unknown[]};
type ApplyResult = {conversation_preferences?: unknown; conversation_revision?: number};

const READ_TIMEOUT = 8000;
const READ_TIMEOUT_ERROR = 'POLICY_TRIAL_READ_TIMEOUT';
const READ_TIMEOUT_TEXT = '读取已应用规则超时，请点击刷新重试。';
const MODES: ConversationMode[] = ['business', 'chat', 'mixed'];

function withTimeout<T>(promise: Promise<T>): Promise<T> {
    return new Promise<T>((resolve, reject) => {
        const timer = setTimeout(() => reject(READ_TIMEOUT_ERROR), READ_TIMEOUT);
        promise.then(
            value => { clearTimeout(timer); resolve(value); },
            reason => { clearTimeout(timer); reject(reason); },
        );
    });
}

// Local state reads can be queued behind a slow startup write; retry once
// instead of leaving the card on a spinner that never settles.
async function readOne<T>(host: NonNullable<typeof native>, name: string, args: Record<string, unknown>): Promise<T> {
    try {
        return await withTimeout(host.core.invoke<T>(name, args));
    } catch (reason) {
        if (reason !== READ_TIMEOUT_ERROR && reason !== 'BUSY') throw reason;
        await new Promise(resolve => setTimeout(resolve, 400));
        return await withTimeout(host.core.invoke<T>(name, args));
    }
}

async function readSnapshot(): Promise<TrialSnapshot> {
    const host = native;
    if (!host) throw 'NATIVE_REQUIRED';
    const [status, model, catalog] = await Promise.all([
        readOne<InboxStatus>(host, 'v561_live_inbox', {action: 'status'}),
        readOne<ModelCatalog>(host, 'v561_semantic_settings', {request: {action: 'read'}}),
        readOne<FaqCatalog>(host, 'v561_confirmed_faq_catalog', {request: {action: 'read'}}),
    ]);
    return buildSnapshot(status, model, catalog);
}

export function PolicyTrial() {
    const [snapshot, setSnapshot] = useState<TrialSnapshot>();
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState('');
    const [attempt, setAttempt] = useState(0);
    const [query, setQuery] = useState('');
    const [testing, setTesting] = useState(false);
    const [verdict, setVerdict] = useState<{question: string; text: string; route: string; answer: string | null}>();
    const [verdictError, setVerdictError] = useState('');
    const [draftMode, setDraftMode] = useState<ConversationMode>();
    const [draftVerdict, setDraftVerdict] = useState<{question: string; mode: ConversationMode; text: string; route: string; answer: string | null}>();
    const [applying, setApplying] = useState(false);
    const [applyFeedback, setApplyFeedback] = useState('');
    const [applyError, setApplyError] = useState('');

    useEffect(() => {
        if (!native) return;
        let active = true;
        setLoading(true);
        setError('');
        setVerdict(undefined);
        setVerdictError('');
        setDraftVerdict(undefined);
        setApplyError('');
        setApplyFeedback('');
        void readSnapshot()
            .then(next => { if (active) setSnapshot(next); })
            .catch(reason => { if (active) setError(reason === READ_TIMEOUT_ERROR ? READ_TIMEOUT_TEXT : message(reason)); })
            .finally(() => { if (active) setLoading(false); });
        return () => { active = false; };
    }, [attempt]);

    const appliedMode: ConversationMode = snapshot ? snapshot.prefs.mode : 'mixed';
    const mode: ConversationMode = draftMode ?? appliedMode;

    async function test() {
        const question = query.trim();
        if (!native || testing || !snapshot || !question) return;
        setTesting(true);
        setVerdict(undefined);
        setVerdictError('');
        try {
            const preview = await native.core.invoke<FaqPreview>('v561_faq_preview', {question});
            const result = trialVerdict(preview, snapshot);
            setVerdict({question, text: result.text, route: result.route, answer: result.answer});
        } catch (reason) {
            setVerdictError(message(reason));
        } finally {
            setTesting(false);
        }
    }

    async function testDraft() {
        const question = query.trim();
        if (!native || testing || !snapshot || !question) return;
        setTesting(true);
        setVerdictError('');
        setDraftVerdict(undefined);
        setApplyFeedback('');
        setApplyError('');
        try {
            const preview = await native.core.invoke<FaqPreview>('v561_faq_preview', {question});
            const result = trialVerdict(preview, draftSnapshot(snapshot, mode));
            setDraftVerdict({question, mode, text: result.text, route: result.route, answer: result.answer});
        } catch (reason) {
            setVerdictError(message(reason));
        } finally {
            setTesting(false);
        }
    }

    async function applyDraft() {
        if (!native || applying || testing || !snapshot || !draftChanged(snapshot, mode)) return;
        setApplying(true);
        setApplyFeedback('');
        setApplyError('');
        setDraftVerdict(undefined);
        try {
            const result = await native.core.invoke<ApplyResult>('v561_live_inbox', {
                action: 'configure_conversation',
                conversationPreferences: draftPrefs(snapshot, mode),
                expectedRevision: snapshot.revisions.conversation,
            });
            const nextRevision = typeof result.conversation_revision === 'number'
                ? result.conversation_revision : snapshot.revisions.conversation;
            const nextPrefs = normalizePrefs(result.conversation_preferences ?? draftPrefs(snapshot, mode));
            setSnapshot(prev => prev ? {...prev, prefs: nextPrefs, revisions: {...prev.revisions, conversation: nextRevision}} : prev);
            setDraftMode(undefined);
            setApplyFeedback(`草稿已应用为修订 ${nextRevision}。生效点：下一次回复判定起（不中断当前在途播放）。`);
        } catch (reason) {
            const text = message(reason);
            if (String(reason) === 'POLICY_REVISION_STALE') {
                // Old revisions never overwrite newer values: reload the applied
                // snapshot/revision and keep the operator's selected draft mode.
                try {
                    setSnapshot(await readSnapshot());
                } catch { /* keep the current snapshot; the next save is still revision-checked */ }
            }
            setApplyError(text);
        } finally {
            setApplying(false);
        }
    }

    const rows = snapshot ? appliedRows(snapshot) : [];
    return <>
        <Card title="策略试验台" action={
            <button type="button" className="link" disabled={!native}
                onClick={() => setAttempt(value => value + 1)}>{loading ? '读取中…' : '刷新'}</button>
        }>
            <p className="hint">对一条模拟评论做规则预判：知识问答命中（本机 FAQ 预览命令）与互动模式走向。「测试已应用规则」只读；草稿试算不保存，只有点「应用草稿为修订 …」才显式保存为下一修订。预判不提交任务、不播报、不修改场次。</p>
            {!native && <Note>策略试验台仅在桌面宿主可用；网页预览不会调用本机规则。</Note>}
            {native && error && <p role="alert">{error}</p>}
            {native && loading && !snapshot && <p role="status">正在读取已应用规则…</p>}
            <label htmlFor="policy-trial-query">模拟评论</label>
            <textarea id="policy-trial-query" rows={2} maxLength={1024} value={query}
                disabled={!native || testing} placeholder="例如：这款商品多少钱？"
                onChange={event => { setQuery(event.target.value); setVerdict(undefined); setDraftVerdict(undefined); setVerdictError(''); }} />
            <div className="actions">
                <button type="button" className="solid" disabled={!native || testing || !snapshot || !query.trim()}
                    onClick={() => void test()}>{testing ? '正在预判…' : '测试已应用规则'}</button>
            </div>
            {verdict && <div className="note" role="status" aria-label="策略试算结果">
                <p><b>模拟评论：</b>{verdict.question}</p>
                <p><b>知识问答预判：</b>{verdict.text}</p>
                <p><b>模式走向：</b>{verdict.route}</p>
                {verdict.answer && <p><b>候选答案：</b>{verdict.answer}</p>}
                <p>预判为只读结果，不提交任务、不写入回复队列；礼物、进房、关注与点赞致谢策略见「互动规则」页签（表单内含草稿试算）。</p>
            </div>}
            {verdictError && <p role="alert">{verdictError}</p>}
            {native && <div className="policy-draft" aria-label="试算草稿">
                <label htmlFor="policy-trial-draft-mode">试算草稿：互动模式</label>
                <select id="policy-trial-draft-mode" value={mode} disabled={!snapshot || testing || applying}
                    onChange={event => {
                        setDraftMode(event.target.value as ConversationMode);
                        setDraftVerdict(undefined);
                        setApplyFeedback('');
                        setApplyError('');
                    }}>
                    {MODES.map(value => <option key={value} value={value}>{MODE_LABELS[value]}</option>)}
                </select>
                <p className="hint">草稿只覆盖互动模式，其余字段沿用当前已应用值；草稿尚未生效。当前已应用：{MODE_LABELS[appliedMode]}（互动修订 {snapshot ? snapshot.revisions.conversation : 0}）。先「试算草稿规则」查看走向，再点「应用草稿为修订 …」显式保存为下一修订，生效点：下一次回复判定起（不中断当前在途播放）。</p>
                <div className="actions">
                    <button type="button" disabled={!snapshot || testing || applying || !query.trim()}
                        onClick={() => void testDraft()}>{testing ? '正在预判…' : '试算草稿规则'}</button>
                    <button type="button" id="policy-trial-apply-draft" className="solid"
                        disabled={!snapshot || testing || applying || !draftChanged(snapshot, mode)}
                        onClick={() => void applyDraft()}>
                        {applying ? '正在应用…' : snapshot ? `应用草稿为修订 ${snapshot.revisions.conversation + 1}` : '应用草稿为修订'}
                    </button>
                </div>
                {draftVerdict && <div className="note" role="status" aria-label="草稿试算结果">
                    <p><b>试算草稿互动模式：</b>{MODE_LABELS[draftVerdict.mode]}（当前已应用：{MODE_LABELS[appliedMode]}）</p>
                    <p><b>模拟评论：</b>{draftVerdict.question}</p>
                    <p><b>知识问答预判：</b>{draftVerdict.text}</p>
                    <p><b>模式走向：</b>{draftVerdict.route}</p>
                    {draftVerdict.answer && <p><b>候选答案：</b>{draftVerdict.answer}</p>}
                    <p>草稿尚未生效：仅为试算，不提交任务、不写入回复队列；点击「应用草稿为修订 …」后才成为已应用规则。</p>
                </div>}
                {applyFeedback && <p role="status" aria-label="草稿应用结果">{applyFeedback}</p>}
                {applyError && <p role="alert" aria-label="草稿应用错误">{applyError}</p>}
            </div>}
        </Card>
        <Card title="已应用规则">
            {!native && <Note>已应用规则仅在桌面宿主可读取。</Note>}
            {native && loading && !snapshot && <p role="status">正在读取已应用规则…</p>}
            {snapshot && rows.map(row => <Line key={row.label} label={<><b>{row.label}</b><p>{row.value}</p></>} />)}
            {snapshot && <p className="hint">以上取自本机实时状态（互动偏好、文本模型与已确认 FAQ 目录）；互动修订 {snapshot.revisions.conversation}、致谢修订 {snapshot.revisions.gift}，在对应页签显式保存后于下一次回复/致谢判定起生效。</p>}
        </Card>
    </>;
}
