// V61 functional panels (model config, inbox/bridge, knowledge, media, memory, safety, evidence).
// Relocated from the retired two-page voice workbench without changing their command contracts.
import { useEffect, useRef, useState } from 'react';
import { DEFAULT_BRIDGE_ADDRESS, invoke } from './api';
import { native, message } from './core';
import { useDraftGuard, useLeave } from './guard';









export function SemanticSettings() {
    type Config = {base_url: string; model: string; deadline_ms: number};
    type Catalog = {active: string | null; models: Record<string, Config>};
    const presets = {
        custom: {label: '自定义', url: '', model: ''},
        deepseek: {label: 'DeepSeek', url: 'https://api.deepseek.com', model: 'deepseek-flash'},
        qwen: {label: '通义千问（北京）', url: 'https://dashscope.aliyuncs.com/compatible-mode/v1', model: ''},
        openai: {label: 'OpenAI', url: 'https://api.openai.com/v1', model: ''},
    };
    const [catalog, setCatalog] = useState<Catalog>({active: null, models: {}});
    const [selection, setSelection] = useState<string | null>(null);
    const [name, setName] = useState('');
    const [preset, setPreset] = useState<keyof typeof presets>('custom');
    const [config, setConfig] = useState<Config>({base_url: '', model: '', deadline_ms: 15000});
    const [baseline, setBaseline] = useState<{name: string; config: Config}>({name: '', config: {base_url: '', model: '', deadline_ms: 15000}});
    const [secretTouched, setSecretTouched] = useState(false);
    const [busy, setBusy] = useState(false);
    const [feedback, setFeedback] = useState('');
    const [failed, setFailed] = useState(false);
    const secretInput = useRef<HTMLInputElement>(null);
    const fieldErrors: Record<string, string> = {
        LLM_URL_INVALID: '服务地址格式无效。远程服务使用 HTTPS，本机服务可使用 HTTP。',
        LLM_URL_NEEDS_BASE: '只填写 API 基础地址，去掉末尾的 /chat/completions。',
        LLM_MODEL_INVALID: '请填写服务商提供的模型 ID。',
        LLM_CREDENTIAL_UNAVAILABLE: '无法读取已保存的 API Key。请在下方重新输入并保存。',
        LLM_SECRET_INVALID: 'API Key 为空、过长或含空白。请核对后重新输入。',
        LLM_CREDENTIAL_STORE_FAILED: '无法保护并保存 API Key，请检查 Windows 用户凭据服务。',
        LLM_SECRET_REQUIRED: '新增模型或更改服务地址、模型 ID 时，请填写 API Key。',
        LLM_MODEL_NOT_FOUND: '服务返回 404，请检查 API 基础地址和模型 ID。',
        LLM_CONFIG_INVALID: '模型设置格式无效，请重新核对配置。',
        LLM_CONFIG_IO: '无法读取或保存本机模型配置。',
        MODEL_DB_IO: '无法读取或写入本机模型设置数据库。',
        MODEL_SETTINGS_CHANGED: '模型列表已在另一窗口更新，请重新打开设置后再保存。',
        LLM_MODEL_NAME_INVALID: '请输入最多 40 字的模型显示名称。',
        LLM_MODEL_NAME_EXISTS: '显示名称已存在，请更换名称或选中该模型编辑。',
        LLM_MODEL_LIMIT: '最多可保存 16 个文本模型。',
    };
    const errorText = (error: unknown) => fieldErrors[String(error)] ?? message(error);
    function editModel(value: Catalog, selected: string | null) {
        if (secretInput.current) secretInput.current.value = '';
        const nextConfig = selected ? value.models[selected] : {base_url: '', model: '', deadline_ms: 15000};
        setSelection(selected);
        setName(selected ?? '');
        setPreset('custom');
        setConfig(nextConfig);
        setBaseline({name: selected ?? '', config: nextConfig});
        setSecretTouched(false);
        setFeedback('');
    }
    useEffect(() => {
        if (!native) return;
        let active = true;
        setBusy(true);
        void invoke<Catalog>('semantic_settings', {request: {action: 'read'}})
             .then(value => {
                if (!active) return;
                setCatalog(value);
                editModel(value, value.active);
            })
            .catch(error => { if (active) {setFailed(true); setFeedback(errorText(error));} })
            .finally(() => { if (active) setBusy(false); });
        return () => { active = false; };
    }, []);
    async function apply(action: 'check' | 'save' | 'test_model' | 'activate'): Promise<{ok: boolean; error?: string}> {
        if (!native || busy) return {ok: false, error: '当前不可保存，请稍后重试。'};
        setBusy(true); setFailed(false); setFeedback('');
        const clean = {...config, base_url: config.base_url.trim(), model: config.model.trim()};
        try {
            if (action === 'save') {
                const input = secretInput.current;
                const secret = input?.value || undefined;
                if (input) input.value = '';
                const savedName = name.trim();
                const persisted = await invoke<Catalog>('semantic_settings',
                    {request: {action, name: savedName, original: selection, config: clean, secret}});
                setCatalog(persisted);
                editModel(persisted, savedName);
                setFeedback(secret ? '模型设置与加密后的 API Key 已写入数据库。'
                    : '模型设置已写入数据库，已保留原有密钥。');
            } else if (action === 'activate') {
                const persisted = await invoke<Catalog>('semantic_settings',
                    {request: {action, name: selection}});
                setCatalog(persisted);
                setFeedback('已设为默认模型。音画会话重载后使用该模型。');
            } else {
                await invoke('semantic_settings', {request: {action, name: selection}});
                setFeedback(action === 'test_model' ? '模型请求成功。' : '已保存的 API Key 可读取。');
            }
            return {ok: true};
        } catch (error) {
            const text = errorText(error);
            setFailed(true);
            setFeedback(text);
            return {ok: false, error: text};
        }
        finally { setBusy(false); }
    }
    const fields = [
        ['base_url', '服务地址', 2048, 'http://127.0.0.1:11434/v1'],
        ['model', '模型名称', 128, ''],
    ] as const;
    const disabled = !native || busy;
    const incomplete = fields.some(([key]) => !config[key].trim());
    const dirty = name !== baseline.name || JSON.stringify(config) !== JSON.stringify(baseline.config) || secretTouched;
    useDraftGuard('LLM 文本模型配置', dirty, () => apply('save'));
    return <section className="card" aria-label="LLM 文本模型配置">
        <div className="actions">
            <label htmlFor="llm-saved-model">已保存模型</label>
            <select id="llm-saved-model" value={selection ?? ''} disabled={disabled}
                onChange={event => editModel(catalog, event.target.value || null)}>
                <option value="">新增模型</option>
                {Object.keys(catalog.models).map(model => <option key={model} value={model}>
                    {model}{model === catalog.active ? '（默认）' : ''}
                </option>)}
            </select>
            <button disabled={disabled || !selection || selection === catalog.active}
                onClick={() => void apply('activate')}>设为默认</button>
        </div>
        {!selection && <div>
            <label htmlFor="llm-provider-preset">服务预设</label>
            <select id="llm-provider-preset" value={preset} disabled={disabled} onChange={event => {
                const key = event.target.value as keyof typeof presets;
                const selected = presets[key];
                setPreset(key);
                setName(key === 'custom' ? '' : selected.label);
                setConfig({...config, base_url: selected.url, model: selected.model});
                setFeedback('');
            }}>
                {Object.entries(presets).map(([key, provider]) => <option key={key} value={key}>{provider.label}</option>)}
            </select>
        </div>}
        <div>
            <label htmlFor="llm-profile-name">显示名称</label>
            <input id="llm-profile-name" value={name} maxLength={40} disabled={disabled}
                onChange={event => setName(event.target.value)}/>
        </div>
        {fields.map(([key, label, length, placeholder]) => <div key={key}>
            <label htmlFor={`semantic-${key}`}>{label}</label>
            <input id={`semantic-${key}`} value={config[key]} maxLength={length} placeholder={placeholder}
                disabled={disabled} onChange={event => {
                    setConfig({...config, [key]: event.target.value}); setFeedback('');
                }}/>
        </div>)}
        <div>
            <label htmlFor="semantic-secret">API Key{selection ? '（保留原密钥可留空）' : ''}</label>
            <input id="semantic-secret" ref={secretInput} type="password" autoComplete="new-password"
                maxLength={4096} disabled={disabled} onChange={() => setSecretTouched(true)}/>
        </div>
        <div className="actions">
            <button disabled={disabled || !selection} onClick={() => void apply('check')}>检查凭据</button>
            <button disabled={disabled || !selection} onClick={() => void apply('test_model')}>测试模型连接</button>
            <button disabled={disabled || incomplete || !name.trim()} onClick={() => void apply('save')}>保存模型设置</button>
        </div>
        <p>检查凭据和测试连接使用已保存的模型。测试连接会发送一次简短请求。</p>
        {feedback && <p role={failed ? 'alert' : 'status'}>{feedback}</p>}
    </section>;
}

export function AsrSettings() {
    type Config = {base_url: string; model: string; deadline_ms: number};
    type Catalog = {active: string | null; models: Record<string, Config>};
    const presets = {
        custom: {label: '自定义', url: '', model: ''},
        openai: {label: 'OpenAI Whisper', url: 'https://api.openai.com/v1', model: 'whisper-1'},
    };
    const [catalog, setCatalog] = useState<Catalog>({active: null, models: {}});
    const [selection, setSelection] = useState<string | null>(null);
    const [name, setName] = useState('');
    const [preset, setPreset] = useState<keyof typeof presets>('custom');
    const [config, setConfig] = useState<Config>({base_url: '', model: '', deadline_ms: 15000});
    const [baseline, setBaseline] = useState<{name: string; config: Config}>({name: '', config: {base_url: '', model: '', deadline_ms: 15000}});
    const [secretTouched, setSecretTouched] = useState(false);
    const [busy, setBusy] = useState(false);
    const [feedback, setFeedback] = useState('');
    const [failed, setFailed] = useState(false);
    const secretInput = useRef<HTMLInputElement>(null);
    const fieldErrors: Record<string, string> = {
        ASR_URL_INVALID: '服务地址格式无效。远程服务使用 HTTPS，本机服务可使用 HTTP。',
        ASR_URL_NEEDS_BASE: '只填写 API 基础地址，不要带 /audio/transcriptions 或 /chat/completions。',
        ASR_MODEL_INVALID: '请填写服务商提供的语音识别模型 ID。',
        ASR_CREDENTIAL_UNAVAILABLE: '无法读取已保存的 API Key。请在下方重新输入并保存。',
        ASR_SECRET_INVALID: 'API Key 为空、过长或含空白。请核对后重新输入。',
        ASR_CREDENTIAL_STORE_FAILED: '无法保护并保存 API Key，请检查 Windows 用户凭据服务。',
        ASR_SECRET_REQUIRED: '新增模型或更改服务地址、模型 ID 时，请填写 API Key。',
        ASR_MODEL_NOT_FOUND: '服务返回 404，请检查 API 基础地址和模型 ID。',
        ASR_CONFIG_INVALID: '语音识别设置格式无效，请重新核对配置。',
        ASR_MODEL_NAME_INVALID: '请输入最多 40 字的显示名称，并选中要操作的模型。',
        ASR_MODEL_NAME_EXISTS: '显示名称已存在，请更换名称或选中该模型编辑。',
        ASR_MODEL_LIMIT: '最多可保存 8 个语音识别模型。',
        ASR_REFERENCE_INVALID: '已保存的密钥引用无效，请在下方重新输入并保存。',
        ASR_CONFIG_IO: '无法读取或保存本机语音识别配置。',
        MODEL_DB_IO: '无法读取或写入本机模型设置数据库。',
        MODEL_SETTINGS_CHANGED: '模型列表已在另一窗口更新，请重新打开设置后再保存。',
    };
    const errorText = (error: unknown) => fieldErrors[String(error)] ?? message(error);
    function editModel(value: Catalog, selected: string | null) {
        if (secretInput.current) secretInput.current.value = '';
        const nextConfig = selected ? value.models[selected] : {base_url: '', model: '', deadline_ms: 15000};
        setSelection(selected);
        setName(selected ?? '');
        setPreset('custom');
        setConfig(nextConfig);
        setBaseline({name: selected ?? '', config: nextConfig});
        setSecretTouched(false);
        setFeedback('');
    }
    useEffect(() => {
        if (!native) return;
        let active = true;
        setBusy(true);
        void invoke<Catalog>('asr_settings', {request: {action: 'read'}})
             .then(value => {
                if (!active) return;
                setCatalog(value);
                editModel(value, value.active);
            })
            .catch(error => { if (active) {setFailed(true); setFeedback(errorText(error));} })
            .finally(() => { if (active) setBusy(false); });
        return () => { active = false; };
    }, []);
    async function apply(action: 'check' | 'save' | 'test_model' | 'activate'): Promise<{ok: boolean; error?: string}> {
        if (!native || busy) return {ok: false, error: '当前不可保存，请稍后重试。'};
        setBusy(true); setFailed(false); setFeedback('');
        const clean = {...config, base_url: config.base_url.trim(), model: config.model.trim()};
        try {
            if (action === 'save') {
                const input = secretInput.current;
                const secret = input?.value || undefined;
                if (input) input.value = '';
                const savedName = name.trim();
                const persisted = await invoke<Catalog>('asr_settings',
                    {request: {action, name: savedName, original: selection, config: clean, secret}});
                setCatalog(persisted);
                editModel(persisted, savedName);
                setFeedback(secret ? '语音识别设置与加密后的 API Key 已写入数据库。'
                    : '语音识别设置已写入数据库，已保留原有密钥。');
            } else if (action === 'activate') {
                const persisted = await invoke<Catalog>('asr_settings',
                    {request: {action, name: selection}});
                setCatalog(persisted);
                setFeedback('已设为默认语音识别模型。语音提问将优先使用该服务。');
            } else {
                await invoke('asr_settings', {request: {action, name: selection}});
                setFeedback(action === 'test_model' ? '语音转写请求成功，服务可访问。' : '已保存的 API Key 可读取。');
            }
            return {ok: true};
        } catch (error) {
            const text = errorText(error);
            setFailed(true);
            setFeedback(text);
            return {ok: false, error: text};
        }
        finally { setBusy(false); }
    }
    const fields = [
        ['base_url', '服务地址', 2048, 'https://api.openai.com/v1'],
        ['model', '模型名称', 128, 'whisper-1'],
    ] as const;
    const disabled = !native || busy;
    const incomplete = fields.some(([key]) => !config[key].trim());
    const dirty = name !== baseline.name || JSON.stringify(config) !== JSON.stringify(baseline.config) || secretTouched;
    useDraftGuard('ASR 语音识别模型配置', dirty, () => apply('save'));
    return <section className="card" aria-label="ASR 语音识别模型配置">
        <h2>ASR 语音识别模型</h2>
        <p>用于语音提问的语音转文本。保存后语音提问优先使用此服务；未保存时沿用文本模型网关（固定 whisper-1）。</p>
        <div className="actions">
            <label htmlFor="asr-saved-model">已保存模型</label>
            <select id="asr-saved-model" value={selection ?? ''} disabled={disabled}
                onChange={event => editModel(catalog, event.target.value || null)}>
                <option value="">新增模型</option>
                {Object.keys(catalog.models).map(model => <option key={model} value={model}>
                    {model}{model === catalog.active ? '（默认）' : ''}
                </option>)}
            </select>
            <button disabled={disabled || !selection || selection === catalog.active}
                onClick={() => void apply('activate')}>设为默认</button>
        </div>
        {!selection && <div>
            <label htmlFor="asr-provider-preset">服务预设</label>
            <select id="asr-provider-preset" value={preset} disabled={disabled} onChange={event => {
                const key = event.target.value as keyof typeof presets;
                const selected = presets[key];
                setPreset(key);
                setName(key === 'custom' ? '' : selected.label);
                setConfig({...config, base_url: selected.url, model: selected.model});
                setFeedback('');
            }}>
                {Object.entries(presets).map(([key, provider]) => <option key={key} value={key}>{provider.label}</option>)}
            </select>
        </div>}
        <div>
            <label htmlFor="asr-profile-name">显示名称</label>
            <input id="asr-profile-name" value={name} maxLength={40} disabled={disabled}
                onChange={event => setName(event.target.value)}/>
        </div>
        {fields.map(([key, label, length, placeholder]) => <div key={key}>
            <label htmlFor={`asr-${key}`}>{label}</label>
            <input id={`asr-${key}`} value={config[key]} maxLength={length} placeholder={placeholder}
                disabled={disabled} onChange={event => {
                    setConfig({...config, [key]: event.target.value}); setFeedback('');
                }}/>
        </div>)}
        <div>
            <label htmlFor="asr-secret">API Key{selection ? '（保留原密钥可留空）' : ''}</label>
            <input id="asr-secret" ref={secretInput} type="password" autoComplete="new-password"
                maxLength={4096} disabled={disabled} onChange={() => setSecretTouched(true)}/>
        </div>
        <div className="actions">
            <button disabled={disabled || !selection} onClick={() => void apply('check')}>检查凭据</button>
            <button disabled={disabled || !selection} onClick={() => void apply('test_model')}>测试语音转写</button>
            <button disabled={disabled || incomplete || !name.trim()} onClick={() => void apply('save')}>保存模型设置</button>
        </div>
        <p>测试语音转写会发送一段静音音频到已保存的服务，验证端点可访问；空转写结果视为成功。</p>
        {feedback && <p role={failed ? 'alert' : 'status'}>{feedback}</p>}
    </section>;
}

export function DanmakuBridgeSettings() {
    const [address, setAddress] = useState('');
    const [baseline, setBaseline] = useState('');
    const [busy, setBusy] = useState(false);
    const [feedback, setFeedback] = useState('');
    const [failed, setFailed] = useState(false);

    async function update(action: 'status' | 'configure_address', nextAddress = address): Promise<{ok: boolean; error?: string}> {
        if (!native) return {ok: false, error: '当前不可保存，请使用原生工作台。'};
        setBusy(true);
        try {
            const result = await invoke<{address: string}>('live_inbox', {
                action, address: action === 'configure_address' ? nextAddress : undefined,
            });
            setAddress(result.address);
            setBaseline(result.address);
            setFailed(false);
            setFeedback(action === 'configure_address' ? '已保存，直播与语音彩排共用。' : '');
            return {ok: true};
        } catch (error) {
            const text = message(error);
            setFailed(true);
            setFeedback(text);
            return {ok: false, error: text};
        } finally {
            setBusy(false);
        }
    }

    const dirty = address !== baseline;
    useDraftGuard('本机弹幕桥接收地址', dirty, () => update('configure_address'));
    useEffect(() => { void update('status'); }, []);

    return <section className="card" aria-label="本机弹幕桥设置">
        <h2>本机弹幕桥</h2>
        <label htmlFor="danmaku-bridge-address">本机接收地址</label>
        <input id="danmaku-bridge-address" type="url" maxLength={64}
            value={address} disabled={!native || busy} onChange={event => setAddress(event.target.value)}/>
        <button type="button" disabled={!native || busy || !address.trim()} onClick={() => void update('configure_address')}>
            保存接收地址
        </button>
        <button type="button" disabled={!native || busy || address === DEFAULT_BRIDGE_ADDRESS}
            onClick={() => void update('configure_address', DEFAULT_BRIDGE_ADDRESS)}>
            使用默认自动接入
        </button>
        <p>默认使用 <code>127.0.0.1:8796</code> 直连 danmaku 的事件流，接收抖音评论。请先开启 danmaku 的事件端口。</p>
        <p>直连事件流会自动接收评论、进房、关注、点赞与结算礼物，无需在 danmaku 配置转发；仍保留 <code>/api/danmaku</code> 接收自建 <code>nai_v1</code> 转发（用于其它采集端）。</p>
        {feedback && <p role={failed ? 'alert' : 'status'}>{feedback}</p>}
    </section>;
}

export function ChatConnections() {
    const platforms = {
        douyin: {name: '抖音', primary: '直播间 ID', secondary: '本机采集器 WebSocket 地址（可选）', hint: '采集器默认使用 ws://127.0.0.1:1089。'},
        bilibili: {name: '哔哩哔哩（B站）', primary: '直播间 ID', secondary: '', hint: '如需登录 Cookie，请在 danmaku 中配置。'},
        youtube: {name: 'YouTube', primary: '直播视频 ID', secondary: '频道 ID 或 @频道标识', hint: '填写直播视频 ID，或填写频道以便 danmaku 查找直播。'},
        wechat: {name: '微信视频号', primary: '本机浏览器调试端口（CDP）', secondary: '', hint: '默认端口为 9223，需与 danmaku 使用的浏览器一致。'},
        kuaishou: {name: '快手', primary: '直播用户 ID', secondary: '', hint: '填入直播链接 /u/ 后的用户 ID，登录 Cookie 在 danmaku 中配置。'},
    };
    type Platform = keyof typeof platforms;
    type Draft = {platform: Platform; room_id?: string; collector_url?: string; video_id?: string;
        channel?: string; cdp_port?: number; user_id?: string; application?: string};
    const [platform, setPlatform] = useState<Platform>('douyin');
    const [application, setApplication] = useState('');
    const [channel, setChannel] = useState('');
    const [baseline, setBaseline] = useState({application: '', channel: ''});
    const [busy, setBusy] = useState(false);
    const [feedback, setFeedback] = useState('');
    const [failed, setFailed] = useState(false);
    const [saved, setSaved] = useState(false);
    const leave = useLeave();
    const fields = platforms[platform];
    const ready = !!application.trim() || (platform === 'youtube' && !!channel.trim());

    function restore(draft: Draft) {
        const nextApplication = draft.room_id ?? draft.video_id ?? draft.user_id ??
            (draft.cdp_port !== undefined ? String(draft.cdp_port) :
                draft.platform === 'douyin' ? draft.channel ?? '' : '');
        const nextChannel = draft.platform === 'youtube' ? draft.channel ?? '' : draft.collector_url ?? '';
        setApplication(nextApplication);
        setChannel(nextChannel);
        setBaseline({application: nextApplication, channel: nextChannel});
    }

    function currentDraft(): Draft {
        const first = application.trim();
        const second = channel.trim();
        switch (platform) {
            case 'douyin': return {platform, room_id: first, collector_url: second || undefined};
            case 'bilibili': return {platform, room_id: first};
            case 'youtube': return {platform, video_id: first || undefined, channel: second || undefined};
            case 'wechat': return {platform, cdp_port: /^\d{1,5}$/.test(first) ? Number(first) : 0};
            case 'kuaishou': return {platform, user_id: first};
        }
    }

    const errorText = (code: unknown) => code === 'CHAT_CONFIG_INVALID'
        ? '请按字段提示填写采集参数。账号或房间标识可用字母、数字、下划线和短横线。'
        : code === 'CHAT_CONFIG_IO' || code === 'MODEL_DB_IO' ? '无法读取或保存本机平台草稿。'
        : code === 'MODEL_SETTINGS_CHANGED' ? '草稿已在另一窗口更新，请重新打开设置。' : message(code);

    useEffect(() => {
        let active = true;
        const initial = platform === 'wechat' ? '9223' : '';
        setApplication(initial); setChannel(''); setSaved(false); setFeedback('');
        setBaseline({application: initial, channel: ''});
        if (!native) return;
        setBusy(true);
        void invoke<Draft | null>('chat_config', {request: {action: 'read', platform}})
            .then(draft => {
                if (!active || !draft) return;
                restore(draft);
                setSaved(true);
            })
            .catch(code => { if (active) { setFailed(true); setFeedback(errorText(code)); } })
            .finally(() => { if (active) setBusy(false); });
        return () => { active = false; };
    }, [platform]);

    async function apply(action: 'check' | 'save'): Promise<{ok: boolean; error?: string}> {
        if (!native || busy) return {ok: false, error: '当前不可保存，请稍后重试。'};
        setBusy(true); setFailed(false); setFeedback('');
        try {
            const draft = await invoke<Draft>('chat_config', {request: {
                action, draft: currentDraft()
            }});
            if (action === 'save') {
                restore(draft);
                setSaved(true);
            }
            setFeedback(action === 'save' ? '平台草稿已保存到本机数据库。' : '配置格式有效。');
            return {ok: true};
        } catch (code) {
            const text = errorText(code);
            setFailed(true);
            setFeedback(text);
            return {ok: false, error: text};
        }
        finally { setBusy(false); }
    }
    const dirty = application !== baseline.application || channel !== baseline.channel;
    useDraftGuard('直播平台接入配置', dirty, () => apply('save'));

    return <section className="card" aria-label="直播弹幕接入">
        <h2>直播弹幕接入</h2>
        <label htmlFor="chat-platform">直播平台</label>
        <select id="chat-platform" value={platform} disabled={busy}
            onChange={e => {
                const next = e.target.value as Platform;
                if (next !== platform) leave(() => setPlatform(next));
            }}>
            {Object.entries(platforms).map(([id, item]) => <option key={id} value={id}>{item.name}</option>)}
        </select>
        <label htmlFor="chat-target">{fields.primary}</label>
        <input id="chat-target" maxLength={platform === 'wechat' ? 5 : 128}
            inputMode={platform === 'wechat' ? 'numeric' : undefined}
            value={application} disabled={busy || !native}
            onChange={e => {setApplication(e.target.value); setSaved(false); setFeedback('');}}/>
        {fields.secondary && <>
            <label htmlFor="chat-secondary">{fields.secondary}</label>
            <input id="chat-secondary" maxLength={128} value={channel} disabled={busy || !native}
                onChange={e => {setChannel(e.target.value); setSaved(false); setFeedback('');}}/>
        </>}
        <p>{fields.hint}</p>
        <p>此处保存 NAI 本机配置。直播间采集请在 danmaku 配置并启动。</p>
        <div className="actions">
            <button disabled={!native || busy || !ready} onClick={() => void apply('check')}>检查配置</button>
            <button disabled={!native || busy || !ready} onClick={() => void apply('save')}>保存配置</button>
        </div>
        <p>{saved ? '配置已保存' : '当前配置未保存'} · 授权未验证 · 未连接</p>
        {feedback && <p role={failed ? 'alert' : 'status'}>{feedback}</p>}
    </section>;
}


export function NetworkProxySettings() {
    type State = {enabled: boolean; url: string};
    const [state, setState] = useState<State>({enabled: false, url: ''});
    const [baseline, setBaseline] = useState<State>({enabled: false, url: ''});
    const [busy, setBusy] = useState(false);
    const [feedback, setFeedback] = useState('');
    const [failed, setFailed] = useState(false);
    const proxyErrors: Record<string, string> = {
        PROXY_URL_REQUIRED: '已启用代理但未填写代理地址，请填写后保存。',
        PROXY_URL_INVALID: '代理地址无效：请使用 http:// 或 https:// 开头的地址，例如 http://127.0.0.1:7890。',
        MODEL_SETTINGS_CHANGED: '代理设置已在另一窗口更新，请重新打开设置后再保存。',
        MODEL_DB_IO: '无法读取或保存本机代理设置。',
    };
    const errorText = (error: unknown) => proxyErrors[String(error)] ?? message(error);
    useEffect(() => {
        if (!native) return;
        let active = true;
        setBusy(true);
        void invoke<State>('network_proxy', {request: {action: 'read'}})
            .then(value => { if (active) {setState(value); setBaseline(value);} })
            .catch(error => { if (active) {setFailed(true); setFeedback(errorText(error));} })
            .finally(() => { if (active) setBusy(false); });
        return () => { active = false; };
    }, []);
    async function save(next: State): Promise<{ok: boolean; error?: string}> {
        if (!native || busy) return {ok: false, error: '当前不可保存，请稍后重试。'};
        setBusy(true); setFailed(false); setFeedback('');
        const clean = {enabled: next.enabled, url: next.url.trim()};
        try {
            const persisted = await invoke<State>('network_proxy',
                {request: {action: 'save', enabled: clean.enabled, url: clean.url}});
            setState(persisted);
            setBaseline(persisted);
            setFeedback(persisted.enabled
                ? '已开启：文本模型等外部请求将经由代理访问；本机 127.0.0.1 服务不受影响。'
                : '已关闭：外部请求直连。');
            return {ok: true};
        } catch (error) {
            const text = errorText(error);
            setFailed(true);
            setFeedback(text);
            return {ok: false, error: text};
        } finally { setBusy(false); }
    }
    const dirty = JSON.stringify(state) !== JSON.stringify(baseline);
    useDraftGuard('网络代理设置', dirty, () => save(state));
    return <section className="card" aria-label="网络代理设置">
        <h2>网络代理</h2>
        <label htmlFor="network-proxy-enabled">
            <input id="network-proxy-enabled" type="checkbox" checked={state.enabled} disabled={!native || busy}
                onChange={event => {setState({...state, enabled: event.target.checked}); setFeedback('');}}/>
            {' '}为外部请求启用代理
        </label>
        <label htmlFor="network-proxy-url">代理地址</label>
        <input id="network-proxy-url" type="url" placeholder="http://127.0.0.1:7890" maxLength={256}
            value={state.url} disabled={!native || busy}
            onChange={event => {setState({...state, url: event.target.value}); setFeedback('');}}/>
        <div className="actions">
            <button type="button" disabled={!native || busy || !dirty} onClick={() => void save(state)}>保存代理设置</button>
        </div>
        <p>开启后，文本模型等外部请求经由所填代理访问；本机 <code>127.0.0.1</code> 语音与模型服务始终直连。代理需自行在本机运行。</p>
        {feedback && <p role={failed ? 'alert' : 'status'}>{feedback}</p>}
    </section>;
}
