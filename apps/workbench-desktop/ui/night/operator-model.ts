// Pure helpers for the operator-facing memory and evidence panels.
// No React or native dependency so the label/number rules can be unit tested.

export const MEMORY_DOMAIN_LABELS: Record<string, string> = {
    work: '工作', session: '会话', audience: '观众', program: '节目',
    story: '剧情', operations: '运营', persona: '人设',
};

export const MEMORY_SCOPE_LABELS: Record<string, string> = {
    decision: '判定', summary: '摘要', prefetch: '预取', playback: '播报',
};

export const EVIDENCE_LAYER_LABELS: Record<string, string> = {
    simulated: '模拟', local: '本机', obs: 'OBS', platform: '平台', audience: '观众端',
};

export const EVIDENCE_STAGE_LABELS: Record<string, string> = {
    received: '收件', decided: '判定', permitted: '获许可', sampled: '设备采样', returned: '归位', failed: '失败',
};

/** Empty means "not provided"; any non-finite / non-integer text is rejected before invoke. */
export function parseOptionalInt(raw: string): {ok: true; value: number | null} | {ok: false; error: string} {
    const text = raw.trim();
    if (!text) return {ok: true, value: null};
    if (!/^-?\d+$/.test(text)) return {ok: false, error: '请填写整数（或留空）。'};
    const value = Number(text);
    if (!Number.isSafeInteger(value)) return {ok: false, error: '数值超出安全整数范围。'};
    return {ok: true, value};
}

export function parseRequiredInt(raw: string, label: string): {ok: true; value: number} | {ok: false; error: string} {
    const parsed = parseOptionalInt(raw);
    if (!parsed.ok) return {ok: false, error: `${label}：${parsed.error}`};
    if (parsed.value === null) return {ok: false, error: `${label}不能为空。`};
    return {ok: true, value: parsed.value};
}

export type MemoryEntry = {
    key: string;
    domain: string;
    subject: {platform: string; room: string; uid: string};
    logical_key: string;
    source: string;
    version: number;
    expires_at_ms: number | null;
    usable_scope: string;
    content: string;
};

/** Compact, human-readable summary of the first few memory entries (no raw JSON wall). */
export function summarizeMemoryEntries(entries: MemoryEntry[] | undefined, limit = 8): string[] {
    if (!entries || entries.length === 0) return ['当前没有记忆条目。'];
    const lines = entries.slice(0, limit).map(entry => {
        const domain = MEMORY_DOMAIN_LABELS[entry.domain] ?? entry.domain;
        const scope = MEMORY_SCOPE_LABELS[entry.usable_scope] ?? entry.usable_scope;
        const who = [entry.subject.platform, entry.subject.room, entry.subject.uid].filter(Boolean).join('/');
        const expiry = entry.expires_at_ms === null ? '不过期' : `到期 ${entry.expires_at_ms}`;
        return `${domain} · ${entry.logical_key} · v${entry.version} · ${scope} · ${who || '跨场'} · ${expiry} · ${entry.content.slice(0, 48)}`;
    });
    if (entries.length > limit) lines.push(`另有 ${entries.length - limit} 条，展开下方原文查看。`);
    return lines;
}

export function formatEvidenceLayers(layers: Array<{layer: string; received: number; returned: number; failed: number; certified: boolean}>): string[] {
    return layers.map(item => {
        const name = EVIDENCE_LAYER_LABELS[item.layer] ?? item.layer;
        return `${name}（${item.layer}）：收件 ${item.received} · 归位 ${item.returned} · 失败 ${item.failed} · ${item.certified ? '已确认' : '未确认'}`;
    });
}
