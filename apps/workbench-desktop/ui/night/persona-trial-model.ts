// Pure draft-trial model for 角色试读 (persona / rules / blocked words dry run
// on 角色与人设). It mirrors the deterministic parts of the host conversation
// gate so an operator can try a simulated comment (and optional model reply)
// against the current draft before saving; the host stays authoritative on
// save. The persona tone and free-form rules are evaluated by the text model
// at decision time, so this module never calls a model or a command, never
// saves, speaks or changes the applied revision. Kept free of React/native
// imports so the rules stay directly testable.

import { DEFAULT_REFUSAL, MODE_LABELS } from './policy-trial-model';
import type { ConversationMode } from './policy-trial-model';

export const PERSONA_MAX_CHARS = 240;
export const RULES_MAX_CHARS = 480;
export const REFUSAL_MAX_CHARS = 96;
export const REPLY_CHARS_HARD_LIMIT = 96;
export const REPLY_CHARS_MIN_LIMIT = 16;
export const BLOCKED_WORD_MAX_CHARS = 32;
export const BLOCKED_WORDS_MAX = 64;

export interface PersonaTrialDraft {
    mode: ConversationMode;
    persona: string;
    rules: string;
    /** Raw textarea text; split like the forms/drawer when checking. */
    blockedWords: string;
    maxReplyChars: number | null;
    refusal: string;
    speakRefusal: boolean;
}

export type PersonaTrialVerdict = 'blocked_comment' | 'comment_only' | 'blocked_reply' | 'pass';

export interface PersonaTrialResult {
    verdict: PersonaTrialVerdict;
    headline: string;
    details: string[];
    route: string;
    refusal: string;
}

// Rust counts `char`s (Unicode scalar values), not UTF-16 code units.
const chars = (value: string) => [...value].length;
// Host normalize() allows newlines in persona/rules but rejects any other
// control character; blocked words and refusal reject all control characters.
const hasControl = (value: string, allowNewline: boolean) =>
    [...value].some(ch => /\p{Cc}/u.test(ch) && !(allowNewline && ch === '\n'));

/** Same splitting the reply-rules drawer and saves use (`\n`, `、`, `,`). */
export function splitBlockedWords(text: string): string[] {
    const words: string[] = [];
    for (const raw of text.split(/[\n、，,]/)) {
        const word = raw.trim();
        if (word && !words.includes(word)) words.push(word);
    }
    return words;
}

/** Mirrors the bounds in `ConversationPreferences::normalize`, returning readable problems. */
export function validatePersonaDraft(draft: PersonaTrialDraft): string[] {
    const problems: string[] = [];
    const persona = draft.persona.trim();
    if (chars(persona) > PERSONA_MAX_CHARS) {
        problems.push(`主播表达风格最多 ${PERSONA_MAX_CHARS} 字（当前 ${chars(persona)} 字）。`);
    }
    if (hasControl(draft.persona, true)) problems.push('主播表达风格不能包含控制字符（换行除外）。');
    const rules = draft.rules.trim();
    if (chars(rules) > RULES_MAX_CHARS) {
        problems.push(`自定义回复规则最多 ${RULES_MAX_CHARS} 字（当前 ${chars(rules)} 字）。`);
    }
    if (hasControl(draft.rules, true)) problems.push('自定义回复规则不能包含控制字符（换行除外）。');
    const words = splitBlockedWords(draft.blockedWords);
    for (const raw of draft.blockedWords.split(/[\n、，,]/)) {
        const word = raw.trim();
        if (!word) continue;
        if (chars(word) > BLOCKED_WORD_MAX_CHARS) {
            problems.push(`屏蔽词「${[...word].slice(0, 12).join('')}…」超过 ${BLOCKED_WORD_MAX_CHARS} 字。`);
        }
        if (hasControl(word, false)) problems.push('屏蔽词不能包含控制字符。');
    }
    if (words.length > BLOCKED_WORDS_MAX) {
        problems.push(`屏蔽词最多 ${BLOCKED_WORDS_MAX} 个（当前 ${words.length} 个）。`);
    }
    const limit = draft.maxReplyChars;
    if (
        limit !== null
        && (!Number.isInteger(limit) || limit < REPLY_CHARS_MIN_LIMIT || limit > REPLY_CHARS_HARD_LIMIT)
    ) {
        problems.push(`单条回复字数上限须为 ${REPLY_CHARS_MIN_LIMIT}–${REPLY_CHARS_HARD_LIMIT} 的整数。`);
    }
    const refusal = draft.refusal.trim();
    if (chars(refusal) > REFUSAL_MAX_CHARS) {
        problems.push(`拒答话术最多 ${REFUSAL_MAX_CHARS} 字（当前 ${chars(refusal)} 字）。`);
    }
    if (hasControl(draft.refusal, false)) problems.push('拒答话术不能包含控制字符。');
    return problems;
}

function routeCopy(mode: ConversationMode): string {
    if (mode === 'business') return '业务问答模式：只用已确认 FAQ 回答；未命中 FAQ 不回答，也不调用文本模型。';
    if (mode === 'chat') return '闲聊模式：不查 FAQ，评论交文本模型按回复风格与回复规则处理。';
    return '混合模式：先查已确认 FAQ；未命中再交文本模型按回复风格与回复规则处理。';
}

const quoted = (words: string[]) => words.map(word => `「${word}」`).join('、');

/**
 * Deterministic dry run of one simulated comment (and an optional simulated
 * model reply) against the draft. Mirrors the host gates:
 * - a comment containing a blocked word is skipped in smart processing
 *   (`rule_blocked`) before FAQ/model routing;
 * - a model reply is spoken only when it fits the operator character limit
 *   (default / hard 96) and contains no blocked word, otherwise `reply_blocked`;
 * - when the model asks for a human or is unavailable, the configured refusal
 *   line (or the default one) is spoken only while `speak_refusal` is on.
 */
export function trialPersonaDraft(draft: PersonaTrialDraft, commentText: string, replyText: string): PersonaTrialResult {
    const comment = commentText.trim();
    const reply = replyText.trim();
    const words = splitBlockedWords(draft.blockedWords);
    const limit = draft.maxReplyChars ?? REPLY_CHARS_HARD_LIMIT;
    const refusalText = draft.refusal.trim();
    const refusal = draft.speakRefusal
        ? `需人工或文本模型不可用时：${refusalText ? '播报拒答话术' : '播报默认拒答话术'}「${refusalText || DEFAULT_REFUSAL}」。`
        : '需人工或文本模型不可用时：不播报拒答，评论标记「需人工」。';
    const commentHits = words.filter(word => comment.includes(word));
    if (commentHits.length > 0) {
        return {
            verdict: 'blocked_comment',
            headline: '评论被跳过，不回应（rule_blocked）。',
            details: [
                `评论命中屏蔽词：${quoted(commentHits)}。`,
                '智能处理下命中屏蔽词的评论在进入 FAQ 或文本模型之前直接跳过。',
            ],
            route: `评论已被拦截，不进入「${MODE_LABELS[draft.mode]}」分流。`,
            refusal,
        };
    }
    const route = routeCopy(draft.mode);
    if (!reply) {
        return {
            verdict: 'comment_only',
            headline: '评论通过屏蔽词检查；未填写模拟回复，未检查出口。',
            details: ['评论未命中任何屏蔽词。'],
            route,
            refusal,
        };
    }
    const length = chars(reply);
    const replyHits = words.filter(word => reply.includes(word));
    const overLimit = length > limit;
    if (overLimit || replyHits.length > 0) {
        const details: string[] = [];
        if (overLimit) details.push(`模拟回复 ${length} 字，超过单条字数上限 ${limit} 字。`);
        if (replyHits.length > 0) details.push(`模拟回复命中屏蔽词：${quoted(replyHits)}。`);
        details.push('模型回复在播报前经出口守门：字数上限或屏蔽词任一不通过即不播报。');
        return {
            verdict: 'blocked_reply',
            headline: '模拟回复不会播报（reply_blocked）。',
            details,
            route,
            refusal,
        };
    }
    return {
        verdict: 'pass',
        headline: '模拟回复通过出口守门，可进入播报。',
        details: [`模拟回复 ${length} 字，未超过上限 ${limit} 字，且未命中屏蔽词。`],
        route,
        refusal,
    };
}
