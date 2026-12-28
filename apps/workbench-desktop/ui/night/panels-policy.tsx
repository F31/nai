import { COMPLIANCE_BASELINE, conversationModeOptions } from './panels-inbox';
import type { ConversationMode, ConversationPreferences } from './panels-inbox';
// V61 functional panels (model config, inbox/bridge, knowledge, media, memory, safety, evidence).
// Relocated from the retired two-page voice workbench without changing their command contracts.
import { useEffect, useState } from 'react';
import { invoke } from './api';
import { native, message } from './core';
import { useDraftGuard } from './guard';
import { diffGift, diffPrefs } from './policy-trial-model';
import { GIFT_TRIAL_KINDS, trialGiftDraft, validateGiftPolicy } from './gift-trial-model';
import type { GiftPolicyLike, GiftTrialKind } from './gift-trial-model';
import { splitBlockedWords, trialPersonaDraft, validatePersonaDraft } from './persona-trial-model';
import type { PersonaTrialResult } from './persona-trial-model';





export function ConversationSettings() {
    const [prefs, setPrefs] = useState<ConversationPreferences>();
    const [baseline, setBaseline] = useState<ConversationPreferences>();
    const [words, setWords] = useState('');
    const [revision, setRevision] = useState(0);
    const [busy, setBusy] = useState(false);
    const [feedback, setFeedback] = useState('');
    const [failed, setFailed] = useState(false);
    const [trialComment, setTrialComment] = useState('你好，今天播什么？');
    const [trialReply, setTrialReply] = useState('');
    const [trial, setTrial] = useState<PersonaTrialResult>();
    async function update(saveFlag: boolean): Promise<{ok: boolean; error?: string}> {
        if (!native || (saveFlag && !prefs)) return {ok: false, error: '当前不可保存，请稍后重试。'};
        setBusy(true);
        try {
            const result = await invoke<{conversation_preferences: ConversationPreferences; conversation_revision?: number}>('live_inbox', {
                action: saveFlag ? 'configure_conversation' : 'status',
                conversationPreferences: saveFlag && prefs ? {...prefs, blocked_words: splitBlockedWords(words)} : undefined,
                expectedRevision: saveFlag ? revision : undefined,
            });
            const nextRevision = typeof result.conversation_revision === 'number' ? result.conversation_revision : revision;
            setPrefs(result.conversation_preferences);
            setWords((result.conversation_preferences.blocked_words ?? []).join('\n'));
            setBaseline(result.conversation_preferences);
            setRevision(nextRevision);
            setFailed(false);
            setFeedback(saveFlag ? `互动设置已保存为修订 ${nextRevision}。生效点：下一次回复判定起。` : '');
            return {ok: true};
        } catch (error) {
            const text = message(error);
            if (saveFlag && String(error) === 'POLICY_REVISION_STALE') {
                // Stale drafts never overwrite the newer value: reload the applied
                // baseline + revision, keep the operator's draft for re-confirmation.
                try {
                    const latest = await invoke<{conversation_preferences: ConversationPreferences; conversation_revision?: number}>('live_inbox', {action: 'status'});
                    setBaseline(latest.conversation_preferences);
                    if (typeof latest.conversation_revision === 'number') setRevision(latest.conversation_revision);
                } catch { /* keep the current baseline; the guard still refuses to leave */ }
            }
            setFailed(true);
            setFeedback(text);
            return {ok: false, error: text};
        } finally {
            setBusy(false);
        }
    }
    const draftPrefs = prefs ? {...prefs, blocked_words: splitBlockedWords(words)} : undefined;
    const dirty = !!draftPrefs && !!baseline && JSON.stringify(draftPrefs) !== JSON.stringify(baseline);
    const changes = draftPrefs && baseline ? diffPrefs(baseline, draftPrefs) : [];
    const trialDraft = {
        mode: prefs?.mode ?? 'mixed',
        persona: prefs?.persona ?? '',
        rules: prefs?.rules ?? '',
        blockedWords: words,
        maxReplyChars: prefs?.max_reply_chars ?? null,
        refusal: prefs?.refusal ?? '',
        speakRefusal: prefs?.speak_refusal !== false,
    };
    const draftProblems = prefs ? validatePersonaDraft(trialDraft) : [];
    // Any draft or trial-input edit invalidates the previous trial output.
    useEffect(() => { setTrial(undefined); }, [prefs, words, trialComment, trialReply]);
    function runTrial() {
        if (!prefs || draftProblems.length > 0 || !trialComment.trim()) return;
        setTrial(trialPersonaDraft(trialDraft, trialComment, trialReply));
    }
    useDraftGuard('评论互动设置', dirty, () => update(true));
    useEffect(() => { void update(false); }, []);
    return <section className="card" aria-label="评论互动">
        <h2>评论互动</h2>
        <label htmlFor="conversation-default">默认纯语音互动模式</label>
        <select id="conversation-default" value={prefs?.mode ?? 'mixed'} disabled={!prefs || busy}
            onChange={event => prefs && setPrefs({...prefs, mode: event.target.value as ConversationMode})}>
            {conversationModeOptions.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
        </select>
        <p>业务问答只回答已发布 FAQ；混合先查 FAQ，未命中由文本模型按回复规则回答；闲聊不使用 FAQ。默认混合。</p>
        <label htmlFor="conversation-persona">主播表达风格</label>
        <textarea id="conversation-persona" maxLength={240} value={prefs?.persona ?? ''} disabled={!prefs || busy}
            placeholder="例如：用简短、友好的口语回应，尽量不用重复称呼。"
            onChange={event => prefs && setPrefs({...prefs, persona: event.target.value})}/>
        <p>用于闲聊及混合模式的闲聊回复。直播中修改风格后，请重新开启智能处理。</p>
        <label htmlFor="conversation-rules">自定义回复规则（在合规基线之内生效，冲突以基线为准）</label>
        <textarea id="conversation-rules" maxLength={480} rows={3} value={prefs?.rules ?? ''} disabled={!prefs || busy}
            placeholder="例如：不比较竞对；不涉及发货时效承诺；优惠活动以店铺页面为准。"
            onChange={event => prefs && setPrefs({...prefs, rules: event.target.value})}/>
        <div className="compliance-baseline" role="note">{COMPLIANCE_BASELINE}</div>
        <label htmlFor="conversation-blocked-words">屏蔽词（每行一个；评论命中直接跳过不回应，回复命中不播报）</label>
        <textarea id="conversation-blocked-words" rows={2} value={words} disabled={!prefs || busy}
            placeholder={'例如：\n加微信\n刷单'}
            onChange={event => setWords(event.target.value)}/>
        <label htmlFor="conversation-max-chars">单条回复字数上限（16–96，默认 96）</label>
        <input id="conversation-max-chars" type="number" min={16} max={96} step={1} disabled={!prefs || busy}
            value={prefs?.max_reply_chars ?? ''} placeholder="96"
            onChange={event => prefs && setPrefs({...prefs, max_reply_chars: event.target.value === '' ? null : Number(event.target.value)})}/>
        <label><input type="checkbox" checked={prefs?.speak_refusal !== false} disabled={!prefs || busy}
            onChange={event => prefs && setPrefs({...prefs, speak_refusal: event.target.checked})}/> 需人工或文本模型不可用时自动播报拒答话术（避免进入「需人工」）</label>
        <label htmlFor="conversation-refusal">拒答话术（留空用默认：这个话题不方便回应，我们聊点别的。）</label>
        <input id="conversation-refusal" maxLength={96} disabled={!prefs || busy || prefs.speak_refusal === false}
            value={prefs?.refusal ?? ''} onChange={event => prefs && setPrefs({...prefs, refusal: event.target.value})}/>
        <label><input type="checkbox" checked={!!prefs?.remember_gifters} disabled={!prefs || busy}
            onChange={event => prefs && setPrefs({...prefs, remember_gifters: event.target.checked})}/>
            跨场记住送礼互动，用于同一房间的回访问候</label>
        <p>只记录伪名标识和最近结算时间，有效期 30 天，最多 256 位观众。</p>
        {changes.length > 0 && <div className="policy-diff" aria-label="待应用修改">
            <p>待应用修改 {changes.length} 项（修订 {revision} → {revision + 1}；保存后立即替换本场已应用设置）：</p>
            <ul>{changes.map(change => <li key={change.label}><b>{change.label}</b>：{change.before} → {change.after}</li>)}</ul>
        </div>}
        {prefs && <div className="policy-draft" aria-label="角色试读草稿">
            <label htmlFor="persona-trial-comment">试读草稿：模拟观众评论</label>
            <textarea id="persona-trial-comment" rows={2} maxLength={256} value={trialComment} disabled={busy}
                onChange={event => setTrialComment(event.target.value)}/>
            <label htmlFor="persona-trial-reply">模拟模型回复（可选，用于检查出口守门）</label>
            <textarea id="persona-trial-reply" rows={2} maxLength={256} value={trialReply} disabled={busy}
                placeholder="留空则只检查评论准入与分流走向"
                onChange={event => setTrialReply(event.target.value)}/>
            {draftProblems.length > 0 && <div className="policy-diff" role="alert" aria-label="角色试读校验">
                <p>当前草稿有 {draftProblems.length} 项校验问题（保存将被拒绝，请先修正）：</p>
                <ul>{draftProblems.map((problem, index) => <li key={index}>{problem}</li>)}</ul>
            </div>}
            {!trialComment.trim() && <p className="hint">请先填写模拟评论后再试读。</p>}
            <div className="actions">
                <button type="button" id="persona-trial-run" disabled={busy || draftProblems.length > 0 || !trialComment.trim()}
                    onClick={() => runTrial()}>试读当前草稿</button>
            </div>
            <p className="hint">按当前草稿试读一条模拟评论（可附模拟模型回复）：只检查确定性规则——屏蔽词（禁区）、回复字数上限、拒答与分流走向；不调用模型、不保存、不播报、不修改已应用修订 {revision}。回复风格只影响称呼、语气与措辞，回复规则仅在合规基线与分流规则之内生效，冲突以基线为准；实际回复文本由文本模型在判定时生成。</p>
            {trial && <div className="note" role="status" aria-label="角色试读结果">
                <p><b>试读结论：</b>{trial.headline}</p>
                {trial.details.map((line, index) => <p key={index}>{line}</p>)}
                <p><b>分流走向：</b>{trial.route}</p>
                <p><b>拒答与兜底：</b>{trial.refusal}</p>
                <p>草稿尚未生效：仅为试读，不保存、不播报、不修改已应用修订 {revision}。</p>
            </div>}
        </div>}
        <p className="hint">当前已应用修订 {revision}；保存后立即应用为修订 {revision + 1}，生效点：下一次回复判定起（不中断当前在途播放）。撤权、静音与停止立即生效。语音互动会话中修改默认模式自下一次回复判定起生效，已判定候选与在途播报保持不变；音画自动回复沿用混合路由。语音互动中修改主播表达风格会停用智能处理并清空最近聊天，需重新开启智能处理。</p>
        <button type="button" disabled={!prefs || busy} onClick={() => void update(true)}>保存评论互动设置</button>
        {feedback && <p role={failed ? 'alert' : 'status'}>{feedback}</p>}
    </section>;
}

export function GiftThanksSettings() {
    type Policy = {priority_gifts: string[]; ordinary: string; priority: string; merge_secs: number; merged: string; welcome: string; welcome_secs: number;
        follow: string; follow_secs: number; like: string; like_min: number; like_secs: number};
    const [policy, setPolicy] = useState<Policy>();
    const [labels, setLabels] = useState('');
    const [baseline, setBaseline] = useState<{policy: Policy; labels: string}>();
    const [revision, setRevision] = useState(0);
    const [busy, setBusy] = useState(false);
    const [feedback, setFeedback] = useState('');
    const [failed, setFailed] = useState(false);
    const [trialKind, setTrialKind] = useState<GiftTrialKind>('gift');
    const [trialNick, setTrialNick] = useState('观众');
    const [trialItem, setTrialItem] = useState('鲜花');
    const [trialCount, setTrialCount] = useState('1');
    const [trial, setTrial] = useState<{rule: string; text: string; note?: string}>();
    const [trialError, setTrialError] = useState('');

    async function update(saveFlag: boolean): Promise<{ok: boolean; error?: string}> {
        if (!native || (saveFlag && !policy)) return {ok: false, error: '当前不可保存，请稍后重试。'};
        setBusy(true);
        try {
            const result = await invoke<{gift_policy: Policy; gift_revision?: number}>('live_inbox', {
                action: saveFlag ? 'configure_gifts' : 'status',
                giftPolicy: saveFlag ? {...policy, priority_gifts: [...new Set(labels.split(/[、，,\n]/).map(label => label.trim()).filter(Boolean))]} : undefined,
                expectedRevision: saveFlag ? revision : undefined,
            });
            const nextLabels = result.gift_policy.priority_gifts.join('、');
            const nextRevision = typeof result.gift_revision === 'number' ? result.gift_revision : revision;
            setPolicy(result.gift_policy);
            setLabels(nextLabels);
            setBaseline({policy: result.gift_policy, labels: nextLabels});
            setRevision(nextRevision);
            setFailed(false);
            setFeedback(saveFlag ? `感谢策略已保存为修订 ${nextRevision}。生效点：下一次致谢判定起。` : '');
            return {ok: true};
        } catch (error) {
            const text = message(error);
            if (saveFlag && String(error) === 'POLICY_REVISION_STALE') {
                // Keep the draft; load the newly applied baseline so the operator
                // can review the remaining diff before saving again.
                try {
                    const latest = await invoke<{gift_policy: Policy; gift_revision?: number}>('live_inbox', {action: 'status'});
                    const latestLabels = latest.gift_policy.priority_gifts.join('、');
                    setBaseline({policy: latest.gift_policy, labels: latestLabels});
                    if (typeof latest.gift_revision === 'number') setRevision(latest.gift_revision);
                } catch { /* keep the current baseline; the guard still refuses to leave */ }
            }
            setFailed(true);
            setFeedback(text);
            return {ok: false, error: text};
        } finally {
            setBusy(false);
        }
    }

    const dirty = !!policy && !!baseline && (labels !== baseline.labels || JSON.stringify(policy) !== JSON.stringify(baseline.policy));
    const changes = policy && baseline ? diffGift(baseline.policy, baseline.labels, policy, labels) : [];
    const problems = policy ? validateGiftPolicy(policy as GiftPolicyLike, labels) : [];
    const trialCountLabel = GIFT_TRIAL_KINDS.find(kind => kind.value === trialKind)?.countLabel ?? '数量';
    // Any draft or trial-input edit invalidates the previous trial output.
    useEffect(() => { setTrial(undefined); setTrialError(''); }, [policy, labels, trialKind, trialNick, trialItem, trialCount]);
    function runTrial() {
        if (!policy || problems.length > 0) return;
        const result = trialGiftDraft(policy as GiftPolicyLike, labels, {
            kind: trialKind, nick: trialNick, item: trialItem, count: Number(trialCount),
        });
        if (result.ok) {
            setTrial({rule: result.rule, text: result.text, note: result.note});
            setTrialError('');
        } else {
            setTrial(undefined);
            setTrialError(result.error);
        }
    }
    useDraftGuard('互动致谢策略', dirty, () => update(true));
    useEffect(() => { void update(false); }, []);
    return <section className="card" aria-label="互动致谢">
        <h2>互动致谢</h2>
        <p>纯语音直播收到结算礼物、关注、进房或点赞时，可在列表预览并确认，或开启空闲自动致谢。话术可使用 {'{昵称}'}、{'{礼物}'}、{'{数量}'}。</p>
        <label htmlFor="gift-priority-names">重点礼物名称</label>
        <input id="gift-priority-names" maxLength={528} placeholder="用顿号分隔" value={labels}
            disabled={busy || !policy} onChange={event => setLabels(event.target.value)}/>
        <label htmlFor="gift-ordinary-text">普通礼物话术</label>
        <input id="gift-ordinary-text" maxLength={96} value={policy?.ordinary ?? ''} disabled={busy || !policy}
            onChange={event => policy && setPolicy({...policy, ordinary: event.target.value})}/>
        <label htmlFor="gift-priority-text">重点礼物话术</label>
        <input id="gift-priority-text" maxLength={96} value={policy?.priority ?? ''} disabled={busy || !policy}
            onChange={event => policy && setPolicy({...policy, priority: event.target.value})}/>
        <label htmlFor="gift-merge-window">普通礼物合并窗口（秒，0 为关闭）</label>
        <input id="gift-merge-window" type="number" min={0} max={10} step={1} value={policy?.merge_secs ?? ''}
            disabled={busy || !policy} onChange={event => policy && setPolicy({...policy, merge_secs: Number(event.target.value)})}/>
        <label htmlFor="gift-merged-text">普通礼物合并话术</label>
        <input id="gift-merged-text" maxLength={96} value={policy?.merged ?? ''} disabled={busy || !policy}
            onChange={event => policy && setPolicy({...policy, merged: event.target.value})}/>
        <label htmlFor="welcome-window">进房问候合并窗口（秒，0 为关闭）</label>
        <input id="welcome-window" type="number" min={0} max={10} step={1} value={policy?.welcome_secs ?? ''}
            disabled={busy || !policy} onChange={event => policy && setPolicy({...policy, welcome_secs: Number(event.target.value)})}/>
        <label htmlFor="welcome-text">进房问候话术（支持昵称、数量）</label>
        <input id="welcome-text" maxLength={96} value={policy?.welcome ?? ''} disabled={busy || !policy}
            onChange={event => policy && setPolicy({...policy, welcome: event.target.value})}/>
        <label htmlFor="follow-window">关注感谢合并窗口（秒，最多 4 人一句）</label>
        <input id="follow-window" type="number" min={0} max={25} step={1} value={policy?.follow_secs ?? ''}
            disabled={busy || !policy} onChange={event => policy && setPolicy({...policy, follow_secs: Number(event.target.value)})}/>
        <label htmlFor="follow-text">关注感谢话术（支持昵称、数量）</label>
        <input id="follow-text" maxLength={96} value={policy?.follow ?? ''} disabled={busy || !policy}
            onChange={event => policy && setPolicy({...policy, follow: event.target.value})}/>
        <label htmlFor="like-threshold">点赞致谢阈值（累计点赞数）</label>
        <input id="like-threshold" type="number" min={1} max={100000} step={1} value={policy?.like_min ?? ''}
            disabled={busy || !policy} onChange={event => policy && setPolicy({...policy, like_min: Number(event.target.value)})}/>
        <label htmlFor="like-window">点赞致谢窗口（秒，攒不够也到期致谢一次；不超过 25）</label>
        <input id="like-window" type="number" min={1} max={25} step={1} value={policy?.like_secs ?? ''}
            disabled={busy || !policy} onChange={event => policy && setPolicy({...policy, like_secs: Number(event.target.value)})}/>
        <label htmlFor="like-text">点赞致谢话术（必须包含 {'{数量}'}）</label>
        <input id="like-text" maxLength={96} value={policy?.like ?? ''} disabled={busy || !policy}
            onChange={event => policy && setPolicy({...policy, like: event.target.value})}/>
        {changes.length > 0 && <div className="policy-diff" aria-label="待应用修改">
            <p>待应用修改 {changes.length} 项（修订 {revision} → {revision + 1}；保存后立即替换本场已应用设置）：</p>
            <ul>{changes.map(change => <li key={change.label}><b>{change.label}</b>：{change.before} → {change.after}</li>)}</ul>
        </div>}
        {policy && <div className="policy-draft" aria-label="致谢试算草稿">
            <label htmlFor="gift-trial-kind">试算草稿：模拟互动</label>
            <select id="gift-trial-kind" value={trialKind} disabled={busy}
                onChange={event => setTrialKind(event.target.value as GiftTrialKind)}>
                {GIFT_TRIAL_KINDS.map(kind => <option key={kind.value} value={kind.value}>{kind.label}</option>)}
            </select>
            {(trialKind === 'gift' || trialKind === 'welcome' || trialKind === 'follow') && <>
                <label htmlFor="gift-trial-nick">模拟昵称</label>
                <input id="gift-trial-nick" maxLength={32} value={trialNick} disabled={busy}
                    onChange={event => setTrialNick(event.target.value)}/>
            </>}
            {(trialKind === 'gift' || trialKind === 'merged') && <>
                <label htmlFor="gift-trial-item">模拟礼物名称</label>
                <input id="gift-trial-item" maxLength={32} value={trialItem} disabled={busy}
                    onChange={event => setTrialItem(event.target.value)}/>
            </>}
            <label htmlFor="gift-trial-count">{trialCountLabel}</label>
            <input id="gift-trial-count" type="number" min={1} max={100000} step={1} value={trialCount} disabled={busy}
                onChange={event => setTrialCount(event.target.value)}/>
            {problems.length > 0 && <div className="policy-diff" role="alert" aria-label="致谢草稿校验">
                <p>当前草稿有 {problems.length} 项校验问题（保存将被拒绝，请先修正）：</p>
                <ul>{problems.map((problem, index) => <li key={index}>{problem}</li>)}</ul>
            </div>}
            <div className="actions">
                <button type="button" id="gift-trial-run" disabled={busy || problems.length > 0}
                    onClick={() => runTrial()}>试算草稿</button>
            </div>
            <p className="hint">按当前草稿话术试算一次模拟互动；草稿尚未生效：试算不保存、不播报、不修改已应用策略。点击「保存互动致谢策略」才应用为修订 {revision + 1}，生效点：下一次致谢判定起。</p>
            {trial && <div className="note" role="status" aria-label="致谢试算结果">
                <p><b>命中规则：</b>{trial.rule}</p>
                <p><b>试算输出：</b>{trial.text}</p>
                {trial.note && <p><b>说明：</b>{trial.note}</p>}
                <p>草稿尚未生效：仅为试算，不保存、不播报、不修改已应用策略。</p>
            </div>}
            {trialError && <p role="alert" aria-label="致谢试算错误">{trialError}</p>}
        </div>}
        <p className="hint">当前已应用修订 {revision}；保存后立即应用为修订 {revision + 1}，生效点：下一次致谢判定起（不中断当前在途播放）。若当前有待确认的礼物、进房、关注或点赞致谢预览，该预览会被清除。撤权、静音与停止立即生效。</p>
        <button type="button" disabled={busy || !policy} onClick={() => void update(true)}>保存互动致谢策略</button>
        {feedback && <p role={failed ? 'alert' : 'status'}>{feedback}</p>}
    </section>;
}

