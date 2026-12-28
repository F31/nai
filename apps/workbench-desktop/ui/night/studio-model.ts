// Pure helpers for night-studio operator closure controls.
// Kept free of React/native imports so disabled reasons, time parsing and
// gating rules stay unit-testable without a DOM.

export type NarrativeCatalog = {
    config: {selection: string; on_exhaustion: string; default_weight: number};
    references: {path: string; authorized_until_ms: number | null; status: string | null; files: number}[];
    entries: number;
    round: number;
    used_in_round: number;
    remaining_in_round: number;
    history: number;
    checkpoint: {content_id: string; round: number; sentence_index: number; pending: boolean; unknown: boolean} | null;
};

export type LibraryBeginState = {disabled: boolean; reason: string; toLibrary: boolean};

/** Why the LiveDesk "内容库开播" button cannot start right now, if anything. */
export function libraryBeginState(library: NarrativeCatalog | null, busy: boolean): LibraryBeginState {
    if (busy) {
        return {disabled: true, reason: '本场运行中；停止或结束后才能从内容库开播。', toLibrary: false};
    }
    if (!library) return {disabled: false, reason: '', toLibrary: false};
    if (library.checkpoint?.unknown) {
        return {disabled: true, reason: '播放位置未知；请到内容库核对并清除未知位置后重试。', toLibrary: true};
    }
    const bad = library.references.filter(reference => reference.status).length;
    if (bad > 0) {
        return {disabled: true, reason: `有 ${bad} 个授权目录失效或已过期；请到内容库重定位或重新授权。`, toLibrary: true};
    }
    if (library.references.length === 0) {
        return {disabled: true, reason: '尚未授权内容目录；请先到内容库添加授权目录。', toLibrary: true};
    }
    if (library.entries === 0) {
        return {disabled: true, reason: '授权目录内没有可讲内容；请到内容库补充素材或重新授权。', toLibrary: true};
    }
    return {disabled: false, reason: '', toLibrary: false};
}

export type LibraryNextStep = {kind: 'reauthorize' | 'clear' | 'ready'; text: string};

/** Guidance shown after a checkpoint is cleared or while the checkpoint is unknown. */
export function libraryNextStep(catalog: NarrativeCatalog | null, cleared: boolean): LibraryNextStep | null {
    if (!catalog) return null;
    if (catalog.checkpoint?.unknown) {
        return {
            kind: 'clear',
            text: '播放位置未知时不会自动续播：请核对断点后点击「清除未知位置」，再确认授权目录仍有效（失效则重新添加并复检），最后回到直播工作台重新开播。',
        };
    }
    if (cleared) {
        if (catalog.references.length === 0 || catalog.entries === 0) {
            return {
                kind: 'reauthorize',
                text: '已清除未知位置。当前没有可用授权目录或条目：请重新添加授权目录并「复检并重建索引」，然后回到直播工作台点击「内容库开播」。',
            };
        }
        return {
            kind: 'ready',
            text: '已清除未知位置，授权目录仍有可用条目；可回到直播工作台重新点击「内容库开播」。',
        };
    }
    if (catalog.references.length === 0) {
        return {kind: 'reauthorize', text: '尚未授权内容目录：请先添加授权目录，再点击「复检并重建索引」。'};
    }
    return null;
}

function pad2(value: number) {
    return String(value).padStart(2, '0');
}

/** Parse `<input type="datetime-local">` (`YYYY-MM-DDTHH:mm[:ss]`) as local epoch ms. */
export function datetimeLocalToMs(value: string): number | null {
    const text = value.trim();
    const match = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})(?::(\d{2}))?$/.exec(text);
    if (!match) return null;
    const [year, month, day, hour, minute, second] = match.slice(1).map(part => (part === undefined ? 0 : Number(part)));
    if (month < 1 || month > 12 || day < 1 || day > 31 || hour > 23 || minute > 59 || second > 59) return null;
    const date = new Date(year, month - 1, day, hour, minute, second, 0);
    if (date.getFullYear() !== year || date.getMonth() !== month - 1 || date.getDate() !== day
        || date.getHours() !== hour || date.getMinutes() !== minute || date.getSeconds() !== second) {
        return null;
    }
    const ms = date.getTime();
    return Number.isFinite(ms) ? ms : null;
}

/** Format epoch ms for `<input type="datetime-local">` at minute precision. */
export function msToDatetimeLocal(ms: number): string {
    const date = new Date(ms);
    if (!Number.isFinite(date.getTime())) return '';
    return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())}T${pad2(date.getHours())}:${pad2(date.getMinutes())}`;
}

/** Human-readable local time; `—` when absent or invalid. */
export function formatDateTime(ms: number | null | undefined): string {
    if (ms === null || ms === undefined) return '—';
    const date = new Date(ms);
    if (!Number.isFinite(date.getTime())) return '—';
    return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())} ${pad2(date.getHours())}:${pad2(date.getMinutes())}:${pad2(date.getSeconds())}`;
}

export type Gate = {disabled: boolean; reason: string};

export type StoryGateView = {
    active_branch: string | null;
    vote_round: number;
    vote_closes_at_ms: number | null;
    last_failure: string | null;
    prefetch: unknown | null;
} | null;

export type StoryGates = {
    beginVote: Gate;
    resolveVote: Gate;
    castVote: Gate;
    quotaFallback: Gate;
    generationFallback: Gate;
    voteOpen: boolean;
    voteEnded: boolean;
    voteRemainingSec: number | null;
};

/** Availability and disabled reasons for the story studio actions. */
export function storyGates(
    view: StoryGateView,
    now: number,
    closesAtMs: number | null,
    identity: {platform: string; room: string; uid: string},
): StoryGates {
    const hasActive = !!view?.active_branch;
    const closes = view?.vote_closes_at_ms ?? null;
    const voteOpen = closes !== null;
    const voteEnded = voteOpen && now >= closes;
    const voteRemainingSec = voteOpen ? Math.max(0, Math.ceil((closes - now) / 1000)) : null;
    const beginVote: Gate = !hasActive
        ? {disabled: true, reason: '请先建立主题与活跃分支。'}
        : closesAtMs === null
            ? {disabled: true, reason: '请先选择有效的投票截止时间。'}
            : closesAtMs <= now
                ? {disabled: true, reason: '投票截止时间必须晚于当前时间。'}
                : {disabled: false, reason: ''};
    const resolveVote: Gate = !voteOpen
        ? {disabled: true, reason: '当前没有进行中的投票轮。'}
        : !voteEnded
            ? {disabled: true, reason: `投票尚未截止（剩余 ${voteRemainingSec} 秒）。`}
            : {disabled: false, reason: ''};
    const identityReady = !!(identity.platform.trim() && identity.room.trim() && identity.uid.trim());
    const castVote: Gate = !hasActive
        ? {disabled: true, reason: '请先建立主题与活跃分支。'}
        : !voteOpen
            ? {disabled: true, reason: '请先开启投票轮。'}
            : voteEnded
                ? {disabled: true, reason: '本轮投票已截止，请先结算。'}
                : !identityReady
                    ? {disabled: true, reason: '平台、房间与可靠 UID 齐备才可计票。'}
                    : {disabled: false, reason: ''};
    const last = view?.last_failure ?? null;
    const quotaFallback: Gate = last === 'STORY_QUOTA_EXHAUSTED'
        ? {disabled: false, reason: ''}
        : {disabled: true, reason: '仅当上次生成因额度耗尽结束时可用。'};
    const generationFallback: Gate = last === 'STORY_GENERATION_FAILED'
        ? {disabled: false, reason: ''}
        : {disabled: true, reason: '仅当上次生成因生成失败结束时可用。'};
    return {beginVote, resolveVote, castVote, quotaFallback, generationFallback, voteOpen, voteEnded, voteRemainingSec};
}

/** Seconds until a pending human exception deadline; `0` once reached. */
export function pendingExceptionRemaining(deadlineAtMs: number | null | undefined, now: number): number | null {
    if (deadlineAtMs === null || deadlineAtMs === undefined) return null;
    return Math.max(0, Math.ceil((deadlineAtMs - now) / 1000));
}
