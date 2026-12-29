// V61 functional panels (model config, inbox/bridge, knowledge, media, memory, safety, evidence).
// Relocated from the retired two-page voice workbench without changing their command contracts.
// 2026-12-29 batch 3: operator-facing summary/refresh/read actions first, diagnostic
// crash-point and raw cursor controls collapsed behind explicit advanced sections.
import { useEffect, useState } from 'react';
import { invoke } from './api';
import { native, message } from './core';
import { MEMORY_DOMAIN_LABELS, MEMORY_SCOPE_LABELS, summarizeMemoryEntries } from './operator-model';

export interface MemoryResponse {
    view: {
        schema_version: number;
        domains: string[];
        entries: Array<{
            key: string;
            domain: string;
            subject: {platform: string; room: string; uid: string};
            logical_key: string;
            source: string;
            version: number;
            expires_at_ms: number | null;
            usable_scope: string;
            content: string;
        }>;
        tombstone_count: number;
        temp_context_count: number;
        played_fact_count: number;
        history_len: number;
        resume: {
            program_id: string;
            branch_id: string;
            version: number;
            sample_offset: number;
            sentence_index: number;
            source: string;
            at_ms: number;
        } | null;
        prefetch_epoch: number;
    };
    prefetch_valid: boolean;
    matches?: unknown[];
}

interface CheckpointResponse {
    view: {
        active: Array<{
            task_id: string;
            epoch: number;
            expected_samples: number;
            last_played_sample: number;
            state: string;
            synthesized: boolean;
            prefetch_cancelled: boolean;
        }>;
        cleared: unknown[];
        dispositions: unknown[];
        committed_tx_count: number;
        restart_epoch: number;
    };
    state: string | null;
}

function hasInvalidNumbers(request: Record<string, unknown>): boolean {
    return Object.values(request).some(value => typeof value === 'number' && !Number.isSafeInteger(value));
}

export function SevenDomainMemoryPanel() {
    const [memory, setMemory] = useState<MemoryResponse | null>(null);
    const [checkpoint, setCheckpoint] = useState<CheckpointResponse | null>(null);
    const [domain, setDomain] = useState('audience');
    const [scope, setScope] = useState('decision');
    const [platform, setPlatform] = useState('douyin');
    const [room, setRoom] = useState('');
    const [uid, setUid] = useState('');
    const [logicalKey, setLogicalKey] = useState('');
    const [source, setSource] = useState('operator:ui');
    const [content, setContent] = useState('');
    const [expiresAt, setExpiresAt] = useState('');
    const [ttlMs, setTtlMs] = useState('60000');
    const [programId, setProgramId] = useState('');
    const [branchId, setBranchId] = useState('');
    const [version, setVersion] = useState('1');
    const [sampleOffset, setSampleOffset] = useState('4800');
    const [playbackState, setPlaybackState] = useState('Complete');
    const [checkedEpoch, setCheckedEpoch] = useState('');
    const [taskId, setTaskId] = useState('');
    const [taskEpoch, setTaskEpoch] = useState('1');
    const [expectedSamples, setExpectedSamples] = useState('4800');
    const [confirmedSamples, setConfirmedSamples] = useState('4800');
    const [crashPoint, setCrashPoint] = useState('after-first-sample');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');

    async function applyMemory(request: Record<string, unknown>) {
        if (!native) return;
        if (hasInvalidNumbers(request)) { setError('数字字段须为有效整数，请核对后重试。'); return; }
        setBusy(true);
        setError('');
        try {
            setMemory(await invoke<MemoryResponse>('memory', {request}));
        } catch (reason) {
            setError(message(reason));
        } finally {
            setBusy(false);
        }
    }

    async function applyCheckpoint(request: Record<string, unknown>) {
        if (!native) return;
        if (hasInvalidNumbers(request)) { setError('数字字段须为有效整数，请核对后重试。'); return; }
        setBusy(true);
        setError('');
        try {
            setCheckpoint(await invoke<CheckpointResponse>('playback_checkpoint_command', {request}));
        } catch (reason) {
            setError(message(reason));
        } finally {
            setBusy(false);
        }
    }

    function refresh() {
        void applyMemory({action: 'status'});
        void applyCheckpoint({action: 'status'});
    }

    useEffect(refresh, []);

    const view = memory?.view;
    const cp = checkpoint?.view;
    const entryFields = {
        domain, platform: platform.trim(), room: room.trim(), uid: uid.trim(),
        logical_key: logicalKey.trim(), source: source.trim(), scope,
        content: content.trim(), expires_at_ms: expiresAt.trim() ? Number(expiresAt.trim()) : null,
    };

    return <div className="card">
        <div className="between">
            <h2>记忆中心</h2>
            <button type="button" disabled={!native || busy} onClick={refresh}>刷新状态</button>
        </div>
        <p className="hint">工作、会话、观众、节目、剧情、运营、人设七域严格隔离；观众按平台、房间与可靠 UID 隔离，禁止按昵称合并。纠错、遗忘与过期均使旧预取代次失效，已播出事实只追加不改写。续讲游标仅由设备 Complete 推进；部分与未知禁止自动续播。</p>
        <p role="status">记忆代次：{view?.prefetch_epoch ?? '-'} · 条目 {view?.entries.length ?? 0} · 临时上下文 {view?.temp_context_count ?? 0} · 已播事实 {view?.played_fact_count ?? 0} · 墓碑 {view?.tombstone_count ?? 0}</p>
        {view?.resume && <p role="status">续讲断点：{view.resume.program_id} / {view.resume.branch_id} · 版本 {view.resume.version} · 采样 {view.resume.sample_offset} · 第 {view.resume.sentence_index + 1} 句</p>}
        <ul>
            {summarizeMemoryEntries(view?.entries).map((line, index) => <li key={index}>{line}</li>)}
        </ul>
        <div className="actions">
            <label htmlFor="mem-domain">域</label>
            <select id="mem-domain" value={domain} onChange={e => setDomain(e.target.value)} disabled={busy}>
                {['work', 'session', 'audience', 'program', 'story', 'operations', 'persona'].map(item => <option key={item} value={item}>{MEMORY_DOMAIN_LABELS[item] ?? item}（{item}）</option>)}
            </select>
            <label htmlFor="mem-scope">可用范围</label>
            <select id="mem-scope" value={scope} onChange={e => setScope(e.target.value)} disabled={busy}>
                {['decision', 'summary', 'prefetch', 'playback'].map(item => <option key={item} value={item}>{MEMORY_SCOPE_LABELS[item] ?? item}（{item}）</option>)}
            </select>
            <label htmlFor="mem-check-epoch">核验预取代次</label>
            <input id="mem-check-epoch" value={checkedEpoch} onChange={e => setCheckedEpoch(e.target.value)} placeholder="旧代次" disabled={busy}/>
            <button type="button" disabled={!native || busy || !checkedEpoch.trim()}
                onClick={() => void applyMemory({action: 'check-prefetch', epoch: Number(checkedEpoch.trim())})}>核验</button>
            {checkedEpoch.trim() && memory && <span role="status">{memory.prefetch_valid ? '预取仍有效' : '预取已失效，旧内容禁止出声'}</span>}
            <button type="button" disabled={!native || busy}
                onClick={() => void applyMemory({action: 'query', domain, platform: platform.trim(), room: room.trim(), uid: uid.trim(), scope})}>按身份检索</button>
            <button type="button" disabled={!native || busy}
                onClick={() => void applyMemory({action: 'summary', scope})}>跨场摘要</button>
            <button type="button" disabled={!native || busy} onClick={() => void applyMemory({action: 'purge-expired'})}>清理过期</button>
        </div>
        {memory?.matches && <details><summary>检索 / 摘要结果（{memory.matches.length}）</summary>
            <pre>{JSON.stringify(memory.matches, null, 2)}</pre>
        </details>}
        <details>
            <summary>诊断：记忆写入与游标维护（高级）</summary>
            <p className="hint">下列操作直接写入隔离数据根，仅用于本机取证与崩溃演练；不替代真实互动产生的记忆。</p>
            <div className="actions">
                <label htmlFor="mem-platform">平台</label>
                <input id="mem-platform" value={platform} onChange={e => setPlatform(e.target.value)} disabled={busy}/>
                <label htmlFor="mem-room">房间</label>
                <input id="mem-room" value={room} onChange={e => setRoom(e.target.value)} disabled={busy}/>
                <label htmlFor="mem-uid">UID</label>
                <input id="mem-uid" value={uid} onChange={e => setUid(e.target.value)} disabled={busy}/>
                <label htmlFor="mem-key">逻辑键</label>
                <input id="mem-key" value={logicalKey} onChange={e => setLogicalKey(e.target.value)} disabled={busy}/>
                <label htmlFor="mem-source">来源</label>
                <input id="mem-source" value={source} onChange={e => setSource(e.target.value)} disabled={busy}/>
                <label htmlFor="mem-content">内容</label>
                <input id="mem-content" value={content} onChange={e => setContent(e.target.value)} disabled={busy}/>
                <label htmlFor="mem-expires">过期毫秒时间戳</label>
                <input id="mem-expires" value={expiresAt} onChange={e => setExpiresAt(e.target.value)} placeholder="留空=不过期" disabled={busy}/>
            </div>
            <div className="actions">
                <button type="button" disabled={!native || busy || !logicalKey.trim() || !content.trim()}
                    onClick={() => void applyMemory({action: 'remember', ...entryFields}).then(() => { setContent(''); })}>写入记忆</button>
                <button type="button" disabled={!native || busy || !logicalKey.trim() || !content.trim()}
                    onClick={() => void applyMemory({action: 'correct', ...entryFields}).then(() => { setContent(''); })}>纠错（新版本）</button>
                <button type="button" disabled={!native || busy || !logicalKey.trim()}
                    onClick={() => void applyMemory({action: 'forget', domain, platform: platform.trim(), room: room.trim(), uid: uid.trim(), logical_key: logicalKey.trim()})}>遗忘</button>
                <label htmlFor="mem-ttl">无 UID 临时上下文 TTL 毫秒</label>
                <input id="mem-ttl" value={ttlMs} onChange={e => setTtlMs(e.target.value)} disabled={busy}/>
                <button type="button" disabled={!native || busy || !content.trim()}
                    onClick={() => void applyMemory({action: 'temporary-context', platform: platform.trim(), room: room.trim(), source: source.trim(), content: content.trim(), ttl_ms: Number(ttlMs.trim())}).then(() => { setContent(''); })}>仅存临时上下文</button>
                <button type="button" disabled={!native || busy} onClick={() => void applyMemory({action: 'rollback'})}>回滚上一份状态</button>
            </div>
            <div className="actions">
                <label htmlFor="mem-program">节目 ID</label>
                <input id="mem-program" value={programId} onChange={e => setProgramId(e.target.value)} disabled={busy}/>
                <label htmlFor="mem-branch">分支 ID</label>
                <input id="mem-branch" value={branchId} onChange={e => setBranchId(e.target.value)} disabled={busy}/>
                <label htmlFor="mem-version">版本</label>
                <input id="mem-version" value={version} onChange={e => setVersion(e.target.value)} disabled={busy}/>
                <label htmlFor="mem-offset">采样偏移</label>
                <input id="mem-offset" value={sampleOffset} onChange={e => setSampleOffset(e.target.value)} disabled={busy}/>
                <label htmlFor="mem-playback">设备回执</label>
                <select id="mem-playback" value={playbackState} onChange={e => setPlaybackState(e.target.value)} disabled={busy}>
                    {['Complete', 'Partial', 'Unknown'].map(item => <option key={item} value={item}>{item}</option>)}
                </select>
                <button type="button" disabled={!native || busy || !programId.trim() || !branchId.trim()}
                    onClick={() => void applyMemory({action: 'commit-resume', program_id: programId.trim(), branch_id: branchId.trim(),
                        version: Number(version.trim()), sample_offset: Number(sampleOffset.trim()), sentence_index: 0,
                        playback_state: playbackState, source: 'device:complete'})}>提交续讲游标</button>
            </div>
        </details>
        <details>
            <summary>诊断：D03 提交前崩溃与去重事务（高级）</summary>
            <p role="status">活跃任务 {cp?.active.length ?? 0} · 已提交事务 {cp?.committed_tx_count ?? 0} · 重启代次 {cp?.restart_epoch ?? 0} · 显式处置 {cp?.dispositions.length ?? 0}</p>
            <div className="actions">
                <label htmlFor="cp-task">任务 ID</label>
                <input id="cp-task" value={taskId} onChange={e => setTaskId(e.target.value)} disabled={busy}/>
                <label htmlFor="cp-epoch">导演 epoch</label>
                <input id="cp-epoch" value={taskEpoch} onChange={e => setTaskEpoch(e.target.value)} disabled={busy}/>
                <label htmlFor="cp-expected">预期采样</label>
                <input id="cp-expected" value={expectedSamples} onChange={e => setExpectedSamples(e.target.value)} disabled={busy}/>
                <label htmlFor="cp-confirmed">设备确认采样</label>
                <input id="cp-confirmed" value={confirmedSamples} onChange={e => setConfirmedSamples(e.target.value)} disabled={busy}/>
                <label htmlFor="cp-crash">崩溃点</label>
                <select id="cp-crash" value={crashPoint} onChange={e => setCrashPoint(e.target.value)} disabled={busy}>
                    {['pending-synthesis', 'synthesized-not-played', 'after-first-sample', 'after-last-sample-before-commit'].map(item => <option key={item} value={item}>{item}</option>)}
                </select>
            </div>
            <div className="actions">
                <button type="button" disabled={!native || busy || !taskId.trim()}
                    onClick={() => void applyCheckpoint({action: 'prepare', task_id: taskId.trim(), epoch: Number(taskEpoch.trim()), expected_samples: Number(expectedSamples.trim())})}>登记任务</button>
                <button type="button" disabled={!native || busy || !taskId.trim()}
                    onClick={() => void applyCheckpoint({action: 'synthesized', task_id: taskId.trim(), epoch: Number(taskEpoch.trim())})}>合成完成</button>
                <button type="button" disabled={!native || busy || !taskId.trim()}
                    onClick={() => void applyCheckpoint({action: 'sample', task_id: taskId.trim(), epoch: Number(taskEpoch.trim()), sample_offset: 960})}>首采样</button>
                <button type="button" disabled={!native || busy || !taskId.trim()}
                    onClick={() => void applyCheckpoint({action: 'sample', task_id: taskId.trim(), epoch: Number(taskEpoch.trim()), sample_offset: Number(expectedSamples.trim())})}>末采样</button>
                <button type="button" disabled={!native || busy || !taskId.trim()}
                    onClick={() => void applyCheckpoint({action: 'device-complete', task_id: taskId.trim(), epoch: Number(taskEpoch.trim()), confirmed_samples: Number(confirmedSamples.trim())})}>设备终态回执</button>
                <button type="button" disabled={!native || busy || !taskId.trim()}
                    onClick={() => void applyCheckpoint({action: 'crash', task_id: taskId.trim(), point: crashPoint})}>注入崩溃</button>
                <button type="button" disabled={!native || busy} onClick={() => void applyCheckpoint({action: 'restart'})}>重启恢复</button>
                <button type="button" disabled={!native || busy || !taskId.trim()}
                    onClick={() => void applyCheckpoint({action: 'resolve-unknown', task_id: taskId.trim(), disposition: 'explicit-discard', verified_samples: null})}>未知显式丢弃</button>
                <button type="button" disabled={!native || busy || !taskId.trim()}
                    onClick={() => void applyCheckpoint({action: 'resolve-unknown', task_id: taskId.trim(), disposition: 'explicit-complete-after-verification', verified_samples: Number(confirmedSamples.trim())})}>核实后显式完播</button>
                <button type="button" disabled={!native || busy || !taskId.trim()}
                    onClick={() => void applyCheckpoint({action: 'cancel', task_id: taskId.trim()})}>取消任务</button>
            </div>
            {cp?.active.map(record => <p key={record.task_id} role="status">任务 {record.task_id} · epoch {record.epoch} · {record.state} · 已播采样 {record.last_played_sample}/{record.expected_samples}{record.prefetch_cancelled ? ' · 预取已取消' : ''}</p>)}
        </details>
        {error && <p role="alert">{error}</p>}
    </div>;
}
