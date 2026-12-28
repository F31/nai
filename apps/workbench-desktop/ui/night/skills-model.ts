// Pure aggregation helpers for the Skills page (智能体 / 技能管理).
// Every dynamic value comes from an existing local status command; this module
// never grants, toggles or implies a permission. Kept free of React/native
// imports so the field rules and disabled reasons stay testable.

export type SkillKey = 'qa' | 'interact' | 'library' | 'story' | 'memory' | 'unattended' | 'evidence';
export type SkillState = 'ready' | 'blocked' | 'error' | 'pending';

export interface SkillMeta {
    name: string;
    detail: string;
    page: number;
    tab?: string;
    permission: string;
    cost: string;
    dependency: string;
}

export const SKILL_ORDER: SkillKey[] = ['qa', 'interact', 'library', 'story', 'memory', 'unattended', 'evidence'];

export const SKILL_META: Record<SkillKey, SkillMeta> = {
    qa: {
        name: '观众问答', detail: '已确认 FAQ、语义检索与无匹配降级', page: 5,
        permission: '只按已发布 FAQ 作答；无匹配不编造，转拒绝或人工。',
        cost: '问答调用文本模型，按场次记入逐请求台账。',
        dependency: '已发布 FAQ + 已保存的 LLM 文本模型',
    },
    interact: {
        name: '实时互动', detail: '本机弹幕桥、自动播报与礼物致谢', page: 8,
        permission: '始终受静音与接管约束；自动动作逐项由操作员显式开启。',
        cost: '播报经主线许可，模型与语音调用记入逐请求台账。',
        dependency: '直播平台配置、弹幕桥与本机语音路线',
    },
    library: {
        name: '授权内容库', detail: '授权目录索引、断点续讲与撤权', page: 13,
        permission: '只索引显式授权目录；到期或撤权后立即停止选取，不复制文件。',
        cost: '本机索引与选材，不产生模型费用。',
        dependency: '已授权且可读的 TXT / Markdown 目录',
    },
    story: {
        name: '故事创作', detail: '大纲、分支投票与逐段审查', page: 14,
        permission: '仅生成未播出的分支；文本模型授权与主线许可由操作员控制。',
        cost: '按段落调用文本模型；额度或预算耗尽转备用内容或收尾。',
        dependency: '已保存的 LLM 文本模型 + 主线许可',
    },
    memory: {
        name: '七域记忆', detail: '跨场续讲、纠错与遗忘', page: 4,
        permission: '仅操作员可查阅、纠错与遗忘；按域与作用域读取。',
        cost: '本机数据根存储，不产生模型费用。',
        dependency: '本机数据根可读写',
    },
    unattended: {
        name: '无人值守', detail: '独立静音、恢复重检与调用预算', page: 3, tab: 'safety',
        permission: '静音与接管绝对优先；恢复须重检并显式武装，不随模型请求放开。',
        cost: '按调用上限计次；失败与费用未知逐项计数。',
        dependency: '时间、路线、授权、内容、调用余量五项启动校验',
    },
    evidence: {
        name: '复盘证据', detail: '场次台账、逐请求追踪与脱敏导出', page: 7,
        permission: '只读本机台账；导出需操作员显式发起并脱敏。',
        cost: '记录每次调用的完成、失败与费用；台账本身不产生费用。',
        dependency: '当前场次台账',
    },
};

export interface FaqSnapshot {
    published_revision: number | null;
    has_draft: boolean;
    entries: unknown[];
}
export interface InboxSnapshot {
    address?: string;
    listening: boolean;
    stream_connected?: boolean;
    stream_reconnecting?: boolean;
    room_name?: string | null;
    room_live?: boolean | null;
    muted?: boolean;
    takeover?: boolean;
    auto_speak?: boolean;
    auto_gifts?: boolean;
    auto_welcome?: boolean;
    auto_follow?: boolean;
    auto_like?: boolean;
    queued_reviews?: number;
    conversation_preferences?: {mode?: string} | null;
}
export interface LibrarySnapshot {
    references: {path: string; status: string | null; files: number}[];
    entries: number;
    remaining_in_round: number;
    checkpoint: {content_id?: string; sentence_index?: number; pending?: boolean; unknown?: boolean} | null;
}
export interface StorySnapshot {
    generator_ready: boolean;
    permit_open: boolean;
    view: {
        topic?: string;
        branches?: unknown[];
        history_len?: number;
        last_failure?: string | null;
    };
}
export interface MemorySnapshot {
    view: {
        domains?: string[];
        entries?: unknown[];
        tombstone_count?: number;
        history_len?: number;
        resume?: unknown | null;
        prefetch_epoch?: number;
    };
}
export interface SafetySnapshot {
    view: {
        lifecycle: string | null;
        session_id: string | null;
        output: string;
        recovery: string;
        policy: {call_cap?: number} | null;
        calls_used: number;
        calls_failed: number;
        calls_unknown_cost: number;
        batch_authorized: boolean;
    };
}
export interface EvidenceSnapshot {
    session: {session_id: string} | null;
    event_count: number;
    request_ids: string[];
}

export interface SkillRaw {
    qa?: FaqSnapshot | null;
    inbox?: InboxSnapshot | null;
    library?: LibrarySnapshot | null;
    story?: StorySnapshot | null;
    memory?: MemorySnapshot | null;
    safety?: SafetySnapshot | null;
    evidence?: EvidenceSnapshot | null;
    errors?: Partial<Record<SkillKey, string>>;
}

export interface SkillRow extends SkillMeta {
    key: SkillKey;
    state: SkillState;
    stateText: string;
    tone: string;
    input: string;
    blocked: string;
}

const MODE_LABELS: Record<string, string> = {business: '业务问答', chat: '闲聊', mixed: '混合'};
const LIFECYCLE_LABELS: Record<string, string> = {running: '运行中', ended: '已结束', 'hard-deadline': '已达硬截止'};
const OUTPUT_LABELS: Record<string, string> = {muted: '静音', armed: '已武装'};
const RECOVERY_LABELS: Record<string, string> = {clear: '无需恢复', required: '需重检并武装', verified: '已核验'};

function label(map: Record<string, string>, value: string | null | undefined, fallback: string) {
    return (value && map[value]) || fallback;
}

function assemble(key: SkillKey, state: SkillState, input: string, blocked: string, override?: Partial<SkillMeta>): SkillRow {
    const meta = {...SKILL_META[key], ...override};
    const stateText = state === 'ready' ? '可用' : state === 'blocked' ? '受限' : state === 'error' ? '读取失败' : '未读取';
    const tone = state === 'ready' ? 'green' : state === 'blocked' ? 'amber' : state === 'error' ? 'pink' : '';
    return {...meta, key, state, stateText, tone, input, blocked};
}

function settle(key: SkillKey, input: string, blocked: string): SkillRow {
    return assemble(key, blocked ? 'blocked' : 'ready', input, blocked);
}

function rowFor(raw: SkillRaw, key: SkillKey, build: () => SkillRow): SkillRow {
    const error = raw.errors?.[key];
    if (error) return assemble(key, 'error', '未读取', error);
    return build();
}

function qaRow(raw: SkillRaw): SkillRow {
    return rowFor(raw, 'qa', () => {
        const faq = raw.qa;
        if (!faq) return assemble('qa', 'pending', '未读取', '尚未读取本机状态');
        const count = faq.entries?.length ?? 0;
        const input = `已确认 FAQ ${count} 条 · 发布修订 ${faq.published_revision ?? '未发布'}${faq.has_draft ? ' · 有未发布草稿' : ''}`;
        const blocked = faq.published_revision == null ? '尚未发布已确认 FAQ'
            : count === 0 ? '已确认 FAQ 为空' : '';
        return settle('qa', input, blocked);
    });
}

function interactRow(raw: SkillRaw): SkillRow {
    return rowFor(raw, 'interact', () => {
        const inbox = raw.inbox;
        if (!inbox) return assemble('interact', 'pending', '未读取', '尚未读取本机状态');
        const prefs = inbox.conversation_preferences;
        const mode = prefs?.mode ? label(MODE_LABELS, prefs.mode, prefs.mode) : '未设置';
        const room = inbox.room_name ? ` · 房间 ${inbox.room_name}` : '';
        const live = inbox.room_live === true ? ' · 房间直播中' : inbox.room_live === false ? ' · 房间未开播' : '';
        const link = inbox.stream_connected ? '已连接' : inbox.stream_reconnecting ? '重连中' : '未连接';
        const queued = inbox.queued_reviews ? ` · 待审 ${inbox.queued_reviews}` : '';
        const input = `桥 ${inbox.address || '未配置'}${room}${live} · 收件${inbox.listening ? '已启动' : '未启动'} · ${link} · 模式 ${mode}${queued}`;
        const blocked = inbox.muted ? '已静音'
            : inbox.takeover ? '已接管'
                : !inbox.listening ? '弹幕收件未启动'
                    : inbox.stream_reconnecting ? '弹幕桥重连中'
                        : !inbox.stream_connected ? '弹幕桥未连接' : '';
        const autos = [
            inbox.auto_speak && '自动播报', inbox.auto_gifts && '自动致谢', inbox.auto_welcome && '自动欢迎',
            inbox.auto_follow && '自动关注', inbox.auto_like && '自动点赞',
        ].filter(Boolean).join(' / ');
        return assemble('interact', blocked ? 'blocked' : 'ready', input, blocked, {
            permission: `自动动作：${autos || '全部关闭'}；始终受静音与接管约束。`,
        });
    });
}

function libraryRow(raw: SkillRaw): SkillRow {
    return rowFor(raw, 'library', () => {
        const library = raw.library;
        if (!library) return assemble('library', 'pending', '未读取', '尚未读取本机状态');
        const refs = library.references ?? [];
        const bad = refs.filter(ref => ref.status);
        const checkpoint = library.checkpoint;
        const resume = checkpoint
            ? ` · 续讲断点 ${checkpoint.content_id || '未命名'}${checkpoint.pending ? '（待确认）' : checkpoint.unknown ? '（未知）' : ''}`
            : '';
        const input = `授权目录 ${refs.length} 个 · 可讲条目 ${library.entries ?? 0} · 本轮剩余 ${library.remaining_in_round ?? 0}${resume}`;
        const blocked = refs.length === 0 ? '未授权任何内容目录'
            : bad.length > 0 ? `${bad.length} 个授权目录失效或已过期`
                : (library.entries ?? 0) === 0 ? '授权目录内没有可讲内容' : '';
        return settle('library', input, blocked);
    });
}

function storyRow(raw: SkillRaw): SkillRow {
    return rowFor(raw, 'story', () => {
        const story = raw.story;
        if (!story) return assemble('story', 'pending', '未读取', '尚未读取本机状态');
        const view = story.view ?? {};
        const failure = view.last_failure ? ` · 上次失败 ${view.last_failure}` : '';
        const input = `主题 ${view.topic || '未设定'} · 分支 ${(view.branches ?? []).length} · 已提交句 ${view.history_len ?? 0}${failure}`;
        const blocked = !story.generator_ready ? '文本模型未授权'
            : !story.permit_open ? '主线许可占用或已静音' : '';
        return settle('story', input, blocked);
    });
}

function memoryRow(raw: SkillRaw): SkillRow {
    return rowFor(raw, 'memory', () => {
        const memory = raw.memory;
        if (!memory) return assemble('memory', 'pending', '未读取', '尚未读取本机状态');
        const view = memory.view ?? {};
        const input = `域 ${(view.domains ?? []).length} · 条目 ${(view.entries ?? []).length} · 墓碑 ${view.tombstone_count ?? 0}`
            + ` · 历史 ${view.history_len ?? 0} · 续讲游标 ${view.resume ? '有' : '无'} · 预取 epoch ${view.prefetch_epoch ?? 0}`;
        return settle('memory', input, '');
    });
}

function unattendedRow(raw: SkillRaw): SkillRow {
    return rowFor(raw, 'unattended', () => {
        const safety = raw.safety;
        if (!safety) return assemble('unattended', 'pending', '未读取', '尚未读取本机状态');
        const view = safety.view;
        const lifecycle = label(LIFECYCLE_LABELS, view.lifecycle, '未开始');
        const output = label(OUTPUT_LABELS, view.output, view.output || '未知');
        const recovery = label(RECOVERY_LABELS, view.recovery, view.recovery || '未知');
        const input = `会话 ${view.session_id || '未开始'} · 生命周期 ${lifecycle} · 输出 ${output} · 恢复 ${recovery}`;
        const cap = view.policy?.call_cap ?? '—';
        const cost = `调用 ${view.calls_used}/${cap} · 失败 ${view.calls_failed} · 费用未知 ${view.calls_unknown_cost}`;
        const permission = `静音与接管绝对优先；输出${view.output === 'armed' ? '已显式武装' : '保持静音'}`
            + `${view.batch_authorized ? ' · 已授权批量调用' : ' · 未授权批量调用'}。`;
        const blocked = !view.lifecycle || !view.session_id ? '未开始无人值守会话'
            : view.lifecycle === 'ended' ? '会话已结束，不能沿用原许可'
                : view.lifecycle === 'hard-deadline' ? '已达硬截止，输出保持静音'
                    : view.recovery === 'required' ? '静音后需重检并显式武装'
                        : view.output !== 'armed' ? '输出未武装（保持静音）' : '';
        return assemble('unattended', blocked ? 'blocked' : 'ready', input, blocked, {permission, cost});
    });
}

function evidenceRow(raw: SkillRaw): SkillRow {
    return rowFor(raw, 'evidence', () => {
        const evidence = raw.evidence;
        if (!evidence) return assemble('evidence', 'pending', '未读取', '尚未读取本机状态');
        const input = evidence.session
            ? `场次 ${evidence.session.session_id} · 事件 ${evidence.event_count ?? 0} · 可追踪请求 ${(evidence.request_ids ?? []).length}`
            : '尚无场次台账';
        return settle('evidence', input, evidence.session ? '' : '尚未开始场次台账');
    });
}

export function buildSkills(raw: SkillRaw): SkillRow[] {
    return [
        qaRow(raw), interactRow(raw), libraryRow(raw), storyRow(raw),
        memoryRow(raw), unattendedRow(raw), evidenceRow(raw),
    ];
}

export function skillCounts(rows: SkillRow[]) {
    return {
        total: rows.length,
        ready: rows.filter(row => row.state === 'ready').length,
        blocked: rows.filter(row => row.state === 'blocked').length,
        error: rows.filter(row => row.state === 'error').length,
        pending: rows.filter(row => row.state === 'pending').length,
    };
}
