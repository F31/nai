// Policy trial bench (自主直播策略 / 策略试验台): read-only preview of the
// applied conversation rules for one simulated comment. It calls only
// existing read-only local commands (inbox status, semantic model read,
// confirmed FAQ catalog read, FAQ preview) and never submits a task, queues a
// reply or changes the session.
import { useEffect, useState } from 'react';
import { message, native } from './core';
import { appliedRows, buildSnapshot, trialVerdict } from './policy-trial-model';
import type { FaqPreview, TrialSnapshot } from './policy-trial-model';
import { Card, Line, Note } from './ui';

type InboxStatus = Record<string, unknown>;
type ModelCatalog = {active?: string | null; models?: Record<string, unknown>};
type FaqCatalog = {published_revision?: number | null; has_draft?: boolean; entries?: unknown[]};

const READ_TIMEOUT = 8000;
const READ_TIMEOUT_ERROR = 'POLICY_TRIAL_READ_TIMEOUT';
const READ_TIMEOUT_TEXT = '读取已应用规则超时，请点击刷新重试。';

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

    useEffect(() => {
        if (!native) return;
        let active = true;
        setLoading(true);
        setError('');
        setVerdict(undefined);
        setVerdictError('');
        void readSnapshot()
            .then(next => { if (active) setSnapshot(next); })
            .catch(reason => { if (active) setError(reason === READ_TIMEOUT_ERROR ? READ_TIMEOUT_TEXT : message(reason)); })
            .finally(() => { if (active) setLoading(false); });
        return () => { active = false; };
    }, [attempt]);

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

    const rows = snapshot ? appliedRows(snapshot) : [];
    return <>
        <Card title="策略试验台" action={
            <button type="button" className="link" disabled={!native}
                onClick={() => setAttempt(value => value + 1)}>{loading ? '读取中…' : '刷新'}</button>
        }>
            <p className="hint">对一条模拟评论做已应用规则的只读预判：知识问答命中（本机 FAQ 预览命令）与当前互动模式的走向。不提交任务、不播报、不修改场次。</p>
            {!native && <Note>策略试验台仅在桌面宿主可用；网页预览不会调用本机规则。</Note>}
            {native && error && <p role="alert">{error}</p>}
            {native && loading && !snapshot && <p role="status">正在读取已应用规则…</p>}
            <label htmlFor="policy-trial-query">模拟评论</label>
            <textarea id="policy-trial-query" rows={2} maxLength={1024} value={query}
                disabled={!native || testing} placeholder="例如：这款商品多少钱？"
                onChange={event => { setQuery(event.target.value); setVerdict(undefined); setVerdictError(''); }} />
            <div className="actions">
                <button type="button" className="solid" disabled={!native || testing || !snapshot || !query.trim()}
                    onClick={() => void test()}>{testing ? '正在预判…' : '测试已应用规则'}</button>
            </div>
            {verdict && <div className="note" role="status" aria-label="策略试算结果">
                <p><b>模拟评论：</b>{verdict.question}</p>
                <p><b>知识问答预判：</b>{verdict.text}</p>
                <p><b>模式走向：</b>{verdict.route}</p>
                {verdict.answer && <p><b>候选答案：</b>{verdict.answer}</p>}
                <p>预判为只读结果，不提交任务、不写入回复队列；礼物、进房、关注与点赞致谢策略见「互动规则」页签。</p>
            </div>}
            {verdictError && <p role="alert">{verdictError}</p>}
        </Card>
        <Card title="已应用规则">
            {!native && <Note>已应用规则仅在桌面宿主可读取。</Note>}
            {native && loading && !snapshot && <p role="status">正在读取已应用规则…</p>}
            {snapshot && rows.map(row => <Line key={row.label} label={<><b>{row.label}</b><p>{row.value}</p></>} />)}
            {snapshot && <p className="hint">以上取自本机实时状态（互动偏好、文本模型与已确认 FAQ 目录）；互动修订 {snapshot.revisions.conversation}、致谢修订 {snapshot.revisions.gift}，在对应页签显式保存后于下一次回复/致谢判定起生效。</p>}
        </Card>
    </>;
}
