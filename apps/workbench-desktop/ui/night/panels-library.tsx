// V61 functional panels (model config, inbox/bridge, knowledge, media, memory, safety, evidence).
// Relocated from the retired two-page voice workbench without changing their command contracts.
import { useEffect, useRef, useState, type FormEvent } from 'react';
import { invoke } from './api';
import { native, message } from './core';
import { useGo } from './nav';
import { Modal } from './ui';
import { datetimeLocalToMs, formatDateTime, libraryNextStep, type NarrativeCatalog } from './studio-model';

type VideoCategory = {name: string; videos: {name: string; bytes: number}[]};
type VideoReference = {path: string; status: string | null; entries: {relative: string; bytes: number | null}[]};
type VideoCatalog = {categories: VideoCategory[]; references: VideoReference[]};
type VideoRequest = {action: 'list' | 'add-reference'}
    | {action: 'create-category' | 'import'; category: string}
    | {action: 'remove-reference'; path: string};

function VideoRows({rows}: {rows: {name: string; bytes: number | null}[]}) {
    return <div className="video-table-wrap"><table className="video-table">
        <thead><tr><th>名称 / 相对路径</th><th>类型</th><th>大小</th></tr></thead>
        <tbody>{rows.map(row => <tr key={row.name}><td>{row.name}</td>
            <td>{row.bytes === null ? '目录' : '视频文件'}</td>
            <td>{row.bytes === null ? '—' : new Intl.NumberFormat('zh-CN').format(row.bytes) + ' 字节'}</td>
        </tr>)}</tbody>
    </table></div>;
}

const videoErrors: Record<string, string> = {
    BUSY: '正在处理其他素材，请稍后重试。',
    VIDEO_CATEGORY_INVALID: '请输入 1–40 个字符，可使用文字、数字、空格、下划线和连字符。',
    VIDEO_CATEGORY_EXISTS: '该分类已存在。',
    VIDEO_CATEGORY_LIMIT: '最多可保存 64 个分类。',
    VIDEO_FILE_EXISTS: '分类中已有同名视频，原文件已保留。',
    VIDEO_FILE_SIZE: '视频为空、超过 512 MB，或在导入期间发生变化。',
    VIDEO_FILE_INVALID: '请选择普通的 MP4、MOV、MKV 或 WebM 文件。',
    VIDEO_FILE_LIMIT: '每个分类最多保存 256 个文件。',
    VIDEO_REFERENCE_UNAVAILABLE: '目录不可访问，或部分子目录读取失败。',
    VIDEO_REFERENCE_LIMIT: '最多保存 8 个本地引用目录。',
    VIDEO_REFERENCE_SCAN_LIMIT: '目录扫描达到数量或层级上限，仅显示已读取的条目。',
    VIDEO_LIBRARY_PATH_REJECTED: '视频库位置不可用，请检查分类目录。',
};

export function VideoLibrary() {
    const [catalog, setCatalog] = useState<VideoCatalog>({categories: [], references: []});
    const {categories, references} = catalog;
    const [selected, setSelected] = useState('');
    const [name, setName] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');
    const category = categories.find(entry => entry.name === selected) ?? categories[0];

    async function operate(request: VideoRequest) {
        if (!native) return;
        setBusy(true);
        setError('');
        try {
            const entries = await invoke<VideoCatalog>('video_catalog', {request});
            setCatalog(entries);
            if (request.action === 'create-category') {
                setSelected(request.category);
                setName('');
            }
        } catch (reason) {
            setError(videoErrors[String(reason)] ?? '无法读取或更新本机视频库。');
        } finally {
            setBusy(false);
        }
    }

    useEffect(() => { void operate({action: 'list'}); }, []);

    return <div className="card">
        <form onSubmit={event => { event.preventDefault(); void operate({action: 'create-category', category: name.trim()}); }}>
            <label htmlFor="video-category-name">新建分类</label>
            <div className="actions video-library-actions">
                <input id="video-category-name" value={name} maxLength={40}
                    onChange={event => setName(event.target.value)}/>
                <button disabled={!native || busy || !name.trim()}>新建分类</button>
            </div>
        </form>
        <label htmlFor="video-category-select">视频分类目录</label>
        <select id="video-category-select" value={category?.name ?? ''} disabled={busy || !categories.length}
            onChange={event => setSelected(event.target.value)}>
            {!categories.length && <option value="">暂无分类</option>}
            {categories.map(entry => <option key={entry.name}>{entry.name}</option>)}
        </select>
        <div className="actions video-library-actions">
            <button type="button" disabled={!native || busy || !category}
                onClick={() => category && void operate({action: 'import', category: category.name})}>导入视频</button>
            <button type="button" disabled={!native || busy} onClick={() => void operate({action: 'list'})}>刷新</button>
        </div>
        {busy && <p role="status">正在处理视频库…</p>}
        {error && <p role="alert" className="error">{error}</p>}
        {category && (category.videos.length ? <VideoRows rows={category.videos}/>
            : <p>这个分类还没有视频。</p>)}
        <p>本机导入会复制原文件。支持 MP4、MOV、MKV、WebM，单个文件最大 512 MiB。</p>
        <section>
            <h2>本地引用目录</h2>
            <button type="button" disabled={!native || busy} onClick={() => void operate({action: 'add-reference'})}>选择本地目录</button>
            <p>引用保留原文件位置，自动读取子目录。刷新可查看目录中的变化。</p>
            {references.map(reference => <details key={reference.path} open>
                <summary>{reference.path.replace(/^\\\\\?\\/, '')}</summary>
                <button type="button" disabled={!native || busy}
                    onClick={() => void operate({action: 'remove-reference', path: reference.path})}>取消引用</button>
                {reference.status && <p role="status">{videoErrors[reference.status]}</p>}
                {reference.entries.length ? <VideoRows rows={reference.entries.map(entry => ({name: entry.relative, bytes: entry.bytes}))}/>
                    : <p>没有可显示的目录或视频文件。</p>}
            </details>)}
        </section>
    </div>;
}


const narrativeStatus: Record<string, string> = {
    NARRATIVE_REFERENCE_UNAVAILABLE: '目录失效，请重定位或重新授权',
    NARRATIVE_UNAUTHORIZED: '授权已撤权或过期',
    NARRATIVE_SCAN_LIMIT: '超出扫描上限',
    NARRATIVE_FILE_TOO_LARGE: '含超限文件',
};

export function NarrativeLibraryPanel() {
    const go = useGo();
    const [catalog, setCatalog] = useState<NarrativeCatalog | null>(null);
    const [path, setPath] = useState('');
    const [until, setUntil] = useState('');
    const [relocateFrom, setRelocateFrom] = useState('');
    const [relocateTo, setRelocateTo] = useState('');
    const [revoking, setRevoking] = useState<string | null>(null);
    const [cleared, setCleared] = useState(false);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');
    const pathInput = useRef<HTMLInputElement>(null);

    async function apply(request: Record<string, unknown>): Promise<boolean> {
        if (!native) return false;
        setBusy(true);
        setError('');
        try {
            setCatalog(await invoke<NarrativeCatalog>('narrative_library', {request}));
            return true;
        } catch (reason) {
            setError(message(reason));
            return false;
        } finally {
            setBusy(false);
        }
    }

    useEffect(() => { void apply({action: 'list'}); }, []);

    function addReference(event: FormEvent) {
        event.preventDefault();
        const raw = until.trim();
        const untilMs = raw ? datetimeLocalToMs(raw) : null;
        if (raw && untilMs === null) {
            setError('授权截止时间格式无效，请重新选择。');
            return;
        }
        void apply({action: 'add-reference', path: path.trim(), authorized_until_ms: untilMs}).then(ok => {
            if (!ok) return;
            setPath('');
            setUntil('');
            setCleared(false);
        });
    }

    const config = catalog?.config ?? {selection: 'random_without_replacement', on_exhaustion: 'rotate', default_weight: 1};
    const nextStep = libraryNextStep(catalog, cleared);
    return <div className="card">
        <h2>授权内容库</h2>
        <p className="hint">仅索引显式授权的 TXT/Markdown 目录，同文多路径按稳定内容身份去重；不复制目录，不影响手输讲稿的纯语音入口。</p>
        <form onSubmit={addReference}>
            <label htmlFor="narrative-path">授权目录绝对路径</label>
            <input id="narrative-path" ref={pathInput} value={path} onChange={e => setPath(e.target.value)} placeholder="D://stories" disabled={busy}/>
            <label htmlFor="narrative-until">授权截止时间（可选，留空为长期有效）</label>
            <input id="narrative-until" type="datetime-local" value={until} onChange={e => setUntil(e.target.value)} disabled={busy}/>
            <div className="actions">
                <button type="submit" disabled={!native || busy || !path.trim()}>添加授权目录</button>
                <button type="button" disabled={!native || busy} onClick={() => void apply({action: 'refresh'})}>复检并重建索引</button>
            </div>
        </form>
        {catalog && <>
            <div className="actions">
                <label htmlFor="narrative-selection">选材策略</label>
                <select id="narrative-selection" value={config.selection} disabled={busy}
                    onChange={e => void apply({action: 'set-config', config: {...config, selection: e.target.value}})}>
                    <option value="random_without_replacement">随机无放回</option>
                    <option value="sequential">顺序</option>
                    <option value="interest_weighted">兴趣加权</option>
                </select>
                <label htmlFor="narrative-exhaustion">耗尽策略</label>
                <select id="narrative-exhaustion" value={config.on_exhaustion} disabled={busy}
                    onChange={e => void apply({action: 'set-config', config: {...config, on_exhaustion: e.target.value}})}>
                    <option value="rotate">换轮继续</option>
                    <option value="end">有界结束</option>
                </select>
                <label htmlFor="narrative-weight">默认权重</label>
                <input id="narrative-weight" type="number" min={1} max={100} value={config.default_weight} disabled={busy}
                    onChange={e => void apply({action: 'set-config', config: {...config, default_weight: Number(e.target.value)}})}/>
            </div>
            <p role="status">有效条目 {catalog.entries} · 第 {catalog.round} 轮 · 本轮已播 {catalog.used_in_round} · 剩余 {catalog.remaining_in_round} · 已提交句 {catalog.history}</p>
            {catalog.checkpoint && <p role="status">断点 {catalog.checkpoint.content_id.slice(0, 12)} · 第 {catalog.checkpoint.sentence_index + 1} 句
                {catalog.checkpoint.pending ? ' · 待提交' : ''}{catalog.checkpoint.unknown ? ' · 位置未知，已禁止自动续播' : ''}</p>}
            <ul>
                {catalog.references.map(reference => <li key={reference.path}>
                    <span>{reference.path} · {reference.files} 个文件 · {reference.authorized_until_ms === null ? '长期有效' : '授权至 ' + formatDateTime(reference.authorized_until_ms)}
                        {reference.status ? ` · ${narrativeStatus[reference.status] ?? message(reference.status)}` : ''}</span>
                    <button type="button" disabled={!native || busy}
                        onClick={() => { setRelocateFrom(reference.path); setRelocateTo(reference.path); }}>重定位</button>
                    <button type="button" disabled={!native || busy}
                        onClick={() => setRevoking(reference.path)}>撤权移除</button>
                </li>)}
            </ul>
            {nextStep && <div className="note" role="status">
                <p>{nextStep.text}</p>
                {nextStep.kind === 'reauthorize' && <button type="button" className="link" disabled={busy}
                    onClick={() => pathInput.current?.focus()}>填写授权目录</button>}
                {nextStep.kind !== 'clear' && <button type="button" className="link" onClick={() => go(0)}>前往直播工作台</button>}
            </div>}
            {relocateFrom && <div className="actions">
                <label htmlFor="narrative-relocate">重定位到新目录</label>
                <input id="narrative-relocate" value={relocateTo} onChange={e => setRelocateTo(e.target.value)} disabled={busy}/>
                <button type="button" disabled={!native || busy || !relocateTo.trim()}
                    onClick={() => void apply({action: 'relocate-reference', from: relocateFrom, to: relocateTo.trim()})
                        .then(ok => { if (ok) { setRelocateFrom(''); setRelocateTo(''); } })}>确认重定位</button>
                <button type="button" disabled={busy} onClick={() => setRelocateFrom('')}>取消</button>
            </div>}
            <div className="actions">
                <button type="button" disabled={!native || busy} onClick={() => void apply({action: 'rollback'})}>回滚上一份配置</button>
                <button type="button" disabled={!native || busy || !catalog.checkpoint?.unknown}
                    onClick={() => void apply({action: 'clear-unknown'}).then(ok => { if (ok) setCleared(true); })}>清除未知位置</button>
                <button type="button" className="primary" disabled={!native || busy || catalog.entries === 0}
                    onClick={() => void apply({action: 'list'})}>刷新状态</button>
            </div>
        </>}
        {error && <p role="alert">{error}</p>}
        {revoking && <Modal title="确认撤权移除" onClose={() => { if (!busy) setRevoking(null); }}>
            <p>将撤权并移除授权目录：<code>{revoking}</code></p>
            <p className="hint">撤权后该目录立即退出选材索引，不会删除原文件。若当前正在讲述其中内容，当前句完播后会报「授权已撤权」（NARRATIVE_UNAUTHORIZED），播放位置被标为未知；后续需要重新授权并清除未知位置，才能继续从内容库开播。</p>
            <div className="actions">
                <button type="button" className="danger" disabled={!native || busy}
                    onClick={() => { const target = revoking; void apply({action: 'remove-reference', path: target}).then(ok => { if (ok) setRevoking(null); }); }}>确认撤权</button>
                <button type="button" disabled={busy} onClick={() => setRevoking(null)}>取消</button>
            </div>
        </Modal>}
    </div>;
}

