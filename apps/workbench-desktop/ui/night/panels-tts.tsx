// V61 functional panels (model config, inbox/bridge, knowledge, media, memory, safety, evidence).
// Relocated from the retired two-page voice workbench without changing their command contracts.
import { useEffect, useRef, useState } from 'react';
import { invoke } from './api';
import { native, message } from './core';
import { useDraftGuard } from './guard';
import { TIMING } from './timing';









export function TtsSettings() {
    type Voice = {model: string; voice: string; language: string};
    type Provider = {audiocpp: Voice} | {qwen: Voice};
    const defaultAudiocpp = {model: 'cosyvoice3', voice: '', language: 'chinese'};
    const defaultQwen = {model: 'qwen3-tts-1.7b-customvoice', voice: 'vivian', language: 'chinese'};
    const empty = {endpoint: 'http://127.0.0.1:50000/v1', provider: {audiocpp: defaultAudiocpp} as Provider | null};
    type Draft = typeof empty;
    type Catalog = {active: string | null; models: Record<string, Draft>};
    const [catalog, setCatalog] = useState<Catalog>({active: null, models: {}});
    const [name, setName] = useState('');
    const [draft, setDraft] = useState(empty);
    const [baseline, setBaseline] = useState<{name: string; draft: Draft}>({name: '', draft: empty});
    const [busy, setBusy] = useState(false);
    const [feedback, setFeedback] = useState<{text: string; failed: boolean}>();
    const [voiceChoices, setVoiceChoices] = useState<string[] | null>(null);
    const [voicesBusy, setVoicesBusy] = useState(false);
    const [libraryOpen, setLibraryOpen] = useState(false);
    const errorText = (error: unknown) => error === 'TTS_CONFIG_INVALID'
        ? '请核对本机服务地址与模型、音色、语言。'
        : error === 'TTS_CONFIG_INCOMPLETE' ? '请完整填写语音服务配置。'
        : error === 'TTS_QWEN_CHECK_FAILED' ? '无法发现 Qwen3-TTS 服务、模型或音色，请核对配置。'
        : error === 'TTS_AUDIOCPP_CHECK_FAILED' ? '无法连接 audiocpp 语音服务，或所选音色不可用；请核对配置。'
        : error === 'TTS_MODEL_NAME_INVALID' ? '请输入 1–40 个字符的配置名称，最多保存 8 项。'
        : error === 'TTS_CONFIG_IO' ? '无法读取或保存语音配置。' : message(error);

    function edit(next: string, models = catalog.models) {
        const loaded = Object.hasOwn(models, next) ? models[next] : empty;
        setName(next);
        setDraft(loaded);
        setBaseline({name: next, draft: loaded});
        setFeedback(undefined);
        setVoiceChoices(null);
    }

    async function loadVoices(target?: Draft) {
        const source = target ?? draft;
        if (!native || voicesBusy || !source.provider || !('audiocpp' in source.provider)) return;
        setVoicesBusy(true);
        try {
            const list = await invoke<string[]>('tts_voices', {
                request: {endpoint: source.endpoint, provider: source.provider},
            });
            setVoiceChoices(list);
        } catch (error) {
            setVoiceChoices(null);
            setFeedback({text: errorText(error), failed: true});
        } finally {
            setVoicesBusy(false);
        }
    }

    useEffect(() => {
        let active = true;
        if (!native) return;
        setBusy(true);
        void invoke<Catalog>('tts_settings', {request: {action: 'read'}})
            .then(value => {
                if (!active) return;
                setCatalog(value);
                edit(value.active ?? '', value.models);
                const selected = value.active ? value.models[value.active] : undefined;
                if (selected?.provider && 'audiocpp' in selected.provider) void loadVoices(selected);
            })
            .catch(error => { if (active) setFeedback({text: errorText(error), failed: true}); })
            .finally(() => { if (active) setBusy(false); });
        return () => { active = false; };
    }, []);

    async function apply(action: 'check' | 'save' | 'activate'): Promise<{ok: boolean; error?: string}> {
        if (!native || busy) return {ok: false, error: '当前不可保存，请稍后重试。'};
        setBusy(true);
        setFeedback(undefined);
        try {
            const value = await invoke<Catalog>('tts_settings', {
                request: action === 'activate' ? {action, name} : action === 'check' ? {action, draft} : {action, name, draft},
            });
            if (action !== 'check') setCatalog(value);
            if (action === 'save') {
                const savedName = name.trim();
                setName(savedName);
                setBaseline({name: savedName, draft});
            }
            setFeedback({failed: false, text: action === 'save' ? '语音配置已保存。'
                : action === 'activate' ? '已选为默认语音配置，重启工作台或重新应用音画设置后生效。'
                : draft.provider && 'qwen' in draft.provider ? '已发现所选 Qwen3-TTS 模型和音色。' : '语音服务可连接且当前空闲。'});
            if (action === 'check') void loadVoices();
            return {ok: true};
        } catch (error) {
            const text = errorText(error);
            setFeedback({text, failed: true});
            return {ok: false, error: text};
        } finally { setBusy(false); }
    }
    const disabled = !native || busy;
    const voice = draft.provider ? ('qwen' in draft.provider ? draft.provider.qwen : draft.provider.audiocpp) : null;
    const incomplete = !draft.endpoint.trim() || !voice || !voice.model.trim() || !voice.language.trim()
        || (draft.provider !== null && 'qwen' in draft.provider && !voice.voice.trim());
    const saved = Object.hasOwn(catalog.models, name) ? catalog.models[name] : undefined;
    const dirty = JSON.stringify({name, draft}) !== JSON.stringify(baseline);
    useDraftGuard('语音模型配置', dirty, () => apply('save'));
    return <section className="card" aria-label="语音模型配置">
        <h2>语音模型配置</h2>
        <p>默认配置：{catalog.active ?? '随本机音画设置'}。</p>
        <label htmlFor="tts-profile">已保存的配置</label>
        <select id="tts-profile" value={saved ? name : ''} disabled={disabled} onChange={event => edit(event.target.value)}>
            <option value="">新建配置</option>
            {Object.keys(catalog.models).map(model => <option key={model}>{model}</option>)}
        </select>
        <label htmlFor="tts-profile-name">配置名称</label>
        <input id="tts-profile-name" value={name} maxLength={40} disabled={disabled} onChange={event => setName(event.target.value)}/>
        <label htmlFor="tts-provider">语音服务类型</label>
        <select id="tts-provider" value={draft.provider && 'qwen' in draft.provider ? 'qwen' : 'audiocpp'} disabled={disabled}
            onChange={event => {
                setVoiceChoices(null);
                const next = event.target.value === 'qwen'
                    ? {...empty, endpoint: 'http://127.0.0.1:8000/v1', provider: {qwen: defaultQwen} as Provider}
                    : {...empty, endpoint: 'http://127.0.0.1:50000/v1', provider: {audiocpp: defaultAudiocpp} as Provider};
                setDraft(next);
                if ('audiocpp' in (next.provider ?? {})) void loadVoices(next);
            }}>
            <option value="audiocpp">audiocpp（CosyVoice3 GGUF）· 整句返回</option>
            <option value="qwen">Qwen3-TTS · 整句返回</option>
        </select>
        <label htmlFor="tts-endpoint">本机服务地址</label>
        <input id="tts-endpoint" value={draft.endpoint} maxLength={256} disabled={disabled}
            onChange={event => { setVoiceChoices(null); setDraft({...draft, endpoint: event.target.value}); }}/>
        {voice && ([['model', '模型名称'], ['voice', '音色'], ['language', '语言']] as const).map(([key, label]) => <div key={key}>
            <label htmlFor={'tts-voice-' + key}>{label}</label>
            {key === 'voice' && draft.provider && 'audiocpp' in draft.provider && voiceChoices !== null
                ? <select id="tts-voice-voice" value={voice.voice} disabled={disabled}
                    onChange={event => {
                        setDraft({...draft, provider: {audiocpp: {...voice, voice: event.target.value}}});
                        setFeedback(undefined);
                    }}>
                    <option value="">服务端默认音色</option>
                    {voiceChoices.map(choice => <option key={choice} value={choice}>{choice}</option>)}
                    {voice.voice && !voiceChoices.includes(voice.voice) &&
                        <option value={voice.voice}>{voice.voice}（不在服务端列表）</option>}
                </select>
                : <input id={'tts-voice-' + key} value={voice[key]} maxLength={128} disabled={disabled}
                onChange={event => {
                    const next = {...voice, [key]: event.target.value};
                    setDraft({...draft, provider: draft.provider && 'qwen' in draft.provider ? {qwen: next} : {audiocpp: next}});
                    setFeedback(undefined);
                }}/>}
            {key === 'voice' && draft.provider && 'audiocpp' in draft.provider && <>
                <p>留空使用服务端默认音色（由 audiocpp 配置的音色预设决定）。</p>
                <button type="button" disabled={disabled || voicesBusy || incomplete}
                    onClick={() => void loadVoices()}>{voicesBusy ? '正在读取…' : voiceChoices === null ? '读取可选音色' : '刷新音色列表'}</button>
                <button type="button" disabled={disabled} onClick={() => setLibraryOpen(true)}>音色库</button>
            </>}
        </div>)}
        <div className="actions">
            <button disabled={disabled || incomplete} onClick={() => void apply('check')}>检查语音服务</button>
            <button disabled={disabled || incomplete || !name.trim()} onClick={() => void apply('save')}>保存语音配置</button>
            <button disabled={disabled || !saved || catalog.active === name || JSON.stringify(saved) !== JSON.stringify(draft)}
                onClick={() => void apply('activate')}>设为默认</button>
        </div>
        {feedback && <p role={feedback.failed ? 'alert' : 'status'}>{feedback.text}</p>}
        {libraryOpen && <>
            <div className="drawer-backdrop" onClick={() => setLibraryOpen(false)}/>
            <aside className="drawer" aria-label="音色库">
                <div className="drawer-head">
                    <h2>音色库</h2>
                    <button type="button" onClick={() => setLibraryOpen(false)}>关闭</button>
                </div>
                <VoiceLibrary onChanged={id => {
                    void loadVoices();
                    if (id && draft.provider && 'audiocpp' in draft.provider) {
                        setDraft({...draft, provider: {audiocpp: {...draft.provider.audiocpp, voice: id}}});
                        setFeedback({failed: false, text: '已选中新音色，保存语音配置后生效。'});
                    }
                }}/>
            </aside>
        </>}
    </section>;
}

type VoiceEntry = {
    id: string; name: string; origin: 'upload' | 'record'; reference_text: string;
    sha256: string; duration_ms: number; sample_rate: number;
    rights_confirmed_at: number; state: 'pending' | 'active';
};
type VoiceManage = {config_path: string; endpoint: string; restart: string[]};
type VoiceLibraryView = {entries: VoiceEntry[]; manage: VoiceManage; outcome?: {id?: string; state: string; detail: string}};

export function VoiceLibrary({onChanged}: {onChanged?: (id?: string) => void}) {
    const [view, setView] = useState<VoiceLibraryView>({entries: [], manage: {config_path: '', endpoint: '', restart: []}});
    const [name, setName] = useState('');
    const [referenceText, setReferenceText] = useState('');
    const [rights, setRights] = useState(false);
    const [busy, setBusy] = useState<string | null>(null);
    const [feedback, setFeedback] = useState<{text: string; failed: boolean}>();
    const [confirmDelete, setConfirmDelete] = useState<string | null>(null);
    const [manageOpen, setManageOpen] = useState(false);
    const [managePath, setManagePath] = useState('');
    const [manageEndpoint, setManageEndpoint] = useState('');
    const [manageProgram, setManageProgram] = useState('');
    const [manageArgs, setManageArgs] = useState('');
    const [recording, setRecording] = useState(false);
    const [recorded, setRecorded] = useState<{url: string; duration_ms: number; overflowed: boolean} | null>(null);
    const recordTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
    const outcomeText: Record<string, string> = {
        VOICE_STORED: '已入库。注册到语音服务并生效后，可在上方音色下拉中选择。',
        VOICE_PENDING_NO_MANAGE: '已保存为「待重启」：在下方配置语音服务管理信息后可一键注册；或手工把预设加入 audiocpp 配置并重启。',
        VOICE_PENDING_MANUAL_RESTART: '预设已写入语音服务配置；重启语音服务后生效，之后点击「注册」确认状态。',
        VOICE_REGISTERED: '音色已生效，可在上方语音配置点「刷新音色列表」后选择。',
        VOICE_DELETED: '音色已删除，服务端预设已移除并生效。',
    };
    const errorText = (error: unknown) => error === 'VOICE_RIGHTS_REQUIRED' ? '请确认拥有该声音的使用权后再上传。'
        : error === 'VOICE_NAME_INVALID' ? '请输入 1–40 个字符的音色名称。'
        : error === 'VOICE_TEXT_INVALID' ? '请填写 2–200 字的参考文本，内容应与音频一致。'
        : error === 'VOICE_INVALID' ? '请选择本机 WAV 音频文件。'
        : error === 'VOICE_SIZE' ? '音频文件需在 20 MiB 以内。'
        : error === 'VOICE_FORMAT' ? '仅支持 PCM 16-bit、8–48kHz、单/双声道的 WAV 文件。'
        : error === 'VOICE_DURATION' ? '参考音频时长需在 2–60 秒之间。'
        : error === 'VOICE_DUPLICATE' ? '相同内容的音频已在音色库中。'
        : error === 'VOICE_LIMIT' ? '音色库最多 16 条，请先删除不再使用的音色。'
        : error === 'VOICE_NOT_FOUND' ? '音色不存在或已被删除。'
        : error === 'VOICE_MANAGE_INVALID' ? '服务管理配置无效：配置文件需完整路径，地址以 http:// 或 https:// 开头。'
        : error === 'VOICE_SERVICE_CONFIG_IO' ? '无法读写语音服务配置文件，请核对路径与权限。'
        : error === 'VOICE_SERVICE_CONFIG_INVALID' ? '语音服务配置文件不是有效的 JSON 对象。'
        : error === 'VOICE_SERVICE_PRESET_LIMIT' ? '服务端音色预设已达上限。'
        : error === 'VOICE_RESTART_FAILED' ? '服务重启命令执行失败；音色保持「待重启」，配置已写入。'
        : error === 'VOICE_RESTART_TIMEOUT' ? '等待服务生效超时；音色保持「待重启」，确认服务状态后可重新注册。'
        : error === 'VOICE_MANAGE_INCOMPLETE' ? '请先填写语音服务管理信息。'
        : error === 'VOICE_RECORD_UNAVAILABLE' ? '没有可用的录音设备，或设备被占用。'
        : error === 'VOICE_RECORD_NOT_STARTED' ? '没有正在进行的录制，请先录制。'
        : error === 'VOICE_RECORD_TOO_SHORT' ? '录制太短（不足 2 秒），请重试。'
        : message(error);

    function adopt(value: VoiceLibraryView) {
        setView(value);
        setManagePath(value.manage.config_path);
        setManageEndpoint(value.manage.endpoint);
        setManageProgram(value.manage.restart[0] ?? '');
        setManageArgs(value.manage.restart.slice(1).join(' '));
    }

    useEffect(() => {
        let active = true;
        if (!native) return;
        void invoke<VoiceLibraryView>('voice_library', {request: {action: 'list'}})
            .then(value => { if (active) adopt(value); })
            .catch(() => {});
        return () => { active = false; };
    }, []);

    async function apply(request: Record<string, unknown>, busyLabel: string) {
        if (!native || busy) return;
        setBusy(busyLabel);
        setFeedback(undefined);
        try {
            const value = await invoke<VoiceLibraryView>('voice_library', {request});
            adopt(value);
            if (value.outcome) {
                setFeedback({failed: false, text: outcomeText[value.outcome.detail] ?? value.outcome.detail});
                onChanged?.(value.outcome.id);
            }
            setConfirmDelete(null);
        } catch (error) {
            if (error === 'VOICE_IN_USE' && request.action === 'delete') {
                setConfirmDelete(String(request.id));
            } else {
                setFeedback({text: errorText(error), failed: true});
            }
        } finally { setBusy(null); }
    }

    const disabled = !native || busy !== null;

    async function recordStart() {
        if (!native || disabled || recording) return;
        setFeedback(undefined);
        try {
            await invoke('voice_record', {action: 'start'});
            setRecorded(null);
            setRecording(true);
            recordTimer.current = setTimeout(() => void recordStop(), TIMING.voiceRecordLimit);
        } catch (error) {
            setFeedback({text: errorText(error), failed: true});
        }
    }

    async function recordStop() {
        if (!native || !recording) return;
        if (recordTimer.current) { clearTimeout(recordTimer.current); recordTimer.current = null; }
        setRecording(false);
        try {
            const result = await invoke<{duration_ms: number; overflowed: boolean; audio: string}>(
                'voice_record', {action: 'stop'});
            setRecorded({url: 'data:audio/wav;base64,' + result.audio, duration_ms: result.duration_ms, overflowed: result.overflowed});
        } catch (error) {
            setFeedback({text: errorText(error), failed: true});
        }
    }

    return <section className="card voice-library-card" aria-label="音色库">
        <p>上传或录制 2–60 秒的参考音频，注册为语音服务的具名音色。仅上传本人或已获授权的声音；音频只保存在本机。</p>
        {view.entries.length > 0 && <table className="voice-table">
            <thead><tr><th>名称</th><th>来源</th><th>时长</th><th>状态</th><th>操作</th></tr></thead>
            <tbody>{view.entries.map(entry => <tr key={entry.id}>
                <td>{entry.name}</td>
                <td>{entry.origin === 'record' ? '录制' : '上传'}</td>
                <td>{Math.round(entry.duration_ms / 100) / 10} 秒</td>
                <td>{entry.state === 'active' ? '已生效' : '待重启'}</td>
                <td>
                    {entry.state !== 'active' &&
                        <button type="button" disabled={disabled} onClick={() => void apply({action: 'register', id: entry.id}, entry.id)}>
                            {busy === entry.id ? '正在注册…' : '注册'}</button>}
                    {confirmDelete === entry.id
                        ? <>
                            <span>正被语音配置引用，确认删除？</span>
                            <button type="button" disabled={disabled} onClick={() => void apply({action: 'delete', id: entry.id, force: true}, entry.id)}>确认删除</button>
                            <button type="button" disabled={disabled} onClick={() => setConfirmDelete(null)}>取消</button>
                        </>
                        : <button type="button" disabled={disabled} onClick={() => void apply({action: 'delete', id: entry.id}, entry.id)}>删除</button>}
                </td>
            </tr>)}</tbody>
        </table>}
        <label htmlFor="voice-clone-name">音色名称</label>
        <input id="voice-clone-name" value={name} maxLength={40} disabled={disabled} onChange={event => setName(event.target.value)}/>
        <label htmlFor="voice-clone-text">参考文本（与音频内容一致）</label>
        <input id="voice-clone-text" value={referenceText} maxLength={200} disabled={disabled}
            placeholder="例如：你好，这是数字人直播。" onChange={event => setReferenceText(event.target.value)}/>
        <label><input type="checkbox" checked={rights} disabled={disabled} onChange={event => setRights(event.target.checked)}/>
            我确认拥有该声音的使用权（本人声音或已获书面授权）</label>
        <div className="actions">
            <button disabled={disabled || !rights || !name.trim() || referenceText.trim().length < 2}
                onClick={() => void apply({action: 'upload', name, reference_text: referenceText, rights}, 'upload')}>
                {busy === 'upload' ? '正在上传…' : '上传音频并入库'}</button>
            {recording
                ? <button type="button" onClick={() => void recordStop()}>停止录制（最长 60 秒）</button>
                : <button type="button" disabled={disabled} onClick={() => void recordStart()}>录制参考音频</button>}
            {recorded && !recording &&
                <button disabled={disabled || !rights || !name.trim() || referenceText.trim().length < 2}
                    onClick={() => void apply({action: 'save_recording', name, reference_text: referenceText, rights}, 'upload')}>
                    {busy === 'upload' ? '正在保存…' : '保存录制为音色'}</button>}
        </div>
        {recorded && !recording && <>
            <p>录制完成（{Math.round(recorded.duration_ms / 100) / 10} 秒{recorded.overflowed ? '，设备中断了部分采样，请试听确认' : ''}），试听满意后保存：</p>
            <audio controls src={recorded.url}/>
        </>}
        {recording && <p role="status">正在录制，最长 60 秒；请朗读上方参考文本。</p>}
        <details open={manageOpen} onToggle={event => setManageOpen(event.currentTarget.open)}>
            <summary>语音服务管理（自动注册到 audiocpp）</summary>
            <p>填写 audiocpp 配置文件路径与重启命令后，注册会自动合并音色预设、重启服务并确认生效。留空则只入库，给出手工步骤。</p>
            <label htmlFor="voice-manage-path">audiocpp 配置文件路径</label>
            <input id="voice-manage-path" value={managePath} maxLength={1024} disabled={disabled}
                placeholder="例如 C:\\nai\\audiocpp\\cosyvoice3.json" onChange={event => setManagePath(event.target.value)}/>
            <label htmlFor="voice-manage-endpoint">服务地址</label>
            <input id="voice-manage-endpoint" value={manageEndpoint} maxLength={512} disabled={disabled}
                placeholder="http://127.0.0.1:50000/v1" onChange={event => setManageEndpoint(event.target.value)}/>
            <label htmlFor="voice-manage-program">重启命令程序（可选）</label>
            <input id="voice-manage-program" value={manageProgram} maxLength={1024} disabled={disabled}
                placeholder="例如 powershell" onChange={event => setManageProgram(event.target.value)}/>
            <label htmlFor="voice-manage-args">重启命令参数（空格分隔，可选）</label>
            <input id="voice-manage-args" value={manageArgs} maxLength={1024} disabled={disabled}
                placeholder="-File C:\\nai\\restart-audiocpp.ps1" onChange={event => setManageArgs(event.target.value)}/>
            <div className="actions">
                <button disabled={disabled} onClick={() => {
                    const program = manageProgram.trim();
                    const restart = program ? [program, ...manageArgs.split(' ').filter(Boolean)] : [];
                    void apply({action: 'manage_save', config_path: managePath, endpoint: manageEndpoint, restart}, 'manage');
                }}>{busy === 'manage' ? '正在保存…' : '保存管理信息'}</button>
            </div>
        </details>
        {feedback && <p role={feedback.failed ? 'alert' : 'status'}>{feedback.text}</p>}
    </section>;
}

