// Pure view-model for the policy trial bench (自主直播策略 / 策略试验台)
// and the pre-save field diff shown by policy forms. Every value comes from
// existing read-only status commands; this module never decides, submits or
// queues a reply for the live session. Kept free of React/native imports so
// the rules stay directly testable.

export type ConversationMode = 'business' | 'chat' | 'mixed';

export const MODE_LABELS: Record<ConversationMode, string> = {
    business: '业务问答',
    chat: '闲聊',
    mixed: '混合',
};

export const DEFAULT_REFUSAL = '这个话题不方便回应，我们聊点别的。';

export interface TrialPrefs {
    mode: ConversationMode;
    persona: string;
    rules: string;
    blocked_words: string[];
    max_reply_chars: number | null;
    refusal: string;
    speak_refusal: boolean;
    remember_gifters: boolean;
}

export interface TrialGift {
    priority_gifts: string[];
    ordinary: string;
    priority: string;
    merge_secs: number;
    merged: string;
    welcome: string;
    welcome_secs: number;
    follow: string;
    follow_secs: number;
    like: string;
    like_min: number;
    like_secs: number;
}

export interface TrialFlags {
    smart_review: boolean;
    auto_speak: boolean;
    conversation: boolean;
    mixed: boolean;
    voice_mode: boolean;
    auto_gifts: boolean;
    auto_welcome: boolean;
    auto_follow: boolean;
    auto_like: boolean;
}

export interface TrialModel {
    active: string | null;
    models: number;
}

export interface TrialFaq {
    published_revision: number | null;
    entries: number;
    has_draft: boolean;
}

/** Applied policy revisions persisted by the host; 0 means no saved change yet. */
export interface TrialRevisions {
    conversation: number;
    gift: number;
}

export interface TrialSnapshot {
    prefs: TrialPrefs;
    gift: TrialGift;
    flags: TrialFlags;
    model: TrialModel;
    faq: TrialFaq;
    revisions: TrialRevisions;
}

export interface FaqPreview {
    outcome: 'answer' | 'clarify' | 'handoff';
    rule: string;
    answer: string | null;
    revision: number | null;
}

export interface TrialVerdict {
    text: string;
    route: string;
    answer: string | null;
    tone: 'green' | 'amber' | 'pink' | '';
}

export interface Row {
    label: string;
    value: string;
}

export interface FieldChange {
    label: string;
    before: string;
    after: string;
}

export const DEFAULT_PREFS: TrialPrefs = {
    mode: 'mixed',
    persona: '',
    rules: '',
    blocked_words: [],
    max_reply_chars: null,
    refusal: '',
    speak_refusal: true,
    remember_gifters: false,
};

export const DEFAULT_GIFT: TrialGift = {
    priority_gifts: [],
    ordinary: '谢谢{昵称}送来的{礼物}！',
    priority: '{昵称}，谢谢你送来的{礼物}，这份支持我收到了！',
    merge_secs: 3,
    merged: '谢谢大家送来的{礼物}，共{数量}份！',
    welcome: '欢迎{昵称}进入直播间！',
    welcome_secs: 3,
    follow: '感谢{昵称}的关注！',
    follow_secs: 5,
    like: '谢谢大家的点赞，已经{数量}个啦，喜欢就点个关注！',
    like_min: 20,
    like_secs: 20,
};

const isMode = (value: unknown): value is ConversationMode =>
    value === 'business' || value === 'chat' || value === 'mixed';
const str = (value: unknown, fallback: string) => typeof value === 'string' ? value : fallback;
const num = (value: unknown, fallback: number) => typeof value === 'number' && Number.isFinite(value) ? value : fallback;
const bool = (value: unknown, fallback: boolean) => typeof value === 'boolean' ? value : fallback;
const count = (value: unknown) => typeof value === 'number' && Number.isInteger(value) && value >= 0 ? value : 0;
const strings = (value: unknown): string[] =>
    Array.isArray(value) ? value.filter((item): item is string => typeof item === 'string') : [];

export function normalizePrefs(raw: unknown): TrialPrefs {
    const source = raw && typeof raw === 'object' ? raw as Record<string, unknown> : {};
    const rawMax = source.max_reply_chars;
    return {
        mode: isMode(source.mode) ? source.mode : DEFAULT_PREFS.mode,
        persona: str(source.persona, ''),
        rules: str(source.rules, ''),
        blocked_words: strings(source.blocked_words),
        max_reply_chars: typeof rawMax === 'number' && Number.isFinite(rawMax) ? rawMax : null,
        refusal: str(source.refusal, ''),
        // Backend default is true: refusals are spoken unless the operator opts out.
        speak_refusal: bool(source.speak_refusal, true),
        remember_gifters: bool(source.remember_gifters, false),
    };
}

export function normalizeGift(raw: unknown): TrialGift {
    const source = raw && typeof raw === 'object' ? raw as Record<string, unknown> : {};
    return {
        priority_gifts: strings(source.priority_gifts),
        ordinary: str(source.ordinary, DEFAULT_GIFT.ordinary),
        priority: str(source.priority, DEFAULT_GIFT.priority),
        merge_secs: num(source.merge_secs, DEFAULT_GIFT.merge_secs),
        merged: str(source.merged, DEFAULT_GIFT.merged),
        welcome: str(source.welcome, DEFAULT_GIFT.welcome),
        welcome_secs: num(source.welcome_secs, DEFAULT_GIFT.welcome_secs),
        follow: str(source.follow, DEFAULT_GIFT.follow),
        follow_secs: num(source.follow_secs, DEFAULT_GIFT.follow_secs),
        like: str(source.like, DEFAULT_GIFT.like),
        like_min: num(source.like_min, DEFAULT_GIFT.like_min),
        like_secs: num(source.like_secs, DEFAULT_GIFT.like_secs),
    };
}

export function buildSnapshot(status: unknown, model: unknown, catalog: unknown): TrialSnapshot {
    const inbox = status && typeof status === 'object' ? status as Record<string, unknown> : {};
    const catalogSource = model && typeof model === 'object' ? model as Record<string, unknown> : {};
    const faqSource = catalog && typeof catalog === 'object' ? catalog as Record<string, unknown> : {};
    const models = catalogSource.models && typeof catalogSource.models === 'object'
        ? Object.keys(catalogSource.models as Record<string, unknown>).length : 0;
    const active = typeof catalogSource.active === 'string' && catalogSource.active ? catalogSource.active : null;
    const revision = typeof faqSource.published_revision === 'number' && Number.isFinite(faqSource.published_revision)
        ? faqSource.published_revision : null;
    return {
        prefs: normalizePrefs(inbox.conversation_preferences),
        gift: normalizeGift(inbox.gift_policy),
        flags: {
            smart_review: bool(inbox.smart_review, false),
            auto_speak: bool(inbox.auto_speak, false),
            conversation: bool(inbox.conversation, false),
            mixed: bool(inbox.mixed, false),
            voice_mode: bool(inbox.voice_mode, false),
            auto_gifts: bool(inbox.auto_gifts, false),
            auto_welcome: bool(inbox.auto_welcome, false),
            auto_follow: bool(inbox.auto_follow, false),
            auto_like: bool(inbox.auto_like, false),
        },
        model: {active, models},
        faq: {
            published_revision: revision,
            entries: Array.isArray(faqSource.entries) ? faqSource.entries.length : 0,
            has_draft: bool(faqSource.has_draft, false),
        },
        revisions: {
            conversation: count(inbox.conversation_revision),
            gift: count(inbox.gift_revision),
        },
    };
}

const onOff = (value: boolean) => value ? '已开启' : '未开启';
const listText = (items: string[], empty = '（无）') => items.length ? items.join('、') : empty;

export function modeSummary(mode: ConversationMode): string {
    if (mode === 'business') return '业务问答（只回答已发布 FAQ）';
    if (mode === 'chat') return '闲聊（不使用 FAQ，由文本模型回复）';
    return '混合（先查 FAQ，未命中交文本模型）';
}

/** Copy of the applied preferences with only the conversation mode overridden. */
export function draftPrefs(snapshot: TrialSnapshot, mode: ConversationMode): TrialPrefs {
    return {...snapshot.prefs, mode, blocked_words: [...snapshot.prefs.blocked_words]};
}

/** True when the trial draft differs from the applied conversation mode. */
export function draftChanged(snapshot: TrialSnapshot | undefined, mode: ConversationMode): boolean {
    return !!snapshot && snapshot.prefs.mode !== mode;
}

/** Snapshot view used to preview one comment against the draft mode. */
export function draftSnapshot(snapshot: TrialSnapshot, mode: ConversationMode): TrialSnapshot {
    return {...snapshot, prefs: draftPrefs(snapshot, mode)};
}

export function appliedRows(snapshot: TrialSnapshot): Row[] {
    const {prefs, gift, flags, model, faq} = snapshot;
    const blocked = prefs.blocked_words;
    const autoThanks = [
        flags.auto_gifts ? '礼物' : '', flags.auto_welcome ? '进房' : '',
        flags.auto_follow ? '关注' : '', flags.auto_like ? '点赞' : '',
    ].filter(Boolean);
    return [
        {label: '互动模式', value: modeSummary(prefs.mode)},
        {label: '回复风格', value: prefs.persona.trim() || '未设置'},
        {label: '回复规则', value: prefs.rules.trim() || '未设置'},
        {
            label: '出口屏蔽词',
            value: blocked.length
                ? `${blocked.length} 个：${blocked.slice(0, 3).join('、')}${blocked.length > 3 ? ' 等' : ''}`
                : '0 个',
        },
        {
            label: '回复字数上限',
            value: prefs.max_reply_chars === null ? '未设置（默认 96 字）' : `${prefs.max_reply_chars} 字`,
        },
        {
            label: '拒答文案',
            value: `${prefs.refusal.trim() || '默认：' + DEFAULT_REFUSAL} · ${prefs.speak_refusal ? '可播报' : '不播报'}`,
        },
        {label: '跨场记住送礼互动', value: prefs.remember_gifters ? '已开启（保留 30 天，最多 256 位）' : '未开启'},
        {label: '文本模型', value: model.active ? `已激活「${model.active}」（共保存 ${model.models} 个）` : '未配置（未激活模型）'},
        {
            label: '已确认 FAQ',
            value: faq.published_revision === null
                ? `尚未发布${faq.has_draft ? '（有未发布草稿）' : ''}`
                : `已发布修订 ${faq.published_revision} · ${faq.entries} 条${faq.has_draft ? '（另有草稿）' : ''}`,
        },
        {label: '智能处理 / 自动播报', value: `${onOff(flags.smart_review)} / ${onOff(flags.auto_speak)}`},
        {label: '自动致谢', value: autoThanks.length ? autoThanks.join('、') : '未开启'},
        {
            label: '礼物致谢话术',
            value: `普通：${gift.ordinary}；重点：${gift.priority}（重点礼物 ${gift.priority_gifts.length ? listText(gift.priority_gifts) : '未指定'}）`,
        },
        {
            label: '合并窗口与阈值',
            value: `普通礼物 ${gift.merge_secs} 秒；进房 ${gift.welcome_secs} 秒；关注 ${gift.follow_secs} 秒；点赞 ${gift.like_min} 次 / ${gift.like_secs} 秒`,
        },
    ];
}

export function trialVerdict(preview: FaqPreview, snapshot: TrialSnapshot): TrialVerdict {
    const {prefs, model} = snapshot;
    const outcome = preview.outcome;
    const hasModel = model.active !== null;
    const modelText = hasModel
        ? `已激活文本模型「${model.active}」，按回复风格与回复规则处理。`
        : '当前文本模型未配置，不会生成回复。';
    const revision = preview.revision === null ? '' : `（FAQ 修订 ${preview.revision}）`;
    let text: string;
    let tone: TrialVerdict['tone'];
    if (outcome === 'answer') {
        text = (preview.rule === 'same_participant_topic' ? '沿用同一参与者的追问主题，可回答' : '命中已确认 FAQ，可回答') + revision;
        tone = 'green';
    } else if (outcome === 'clarify') {
        text = '需要先澄清所指对象（未命中单条 FAQ）' + revision;
        tone = 'amber';
    } else if (outcome === 'handoff') {
        text = '无已确认 FAQ 匹配' + revision;
        tone = 'pink';
    } else {
        text = `未识别的预判结果（${String((preview as {outcome?: unknown}).outcome)}）` + revision;
        tone = 'pink';
    }

    let route: string;
    if (prefs.mode === 'business') {
        route = outcome === 'answer'
            ? '业务问答模式：直接使用已发布 FAQ 回答。'
            : outcome === 'clarify'
                ? '业务问答模式：不会转文本模型，需人工补充说明。'
                : '业务问答模式只回答已发布 FAQ；未命中不会回答。';
    } else if (prefs.mode === 'chat') {
        route = '闲聊模式不使用 FAQ；' + modelText;
    } else if (outcome === 'answer') {
        route = '混合模式：先命中 FAQ，直接回答，不再调用文本模型。';
    } else if (outcome === 'clarify') {
        route = '混合模式：FAQ 需先澄清，本次不会转文本模型。';
    } else {
        route = '混合模式：未命中 FAQ 时交由文本模型；' + modelText;
    }
    return {text, route, answer: outcome === 'answer' ? preview.answer : null, tone};
}

export function diffPrefs(beforeRaw: Partial<TrialPrefs> | null | undefined, afterRaw: Partial<TrialPrefs> | null | undefined): FieldChange[] {
    const before = normalizePrefs(beforeRaw);
    const after = normalizePrefs(afterRaw);
    const changes: FieldChange[] = [];
    const push = (label: string, a: string, b: string) => {
        if (a !== b) changes.push({label, before: a, after: b});
    };
    const show = (value: string) => value.trim() || '（未设置）';
    push('默认纯语音互动模式', MODE_LABELS[before.mode], MODE_LABELS[after.mode]);
    push('主播表达风格', show(before.persona), show(after.persona));
    push('跨场记住送礼互动', onOff(before.remember_gifters), onOff(after.remember_gifters));
    push('回复规则', show(before.rules), show(after.rules));
    push('出口屏蔽词', listText(before.blocked_words, '0 个'), listText(after.blocked_words, '0 个'));
    push(
        '回复字数上限',
        before.max_reply_chars === null ? '默认 96 字' : `${before.max_reply_chars} 字`,
        after.max_reply_chars === null ? '默认 96 字' : `${after.max_reply_chars} 字`,
    );
    push(
        '拒答文案',
        before.refusal.trim() ? before.refusal : '（默认拒答文案）',
        after.refusal.trim() ? after.refusal : '（默认拒答文案）',
    );
    push('播报拒答文案', before.speak_refusal ? '可播报' : '不播报', after.speak_refusal ? '可播报' : '不播报');
    return changes;
}

export function splitGiftLabels(labels: string): string[] {
    return [...new Set(labels.split(/[、，,\n]/).map(label => label.trim()).filter(Boolean))];
}

export function diffGift(before: TrialGift, beforeLabels: string, after: TrialGift, afterLabels: string): FieldChange[] {
    const changes: FieldChange[] = [];
    const push = (label: string, a: string, b: string) => {
        if (a !== b) changes.push({label, before: a, after: b});
    };
    const show = (value: string) => value.trim() || '（未设置）';
    push('重点礼物名称', listText(splitGiftLabels(beforeLabels)), listText(splitGiftLabels(afterLabels)));
    push('普通礼物话术', show(before.ordinary), show(after.ordinary));
    push('重点礼物话术', show(before.priority), show(after.priority));
    push('普通礼物合并窗口（秒）', String(before.merge_secs), String(after.merge_secs));
    push('普通礼物合并话术', show(before.merged), show(after.merged));
    push('进房问候合并窗口（秒）', String(before.welcome_secs), String(after.welcome_secs));
    push('进房问候话术', show(before.welcome), show(after.welcome));
    push('关注感谢合并窗口（秒）', String(before.follow_secs), String(after.follow_secs));
    push('关注感谢话术', show(before.follow), show(after.follow));
    push('点赞致谢阈值（累计点赞数）', String(before.like_min), String(after.like_min));
    push('点赞致谢窗口（秒）', String(before.like_secs), String(after.like_secs));
    push('点赞致谢话术', show(before.like), show(after.like));
    return changes;
}
