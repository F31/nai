// Read-only task-assignment summary for 模型配置 → 任务分配. The backend has
// no per-purpose routing contract yet, so this module only aggregates the
// default configurations that already exist (LLM, TTS, visual portrait) and
// states plainly that per-purpose routing is not connected. Pure data
// helpers only: no React/native imports, no commands of its own.

export type TtsVoice = { model: string; voice: string; language?: string };
export type TtsProvider = { audiocpp: TtsVoice } | { qwen: TtsVoice };
export type TtsDraft = { endpoint?: string; provider?: TtsProvider | null };
export type TtsCatalog = { active: string | null; models: Record<string, TtsDraft> };

export type LlmEntry = { base_url?: string; model?: string };
export type LlmCatalog = { active: string | null; models: Record<string, LlmEntry> };

export type VisualSnapshot = {
    model_dir?: string | null;
    selected?: string | null;
    portraits?: { id: string; name: string }[];
    blocker?: string | null;
};

export type RoutingInput = {
    tts: TtsCatalog | null;
    llm: LlmCatalog | null;
    visual: VisualSnapshot | null;
    visualPrepared?: boolean;
};

export type TaskRoutingRow = {
    key: 'llm' | 'tts' | 'video';
    label: string;
    value: string;
    note: string;
    tab: 'llm' | 'tts' | 'video';
};

export type TaskRoutingView = {
    rows: TaskRoutingRow[];
    unavailable: string;
    summary: string;
};

export const TASK_ROUTING_UNAVAILABLE = '按用途路由尚未接入：没有按用途选择模型的开关或字段，当前所有任务固定使用各模型的默认配置。';

const own = (record: Record<string, unknown>, key: string) => Object.prototype.hasOwnProperty.call(record, key);

function llmRow(llm: LlmCatalog | null): TaskRoutingRow {
    let value = '默认文本模型：尚未读取';
    if (llm) {
        const active = typeof llm.active === 'string' && llm.active.trim() ? llm.active : null;
        if (!active) {
            value = '默认文本模型：未保存（使用本机配置默认）';
        } else {
            const entry = llm.models && own(llm.models as Record<string, unknown>, active) ? llm.models[active] : undefined;
            const model = entry && typeof entry.model === 'string' ? entry.model.trim() : '';
            value = model ? `默认文本模型：${active}（${model}）` : `默认文本模型：${active}`;
        }
    }
    return {
        key: 'llm',
        label: '回复与策略判定',
        value,
        note: '回复、策略判定、故事生成与记忆整理固定使用「LLM 文本模型」页签的默认模型。',
        tab: 'llm',
    };
}

function ttsRow(tts: TtsCatalog | null): TaskRoutingRow {
    let value = '默认语音配置：尚未读取';
    if (tts) {
        const active = typeof tts.active === 'string' && tts.active.trim() ? tts.active : null;
        if (!active) {
            value = '默认语音配置：随本机音画设置';
        } else {
            const draft = tts.models && own(tts.models as Record<string, unknown>, active) ? tts.models[active] : undefined;
            const provider = draft?.provider ?? null;
            if (!provider) {
                value = `默认语音配置：${active}（未保存服务类型）`;
            } else {
                const qwen = 'qwen' in provider;
                const voice = qwen ? provider.qwen : provider.audiocpp;
                const kind = qwen ? 'Qwen3-TTS' : 'audiocpp';
                const model = typeof voice?.model === 'string' && voice.model.trim() ? voice.model.trim() : '未填模型';
                const voiceName = typeof voice?.voice === 'string' && voice.voice.trim()
                    ? `音色 ${voice.voice.trim()}`
                    : qwen ? '音色未填' : '音色由服务端默认';
                value = `默认语音配置：${active} · ${kind} · ${model} · ${voiceName}`;
            }
        }
    }
    return {
        key: 'tts',
        label: '语音合成',
        value,
        note: '讲稿、回复、礼物致谢与拒答统一使用该语音配置；未保存时沿用本机音画设置。',
        tab: 'tts',
    };
}

function videoRow(visual: VisualSnapshot | null, prepared: boolean): TaskRoutingRow {
    let value = '本场肖像：尚未读取 · FlashHead 目录：未识别';
    if (visual) {
        const portraits = Array.isArray(visual.portraits) ? visual.portraits : [];
        const selected = visual.selected
            ? (portraits.find(item => item.id === visual.selected)?.name ?? visual.selected)
            : null;
        const dir = typeof visual.model_dir === 'string' && visual.model_dir.trim() ? visual.model_dir.trim() : null;
        value = visual.blocker
            ? '数字人画面：资源不足已阻断'
            : `本场肖像：${selected ?? '未选择'} · FlashHead 目录：${dir ?? '未识别'}`;
    }
    return {
        key: 'video',
        label: '数字人画面',
        value,
        note: `画面准备：${prepared ? '已准备' : '未准备'}；纯语音模式不启用画面，模型目录与肖像裁剪在「视频模型」页签管理。`,
        tab: 'video',
    };
}

export function buildTaskRouting(input: RoutingInput): TaskRoutingView {
    const rows = [
        llmRow(input.llm),
        ttsRow(input.tts),
        videoRow(input.visual, input.visualPrepared === true),
    ];
    return {
        rows,
        unavailable: TASK_ROUTING_UNAVAILABLE,
        summary: `已汇总 ${rows.length} 项默认配置 · 按用途路由尚未接入`,
    };
}
