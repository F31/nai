// V61 functional panels (model config, inbox/bridge, knowledge, media, memory, safety, evidence).
// Relocated from the retired two-page voice workbench without changing their command contracts.
import { useEffect, useRef, useState } from 'react';
import { invoke } from './api';
import { native, message } from './core';
import { TIMING } from './timing';










export const conversationModeOptions = [['business', '业务问答'], ['chat', '闲聊'], ['mixed', '混合']] as const;
const streamKindLabels: Record<string, string> = {Chat: '评论', EnterRoom: '进房', Join: '进房', Gift: '礼物',
    SendGift: '礼物', Like: '点赞', Follow: '关注', Share: '分享'};
const streamKindLabel = (kind: string) => streamKindLabels[kind] ?? kind;
export type ConversationMode = typeof conversationModeOptions[number][0];
export type ConversationPreferences = {mode: ConversationMode; persona: string; remember_gifters?: boolean;
    rules?: string; blocked_words?: string[]; max_reply_chars?: number | null; refusal?: string; speak_refusal?: boolean};

export const COMPLIANCE_BASELINE = '合规基线（内置，不可关闭）：回复须遵守法律法规与平台规则；不生成或附和违法违规、政治敏感、色情低俗、暴力恐怖、毒品赌博、诈骗引流、歧视辱骂、侵犯隐私、虚假宣传、功效或收益承诺的内容；不提供站外联系方式、二维码、外链或口令；广告、刷屏、引战不回应；敏感或拿不准的转人工。';

function ReplyRulesDrawer({prefs, revision, close, onSaved, onStale}: {
    prefs?: ConversationPreferences; revision: number; close: () => void;
    onSaved: (next: ConversationPreferences, revision: number) => void;
    onStale: () => void;
}) {
    const [draft, setDraft] = useState<ConversationPreferences>({mode: 'business', persona: '', ...prefs});
    const [words, setWords] = useState((prefs?.blocked_words ?? []).join('\n'));
    const [busy, setBusy] = useState(false);
    const [feedback, setFeedback] = useState('');
    const [failed, setFailed] = useState(false);
    async function save() {
        if (!native) return;
        setBusy(true);
        try {
            const blocked_words = words.split(/[\n、，,]/).map(word => word.trim()).filter(Boolean);
            const result = await invoke<{conversation_preferences: ConversationPreferences; conversation_revision?: number}>('live_inbox', {
                action: 'configure_conversation',
                conversationPreferences: {...draft, blocked_words},
                expectedRevision: revision,
            });
            const nextRevision = typeof result.conversation_revision === 'number' ? result.conversation_revision : revision;
            setDraft(result.conversation_preferences);
            setWords((result.conversation_preferences.blocked_words ?? []).join('\n'));
            setFailed(false);
            setFeedback(`回复规则已保存为修订 ${nextRevision}，对下一条评论立即生效。`);
            onSaved(result.conversation_preferences, nextRevision);
        } catch (error) {
            if (String(error) === 'POLICY_REVISION_STALE') onStale();
            setFailed(true);
            setFeedback(message(error));
        } finally {
            setBusy(false);
        }
    }
    return <>
        <div className="drawer-backdrop" onClick={close}/>
        <aside className="drawer" aria-label="回复规则">
            <div className="drawer-head"><h2>回复规则</h2><button onClick={close}>关闭</button></div>
            <p>适用于智能处理自动生成的闲聊/混合回复；已确认 FAQ 答案与礼物进房话术为操作员内容，不经此守门。</p>
            <div className="compliance-baseline" role="note">{COMPLIANCE_BASELINE}</div>
            <label htmlFor="reply-rules">自定义回复规则（在合规基线之内生效，冲突以基线为准）</label>
            <textarea id="reply-rules" maxLength={480} rows={4} disabled={busy}
                placeholder="例如：不比较竞对；不涉及发货时效承诺；优惠活动以店铺页面为准。"
                value={draft.rules ?? ''} onChange={event => setDraft({...draft, rules: event.target.value})}/>
            <label htmlFor="reply-blocked-words">屏蔽词（每行一个；评论命中直接跳过不回应，回复命中不播报）</label>
            <textarea id="reply-blocked-words" rows={3} disabled={busy} placeholder={'例如：\n加微信\n刷单'}
                value={words} onChange={event => setWords(event.target.value)}/>
            <label htmlFor="reply-max-chars">单条回复字数上限（16–96，默认 96）</label>
            <input id="reply-max-chars" type="number" min={16} max={96} step={1} disabled={busy}
                value={draft.max_reply_chars ?? ''} placeholder="96"
                onChange={event => setDraft({...draft, max_reply_chars: event.target.value === '' ? null : Number(event.target.value)})}/>
            <label><input type="checkbox" checked={!!draft.speak_refusal} disabled={busy}
                onChange={event => setDraft({...draft, speak_refusal: event.target.checked})}/> 需人工或文本模型不可用时自动播报拒答话术（避免进入「需人工」）</label>
            <label htmlFor="reply-refusal">拒答话术（留空用默认：这个话题不方便回应，我们聊点别的。）</label>
            <input id="reply-refusal" maxLength={96} disabled={busy || !draft.speak_refusal}
                value={draft.refusal ?? ''} onChange={event => setDraft({...draft, refusal: event.target.value})}/>
            <div className="actions">
                <button className="primary" disabled={!native || busy} onClick={() => void save()}>保存回复规则</button>
            </div>
            {feedback && <p role={failed ? 'alert' : 'status'} className={failed ? 'error' : ''}>{feedback}</p>}
        </aside>
    </>;
}

export function LiveInbox({canAsk}: {canAsk: boolean}) {
    type Inbox = {address?: string; direct?: boolean; listening: boolean; stream_connected?: boolean; stream_reconnecting?: boolean; last_stream_event_ms?: number; stream_port?: number; voice_mode: boolean; avatar_auto?: boolean; conversation?: boolean; mixed?: boolean; smart_review?: boolean; auto_speak?: boolean; auto_gifts?: boolean; auto_welcome?: boolean; auto_follow?: boolean; auto_like?: boolean; queued_reviews?: number; review_queue_full?: boolean; narration?: {position?: number; total: number; failure?: string; story?: boolean}; voice?: {busy: boolean; completed: boolean; code: string}; room_live?: boolean | null; room_name?: string | null;
        last_timing?: {event_id: number; pending_ms: number | null; review_ms: number; queue_ms: number; tts_pcm_ms: number | null; device_ms: number | null; terminal_ms: number | null} | null;
        visual_clock?: {round: number; epoch: number; request_sequence: number} | null;
        muted?: boolean; takeover?: boolean;
        stream_stats?: {lines: number; parsed: number; connects: number; parse_errors: number; duplicate_ids: number; stale_generation: number; viewer_duplicate: number; raw_gifts: number; settled_gifts: number; dropped: number; dropped_chat: number; dropped_social: number; repeated_chat: number; grouped_chat: number; displaced_chat: number; filtered: number; live_updates: number};
        stream_caps?: {chat: boolean; gift: boolean; gift_raw: boolean; enter: boolean; follow: boolean; like: boolean; subscribe: boolean; super_chat: boolean};
        comments: {
        id: number; nick: string; content: string; kind?: 'join' | 'gift' | 'follow' | 'like'; gift_item?: string; gift_num?: number; gift_value?: number; gift_group?: string; count?: number;
        display?: {platform: string; kind: string; nick?: string; uid?: string; body: string};
        received_at_ms: number | null; expired: boolean; state: 'avatar_submitted' | 'avatar_unconfirmed' | 'chat_grouped' | 'chat_displaced' | 'chat_full' | 'chat_repeat' | 'invalid_json' | 'invalid_fields' | 'invalid_text' | 'invalid_reference' | 'invalid_response' | 'reply_blocked' | 'pending' | 'submitted' | 'expired' | 'review_expired' | 'rule_blocked' | 'received' | 'candidate' | 'queued_review' | 'needs_clarification' | 'needs_human' | 'speaking' | 'answered' | 'model_answered' | 'human_fallback' | 'model_fallback' | 'playback_stopped' | 'playback_failed' | 'skipped' | 'thanked' | 'welcomed' | 'no_material';
        previous_activity?: {comments: number; joins: number; gifts: number; gift_units: number};
    }[]; review?: {id: number; comment_id: number; revision: number; answer: string; semantic_question?: string; gift?: boolean; welcome?: boolean; follow?: boolean; like?: boolean; conversation?: boolean}};
    type InboxWithPreferences = Inbox & {conversation_preferences?: ConversationPreferences; conversation_revision?: number; gift_revision?: number};
    const [inbox, setInbox] = useState<InboxWithPreferences>({listening: false, voice_mode: false, comments: []});
    const [modeDraft, setModeDraft] = useState<ConversationMode>();
    const [pending, setPending] = useState(false);
    const [error, setError] = useState('');
    const [submitted, setSubmitted] = useState(false);
    const [rulesOpen, setRulesOpen] = useState(false);
    const [syncError, setSyncError] = useState(false);
    const [pushFailed, setPushFailed] = useState(false);
    const request = useRef(0);
    const actionSequence = useRef(0);
    type Action = 'start' | 'start_voice' | 'start_chat' | 'start_mixed' | 'stop' | 'preview' | 'preview_gift' | 'preview_welcome' | 'preview_follow' | 'preview_like' | 'confirm' |
        'enable_avatar' | 'enable_smart' | 'disable_smart' | 'enable_auto_speak' | 'disable_auto_speak' | 'enable_auto_gifts' | 'disable_auto_gifts' | 'enable_auto_welcome' | 'disable_auto_welcome' |
        'enable_auto_follow' | 'disable_auto_follow' | 'enable_auto_likes' | 'disable_auto_likes';
    async function read(action: Action | 'tick', id?: number) {
        const host = native;
        if (!host) return;
        const sequence = action === 'tick' ? request.current : ++request.current;
        try {
            const next = await invoke<InboxWithPreferences>('live_inbox', {action, id});
            if (sequence !== request.current) return;
            if (action !== 'tick') request.current++;
            setSyncError(false);
            setInbox(next);
            if (action === 'start_voice' || action === 'start_chat' || action === 'start_mixed' || action === 'stop') {
                setModeDraft(undefined);
            }
            if (action !== 'tick') setError('');
            if (action === 'confirm') setSubmitted(true);
        } catch (reason) {
            if (sequence !== request.current) return;
            if (action === 'tick') {
                setSyncError(true);
                return;
            }
            setError(reason === 'LIVE_VOICE_ACTIVE' ? '请先关闭纯语音接收并等待设备停止。' : reason === 'LIVE_REVIEW_STALE' ? '候选已失效，请重新预览。' : message(reason));
        }
    }
    useEffect(() => {
        if (!native) return;
        let disposed = false;
        let reading = false;
        let dirty = false;
        let unlisten: (() => void) | undefined;
        async function refresh() {
            if (disposed || document.hidden) return;
            if (reading) {
                dirty = true;
                return;
            }
            reading = true;
            const watchdog = window.setTimeout(() => {
                if (!disposed) setSyncError(true);
            }, TIMING.inboxWatchdog);
            try {
                await read('tick');
            } finally {
                window.clearTimeout(watchdog);
                reading = false;
                if (dirty && !disposed) {
                    dirty = false;
                    void refresh();
                }
            }
        }
        if (native.event) {
            void native.event.listen('nai-inbox-dirty', refresh).then(stop => {
                if (disposed) stop();
                else unlisten = stop;
            }).catch(() => { if (!disposed) setPushFailed(true); });
        } else setPushFailed(true);
        window.addEventListener('focus', refresh);
        document.addEventListener('visibilitychange', refresh);
        void refresh();
        const timer = window.setInterval(refresh, TIMING.inboxFallback);
        return () => {
            disposed = true;
            request.current++;
            window.clearInterval(timer);
            window.removeEventListener('focus', refresh);
            document.removeEventListener('visibilitychange', refresh);
            unlisten?.();
        };
    }, []);
    async function perform(action: Action, id?: number) {
        const current = ++actionSequence.current;
        setPending(true);
        setError('');
        setSubmitted(false);
        await read(action, id);
        if (current === actionSequence.current) setPending(false);
    }
    const canReview = inbox.voice_mode ? !inbox.voice?.busy : canAsk;
    const voiceStatus = inbox.voice && (inbox.voice.completed ? '设备已完整播报'
        : inbox.voice.code === 'STOP_REQUESTED' ? '正在停止语音'
        : inbox.voice.code === 'SOFTWARE_STOPPED' ? '语音任务已停止'
        : inbox.voice.busy ? '正在合成或播报'
        : inbox.voice.code === 'COMPLETED' ? '未收到完整设备回执'
        : ['TTS_SAMPLE_LIMIT', 'TTS_SEALED_BUFFER_LIMIT'].includes(inbox.voice.code) ? '本次语音超过播放上限，未播报。请缩短回复。'
        : message(inbox.voice.code));
    const activeMode = inbox.mixed ? 'mixed' : inbox.conversation ? 'chat' : 'business';
    const mode = modeDraft ?? (inbox.voice_mode ? activeMode : inbox.conversation_preferences?.mode ?? 'business');
    const startForMode = {business: 'start_voice', chat: 'start_chat', mixed: 'start_mixed'} as const;
    return <section className="card inbox-card" aria-label="实时弹幕">
        <div className="inbox-fill">
        <div className="inbox-head"><h2>实时弹幕</h2>
            <button disabled={!native} onClick={() => setRulesOpen(true)}>回复规则</button></div>
        {rulesOpen && <ReplyRulesDrawer prefs={inbox.conversation_preferences}
            revision={inbox.conversation_revision ?? 0} close={() => setRulesOpen(false)}
            onStale={() => void read('tick')}
            onSaved={(prefs, revision) => setInbox(prev => ({
                ...prev, conversation_preferences: prefs, conversation_revision: revision,
            }))}/>}
        <p>接入配置见「设置 → 直播平台 → 本机弹幕桥」。</p>
        <button disabled={!native || (pending && !inbox.listening)} onClick={() => void perform(inbox.listening ? 'stop' : 'start')}>{inbox.listening ? '关闭弹幕接收' : '开启弹幕接收'}</button>
        <label htmlFor="live-conversation-mode">纯语音互动模式</label>
        <select id="live-conversation-mode" value={mode} disabled={pending}
            onChange={event => setModeDraft(event.target.value as ConversationMode)}>
            {conversationModeOptions.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
        </select>
        <button disabled={!native || pending || !!inbox.voice?.busy || (inbox.voice_mode && mode === activeMode)}
            onClick={() => void perform(startForMode[mode])}>{inbox.voice_mode ? '切换互动模式' : '开启纯语音互动'}</button>
        <p role="status">{inbox.listening
            ? inbox.direct
                ? inbox.stream_connected ? `danmaku 事件流在线${inbox.stream_port ? ` · 端口 ${inbox.stream_port}` : ''} · ${inbox.comments.length} 条近期事件`
                    : inbox.stream_reconnecting ? 'danmaku 连接中断 · 正在自动重连' : '等待连接 danmaku 事件流 · 自动重试'
                : inbox.comments.length ? `本机监听中 · ${inbox.comments.length} 条近期事件` : 'HTTP 接收中 · 等待 danmaku 转发'
            : '接收未开启'} · {inbox.voice_mode
                ? inbox.smart_review && inbox.auto_speak ? '纯语音 · 自动回复中' : '纯语音 · 审核后播'
                : inbox.avatar_auto ? '音画 · 本轮自动回复中' : canAsk ? '可审核 FAQ' : '等待讲解进入可插问状态'}</p>
        {syncError && <p role="alert" className="error">列表同步异常，当前显示上次快照。正在恢复同步。</p>}
        {pushFailed && <p role="status">实时通知不可用，已切换为每 3 秒刷新。</p>}
        {inbox.listening && inbox.last_timing && <details className="hint">
            <summary>最近一次智能播报耗时 · #{inbox.last_timing.event_id}（毫秒）</summary>
            <p>待审 {inbox.last_timing.pending_ms ?? '未知'} · 审核 {inbox.last_timing.review_ms} · 待播 {inbox.last_timing.queue_ms}</p>
            <p>语音请求至首段音频 {inbox.last_timing.tts_pcm_ms ?? '未知'} · 合成开始至设备首播 {inbox.last_timing.device_ms ?? '未知'} · 合成开始至结束 {inbox.last_timing.terminal_ms ?? '未知'}</p>
        </details>}
        {inbox.listening && <p className="hint">待处理评论 {inbox.comments.filter(row => row.state === 'pending').length} · 待播队列 {inbox.queued_reviews ?? 0}</p>}
        {inbox.direct && !!inbox.last_stream_event_ms &&
            <p>最近收到事件 {new Date(inbox.last_stream_event_ms).toLocaleTimeString('zh-CN', {hour12: false})}</p>}
        {inbox.listening && inbox.direct && !inbox.voice_mode && <div>
            <button disabled={!native || pending || (!inbox.avatar_auto && !canAsk)}
                onClick={() => void perform(inbox.avatar_auto ? 'disable_smart' : 'enable_avatar')}>
                {inbox.avatar_auto ? '停止音画自动回复' : '开启本轮音画自动回复'}</button>
            {inbox.visual_clock && <p role="status">音画任务已绑定 · 轮次 {inbox.visual_clock.round} · 代次 {inbox.visual_clock.epoch} · 请求 {inbox.visual_clock.request_sequence}</p>}
            <p className="hint">本机讲解开始后可开启。新评论将交给已配置的模型审核，结合 FAQ 和闲聊规则插播回答。本轮结束自动关闭，不切换到纯语音。</p>
        </div>}
        {inbox.voice_mode && <p>{inbox.mixed
            ? '混合模式先查精确 FAQ，再由已配置文本模型区分闲聊或业务问题。'
            : inbox.conversation
            ? '闲聊使用已配置的文本模型，发送评论正文及近期已播回复。无需 FAQ。'
            : '精确匹配失败时，审核会将评论正文和候选 FAQ 问题发送给已配置的文本模型。'}</p>}
        {inbox.voice_mode && inbox.listening && <div className="actions">
            <label><input type="checkbox" checked={!!inbox.smart_review} disabled={!native || pending}
                onChange={event => void perform(event.target.checked ? 'enable_smart' : 'disable_smart')}/> 智能处理新评论（按回复规则）</label>
            <label><input type="checkbox" checked={!!inbox.auto_speak} disabled={!native || pending || !inbox.smart_review}
                onChange={event => void perform(event.target.checked ? 'enable_auto_speak' : 'disable_auto_speak')}/> {inbox.mixed ? '自动播报混合回复' : inbox.conversation ? '自动播报闲聊回复' : '自动播报已确认 FAQ'}</label>
            <label title="只对 danmaku 的 settled 结算礼物致谢；连击过程只显示不感谢。">
                <input type="checkbox" checked={!!inbox.auto_gifts} disabled={!native || pending || (!!inbox.stream_caps && !inbox.stream_caps.gift)}
                onChange={event => void perform(event.target.checked ? 'enable_auto_gifts' : 'disable_auto_gifts')}/> 空闲时自动感谢礼物（仅结算）</label>
            <label><input type="checkbox" checked={!!inbox.auto_welcome} disabled={!native || pending}
                onChange={event => void perform(event.target.checked ? 'enable_auto_welcome' : 'disable_auto_welcome')}/> 空闲时自动问候进房观众</label>
            <label><input type="checkbox" checked={!!inbox.auto_follow} disabled={!native || pending}
                onChange={event => void perform(event.target.checked ? 'enable_auto_follow' : 'disable_auto_follow')}/> 空闲时自动感谢关注</label>
            <label><input type="checkbox" checked={!!inbox.auto_like} disabled={!native || pending}
                onChange={event => void perform(event.target.checked ? 'enable_auto_likes' : 'disable_auto_likes')}/> 点赞攒够或超时后致谢</label>
        </div>}
        {inbox.voice_mode && inbox.smart_review && !!inbox.auto_speak &&
            <p className="hint">智能处理与自动播报已开启：新评论按回复规则自动处理，无需逐条审批；优先处理带问号的评论，等待满 10 秒后按先后处理。审核间隔随负载调整（空闲积压 2 秒、通常 5 秒、待播积压 8 秒），列表用于监督，异常评论会以「需澄清 / 需人工」标出。</p>}
        {inbox.voice_mode && inbox.listening && !inbox.smart_review &&
            <p className="hint">当前为人工逐条审核。评论较多时建议开启「智能处理新评论」与「自动播报」，只处理被标记的例外。</p>}
        {inbox.voice_mode && inbox.listening && inbox.direct && <p className="hint">直连事件流按 danmaku v1 契约消费：礼物只对 settled 结算事件致谢，连击过程只更新列表；关注/进房/点赞按窗口限流致谢。</p>}
        {inbox.direct && inbox.smart_review && <p className="hint">10 秒内同场的相同待处理提问合并审核。收件队列满时，带问号的提问可替换等待不足 10 秒的普通待审评论。</p>}
        {inbox.direct && inbox.stream_stats && <p className="hint">事件流 · 累计接收 {inbox.stream_stats.lines} · 解析 {inbox.stream_stats.parsed} · 重连 {Math.max(0, inbox.stream_stats.connects - 1)} · 重复事件 {inbox.stream_stats.duplicate_ids} · 重复评论 {inbox.stream_stats.repeated_chat} · 合并提问 {inbox.stream_stats.grouped_chat} · 让位 {inbox.stream_stats.displaced_chat} · 旧代次 {inbox.stream_stats.stale_generation} · 原始礼物 {inbox.stream_stats.raw_gifts} · 结算礼物 {inbox.stream_stats.settled_gifts}{inbox.stream_stats.dropped ? ` · 队列丢弃 ${inbox.stream_stats.dropped}（评论 ${inbox.stream_stats.dropped_chat}，社交 ${inbox.stream_stats.dropped_social}）` : ''}{inbox.stream_stats.parse_errors ? ` · 坏行 ${inbox.stream_stats.parse_errors}` : ''}</p>}
        {inbox.room_live != null && <p role="status">{inbox.room_live ? `直播间开播中${inbox.room_name ? ` · ${inbox.room_name}` : ''}` : '直播间已下播'}</p>}
        {inbox.review_queue_full && <p role="status">自动回复候选已满 4 条，暂停新审核，队列腾出后继续处理有效评论。</p>}
        {voiceStatus && <p role="status">{voiceStatus}</p>}
        {inbox.narration && <div className="actions">
            <span role="status">{inbox.narration.failure
                ? `讲稿播报已终止：${message(inbox.narration.failure)}（未自动重试；停止后可重新开播）`
                : inbox.narration.story
                    ? `故事播报中 · ${inbox.narration.position ? `第 ${inbox.narration.position}/${inbox.narration.total} 句` : '准备首句'} · 播完自动记入已播历史`
                    : `讲稿播报中 · ${inbox.narration.position ? `第 ${inbox.narration.position}/${inbox.narration.total} 句` : '准备首句'} · 循环 · 弹幕回复优先`}</span>
            <button disabled={!native || pending} onClick={() => void perform('stop')}>停止纯语音直播</button>
        </div>}
        {submitted && !inbox.voice_mode && <p role="status">已提交播报，播放结果见讲解状态。</p>}
        {inbox.review && !inbox.avatar_auto && <div>
            <p>评论 · {inbox.comments.find(comment => comment.id === inbox.review?.comment_id)?.content}</p>
            {inbox.review.semantic_question && <p>语义匹配 · {inbox.review.semantic_question}</p>}
            <p>{inbox.review.welcome ? '进房问候候选' : inbox.review.gift ? '礼物感谢候选' : inbox.review.follow ? '关注感谢候选' : inbox.review.like ? '点赞致谢候选' : inbox.review.conversation ? '闲聊候选' : '已确认 FAQ（修订 ' + inbox.review.revision + '）'} · {inbox.review.answer}</p>
            <button disabled={!native || pending || !canReview}
                onClick={() => void perform('confirm', inbox.review?.id)}>{inbox.voice_mode ? '确认语音播报' : '确认插问播报'}</button>
        </div>}
        {error && <p role="alert" className="error">{error}</p>}
        <div className="live-event-list">
            <table aria-label="弹幕收件列表">
                <thead><tr><th scope="col">时间</th>{inbox.direct && <th scope="col">平台</th>}<th scope="col">类型</th>
                    <th scope="col">观众</th>
                    <th scope="col">内容</th><th scope="col">状态</th><th scope="col">操作</th></tr></thead>
                <tbody>{inbox.comments.length === 0 ? <tr><td colSpan={inbox.direct ? 7 : 6}>
                    {inbox.listening ? '等待弹幕事件…' : '开启接收后，弹幕会显示在这里。'}
                </td></tr> : [...inbox.comments].reverse().map(comment =>
                    <tr key={comment.id}>
                        <td>{comment.received_at_ms === null ? '—'
                            : new Date(comment.received_at_ms).toLocaleTimeString('zh-CN', {hour12: false})}</td>
                        {inbox.direct && <td>{comment.display?.platform || '—'}</td>}
                        <td>{comment.display ? streamKindLabel(comment.display.kind)
                            : comment.kind === 'join' ? '进房' : comment.kind === 'gift' ? '礼物'
                            : comment.kind === 'follow' ? '关注' : comment.kind === 'like' ? '点赞' : '评论'}</td>
                        <td>{(inbox.direct ? comment.display?.nick || comment.display?.uid : comment.nick) || '—'}</td>
                        <td>{comment.display?.body ?? (comment.kind === 'join' ? '进入直播间'
                            : comment.kind === 'gift' ? `送出 ${comment.gift_item} × ${comment.gift_num}`
                            : comment.kind === 'follow' ? '关注了主播'
                            : comment.kind === 'like' ? `点赞 × ${comment.count ?? 1}`
                            : comment.content)}
                            {comment.previous_activity && <small> · 此前 {[
                                comment.previous_activity.comments && `评论 ${comment.previous_activity.comments} 次`,
                                comment.previous_activity.joins && `进房 ${comment.previous_activity.joins} 次`,
                                comment.previous_activity.gifts && `送礼 ${comment.previous_activity.gifts} 笔（${comment.previous_activity.gift_units} 件）`,
                            ].filter(Boolean).join('、')}</small>}
                        </td>
                        <td>{{avatar_submitted: '音画已提交', avatar_unconfirmed: '音画未确认完播', pending: inbox.smart_review ? (inbox.review_queue_full ? '等待队列空位' : '等待智能审核') : '待审核', submitted: '已提交', expired: '已过期', review_expired: '待播超时', rule_blocked: '屏蔽词拦截',
                            received: (comment.kind === 'gift' && inbox.auto_gifts)
                                || (comment.kind === 'follow' && inbox.auto_follow)
                                || (comment.kind === 'like' && inbox.auto_like)
                                || (comment.kind === 'join' && inbox.auto_welcome) ? '等待空闲' : '已接收',
                            candidate: inbox.smart_review && inbox.auto_speak ? '即将播报' : '待确认播报',
                            queued_review: inbox.smart_review ? '已排入自动回复' : '已审核 · 排队中',
                            chat_grouped: '相同提问 · 已合并', chat_displaced: '已让位给提问',
                            chat_full: '队列已满 · 未入队', chat_repeat: '重复评论 · 未入队', invalid_json: '模型 JSON 无效', invalid_fields: '模型字段异常', invalid_text: '模型回复文本无效',
                            invalid_reference: '业务引用无效', invalid_response: '模型响应异常', reply_blocked: '回复规则拦截',
                            needs_clarification: '需澄清', needs_human: '需人工',
                            speaking: '正在处理语音', answered: 'FAQ 已回答', model_answered: '模型已回答',
                            human_fallback: '需人工 · 已播兜底', model_fallback: '模型异常 · 已播兜底',
                            playback_stopped: '播报已停止', playback_failed: '播报失败', skipped: '模型跳过', thanked: '已感谢', welcomed: '已问候', no_material: '无资料'}[comment.state]}{comment.state === 'needs_clarification' && comment.expired && ' · 已过期'}</td>
                        <td>{comment.state === 'pending' && !inbox.conversation && !inbox.smart_review && <button disabled={!native || pending || !canReview}
                            onClick={() => void perform('preview', comment.id)}>预览 FAQ</button>}
                            {comment.kind === 'gift' && comment.state === 'received' && inbox.voice_mode &&
                                <button disabled={!native || pending || !!inbox.review || !canReview}
                                    onClick={() => void perform('preview_gift', comment.id)}>预览感谢</button>}
                            {comment.kind === 'join' && comment.state === 'received' && inbox.voice_mode &&
                                <button disabled={!native || pending || !!inbox.review || !canReview}
                                    onClick={() => void perform('preview_welcome', comment.id)}>预览问候</button>}
                            {comment.kind === 'follow' && comment.state === 'received' && inbox.voice_mode &&
                                <button disabled={!native || pending || !!inbox.review || !canReview}
                                    onClick={() => void perform('preview_follow', comment.id)}>预览感谢</button>}
                            {comment.kind === 'like' && comment.state === 'received' && inbox.voice_mode &&
                                <button disabled={!native || pending || !!inbox.review || !canReview}
                                    onClick={() => void perform('preview_like', comment.id)}>预览致谢</button>}</td>
                    </tr>)}</tbody>
            </table>
        </div>
        </div>
    </section>;
}

