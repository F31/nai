// Unified native command surface, error catalog and stable contract exports.
// Command names are frozen against schemas/workbench/commands.json by the architecture guard.
import { Event as LiveEvent, Kind as LiveKind } from '@nai/contracts/studio/live_session';
import { Event as AuditionEvent, Kind as AuditionKind } from '@nai/contracts/studio/audition_control';
import { TIMING } from './timing';

export { LiveEvent, LiveKind, AuditionEvent, AuditionKind };

export type Native = {
    event?: {
        listen(name: string, handler: (payload?: unknown) => void): Promise<() => void>;
        emit?(name: string, payload?: unknown): Promise<void>;
    };
    webviewWindow?: {
        WebviewWindow: new (label: string, options?: Record<string, unknown>) => object;
    };
    core: {
        invoke<T>(name: string, args?: Record<string, unknown>): Promise<T>;
    };
};
export const DEFAULT_BRIDGE_ADDRESS = 'http://127.0.0.1:8796';

export const native = (window as Window & {
    __TAURI__?: Native;
}).__TAURI__;

/** Single source of truth for UI command names (mirrors schemas/workbench/commands.json). */
export const COMMANDS = {
    live_status: 'live_status',
    trial_enter: 'trial_enter',
    trial_control: 'trial_control',
    trial_semantic: 'trial_semantic',
    semantic_settings: 'semantic_settings',
    asr_settings: 'asr_settings',
    network_proxy: 'network_proxy',
    tts_settings: 'tts_settings',
    tts_voices: 'tts_voices',
    voice_library: 'voice_library',
    voice_record: 'voice_record',
    trial_status: 'trial_status',
    live_prepare: 'live_prepare',
    live_begin_local: 'live_begin_local',
    live_begin_audio: 'live_begin_audio',
    live_begin_library: 'live_begin_library',
    narrative_library: 'narrative_library',
    story_skill: 'story_skill',
    memory: 'memory',
    playback_checkpoint_command: 'playback_checkpoint_command',
    unattended_safety: 'unattended_safety',
    session_evidence: 'session_evidence',
    local_scene: 'local_scene',
    live_start: 'live_start',
    live_prepare_content: 'live_prepare_content',
    live_play_prepared: 'live_play_prepared',
    live_ask: 'live_ask',
    faq_preview: 'faq_preview',
    faq_drill: 'faq_drill',
    faq_replay: 'faq_replay',
    chat_config: 'chat_config',
    confirmed_faq_catalog: 'confirmed_faq_catalog',
    live_inbox: 'live_inbox',
    live_safety: 'live_safety',
    live_stop: 'live_stop',
    live_config: 'live_config',
    live_default_config: 'live_default_config',
    live_setup_checks: 'live_setup_checks',
    video_catalog: 'video_catalog',
    live_import_knowledge: 'live_import_knowledge'
} as const;
export type CommandName = (typeof COMMANDS)[keyof typeof COMMANDS];

/** All UI invocations go through this bridge; errors are passed through unchanged for message(). */
export function invoke<T>(name: CommandName, args?: Record<string, unknown>): Promise<T> {
    return native!.core.invoke<T>(name, args);
}

export const errors: Record<string, string> = { LIVE_VOICE_ACTIVE: '请先关闭直播纯语音接收并等待设备停止。', BRIDGE_REPLY_RECENT: '这条答复刚播过，已跳过重复播报。', SCENE_INVALID: '场次无效，请填写名称和讲稿。', SCENE_LIMIT: '本机已保存 8 个场次。', SCENE_IO: '无法读写本机场次草稿。', SCENE_NOT_SAVED: '请先保存场次。', SCENE_FAQ_CHANGED: '已确认 FAQ 的版本有变化，请核对资料后重新保存场次。', FAQ_CLARIFY: '请说明所指对象，或使用本场同一参与者标识。', FAQ_PARTICIPANT_INVALID: '参与者标识最多 64 字符。', DRILL_NOT_ENABLED: '演练授权已关闭或过期。', DRILL_STALE: '模拟事件重复或授权代次已变化。', DRILL_BUSY: '当前已有待回复候选。', DRILL_EXHAUSTED: '演练需重新启动工作台。', FAQ_NO_MATCH: '没有找到已确认的 FAQ，请人工回答。', FAQ_CONFIG_INVALID: '已确认 FAQ 文件无效，请修正后重新加载音画配置。', LLM_ANSWER_TRUNCATED: '文本模型响应被截断，本次未播放或恢复；未自动重试。', LLM_NOT_CONFIGURED: '请在音画配置中设置文本模型后再提问。', LLM_CREDENTIAL_UNAVAILABLE: '无法读取文本模型凭据，请检查系统凭据配置。', LLM_AUTH_FAILED: '文本模型认证失败，请检查密钥。', LLM_PAYMENT_REQUIRED: '文本模型余额不足或需要付费。', LLM_RATE_LIMITED: '文本模型请求受限，请稍后再试；未自动重试。', LLM_TIMEOUT: '文本回答超时，本次未播放或恢复；未自动重试。', LLM_ANSWER_INVALID: '文本回答格式或长度不符合要求，本次未播放；未自动重试。', LLM_INPUT_TOO_LARGE: '原稿与问题过长，请缩短后重新准备。', LLM_REQUEST_FAILED: '文本模型请求失败，本次未播放或恢复；未自动重试。', REPLY_NOT_AVAILABLE: '请在播放已备内容时提问。', VISUAL_UNAVAILABLE: '数字人进程已断开，公共画面已清空；请重新准备。', CONTENT_NOT_PREPARED: '已备内容不匹配或已过期，请重新准备；未自动生成。', CONTENT_PREPARATION_FAILED: '内容准备失败；首版请使用一个简短完整句，检查语音服务与缓存容量后重试。', PREPARED_PLAY_FAILED: '已备内容播放未完成；已停止，不会自动重试。', VIDEO_CONFIG_REQUIRED: '视频尚未配置。请前往「设置 → 模型 → 视频模型」，也可先使用本机语音问答。', CONFIG_REQUIRED: '请在设置中选择本机音画配置。', CONFIG_INVALID: '音画配置无效，请检查所选文件。', PROGRAMS_MISSING: '缺少音画控制或音频程序，请使用完整开发组合。', NOT_PREPARED: '请先准备数字人。', BUSY: '正在处理，请稍候；需要中断可点击停止。', TEXT_INVALID: '请输入1—1024个字符。', PREPARE_FAILED: '准备未完成，请检查本机模型、形象和运行环境。', CUDA_PREPARATION_FAILED: 'CUDA 模型预热失败，数字人尚未就绪；请检查运行日志后重新准备，未自动重试。', CUDA_MEMORY_EXHAUSTED: '显存不足，数字人准备失败；请关闭其他占用显存的程序后重试。', HOST_MEMORY_EXHAUSTED: '系统内存或页面文件空间不足，数字人准备失败；请释放内存后重新准备。', TTS_PREPARATION_FAILED: '语音预热失败，请检查本地语音服务后重新准备；未自动重试。', PREPARATION_CANCELLED: '数字人准备已停止。', MODEL_PREPARATION_FAILED: '模型加载或预热失败，请检查模型文件和运行环境。', PREPARATION_TIMEOUT: '数字人准备超时，尚未就绪；未自动重试。本机首次准备需要编译推理内核（约数分钟），编译结果会保留，重新点击准备通常即可在时限内完成。', PLAY_FAILED: '本段音画播放未完成，请检查语音服务和设备；未自动重试。', SESSION_EXITED: '音画会话已退出，请检查配置后重新选择；不会自动恢复。' };
errors.PROXY_URL_REQUIRED = '已启用代理但未填写代理地址，请填写后保存。';
errors.PROXY_URL_INVALID = '代理地址无效：请使用 http:// 或 https:// 开头的地址，例如 http://127.0.0.1:7890。';
errors.OBS_NOT_CONFIGURED = '请先选择包含独立 OBS 的本机音画配置。';
errors.DEFAULT_ASSETS_MISSING = '默认配置所需模型或素材缺失，请检查本机装配目录。';
errors.PYTHON_MISSING = '未找到本机 Python 解释器，无法启动形象 worker。';
errors.PYTHON_DEPS_MISSING = '本机 Python 缺少形象 worker 依赖（protobuf/numpy/soxr），无法生成默认配置；请安装后重试或选择已有配置。';
errors.PYTHON_CUDA_UNAVAILABLE = '本机 Python 缺少可用的 CUDA torch，数字人画面无法预热；请准备 FlashHead 运行环境（torch cu128 与可见 GPU）后重试，或选择已有配置。';
export const AUDIO_LIVE_FALLBACK = ['CUDA_PREPARATION_FAILED', 'CUDA_MEMORY_EXHAUSTED', 'HOST_MEMORY_EXHAUSTED', 'MODEL_PREPARATION_FAILED', 'PREPARATION_TIMEOUT', 'PREPARE_FAILED', 'PYTHON_CUDA_UNAVAILABLE'];
errors.MODEL_MISSING = '未找到完整 FlashHead 权重。请在视频模型页选择包含 Model_Lite 和 VAE_LTX 的目录。';
errors.MODEL_LITE_MISSING = 'FlashHead 缺少 Model_Lite 权重，请恢复该目录后重新应用配置。';
errors.MODEL_VAE_MISSING = 'FlashHead 缺少 VAE_LTX 权重，请恢复该目录后重新应用配置。';
errors.UPSTREAM_MISSING = '缺少 FlashHead 程序，请恢复上游程序目录后重新应用配置。';
errors.DATA_ROOT_UNAVAILABLE = '无法打开本机数据目录，请检查目录权限后重新启动工作台。';
errors.DATA_ROOT_INCOMPATIBLE = '该数据目录包含不兼容的数据库，请使用新的 nai-workbench 数据目录重新启动。';
errors.ARGUMENTS_INVALID = '启动参数无效，请从工作台启动入口重新打开。';
errors.MAPPING_READER_MISSING = '缺少画面读取脚本（scripts/avatar_mapping_reader.py），未生成配置。';
errors.WAV2VEC_MISSING = '默认 wav2vec 模型缺失，未生成配置。';
errors.PORTRAIT_MISSING = '默认授权肖像缺失，未生成配置。';
errors.PORTRAIT_UNREADABLE = '无法读取肖像文件，请重新导入。';
errors.PORTRAIT_CHANGED = '肖像文件与导入时不一致，请重新导入。';
errors.PORTRAIT_INVALID = '请选择不超过 8 MiB 的 JPG 图片。';
errors.PORTRAIT_LIBRARY_IO = '无法读取或保存本机肖像。';
errors.PORTRAIT_CROP_INVALID = '裁剪比例需为 1.5 到 4.0 之间的数值。';
errors.VIDEO_SETTINGS_IO = '无法读取或保存视频模型设置。';
errors.WORKER_MISSING = '默认形象 worker 脚本缺失，未生成配置。';
errors.WORKER_DEPS_MISSING = '默认 worker 依赖目录缺失，未生成配置。';
errors.CONTRACTS_MISSING = '默认契约生成物缺失，未生成配置。';
errors.DEFAULT_WRITE_FAILED = '默认配置写入失败，请检查数据目录权限。';
errors.OBS_NOT_READY = '未收到本次隔离 OBS 的有效启录回执，请检查接收端后重试。';
errors.OBS_REPEAT_LIMIT = '本轮 OBS 播放超过场次句数或语音时长上限，请缩短讲稿或减少播放次数。';
errors.OUTPUT_WINDOW_UNAVAILABLE = '公共输出窗口已最小化或没有有效显示区域，音画任务已停止。请恢复窗口后重新准备内容并播放；不会自动恢复。';
errors.SETUP_TTS_CONFIG = '语音配置无法读取，请在音画配置中选择本机语音配置。';
errors.SETUP_TTS_OFFLINE = '本机语音端口无法连接，请启动 audiocpp 语音服务并确认配置的端口。';
errors.SETUP_TTS_HEALTH_INVALID = '本机语音服务未通过健康检查，请确认该端口运行的是 audiocpp（24 kHz）。';
errors.SETUP_AVATAR_CONFIG = '形象配置无法读取，请选择包含有效形象配置的音画配置。';
errors.SETUP_WEIGHTS_MISSING = '缺少 FlashHead Lite 或 VAE 权重，请恢复对应权重文件后重新检查。';
errors.SETUP_OBS_STOPPED = 'OBS 未运行。需要独立录制时，请打开 OBS 并按本场配置启录。';
errors.SETUP_OBS_UNKNOWN = '无法确认 OBS 进程状态。需要录制时，请检查 OBS 是否已启动。';
errors.IMPORT_CONFIRM_REQUIRED = '请先确认你有权使用该文档。';
errors.IMPORT_SOURCE_INVALID = '请输入本机 .txt 或 .md 文件的完整路径。';
errors.IMPORT_PATH_REJECTED = '已拒绝不安全的导入路径。请使用不含“..”的完整路径。';
errors.IMPORT_FAILED = '导入失败。请检查文档是否可读、是否非空，以及大小是否在 10 MiB 以内。';
errors.TRIAL_ACTIVE = '请先退出私有试播，等待试听停止后再开始讲解。';
errors.TRIAL_CLOSED = '本次私有试播已结束，请重新打开。';
errors.TRIAL_AUDIO_UNAVAILABLE = '缺少本机试听程序，请使用含试听程序的运行组合。';
errors.SAFETY_NO_RECEIPT = '安全指令未收到回执，状态未知，请重试。';
errors.VOICE_RECORD_UNAVAILABLE = '没有可用的麦克风设备，或设备被其他程序占用。';
errors.VOICE_RECORD_NOT_STARTED = '麦克风尚未开启。';
errors.VOICE_RECORD_TOO_SHORT = '录音太短，请靠近麦克风再试一次。';
errors.VOICE_AUDIO_INVALID = '录音数据无效，请重新开启麦克风。';
errors.VOICE_TRANSCRIBE_UNAVAILABLE = '当前文本模型服务未提供语音转写接口，无法识别语音；可改用文字提问。';
errors.VOICE_TRANSCRIBE_REJECTED = '语音转写请求被服务拒绝，请检查模型配置或缩短提问后重试。';
errors.VOICE_TRANSCRIBE_EMPTY = '没有识别到语音内容，请靠近麦克风重试。';
errors.VOICE_TRANSCRIBE_TOO_LARGE = '录音超出语音转写大小限制，请缩短提问。';
errors.STORY_PLAYBACK_INCOMPLETE = '设备未完整播完本句，未记入已播历史。';
errors.STORY_STALE_BRANCH = '分支版本已变更，旧预取与在途结果已作废。';
export function message(value: unknown) { return errors[String(value)] ?? '操作未完成，请检查本机服务和音画配置。'; }
export function safetyInvoke<T>(promise: Promise<T>, timeoutMs = TIMING.safetyReceipt): Promise<T> {
    return new Promise<T>((resolve, reject) => {
        const timer = setTimeout(() => reject('SAFETY_NO_RECEIPT'), timeoutMs);
        promise.then(
            value => { clearTimeout(timer); resolve(value); },
            reason => { clearTimeout(timer); reject(reason); },
        );
    });
}
errors.BRIDGE_BIND_FAILED = '无法开启本机接收桥，请检查配置的端口是否被占用。';
errors.GIFT_POLICY_INVALID = '请检查重点礼物名称和互动话术中的占位符。';
errors.GIFT_POLICY_IO = '无法读取互动致谢设置。';
errors.GIFT_AUTO_UNAVAILABLE = '自动致谢需要纯语音模式且事件流可用；礼物感谢仅对结算事件生效。';
errors.CONVERSATION_PREFS_INVALID = '请输入最多 240 字的主播风格，并选择有效的默认互动模式。';
errors.CONVERSATION_PREFS_IO = '无法读取直播互动设置。';
errors.POLICY_REVISION_STALE = '策略已被更新，本次保存基于旧修订，未覆盖新值；已载入最新已应用策略，请核对差异后重新保存。';
errors.POLICY_REVISION_REQUIRED = '缺少草稿所基于的策略修订号，请刷新后重试。';
errors.POLICY_REVISION_IO = '无法读取或保存策略修订号，请检查本机数据目录。';
errors.BRIDGE_STREAM_UNAVAILABLE = '未连上 danmaku 的本机事件流。请确认 danmaku 已开启 8796 事件端口，再开启接收。';
errors.BRIDGE_ADDRESS_INVALID = '请输入本机 HTTP 基础地址，例如 http://127.0.0.1:8796。';
errors.BRIDGE_ADDRESS_ACTIVE = '请先关闭弹幕接收并离开彩排，再修改地址。';
errors.BRIDGE_ADDRESS_IO = '无法读取本机弹幕桥地址。';
errors.BRIDGE_DISABLED = '本机接收桥已关闭。';
errors.NARRATIVE_REFERENCE_UNAVAILABLE = '授权素材目录不可用或已撤权，请重定位目录后重试。';
errors.NARRATIVE_REFERENCE_LIMIT = '最多添加 8 个授权目录。';
errors.NARRATIVE_AUTHORIZATION_EXPIRED = '授权有效期已过，请重新设置有效时间。';
errors.NARRATIVE_SOURCE_CHANGED = '已预取素材的源文件改变，已停止自动续播并标记未知位置。';
errors.NARRATIVE_UNKNOWN_POSITION = '播放位置未知，已禁止自动续播；请核对后清除未知位置。';
errors.NARRATIVE_EXHAUSTED = '授权内容本轮已耗尽且未启用换轮，已按策略有界收尾。';
errors.NARRATIVE_STATE_INCOMPATIBLE = '内容库状态版本不兼容，未静默迁移；请显式回滚或核对数据根。';
errors.NARRATIVE_FILE_TOO_LARGE = '单个素材超过 2 MiB 上限，已跳过该文件。';
errors.NARRATIVE_SCAN_LIMIT = '授权目录超出扫描上限，请缩小目录范围。';
errors.BRIDGE_COMMENT_STALE = '这条评论已经处理或过期。';
errors.EVIDENCE_NO_SESSION = '尚未开始场次台账；请先到直播复盘开始场次。';
errors.EVIDENCE_SESSION_ENDED = '当前场次已终止；请先到直播复盘开始新场次。';
errors.EVIDENCE_SESSION_ACTIVE = '已有进行中的场次；请先记录终止原因再开始新场次。';
errors.EVIDENCE_REQUEST_INVALID = '请求 ID 不能为空且不超过 120 字符。';
errors.EVIDENCE_UNKNOWN_REQUEST = '当前场次没有这个请求 ID；请核对后重试。';
errors.EVIDENCE_SALT_REQUIRED = '请填写脱敏盐后再导出。';
errors.NARRATIVE_REFERENCE_NOT_FOUND = '授权列表中没有这个目录，可能已被撤权。';
errors.NARRATIVE_NO_CHECKPOINT = '当前没有可提交或清除的播放断点。';
errors.NARRATIVE_PENDING_COMMIT = '上一句仍待设备回执提交，暂不能开始下一句。';
errors.NARRATIVE_STALE_ROUND = '内容库轮次已变化，旧断点已作废。';
errors.NARRATIVE_ROUND_ROTATED = '本轮已播完，已切换到下一轮。';
errors.NARRATIVE_UNAUTHORIZED = '授权已撤权或过期，当前句无法计入已播；请核对授权并清除未知位置。';
errors.NARRATIVE_CONFIG_INVALID = '内容库选材配置无效。';
errors.NARRATIVE_EMPTY_CONTENT = '授权目录内没有可讲内容。';
errors.NARRATIVE_CONFLICT = '内容库状态已被其他操作更新，请刷新后重试。';
errors.NARRATIVE_IO = '无法读写内容库状态文件。';
errors.NARRATIVE_NO_ROLLBACK = '没有可回滚的上一份内容库配置。';
errors.NARRATIVE_STATE_LIMIT = '内容库历史已达上限。';
errors.STORY_NOT_STARTED = '尚未建立故事主题与分支。';
errors.STORY_NOT_FOUND = '没有找到对应分支。';
errors.STORY_POSITION_INVALID = '播放位置不在已审查的段落范围内。';
errors.STORY_PARAGRAPH_OUT_OF_RANGE = '段落总长度不在 20-40 秒目标内。';
errors.STORY_SENTENCE_OUT_OF_RANGE = '语义句长度不在 3-8 秒目标内。';
errors.STORY_OUTLINE_INVALID = '大纲格式不符合守门要求。';
errors.STORY_TOPIC_INVALID = '故事主题不能为空且不超过 200 字符。';
errors.STORY_BRANCH_LIMIT = '分支数量已达上限。';
errors.STORY_PARAGRAPH_LIMIT = '当前分支段落数量已达上限。';
errors.STORY_VOTE_WINDOW_INVALID = '投票截止时间必须晚于当前时间。';
errors.STORY_VOTE_IDENTITY_MISSING = '平台、房间与可靠 UID 齐备才可计票。';
errors.STORY_VOTE_NOT_OPEN = '当前没有进行中的投票轮。';
errors.STORY_VOTE_CLOSED = '本轮投票已截止。';
errors.STORY_VOTE_OPEN = '投票尚未截止，暂不能结算。';
errors.STORY_VOTE_LIMIT = '本轮投票人数已达上限。';
errors.STORY_GENERATION_FAILED = '故事生成失败；可转授权备用内容或有界收尾。';
errors.STORY_QUOTA_EXHAUSTED = '故事生成额度或输出上限耗尽；可转授权备用内容或有界收尾。';
errors.STORY_FAILURE_UNCLASSIFIED = '失败原因不属于额度耗尽或生成失败。';
errors.STORY_NO_ROLLBACK = '没有可回滚的上一份创作状态。';
errors.STORY_NO_PARAGRAPH = '尚无可预取的已审查段落。';
errors.STORY_CONFIG_INVALID = '故事守门配置无效。';
errors.STORY_IO = '无法读写故事技能状态文件。';
errors.STORY_STATE_INCOMPATIBLE = '故事技能状态版本不兼容，未静默迁移。';
errors.STORY_STATE_LIMIT = '故事状态历史已达上限。';
errors.STORY_CONFLICT = '故事状态已被其他操作更新，请刷新后重试。';
errors.STORY_UNCLASSIFIED = '故事请求无法归类。';
errors.STORY_UNKNOWN_REQUEST = '未知的故事请求。';
errors.STORY_PARAGRAPH_SENTENCE_COUNT = '段落句数超出守门范围。';
errors.STORY_PARAGRAPH_SENTENCE_MIN_CHARS = '段落语义句长度低于守门下限。';
errors.STORY_PARAGRAPH_SENTENCE_MAX_CHARS = '段落语义句长度超过守门上限。';
errors.SAFETY_POLICY_INVALID = '安全策略无效：租约、故障宽限、人工例外超时与调用上限都必须大于 0。';
errors.SAFETY_SESSION_ID_INVALID = '无人值守场次 ID 无效（不能为空且不超过 160 字符）。';
errors.SAFETY_SESSION_ACTIVE = '已有进行中的无人值守会话，请先结束或等待硬截止。';
errors.SAFETY_SESSION_NOT_RUNNING = '当前没有进行中的无人值守会话。';
errors.SAFETY_SESSION_ENDED = '无人值守会话已结束，不能沿用原会话。';
errors.SAFETY_CLOCK_INVALID = '时钟无效，无法开始或推进无人值守会话。';
errors.SAFETY_CLOCK_REGRESSION = '时钟回退，已拒绝本次操作。';
errors.SAFETY_DEADLINE_INVALID = '硬截止时间必须晚于当前时间。';
errors.SAFETY_HARD_DEADLINE_REACHED = '已达硬截止，输出保持静音。';
errors.SAFETY_ROUTE_UNAVAILABLE = '路线未就绪，预检未通过。';
errors.SAFETY_AUTHORIZATION_REQUIRED = '尚未授权，预检未通过。';
errors.SAFETY_CONTENT_UNAVAILABLE = '内容不可用，预检未通过。';
errors.SAFETY_CALL_CAP_EXHAUSTED = '调用余量不足，预检未通过。';
errors.SAFETY_PREFLIGHT_INVALID = '启动前预检无效。';
errors.SAFETY_RECOVERY_REQUIRED = '需先完成重检并显式武装后才能恢复输出。';
errors.SAFETY_RECOVERY_NOT_REQUIRED = '当前无需恢复重检。';
errors.SAFETY_LEASE_EXPIRED = '媒体租约已过期，输出已静音。';
errors.SAFETY_LEASE_INVALID = '媒体租约时间无效。';
errors.SAFETY_EXCEPTION_PENDING = '已有待决人工例外，等待超时或结算后再发起。';
errors.SAFETY_EPOCH_MISMATCH = '恢复 epoch 与当前租约不一致。';
errors.SAFETY_CALL_INVALID = '调用申请无效。';
errors.SAFETY_PAID_RETRY_FORBIDDEN = '禁止对原调用自动付费重试。';
errors.SAFETY_BATCH_NOT_AUTHORIZED = '本场未授权批量调用。';
errors.SAFETY_BUDGET_EXHAUSTED = '调用预算已耗尽。';
errors.SAFETY_CALL_STATUS_INVALID = '调用结果状态无效。';
errors.SAFETY_CALL_UNKNOWN = '没有找到对应调用记录。';
errors.SAFETY_CALL_ALREADY_FINISHED = '该调用已归集结果，不能重复提交。';
errors.SAFETY_STATE_INCOMPATIBLE = '无人值守状态版本不兼容。';
errors.SAFETY_IO = '无法读写无人值守状态文件。';
errors.SAFETY_CONFLICT = '无人值守状态已被其他操作更新，请重试。';
