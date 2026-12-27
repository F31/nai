// Request ledger for the Runs page (复盘 / 运行记录).
// Reads the same local evidence store as the review evidence panel:
// `v561_session_evidence` status lists trackable request IDs, trace returns
// the recorded stages, terminal state, device samples, calls and cost.
// No backend command is added here; the contract stays unchanged.
import { useEffect, useState } from 'react';
import { message, native } from './core';
import {
    callsText, samplesText, sessionText, stageChain, terminalText, terminalTone,
} from './ledger-model';
import type { LedgerView, TraceReport } from './ledger-model';
import { Card, Line, Note, Tag } from './ui';

interface EvidenceResponse {
    view: LedgerView;
    trace?: TraceReport;
}

export function RequestLedger() {
    const [view, setView] = useState<LedgerView | null>(null);
    const [loading, setLoading] = useState(false);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');
    const [query, setQuery] = useState('');
    const [trace, setTrace] = useState<TraceReport | null>(null);

    async function load() {
        if (!native) return;
        setLoading(true);
        setError('');
        try {
            const response = await native.core.invoke<EvidenceResponse>('v561_session_evidence', {request: {action: 'status'}});
            setView(response.view);
        } catch (reason) {
            setError(message(reason));
        } finally {
            setLoading(false);
        }
    }

    async function track(raw: string) {
        const requestId = raw.trim();
        if (!native || !requestId || busy) return;
        if (view && !view.session) {
            setError(message('EVIDENCE_NO_SESSION'));
            return;
        }
        setBusy(true);
        setError('');
        try {
            const response = await native.core.invoke<EvidenceResponse>('v561_session_evidence', {
                request: {action: 'trace', request_id: requestId},
            });
            setView(response.view);
            setTrace(response.trace ?? null);
        } catch (reason) {
            setError(message(reason));
        } finally {
            setBusy(false);
        }
    }

    useEffect(() => { void load(); }, []);

    return <Card title="逐请求台账" action={
        <button type="button" className="link" disabled={!native || loading || busy} onClick={() => void load()}>
            {loading ? '读取中…' : '刷新'}
        </button>
    }>
        <p className="hint">按请求 ID 追踪收件、决策、许可、设备采样、归位或失败；台账与「直播复盘」的复盘证据共用本机记录。</p>
        {!native && <Note>逐请求台账仅在桌面宿主可用；网页预览不读取本机记录。</Note>}
        {native && loading && !view && <p role="status">正在读取逐请求台账…</p>}
        {native && view && <>
            {view.session
                ? <Line label="当前场次"><span>{sessionText(view)}</span></Line>
                : <Note>尚未开始场次台账；在「直播复盘 → 复盘证据」开始场次并记录事件后，逐请求台账会出现在这里。</Note>}
            {view.request_ids.length > 0
                ? view.request_ids.map(id => <Line key={id} label={<code>{id}</code>}>
                    <button type="button" disabled={busy} onClick={() => void track(id)}>追踪</button>
                </Line>)
                : view.session && <Note>当前场次尚无请求记录；可在「直播复盘 → 复盘证据」记录阶段事件。</Note>}
        </>}
        <div className="actions">
            <label htmlFor="ledger-request">按请求 ID 追踪</label>
            <input id="ledger-request" value={query} maxLength={120} disabled={!native || busy}
                onChange={event => setQuery(event.target.value)} />
            <button type="button" disabled={!native || busy || !query.trim()} onClick={() => void track(query)}>追踪请求</button>
        </div>
        {trace && <div role="region" aria-label="请求追踪结果">
            <h3>请求 {trace.request_id}</h3>
            <Line label="阶段链"><span>{stageChain(trace.stages)}</span></Line>
            <Line label="终态">
                <Tag tone={terminalTone(trace.terminal)}>{terminalText(trace.terminal)}</Tag>
            </Line>
            <Line label="设备采样"><span>{samplesText(trace.device_samples)}</span></Line>
            <Line label="调用与费用"><span>{callsText(trace.calls)} · {trace.cost_display}</span></Line>
            <Line label="场次"><span>{trace.session_id} · 策略版本 {trace.policy_version}</span></Line>
        </div>}
        {error && <p role="alert" className="error">{error}</p>}
    </Card>;
}
