// Pure draft-trial model for the 互动致谢 (gift thanks) form. It mirrors the
// host's gift-thanks template rendering and validation so an operator can try
// a simulated interaction against the current draft before saving; the host
// stays authoritative on save. Kept free of React/native imports: it never
// calls a command, submits a task, speaks or changes the applied policy.

import { splitGiftLabels } from './policy-trial-model';

export type GiftTrialKind = 'gift' | 'merged' | 'welcome' | 'follow' | 'like';

export interface GiftPolicyLike {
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

export interface GiftTrialEvent {
    kind: GiftTrialKind;
    nick: string;
    item: string;
    count: number;
}

export type GiftTrialResult =
    | {ok: true; rule: string; text: string; note?: string}
    | {ok: false; error: string};

export const GIFT_TRIAL_KINDS: {value: GiftTrialKind; label: string; countLabel: string}[] = [
    {value: 'gift', label: '单条礼物', countLabel: '单条礼物数量（份）'},
    {value: 'merged', label: '合并后的普通礼物', countLabel: '合并礼物数量合计（份，至少 2）'},
    {value: 'welcome', label: '进房问候', countLabel: '进房人数'},
    {value: 'follow', label: '关注感谢', countLabel: '关注人数'},
    {value: 'like', label: '点赞致谢', countLabel: '累计点赞数'},
];

// Rust counts `char`s (Unicode scalar values), not UTF-16 code units.
const chars = (value: string) => [...value].length;
const hasControl = (value: string) => /\p{Cc}/u.test(value);
const isInt = (value: number) => Number.isInteger(value);

/** Mirrors `v561_gift_thanks::render`: `{昵称}`/`{礼物}`/`{数量}`, no stray braces, ≤256 chars. */
export function renderGiftTemplate(
    template: string,
    vars: {nick: string; item: string; units: string},
): {ok: true; text: string} | {ok: false; error: string} {
    const substitutions: Record<string, string> = {'昵称': vars.nick, '礼物': vars.item, '数量': vars.units};
    let output = '';
    let remaining = template;
    for (;;) {
        const at = remaining.indexOf('{');
        if (at < 0) break;
        const literal = remaining.slice(0, at);
        if (literal.includes('}')) return {ok: false, error: '占位符格式无效：出现多余的右花括号。'};
        output += literal;
        const after = remaining.slice(at + 1);
        const end = after.indexOf('}');
        if (end < 0) return {ok: false, error: '占位符未闭合：缺少右花括号。'};
        const field = after.slice(0, end);
        const value = substitutions[field];
        if (value === undefined) return {ok: false, error: `未知占位符 {${field}}（仅支持 {昵称}、{礼物}、{数量}）。`};
        output += value;
        remaining = after.slice(end + 1);
    }
    if (remaining.includes('}')) return {ok: false, error: '占位符格式无效：出现多余的右花括号。'};
    output += remaining;
    if (chars(output) > 256) return {ok: false, error: '渲染结果超过 256 字。'};
    return {ok: true, text: output};
}

/** Mirrors `v561_gift_thanks::Policy::check`, returning human-readable problems. */
export function validateGiftPolicy(policy: GiftPolicyLike, labelText: string): string[] {
    const problems: string[] = [];
    const labels = splitGiftLabels(labelText);
    if (!isInt(policy.merge_secs) || policy.merge_secs < 0 || policy.merge_secs > 10)
        problems.push('普通礼物合并窗口须为 0–10 的整数秒（0 为关闭）。');
    if (!isInt(policy.welcome_secs) || policy.welcome_secs < 0 || policy.welcome_secs > 10)
        problems.push('进房问候合并窗口须为 0–10 的整数秒（0 为关闭）。');
    if (!isInt(policy.follow_secs) || policy.follow_secs < 0 || policy.follow_secs > 25)
        problems.push('关注感谢合并窗口须为 0–25 的整数秒（0 为关闭）。');
    if (!isInt(policy.like_secs) || policy.like_secs < 1 || policy.like_secs > 25)
        problems.push('点赞致谢窗口须为 1–25 的整数秒。');
    if (!isInt(policy.like_min) || policy.like_min < 1 || policy.like_min > 100000)
        problems.push('点赞致谢阈值须为 1–100000 的整数。');
    if (labels.length > 16) problems.push(`重点礼物名称最多 16 个（当前 ${labels.length} 个）。`);
    for (const label of labels) {
        if (chars(label) > 32) problems.push(`重点礼物名称「${label.slice(0, 12)}…」超过 32 字。`);
        if (hasControl(label)) problems.push('重点礼物名称不能包含控制字符。');
    }
    const checkTemplate = (
        name: string,
        template: string,
        sample: {nick: string; item: string; units: string},
        options: {required?: string[]; forbidden?: string[]},
    ) => {
        if (!template.trim()) {
            problems.push(`${name}不能为空。`);
            return;
        }
        if (chars(template) > 96) problems.push(`${name}最多 96 字。`);
        if (hasControl(template)) problems.push(`${name}不能包含控制字符。`);
        for (const required of options.required ?? []) {
            if (!template.includes(required)) problems.push(`${name}必须包含 ${required}。`);
        }
        for (const forbidden of options.forbidden ?? []) {
            if (template.includes(forbidden)) problems.push(`${name}不能包含 ${forbidden}。`);
        }
        const rendered = renderGiftTemplate(template, sample);
        if (!rendered.ok) problems.push(`${name}：${rendered.error}`);
    };
    checkTemplate('普通礼物话术', policy.ordinary, {nick: '观众', item: '礼物', units: '1'}, {required: ['{礼物}']});
    checkTemplate('重点礼物话术', policy.priority, {nick: '观众', item: '礼物', units: '1'}, {required: ['{礼物}']});
    checkTemplate('普通礼物合并话术', policy.merged, {nick: '观众', item: '礼物', units: '1'}, {required: ['{礼物}']});
    checkTemplate('进房问候话术', policy.welcome, {nick: '大家', item: '', units: '2'}, {forbidden: ['{礼物}']});
    checkTemplate('关注感谢话术', policy.follow, {nick: '大家', item: '', units: '2'}, {forbidden: ['{礼物}']});
    checkTemplate('点赞致谢话术', policy.like, {nick: '大家', item: '', units: '20'}, {required: ['{数量}'], forbidden: ['{礼物}']});
    return problems;
}

/** Trials one simulated social event against the draft policy without saving it. */
export function trialGiftDraft(policy: GiftPolicyLike, labelText: string, event: GiftTrialEvent): GiftTrialResult {
    const labels = splitGiftLabels(labelText);
    const shown = labels.length ? labels.join('、') : '未指定';
    const priority = labels.includes(event.item);
    if (!isInt(event.count) || event.count < 1) {
        const what = event.kind === 'like' ? '累计点赞数' : event.kind === 'welcome' ? '进房人数'
            : event.kind === 'follow' ? '关注人数' : '礼物数量';
        return {ok: false, error: `${what}须为不小于 1 的整数。`};
    }
    let rule: string;
    let template: string;
    let vars: {nick: string; item: string; units: string};
    let note: string | undefined;
    if (event.kind === 'gift') {
        if (!event.item.trim()) return {ok: false, error: '请填写礼物名称。'};
        rule = priority
            ? `重点礼物话术（「${event.item}」在重点礼物名称 ${shown} 中）`
            : `普通礼物话术（未命中重点礼物名称 ${shown}）`;
        template = priority ? policy.priority : policy.ordinary;
        vars = {nick: event.nick.trim() || '观众', item: event.item, units: String(event.count)};
    } else if (event.kind === 'merged') {
        if (!event.item.trim()) return {ok: false, error: '请填写礼物名称。'};
        if (event.count < 2) return {ok: false, error: '合并致谢至少需要 2 份礼物。'};
        if (priority) return {ok: false, error: `「${event.item}」是重点礼物，按单条重点礼物话术致谢，不合并。`};
        if (policy.merge_secs === 0) return {ok: false, error: '普通礼物合并窗口为 0（已关闭），不会触发合并致谢。'};
        rule = `普通礼物合并话术（同一普通礼物在 ${policy.merge_secs} 秒窗口内累计 ${event.count} 份）`;
        template = policy.merged;
        vars = {nick: '大家', item: event.item, units: String(event.count)};
    } else if (event.kind === 'welcome' || event.kind === 'follow') {
        const single = event.count === 1;
        const window = event.kind === 'welcome' ? policy.welcome_secs : policy.follow_secs;
        rule = `${event.kind === 'welcome' ? '进房问候话术' : '关注感谢话术'}（${single ? '单人' : `合并 ${event.count} 人`}；窗口 ${window} 秒）`;
        template = event.kind === 'welcome' ? policy.welcome : policy.follow;
        vars = {nick: single ? event.nick.trim() || '观众' : '大家', item: '', units: String(event.count)};
        if (event.kind === 'follow' && event.count > 4) note = '关注感谢每组最多 4 人一句，超出部分按下一组处理。';
    } else {
        rule = `点赞致谢话术（阈值 ${policy.like_min} 次 / 窗口 ${policy.like_secs} 秒）`;
        template = policy.like;
        vars = {nick: '大家', item: '', units: String(event.count)};
        note = event.count < policy.like_min
            ? `累计 ${event.count} 次未达阈值 ${policy.like_min}，仅在 ${policy.like_secs} 秒窗口到期时致谢。`
            : `累计 ${event.count} 次已达阈值 ${policy.like_min}。`;
    }
    const rendered = renderGiftTemplate(template, vars);
    if (!rendered.ok) return {ok: false, error: rendered.error};
    return note ? {ok: true, rule, text: rendered.text, note} : {ok: true, rule, text: rendered.text};
}
