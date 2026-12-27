// Pure presentation helpers for the request ledger (request-level trace).
// Kept free of React/native imports so the formatting rules stay testable.
export interface TraceCalls {
    total: number;
    completed: number;
    failed: number;
    known_cost_count: number;
    known_cost_micros: number;
    unknown_cost_count: number;
}

export type TraceTerminal =
    | { kind: 'returned'; layer?: string }
    | { kind: 'failed'; at?: string; layer?: string }
    | { kind: 'pending'; last_stage?: string };

export interface TraceReport {
    request_id: string;
    session_id: string;
    policy_version: number;
    stages: string[];
    terminal: TraceTerminal;
    device_samples?: number | null;
    calls: TraceCalls;
    cost_display: string;
}

export interface LedgerView {
    session: { session_id: string; policy_version: number; started_at_ms: number; terminated_reason: string | null } | null;
    event_count: number;
    request_ids: string[];
    termination_reason: string | null;
}

const STAGE_LABELS: Record<string, string> = {
    received: '收件', decided: '决策', permitted: '许可', sampled: '设备采样', returned: '归位', failed: '失败',
};
const LAYER_LABELS: Record<string, string> = {
    simulated: '模拟', local: '本机', obs: 'OBS', platform: '平台', audience: '观众端',
};

export function stageLabel(stage: string) {
    return STAGE_LABELS[stage] ?? (stage || '未知阶段');
}
export function layerLabel(layer: string | undefined) {
    return layer ? (LAYER_LABELS[layer] ?? layer) : '未知层';
}
export function terminalText(terminal: TraceTerminal) {
    if (terminal.kind === 'returned') return `已归位（${layerLabel(terminal.layer)}）`;
    if (terminal.kind === 'failed') return `失败于${stageLabel(terminal.at ?? '')}（${layerLabel(terminal.layer)}）`;
    if (terminal.kind === 'pending') return `未完成，停留在${stageLabel(terminal.last_stage ?? '')}`;
    return '状态未知';
}
export function terminalTone(terminal: TraceTerminal) {
    if (terminal.kind === 'returned') return 'green';
    if (terminal.kind === 'failed') return 'amber';
    return '';
}
export function callsText(calls: TraceCalls) {
    return `调用 ${calls.total}（完成 ${calls.completed} / 失败 ${calls.failed}）`;
}
export function stageChain(stages: string[]) {
    return stages.length ? stages.map(stageLabel).join(' → ') : '无阶段记录';
}
export function samplesText(samples: number | null | undefined) {
    return samples != null ? `${samples} 个` : '未记录';
}
export function sessionText(view: LedgerView) {
    if (!view.session) return '';
    return `${view.session.session_id} · 策略版本 ${view.session.policy_version} · ${view.termination_reason ?? '进行中'}`;
}
