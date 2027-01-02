// Page 0 — 直播工作台. Three-column night grid: stage + 导演 on the left,
// realtime inbox on the right, following docs/nai-studio-night.html.
import { useEffect, useRef, useState } from 'react';
import { invoke, LiveKind as Kind } from './api';
import { native, loopStatus, localGenerationActive, LocalElapsed, monotonicNow, message } from './core';
import { useSession } from './session';
import { useGo } from './nav';
import { Icon, Line, Modal, Tag } from './ui';
import { DouyinReplay, FaqDrill, FaqPreview, LiveInbox } from './panels';
import { deviceLevel, deviceSamples } from './level-model';
import { libraryBeginState, type NarrativeCatalog } from './studio-model';
import { TIMING } from './timing';
import { useLiveFrame, publishMirrorState, openStageWindow } from './stage';

function useBusySeconds(active: boolean) {
    const [started, setStarted] = useState<number | null>(null);
    const [seconds, setSeconds] = useState(0);
    useEffect(() => {
        if (!active) { setStarted(null); setSeconds(0); return; }
        setStarted(monotonicNow());
        setSeconds(0);
    }, [active]);
    useEffect(() => {
        if (started === null) return;
        const timer = setInterval(() => setSeconds(Math.floor((monotonicNow() - started) / 1000)), TIMING.clockTick);
        return () => clearInterval(timer);
    }, [started]);
    return seconds;
}

function clampClock(seconds: number) {
    const safe = Math.max(0, seconds);
    return String(Math.floor(safe / 60)).padStart(2, '0') + ':' + String(safe % 60).padStart(2, '0');
}

export function LiveDesk() {
    const s = useSession();
    const go = useGo();
    const [modal, setModal] = useState<'lineup' | 'insert' | 'decision' | 'avatar' | null>(null);
    const [menu, setMenu] = useState(false);
    const [library, setLibrary] = useState<NarrativeCatalog | null>(null);
    const screenRef = useRef<HTMLElement>(null);
    const {view} = s;
    const busy = view.busy;
    useEffect(() => {
        if (!native) return;
        let active = true;
        void invoke<NarrativeCatalog>('narrative_library', {request: {action: 'list'}})
            .then(value => { if (active) setLibrary(value); })
            .catch(() => { if (active) setLibrary(null); });
        return () => { active = false; };
    }, [view.busy]);
    const beginState = libraryBeginState(library, busy);
    const choosing = s.visualBusy;
    const audioOnly = view.code === 'VIDEO_CONFIG_REQUIRED';
    const seconds = useBusySeconds(busy);
    const mutedNow = s.safety.muted;
    const lamp = busy && !mutedNow && !s.safety.takeover;
    const liveLabel = mutedNow ? '静音' : s.safety.takeover ? '人工' : busy ? 'LIVE' : view.kind === Kind.KIND_STOPPED ? '已结束' : '待机';
    const samples = deviceSamples(view);
    const level = deviceLevel(view);
    const dirText = [loopStatus(s.looping, s.rounds), s.status].filter(Boolean).join(' ');
    const preview = s.visual?.preview;
    const portraits = s.visual?.previews ?? [];
    const multiAvatar = portraits.length > 1;
    const portraitStage = s.visual?.output_ratio === 'portrait';
    const ratioLabel = portraitStage ? '9:16（适应手机）' : '16:9（适应电脑或电视）';
    const nextRatioLabel = portraitStage ? '16:9（适应电脑或电视）' : '9:16（适应手机）';
    const liveFrame = useLiveFrame(busy && !audioOnly);
    useEffect(() => {
        publishMirrorState({
            script: s.script, segment: s.segment, segmentIndex: s.segmentIndex, segments: s.segments.length,
            busy, ratio: portraitStage ? '9:16' : '16:9', preview: preview ?? null,
            label: liveLabel, seconds,
        });
    }, [s.script, s.segment, s.segmentIndex, s.segments.length, busy, portraitStage, preview, liveLabel, seconds]);
    function closeMenu(refocus: () => void) {
        setMenu(false);
        refocus();
    }
    useEffect(() => {
        if (!menu) return;
        const dismiss = (event: MouseEvent) => {
            if (!(event.target as HTMLElement).closest('.settingsWrap')) setMenu(false);
        };
        document.addEventListener('mousedown', dismiss);
        return () => document.removeEventListener('mousedown', dismiss);
    }, [menu]);
    function switchAvatar(step: number) {
        if (s.visualBusy) return;
        const current = portraits.findIndex(portrait => portrait.id === s.visual?.selected);
        const target = current < 0
            ? (step > 0 ? 0 : portraits.length - 1)
            : (current + step + portraits.length) % portraits.length;
        const next = portraits[target];
        if (next && next.id !== s.visual?.selected) {
            void s.updateVisual({action: 'select_portrait', id: next.id});
        }
    }

    function primary() {
        if (!native) return;
        if (busy) { void s.act('live_stop'); return; }
        if (audioOnly) { void s.act('live_begin_audio', {text: s.script}); return; }
        s.oneClick(s.script);
    }
    function fullscreen() {
        if (document.fullscreenElement) { void document.exitFullscreen(); return; }
        const request = screenRef.current?.requestFullscreen?.();
        if (request) void request.catch(() => s.toast('浏览器未允许全屏'));
    }
    function toggleOutputRatio() {
        if (!native || busy || s.visualBusy) return;
        void s.updateVisual({ action: 'set_output_ratio', ratio: portraitStage ? 'landscape' : 'portrait' });
    }
    return <div className="desk">
        <div className="nightgrid">
            <div className="mainstage">
                <div className="player">
                    <div className={'stage ' + (portraitStage ? 'portrait' : 'landscape')}>
                    <section className={'screen ' + (portraitStage ? 'portrait' : 'landscape')} id="screen"
                        data-ratio={portraitStage ? '9:16' : '16:9'} ref={screenRef} aria-label="舞台预览">
                        {audioOnly || (!liveFrame && !preview)
                            ? <div className="audioStage"><strong>{audioOnly ? '语音模式 · 无画面' : '未选择肖像'}</strong><span className="levelTag" role="note">{level.text}</span></div>
                            : liveFrame
                                ? <img className="liveFrame" alt="实时舞台画面" src={liveFrame} />
                                : <img alt="本场数字人形象预览" src={preview ?? undefined} />}
                        {s.visualBusy && s.visualPending && <div className="stageLoading" role="status">
                            <i className="spinner" aria-hidden="true" />
                            <span>{s.visualPending}</span>
                            <small>正在加载数字人资源，请稍候…</small>
                        </div>}
                        <div className="overlay top between">
                            <div className="glass liveChip">
                                <i className={'lamp' + (lamp ? ' hot' : '')} />
                                {liveLabel}
                                <span>{clampClock(seconds)}</span>
                            </div>
                            <div className="row avatarSwitch">
                                <button className="glass square" onClick={() => setModal('avatar')}
                                    aria-label="数字人形象" title="数字人形象：选择与上传肖像">
                                    <Icon name="user" />
                                </button>
                                <button className="glass square" onClick={() => switchAvatar(-1)}
                                    aria-label="上一位数字人" title="切换上一位数字人"
                                    disabled={!multiAvatar || s.visualBusy || busy}>
                                    <Icon name="left" />
                                </button>
                                <button className="glass square" onClick={() => switchAvatar(1)}
                                    aria-label="下一位数字人" title="切换下一位数字人"
                                    disabled={!multiAvatar || s.visualBusy || busy}>
                                    <Icon name="right" />
                                </button>
                                <div className="settingsWrap">
                                    <button className="glass" onClick={() => setMenu(open => !open)}
                                        aria-label="画面与输出设置" aria-expanded={menu} aria-haspopup="menu"
                                        title="画面与输出设置：独立舞台与输出设置">
                                        <Icon name="tune" />
                                    </button>
                                    {menu && <div className="stageMenu" role="menu" aria-label="画面与输出">
                                        <button type="button" role="menuitem" onClick={() => closeMenu(() => {
                                            void openStageWindow().then(error => {
                                                if (error) s.toast(error);
                                            });
                                        })}>
                                            <Icon name="video" /><span>独立舞台</span>
                                        </button>
                                        <button type="button" role="menuitem" onClick={() => closeMenu(() => go(10))}>
                                            <Icon name="tune" /><span>输出设置</span>
                                        </button>
                                    </div>}
                                </div>
                            </div>
                        </div>
                        <div className="overlay bottom">
                            <div className="caption">{s.script ? s.segment : ''}</div>
                            <div className="between meta">
                                <div className="row grow">
                                    <b className="ellipsis">{voiceModeLabel(audioOnly)}</b>
                                    <small>第 {s.segmentIndex + 1} / {s.segments.length} 段</small>
                                </div>
                                <div className="row metaActions">
                                    <button className="plain ratioBtn" type="button"
                                        disabled={!native || s.visualBusy || busy}
                                        data-ratio={portraitStage ? '9:16' : '16:9'}
                                        aria-label={`当前 ${ratioLabel}，点击切换为 ${nextRatioLabel}`}
                                        title={`当前 ${ratioLabel}，点击切换为 ${nextRatioLabel}`}
                                        onClick={toggleOutputRatio}>
                                        <Icon name={portraitStage ? 'ratioTall' : 'ratioWide'} />
                                    </button>
                                    <button className="plain" onClick={fullscreen} aria-label="全屏" title="全屏"><Icon name="full" /></button>
                                </div>
                            </div>
                        </div>
                    </section>
                    </div>
                    <div className="playercontrols">
                        <div className="wavebox">
                            <time>{clampClock(seconds)}</time>
                            <div className="soundline" aria-hidden="true">
                                <div className="sampleTrack"><i style={{width: samples.percent + '%'}} /></div>
                            </div>
                            <time>第 {s.segmentIndex + 1}/{s.segments.length} 段</time>
                        </div>
                        <p className="deviceLine" role="status">
                            <span className="levelTag">{level.text}</span>
                            {level.available && <span className="levelMeter" aria-hidden="true"><i style={{width: level.peakPercent + '%'}} /></span>}
                            <span className="device-samples">{samples.text}</span>
                        </p>
                        <div className="transport">
                            <div className="row">
                                <button className="plain wide" onClick={() => setModal('lineup')} title="直播进程与高级播放">
                                    <Icon name="list" />节目单
                                </button>
                            </div>
                            <div className="row move">
                                <button className="plain" aria-label="上一段" title="上一段" disabled={busy || s.segmentIndex === 0}
                                    onClick={() => s.setSegmentIndex(s.segmentIndex - 1)}><Icon name="previous" /></button>
                                <button className="primaryplay" aria-label={busy ? '停止' : '开播'} title={busy ? '停止' : '开播'}
                                    disabled={!native || (!busy && !s.script.trim())} onClick={primary}>
                                    <Icon name={busy ? 'pause' : 'play'} />
                                </button>
                                <button className="plain" aria-label="下一段" title="下一段" disabled={busy || s.segmentIndex >= s.segments.length - 1}
                                    onClick={() => s.setSegmentIndex(s.segmentIndex + 1)}><Icon name="next" /></button>
                            </div>
                            <div className="row rightops" role="group" aria-label="安全控制">
                                <button className={'insertBtn micToggle' + (s.micRecording ? ' on' : '')}
                                    disabled={!native || s.micBusy}
                                    aria-label={s.micRecording ? '关闭麦克风' : '开启麦克风'}
                                    aria-pressed={s.micRecording}
                                    title={s.micRecording
                                        ? '关闭麦克风：结束录音并让数字人回答'
                                        : '开启麦克风：语音向数字人提问（播放已备内容时可用）'}
                                    onClick={() => void s.toggleMic()}>
                                    <Icon name={s.micRecording ? 'mic' : 'micOff'} />
                                    {s.micRecording && <span className="micLevel" role="img"
                                        aria-label={`麦克风电平 ${Math.round(((s.micPeak ?? 0) / 32767) * 100)}%`}>
                                        <span className="micLevelBar"
                                            style={{width: `${Math.min(100, Math.round(((s.micPeak ?? 0) / 32767) * 100))}%`}} />
                                    </span>}
                                </button>
                                {s.safety.takeover && !mutedNow && <button className="plain" disabled={!native || s.safety.busy}
                                    aria-label="恢复自动" title="解除人工接管"
                                    onClick={() => void s.applySafety('resume')}>
                                    <Icon name="play" />
                                </button>}
                                <button className="plain safetyMute" disabled={!native || s.safety.busy}
                                    aria-label={mutedNow ? '恢复声音' : '静音'}
                                    title={mutedNow ? '已静音：点击恢复声音（解除静音）' : '静音（键盘 Alt+M）'}
                                    onClick={() => void s.applySafety(mutedNow ? 'resume' : 'mute')}>
                                    <Icon name={mutedNow ? 'mute' : 'sound'} />
                                </button>
                            </div>
                        </div>
                        {s.micNotice && <p className={'micNotice' + (s.micAlert ? ' alert' : '')}
                            role={s.micAlert ? 'alert' : 'status'}>{s.micNotice}</p>}
                    </div>
                </div>
                {s.audioFallback && <p className="preview-note" role="status">{s.audioFallback}</p>}
                <div className="director">
                    <div className="between">
                        <div className="row grow">
                            <Icon name="spark" /><b>自主导演</b><span className="state">{s.sayState}</span>
                        </div>
                        <button className="plain subtle" onClick={() => setModal('decision')}>查看决策 <Icon name="go" /></button>
                    </div>
                    <p className="directorText">{dirText}</p>
                    <div className="row directorActions">
                        <button disabled={!native || beginState.disabled}
                            onClick={() => void s.act('live_begin_library')}
                            title={beginState.reason || '从授权内容库取下一篇开播'}>
                            <Icon name="shuffle" />内容库开播
                        </button>
                        <button onClick={() => go(7)} title="弹幕演练与复盘"><Icon name="chip" />演练</button>
                        <button onClick={() => go(3)} title="自主直播策略"><Icon name="tune" />策略</button>
                    </div>
                    {!busy && beginState.reason && <p className="hint" role="status">{beginState.reason}
                        {beginState.toLibrary && <> <button className="link" type="button" onClick={() => go(13)}>前往内容库 <Icon name="go" /></button></>}
                    </p>}
                </div>
            </div>
            <section className="rightpane">
                <div className="between chattitle">
                    <h2>实时互动</h2>
                    <button className="channel" onClick={() => go(8)}>弹幕桥设置</button>
                </div>
                <div className="rightpane-inbox"><LiveInbox canAsk={s.canAsk} /></div>
            </section>
        </div>
        {localGenerationActive(view) && <LocalElapsed key={String(view.requestSequence)} />}
        <footer className="between">
            <div className="row">
                <i className="dot" />
                <span>{s.sayState}</span>
                <span className="sep" />
                <span>{voiceModeLabel(audioOnly)}</span>
                {s.view.ttsPrepared && <><span className="sep" /><span>语音已预热</span></>}
                {s.view.visualPrepared && <><span className="sep" /><span>画面已准备</span></>}
            </div>
            <div className="row">
                <button className="plain" onClick={() => go(15)}><Icon name="clock" />运行记录</button>
            </div>
        </footer>
        {modal === 'lineup' && <Modal title="直播进程" onClose={() => setModal(null)}>
            <div className="col" style={{gap: 8}}>
                {s.segments.map((line, index) => (
                    <button key={index} className={'item grow' + (index === s.segmentIndex ? ' on' : '')}
                        disabled={busy} onClick={() => s.setSegmentIndex(index)}>
                        <span className="num">{index === s.segmentIndex ? <Icon name="wave" /> : String(index + 1).padStart(2, '0')}</span>
                        <span className="grow">
                            <b>{line.slice(0, 42) || '空段'}</b>
                            <small>{line.length} 字符</small>
                        </span>
                    </button>
                ))}
            </div>
            <h2>准备与播放</h2>
            <p className="hint">「准备讲解内容」逐句准备整段内容，全部完成后可重复播放；已备内容到期或关闭工作台后会清除。</p>
            <div className="actions">
                <button disabled={!native || busy || s.ready || choosing} onClick={() => void s.act('live_prepare')}>
                    {view.kind === Kind.KIND_PREPARING ? '准备中…' : s.ready ? '已准备' : '准备数字人'}
                </button>
                <button disabled={!native || busy || !s.ready || !s.script.trim()}
                    onClick={() => { s.setPreparedText(s.script); void s.act('live_prepare_content', {text: s.script}); }}>准备讲解内容</button>
                <button className="solid" disabled={!native || busy || choosing || !s.ready || !s.contentReady(s.script) || s.looping}
                    onClick={() => s.playPrepared(s.script)}>{s.looping ? '循环播放中…' : '播放已备内容'}</button>
                <button disabled={!native || busy || choosing || !s.ready || !s.script.trim()}
                    onClick={() => void s.act('live_start', {text: s.script})}>生成并播放</button>
            </div>
            {s.obsAddress && <section aria-label="独立 OBS 输出">
                <label><input type="checkbox" checked={s.obs} disabled={busy || s.looping}
                    onChange={event => { s.setObs(event.target.checked); if (event.target.checked) s.setRepeat(false); }} /> 本次发送至独立 OBS</label>
                <div>
                    <input aria-label="OBS 接收地址" readOnly value={s.obsAddress} onFocus={event => event.target.select()} />
                    <button onClick={() => void navigator.clipboard.writeText(s.obsAddress).catch(() => s.toast('复制失败，可选择地址后手动复制。'))}>复制</button>
                </div>
                <p role="status">{s.obsStatus}操作前请确认本次隔离 OBS 已开始录制。</p>
            </section>}
            <label><input type="checkbox" checked={s.repeat} disabled={busy || s.looping || (s.obs && !!s.obsAddress)}
                onChange={event => s.setRepeat(event.target.checked)} /> 循环播放已备内容</label>
            <h2>弹幕演练</h2>
            <DouyinReplay />
        </Modal>}
        {modal === 'insert' && <Modal title="互动提问与插播" onClose={() => setModal(null)}>
            <label htmlFor="participant">参与者标识（追问时使用）</label>
            <input id="participant" value={s.participant} maxLength={64} onChange={event => s.setParticipant(event.target.value)} />
            <label htmlFor="question">提问</label>
            <input id="question" value={s.question} maxLength={1024} onChange={event => s.setQuestion(event.target.value)} />
            <div className="actions">
                <button disabled={!native || !s.question.trim() || !s.canAsk}
                    onClick={() => void s.act('live_ask', {question: s.question, confirmedFaq: true, participant: s.participant})}>查已确认 FAQ</button>
                <button disabled={!native || !s.question.trim() || !s.canAsk}
                    onClick={() => void s.act('live_ask', {question: s.question})}>AI回答</button>
            </div>
            <FaqPreview question={s.question} participant={s.participant} scope={String(view.requestSequence) + view.code} />
            <FaqDrill question={s.question} participant={s.participant} canPlay={s.canAsk} />
            <p className="hint">播放已备内容时可插问；回答后自动继续原稿。停止将同时取消回答和恢复。也可关闭本窗口，点击舞台下方麦克风图标用语音提问。</p>
        </Modal>}
        {modal === 'avatar' && <AvatarModal onClose={() => setModal(null)} />}
        {modal === 'decision' && <Modal title="自主导演 · 决策" onClose={() => setModal(null)}>
            <Line label="当前状态"><Tag tone="vio">{s.sayState}</Tag></Line>
            <p className="hint">{dirText}</p>
            <Line label="语音预热"><span>{s.view.ttsPrepared ? '已预热' : '未预热'}</span></Line>
            <Line label="画面准备"><span>{s.view.visualPrepared ? '已准备' : '未准备'}</span></Line>
            <Line label="内容准备"><span>{s.view.contentPrepared ? '本段已备' : '未准备'}</span></Line>
            <Line label="循环播放"><span>{s.looping ? '第 ' + (s.rounds + 1) + ' 轮' : '关闭'}</span></Line>
            <h2>最近操作</h2>
            {s.logs.length === 0 ? <p className="hint">尚无操作记录。</p> : <div className="col" style={{gap: 4}}>
                {s.logs.slice(0, 12).map((entry, index) => (
                    <Line key={index} label={<><b>{entry.title}</b><p className="hint">{entry.detail}</p></>}><small>{entry.at}</small></Line>
                ))}
            </div>}
        </Modal>}
    </div>;
}

function voiceModeLabel(audioOnly: boolean) {
    return audioOnly ? '纯语音模式' : '数字人音画';
}

const PORTRAIT_EMPTY = '尚未导入数字人形象。点击「+」上传一张或多张 JPG 后即可生成数字人音画。';
const PORTRAIT_HINT = '支持 JPG，单张不超过 8 MiB，可一次选择多张，肖像库最多保留 64 张；双击卡片选用并关闭窗口，悬停卡片右上角可删除。';
const PORTRAIT_GRID_LIMIT = 9;

/** Live-desk portrait picker: 3-column card grid (max 3 rows, then `更多`),
 *  an upload `+` card, hover delete, double-click select + close. Selection
 *  re-applies the video session, which refreshes the stage preview bound to
 *  `visual.preview`. */
function AvatarModal({ onClose }: { onClose: () => void }) {
    const s = useSession();
    const {visual, visualBusy, visualPending, visualNotice, visualError, updateVisual, view} = s;
    const [expanded, setExpanded] = useState(false);
    const previews = visual?.previews ?? [];
    const hidden = Math.max(0, previews.length - PORTRAIT_GRID_LIMIT);
    const shown = expanded ? previews : previews.slice(0, PORTRAIT_GRID_LIMIT);
    const locked = !native || visualBusy || view.busy;
    function choose(id: string) {
        if (locked) return;
        if (id === visual?.selected) { onClose(); return; }
        void updateVisual({action: 'select_portrait', id}).then(ok => { if (ok) onClose(); });
    }
    return <Modal title="数字人形象" onClose={onClose}>
        <div className="portraitGrid" role="listbox" aria-label="数字人形象列表">
            {shown.map(portrait => (
                <div key={portrait.id} role="option" tabIndex={0} aria-selected={portrait.id === visual?.selected}
                    className={'portraitCard item grow' + (portrait.id === visual?.selected ? ' on' : '')}
                    title={portrait.id === visual?.selected ? '当前数字人（双击关闭）' : '双击选用该数字人并关闭'}
                    onDoubleClick={() => choose(portrait.id)}
                    onKeyDown={event => { if (event.key === 'Enter' || event.key === ' ') { event.preventDefault(); choose(portrait.id); } }}>
                    {portrait.image
                        ? <img alt={'数字人形象 ' + portrait.name} src={portrait.image} />
                        : <span className="num"><Icon name="user" /></span>}
                    <small className="ellipsis">{portrait.name}</small>
                    <button type="button" className="portraitDelete" disabled={locked}
                        aria-label={'删除数字人形象 ' + portrait.name} title="删除该数字人形象"
                        onClick={event => { event.stopPropagation(); void updateVisual({action: 'delete_portrait', id: portrait.id}); }}
                        onDoubleClick={event => event.stopPropagation()}>
                        <Icon name="close" />
                    </button>
                </div>
            ))}
            <button type="button" className="portraitAdd item" disabled={locked}
                aria-label="上传数字人形象" title="上传数字人肖像（JPG，可多选，单张不超过 8 MiB）"
                onClick={() => void updateVisual({action: 'import_portrait'})}>
                <span className="num"><Icon name="add" /></span>
                <small>上传形象</small>
            </button>
        </div>
        {previews.length === 0 && <p className="hint">{PORTRAIT_EMPTY}</p>}
        {hidden > 0 && <button type="button" className="portraitMore" onClick={() => setExpanded(value => !value)}>
            {expanded ? '收起' : `更多（还有 ${hidden} 张）`}
        </button>}
        <p className="hint">{PORTRAIT_HINT}</p>
        {visual?.blocker && <p role="alert" className="error">资源不足，已阻断：{message(visual.blocker)}</p>}
        {visualNotice && <p role={visualError ? 'alert' : 'status'}>{visualNotice}</p>}
        {visualBusy && visualPending && <p role="status">{visualPending}</p>}
        <p className="hint">选择后立即应用并刷新舞台画面；视频模型目录仍在「设置 → 模型 → 视频模型」管理。</p>
    </Modal>;
}
