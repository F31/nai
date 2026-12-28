// V61 functional panels (model config, inbox/bridge, knowledge, media, memory, safety, evidence).
// Relocated from the retired two-page voice workbench without changing their command contracts.
import { useEffect, useRef, useState } from 'react';
import { invoke } from './api';
import { native, message } from './core';
import { usePolling } from './usePolling';





import { formatDateTime, pendingExceptionRemaining } from './studio-model';
import { TIMING } from './timing';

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
            const result = await invoke<SafetyResponse>('unattended_safety', {request});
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

    useEffect(() => {
        void applySafety({action: 'status'});
        return () => { aliveRef.current = false; };
    }, []);
    usePolling(async () => {
        setNow(Date.now());
        if (!native || busyRef.current) return;
        const result = await invoke<SafetyResponse>('unattended_safety', {request: {action: 'status'}});
        if (aliveRef.current) {
            setSafety(previous => ({view: result.view, call_id: result.call_id ?? previous?.call_id}));
        }
    }, { intervalMs: TIMING.safetyStatus });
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

