// Pages 2, 7, 8, 9, 10, 15 of the V6.1 night studio.
import { useEffect, useState } from 'react';
import { native, message } from './core';
import { useSession } from './session';
import { useGo, type PageFocus } from './nav';
import { useLeave } from './guard';
import { RequestLedger } from './ledger';
import { buildTaskRouting, TASK_ROUTING_UNAVAILABLE } from './task-routing-model';
import type { LlmCatalog, TaskRoutingRow, TtsCatalog } from './task-routing-model';
import { DATA_ROOT_ARGUMENT, DATA_ROOT_ENTRIES, DATA_ROOT_NOTES, SHORTCUT_NOTE, SHORTCUT_ROWS } from './settings-model';
import { Card, Choice, Icon, Line, Note, PageTitle, Tabs, Tag } from './ui';
import { invoke, type CommandName } from './api';
import {
    AuditionTiming, ChatConnections, DanmakuBridgeSettings, DouyinReplay, FaqDrill, FaqPreview,
    NetworkProxySettings, PrivateTrial, SemanticSettings, SessionEvidencePanel, TtsSettings,
} from './panels';

export function RehearsalPage() {
    const s = useSession();
    const go = useGo();
    if (s.trial !== undefined) {
        return <PrivateTrial epoch={s.trial} draft={s.script} onResult={s.setTrialResult} close={s.closeTrial} />;
    }
    const preview = s.visual?.preview;
    return <>
        <PageTitle title="私有彩排" actions={
            <button className="solid" disabled={!native || s.view.busy} onClick={() => void s.enterTrial()}>
                <Icon name="play" />进入私有彩排
            </button>
        } />
        <div className="cols">
            <div className="col">
                <Card title="私有画面预览">
                    {preview
                        ? <img className="portrait" src={preview} alt="私有彩排肖像预览" />
                        : <Note>尚未选择肖像；可先进行纯语音问答彩排。</Note>}
                    <Choice title="当前形象" detail="肖像、裁剪与视频模型在模型配置中管理" onClick={() => go(9, 'video')} />
                    <Note>彩排记录与直播列表隔离；不会连接直播间或调用直播输出。</Note>
                </Card>
            </div>
            <div className="col">
                <Card title="彩排说明">
                    <Line label="隔离方式"><span>独立 epoch，与直播会话互斥</span></Line>
                    <Line label="当前状态"><Tag tone="vio">{s.sayState}</Tag></Line>
                    {s.trialResult && <div>
                        <h2>上次彩排结果</h2>
                        <p>{s.trialResult.answer}</p>
                        <p>{s.trialResult.status}{s.trialResult.samples ? ' · ' + s.trialResult.samples + ' 个样本' : ''}</p>
                        <dl className="trial-timeline"><AuditionTiming timing={s.trialResult.timing} /></dl>
                        <button onClick={() => s.setTrialResult(undefined)}>知道了</button>
                    </div>}
                    <Note>进入彩排后会离开直播运行面；结束后返回本页。</Note>
                </Card>
            </div>
        </div>
    </>;
}
export function ReviewPage() {
    const s = useSession();
    const go = useGo();
    return <>
        <PageTitle title="直播复盘" actions={
            <button onClick={() => go(15)}><Icon name="clock" />运行记录</button>
        } />
        <div className="cols">
            <div className="col">
                <Card title="互动演练">
                    <label htmlFor="review-participant">参与者标识</label>
                    <input id="review-participant" value={s.participant} maxLength={64}
                        onChange={event => s.setParticipant(event.target.value)} />
                    <label htmlFor="review-question">模拟提问</label>
                    <input id="review-question" value={s.question} maxLength={1024}
                        onChange={event => s.setQuestion(event.target.value)} />
                    <FaqPreview question={s.question} participant={s.participant}
                        scope={String(s.view.requestSequence) + s.view.code} />
                    <FaqDrill question={s.question} participant={s.participant} canPlay={s.canAsk} />
                    <h2>抖音定时回放演练</h2>
                    <DouyinReplay />
                </Card>
            </div>
            <div className="col">
                <SessionEvidencePanel />
            </div>
        </div>
    </>;
}

const EMPTY_LOG = '尚无操作记录。开播、提问、切换肖像与保存设置会记录在这里。';

export function RunsPage() {
    const s = useSession();
    const go = useGo();
    return <>
        <PageTitle title="运行记录" actions={<>
            <button onClick={() => go(7)}><Icon name="chart" />直播复盘</button>
            <button onClick={() => go(3)}><Icon name="chip" />策略与异常演练</button>
        </>} />
        <div className="cols">
            <div className="col">
                <Card title={'自主导演 · 最近 ' + s.logs.length + ' 条'}>
                    {s.logs.length === 0
                        ? <Note>{EMPTY_LOG}</Note>
                        : s.logs.map((entry, index) => (
                            <Line key={index} label={<><b>{entry.title}</b><p>{entry.detail}</p></>}>
                                <small>{entry.at}</small>
                            </Line>
                        ))}
                </Card>
            </div>
            <div className="col">
                <RequestLedger />
            </div>
        </div>
    </>;
}
const PLATFORM_NOTE = '平台登录与采集由 danmaku 负责；本机工作台只消费本机事件流，无法代替平台开播。';

export function PlatformPage() {
    return <>
        <PageTitle title="直播平台" />
        <div className="cols">
            <div className="col"><DanmakuBridgeSettings /></div>
            <div className="col">
                <ChatConnections />
                <Note>{PLATFORM_NOTE}</Note>
            </div>
        </div>
    </>;
}

const MODEL_TABS = [
    ['tts', 'TTS 语音模型'], ['llm', 'LLM 文本模型'], ['video', '视频模型'], ['route', '任务分配'],
] as const;
type ModelTab = typeof MODEL_TABS[number][0];
const ROUTE_OFFLINE = '任务分配仅在桌面宿主可读取本机模型配置；当前固定使用已保存的默认文本模型、默认语音配置与已选肖像。';
const ROUTE_TAB_LABELS: Record<TaskRoutingRow['tab'], string> = {
    llm: 'LLM 文本模型', tts: 'TTS 语音模型', video: '视频模型',
};

function TaskRouting({ onOpenTab }: { onOpenTab: (tab: ModelTab) => void }) {
    const s = useSession();
    const [tts, setTts] = useState<TtsCatalog | null>(null);
    const [llm, setLlm] = useState<LlmCatalog | null>(null);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');
    const [tick, setTick] = useState(0);
    useEffect(() => {
        if (!native) return;
        let active = true;
        setBusy(true);
        setError('');
        // Both settings commands take the host import lock briefly; read them
        // one after another and retry once when the other side reports BUSY.
        const read = async <T,>(name: CommandName): Promise<T> => {
            try {
                return await invoke<T>(name, {request: {action: 'read'}});
            } catch (reason) {
                if (String(reason) !== 'BUSY') throw reason;
                return await invoke<T>(name, {request: {action: 'read'}});
            }
        };
        void (async () => {
            let ttsValue: TtsCatalog | null = null;
            let llmValue: LlmCatalog | null = null;
            let failed = '';
            try {
                ttsValue = await read<TtsCatalog>('tts_settings');
            } catch (reason) {
                failed = message(reason);
            }
            try {
                llmValue = await read<LlmCatalog>('semantic_settings');
            } catch (reason) {
                failed = failed || message(reason);
            }
            if (!active) return;
            setTts(ttsValue);
            setLlm(llmValue);
            setError(failed);
            setBusy(false);
        })();
        return () => { active = false; };
    }, [tick]);
    if (!native) {
        return <section className="card" aria-label="任务分配总览">
            <h2>任务分配总览</h2>
            <Note>{ROUTE_OFFLINE}</Note>
            <Note>{TASK_ROUTING_UNAVAILABLE}</Note>
        </section>;
    }
    const view = buildTaskRouting({
        tts, llm, visual: s.visual ?? null, visualPrepared: s.view.visualPrepared,
    });
    return <section className="card" aria-label="任务分配总览">
        <div className="between cardhead">
            <h2>任务分配总览</h2>
            <button disabled={busy} onClick={() => setTick(n => n + 1)}>{busy ? '读取中…' : '刷新模型配置'}</button>
        </div>
        <p className="hint">{view.summary}</p>
        {error && <p role="alert" className="error">{error}</p>}
        {view.rows.map(row => <div key={row.key}>
            <Line label={<b>{row.label}</b>}><span>{row.value}</span></Line>
            <p className="hint">{row.note}</p>
            <button onClick={() => onOpenTab(row.tab)}>前往 {ROUTE_TAB_LABELS[row.tab]}</button>
        </div>)}
        <Note>{view.unavailable}</Note>
    </section>;
}

export function ModelsPage({focus}: {focus?: PageFocus | null}) {
    const leave = useLeave();
    const [tab, setTab] = useState<ModelTab>(() =>
        MODEL_TABS.some(([id]) => id === focus?.tab) ? focus!.tab as ModelTab : 'tts');
    useEffect(() => {
        if (focus && MODEL_TABS.some(([id]) => id === focus.tab)) setTab(focus.tab as ModelTab);
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [focus?.seq]);
    const selectTab = (next: ModelTab) => {
        if (next !== tab) leave(() => setTab(next));
    };
    return <>
        <PageTitle title="模型配置" />
        <Tabs label="模型类型" items={MODEL_TABS} value={tab} onChange={selectTab} />
        <div className="col" style={{marginTop: 16}}>
            {tab === 'tts' && <TtsSettings />}
            {tab === 'llm' && <><SemanticSettings /><NetworkProxySettings /></>}
            {tab === 'video' && <><VideoModelCard /><PortraitCard /></>}
            {tab === 'route' && <TaskRouting onOpenTab={selectTab} />}
        </div>
    </>;
}
const MODEL_DIR_HINT = '请选择包含 Model_Lite 和 VAE_LTX 的目录。';
const PORTRAIT_PROMPT = '请选择已导入的肖像';
const PORTRAIT_RIGHTS = '我拥有该肖像的使用权';
const PORTRAIT_CROP = '裁剪比例（面部占比）：';

function VideoModelCard() {
    const {visual, visualBusy, visualNotice, visualError, updateVisual, view} = useSession();
    const modelDir = visual?.manual ? visual.model_dir : null;
    return <Card title="本机 FlashHead">
        <Line label="模型目录"><span>{visual?.model_dir ?? '未识别'}</span></Line>
        <details><summary>手动选择模型目录</summary>
            <p className="hint">{MODEL_DIR_HINT}</p>
            <button disabled={!native || visualBusy} onClick={() => void updateVisual({action: 'choose_model'})}>选择模型目录</button>
            {visual?.manual && <button disabled={visualBusy || view.busy}
                onClick={() => void updateVisual({action: 'apply', model_dir: null})}>恢复自动识别并应用</button>}
        </details>
        <div className="actions">
            <button disabled={!native || visualBusy} onClick={() => void updateVisual({action: 'check', model_dir: modelDir})}>检查依赖</button>
            <button className="solid" disabled={!native || visualBusy || view.busy}
                onClick={() => void updateVisual({action: 'apply', model_dir: modelDir})}>保存并应用</button>
        </div>
        {visualBusy && <p role="status">正在读取或检查本机配置…</p>}
        {visual?.checks && <ul>{visual.checks.map(item => <li key={item.label}>
            <strong>{item.label}</strong> · {item.error ? message(item.error) : '通过'}
        </li>)}</ul>}
        {visualNotice && <p role={visualError ? 'alert' : 'status'}>{visualNotice}</p>}
    </Card>;
}

function PortraitCard() {
    const s = useSession();
    const {visual, visualBusy, authorizedPortrait, setAuthorizedPortrait, crop, setCrop, updateVisual, view} = s;
    const blocker = visual?.blocker ? message(visual.blocker) : '';
    return <Card title="本场肖像">
        {visual?.preview && <img className="portrait" src={visual.preview} alt="当前选中肖像预览" />}
        <label htmlFor="live-portrait">本场肖像</label>
        <select id="live-portrait" value={visual?.selected ?? ''}
            disabled={!native || visualBusy || view.busy || !visual?.portraits.length}
            onChange={event => { if (event.target.value) void updateVisual({action: 'select_portrait', id: event.target.value}); }}>
            <option value="">{PORTRAIT_PROMPT}</option>
            {visual?.portraits.map(portrait => <option key={portrait.id} value={portrait.id}>{portrait.name}</option>)}
        </select>
        <label><input type="checkbox" checked={authorizedPortrait} disabled={visualBusy || view.busy}
            onChange={event => setAuthorizedPortrait(event.target.checked)} /> {PORTRAIT_RIGHTS}</label>
        <button disabled={!native || !authorizedPortrait || visualBusy || view.busy}
            onClick={() => void updateVisual({action: 'import_portrait', authorized: authorizedPortrait})}>导入肖像</button>
        <label htmlFor="portrait-crop">{PORTRAIT_CROP}{crop.toFixed(1)}</label>
        <input id="portrait-crop" type="range" min="1.5" max="4" step="0.1" value={crop}
            disabled={!native || visualBusy || view.busy}
            onChange={event => setCrop(Number(event.target.value))} />
        <button disabled={!native || visualBusy || view.busy || !visual || Math.abs(crop - visual.face_ratio) < 0.05}
            onClick={() => void updateVisual({action: 'set_crop', face_ratio: crop})}>保存裁剪</button>
        {visual?.blocker && <p role="alert" className="error">资源不足，已阻断：{blocker}</p>}
    </Card>;
}
const SETUP_EMPTY = '尚未完成本机依赖检查。';
const SETUP_PASS = '本机依赖检查通过：语音服务、形象配置与运行环境可用。';
const SETUP_TITLE = '待处理的本机依赖';
const OBS_MISSING = '当前配置不包含独立 OBS 输出。';
const OBS_HINT = '操作前请确认本次隔离 OBS 已开始录制；OBS 捕获时请保持公共输出窗口展开。';
const BASELINE_NOTE = '单个数字人、单个语音服务；不自动重试。准备成功不代表持续实时或平台开播通过。';
const COPY_FAILED = '复制失败，可选择地址后手动复制。';

export function SettingsPage() {
    const s = useSession();
    const go = useGo();
    const issues = s.setupIssues;
    return <>
        <PageTitle title="系统设置" actions={
            <button className="solid" disabled={!native || s.checkingSetup} onClick={() => void s.checkSetup()}>
                <Icon name="ok" />{s.checkingSetup ? '检查中…' : '检查开播条件'}
            </button>
        } />
        <div className="cols">
            <div className="col">
                <Card title="输出与画面">
                    <Line label="画面来源"><span>{s.view.visualPrepared ? '已准备' : '未准备'} · FlashHead Lite</span></Line>
                    <Line label="语音服务"><span>{s.view.ttsPrepared ? '已预热' : '未预热'}</span></Line>
                    {s.obsAddress
                        ? <div>
                            <label><input type="checkbox" checked={s.obs} disabled={s.view.busy || s.looping}
                                onChange={event => { s.setObs(event.target.checked); if (event.target.checked) s.setRepeat(false); }} /> 本次发送至独立 OBS</label>
                            <div>
                                <input aria-label="OBS 接收地址" readOnly value={s.obsAddress} onFocus={event => event.target.select()} />
                                <button onClick={() => void navigator.clipboard.writeText(s.obsAddress).catch(() => s.toast(COPY_FAILED))}>复制</button>
                            </div>
                            <p role="status" className="hint">{s.obsStatus}{OBS_HINT}</p>
                        </div>
                        : <Note>{OBS_MISSING}</Note>}
                    <Choice title="视频模型与肖像" detail="FlashHead 目录、肖像导入与面部裁剪" onClick={() => go(9, 'video')} />
                </Card>
                <Card title="快捷键" ariaLabel="快捷键">
                    {SHORTCUT_ROWS.map(row => <div key={row.keys}>
                        <Line label={<b>{row.title}</b>}><kbd>{row.keys}</kbd></Line>
                        <p className="hint">{row.detail}</p>
                    </div>)}
                    <Note>{SHORTCUT_NOTE}</Note>
                </Card>
            </div>
            <div className="col">
                <Card title="运行与诊断">
                    <Line label="当前状态"><Tag tone="vio">{s.sayState}</Tag></Line>
                    <p className="hint">{s.status}</p>
                    {issues === null
                        ? <Note>{SETUP_EMPTY}</Note>
                        : issues.length === 0
                            ? <Note>{SETUP_PASS}</Note>
                            : <div>
                                <h2>{SETUP_TITLE}</h2>
                                <ul>{issues.map(code => <li key={code}>{message(code)}</li>)}</ul>
                            </div>}
                    <div className="actions">
                        <button onClick={() => go(15)}>运行记录</button>
                        <button onClick={() => go(7)}>直播复盘</button>
                    </div>
                    <Note>{BASELINE_NOTE}</Note>
                </Card>
                <Card title="数据位置" ariaLabel="数据位置">
                    <Line label="单一数据根"><span>本机数据目录</span></Line>
                    <Line label="启动参数"><code>{DATA_ROOT_ARGUMENT}</code></Line>
                    <ul>{DATA_ROOT_ENTRIES.map(entry => <li key={entry}>{entry}</li>)}</ul>
                    {DATA_ROOT_NOTES.map(note => <p className="hint" key={note}>{note}</p>)}
                </Card>
            </div>
        </div>
    </>;
}





