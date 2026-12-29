// V61 functional panels (model config, inbox/bridge, knowledge, media, memory, safety, evidence).
// Relocated from the retired two-page voice workbench without changing their command contracts.
// 2026-12-29 batch 3: operator-facing status/session/event workflow stays visible;
// low-level call injection and redacted export sit under an explicit advanced section.
import { useEffect, useState } from 'react';
import { invoke } from './api';
import { native, message } from './core';
import { EVIDENCE_LAYER_LABELS, EVIDENCE_STAGE_LABELS, formatEvidenceLayers } from './operator-model';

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

function hasInvalidNumbers(request: Record<string, unknown>): boolean {
    return Object.values(request).some(value => typeof value === 'number' && !Number.isSafeInteger(value));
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
        if (hasInvalidNumbers(request)) { setError('数字字段须为有效整数，请核对后重试。'); return; }
        setBusy(true);
        setError('');
        try {
            setResponse(await invoke<EvidenceResponse>('session_evidence', {request}));
        } catch (reason) {
            setError(message(reason));
        } finally {
            setBusy(false);
        }
    }

    useEffect(() => { void applyEvidence({action: 'status'}); }, []);
    const view = response?.view;

    return <div className="card">
        <div className="between">
            <h2>复盘证据（S02 关联、追踪与脱敏导出）</h2>
            <button type="button" disabled={!native || busy} onClick={() => void applyEvidence({action: 'status'})}>刷新台账</button>
        </div>
        <p className="hint">证据按模拟、本机、OBS、平台、观众端五层标记；仅本机完播不会标记更高层。调用与失败分别计数，存在未知费用时以未知形态显示，不显示为零。导出前对身份加盐伪名化并脱敏评论正文。</p>
        {view && <>
            <p role="status">场次 {view.session?.session_id ?? '未开始'} · 策略版本 {view.session?.policy_version ?? '-'} · 事件 {view.event_count} · 终止原因 {view.termination_reason ?? '进行中'}</p>
            <p role="status">调用 {view.call_summary.total}（完成 {view.call_summary.completed} / 失败 {view.call_summary.failed}）· 费用 {view.cost_display}</p>
            <p role="status">已确认层 {view.confirmed_layers.length ? view.confirmed_layers.map(code => EVIDENCE_LAYER_LABELS[code] ?? code).join('、') : '无'}</p>
            <ul>
                {formatEvidenceLayers(view.layers).map((line, index) => <li key={index}>{line}</li>)}
            </ul>
            {view.request_ids.length > 0 && <p role="status">可追踪请求：{view.request_ids.join('、')}</p>}
        </>}
        <h3>场次台账</h3>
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
                {['received', 'decided', 'permitted', 'sampled', 'returned', 'failed'].map(item => <option key={item} value={item}>{EVIDENCE_STAGE_LABELS[item] ?? item}（{item}）</option>)}
            </select>
            <label htmlFor="evidence-layer">证据层</label>
            <select id="evidence-layer" value={layer} onChange={e => setLayer(e.target.value)} disabled={busy}>
                {['simulated', 'local', 'obs', 'platform', 'audience'].map(item => <option key={item} value={item}>{EVIDENCE_LAYER_LABELS[item] ?? item}（{item}）</option>)}
            </select>
            <label htmlFor="evidence-decision">判断</label>
            <input id="evidence-decision" value={decision} onChange={e => setDecision(e.target.value)} disabled={busy}/>
            <label htmlFor="evidence-detail">系统详情</label>
            <input id="evidence-detail" value={detail} onChange={e => setDetail(e.target.value)} disabled={busy}/>
            <label htmlFor="evidence-samples">设备采样数</label>
            <input id="evidence-samples" value={samples} onChange={e => setSamples(e.target.value)} placeholder="留空" disabled={busy}/>
            <label htmlFor="evidence-failed-at">失败所在阶段</label>
            <select id="evidence-failed-at" value={failedAt} onChange={e => setFailedAt(e.target.value)} disabled={busy}>
                {['', 'received', 'decided', 'permitted', 'sampled'].map(item => <option key={item} value={item}>{item ? EVIDENCE_STAGE_LABELS[item] ?? item : '不适用'}</option>)}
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
        <details>
            <summary>诊断：调用录入与脱敏导出（高级）</summary>
            <p className="hint">调用与导出用于复盘取证；未知费用不得填 0，留空即按未知记录。</p>
            <div className="actions">
                <label htmlFor="evidence-call-request">调用请求 ID</label>
                <input id="evidence-call-request" value={callRequest} onChange={e => setCallRequest(e.target.value)} disabled={busy}/>
                <label htmlFor="evidence-call-layer">调用层</label>
                <select id="evidence-call-layer" value={callLayer} onChange={e => setCallLayer(e.target.value)} disabled={busy}>
                    {['simulated', 'local', 'obs', 'platform', 'audience'].map(item => <option key={item} value={item}>{EVIDENCE_LAYER_LABELS[item] ?? item}（{item}）</option>)}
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
        </details>
        {response?.trace !== undefined && <details open><summary>追踪结果</summary><pre>{JSON.stringify(response.trace, null, 2)}</pre></details>}
        {response?.export !== undefined && <details open><summary>脱敏导出</summary><pre>{JSON.stringify(response.export, null, 2)}</pre></details>}
        {error && <p role="alert">{error}</p>}
    </div>;
}
