// V6.1 night studio shell: left rail, header safety cluster and page routing.
import { useCallback, useRef, useState } from 'react';
import { LiveKind as Kind } from './api';
import { errors, message, native } from './core';
import { createDraftHub, savePending, type DraftGuard } from './draft';
import { DraftContext, LeaveContext } from './guard';
import { useNightSession, useSession } from './session';
import { ICONS, NAMES, RAIL, NavContext, railOf, type PageFocus } from './nav';
import { Emblem, Icon, Modal, Tag } from './ui';
import { LiveDesk } from './live';
import { MemoryPage, PlanPage, PolicyPage, PersonaPage } from './pages-plan';
import { SkillsPage } from './skills';
import { ContentPage, CreatePage, KnowledgePage, MediaPage } from './pages-content';
import { RehearsalPage, ReviewPage, RunsPage, PlatformPage, ModelsPage, SettingsPage } from './pages-ops';
import { PrivateTrial, SavedScene } from './panels';

type ShellModal = 'save' | 'guide' | 'notices' | 'overview' | null;

function pageBody(page: number, focus: PageFocus | null) {
    switch (page) {
        case 0: return null;
        case 1: return <PlanPage />;
        case 2: return <RehearsalPage />;
        case 3: return <PolicyPage focus={focus} />;
        case 4: return <MemoryPage />;
        case 5: return <KnowledgePage />;
        case 6: return <MediaPage />;
        case 7: return <ReviewPage />;
        case 8: return <PlatformPage />;
        case 9: return <ModelsPage focus={focus} />;
        case 10: return <SettingsPage />;
        case 11: return <PersonaPage />;
        case 12: return <SkillsPage />;
        case 13: return <ContentPage />;
        case 14: return <CreatePage />;
        case 15: return <RunsPage />;
        default: return null;
    }
}

export function NightApp() {
    const {session, Provider} = useNightSession();
    return <Provider value={session}><Shell /></Provider>;
}

type Leaving = {guards: DraftGuard[]; proceed: () => void; focus: HTMLElement | null};

function scrollTop() {
    window.scrollTo(0, 0);
    document.querySelector('main')?.scrollTo(0, 0);
}

function Shell() {
    const s = useSession();
    const [page, setPage] = useState(0);
    const [focus, setFocus] = useState<(PageFocus & {page: number}) | null>(null);
    const focusSeq = useRef(0);
    const [modal, setModal] = useState<ShellModal>(null);
    const [hub] = useState(createDraftHub);
    const [leaving, setLeaving] = useState<Leaving | null>(null);
    const [saving, setSaving] = useState(false);
    const [saveError, setSaveError] = useState<string | null>(null);
    const trialing = s.trial !== undefined;
    const current = trialing ? 2 : page;
    const group = railOf(current);
    const safetyAlert = s.safety.alert;
    const leave = useCallback((proceed: () => void) => {
        const guards = hub.pending();
        if (guards.length === 0) {
            proceed();
            return;
        }
        const active = typeof document !== 'undefined' ? document.activeElement : null;
        setSaveError(null);
        setLeaving({guards, proceed, focus: active && typeof (active as HTMLElement).focus === 'function' ? active as HTMLElement : null});
    }, [hub]);
    function cancelLeave() {
        if (saving) return;
        const focus = leaving?.focus;
        setLeaving(null);
        setSaveError(null);
        if (focus) setTimeout(() => focus.focus(), 0);
    }
    function discardAndLeave() {
        if (!leaving || saving) return;
        const {proceed} = leaving;
        setLeaving(null);
        setSaveError(null);
        proceed();
    }
    async function saveAndLeave() {
        if (!leaving || saving) return;
        setSaving(true);
        setSaveError(null);
        const result = await savePending(leaving.guards);
        setSaving(false);
        if (!result.ok) {
            setSaveError(result.error || '保存失败，尚未离开。');
            return;
        }
        const {proceed} = leaving;
        setLeaving(null);
        proceed();
    }
    function go(next: number, tab?: string) {
        if (next === current && !trialing && tab === undefined) {
            setModal(null);
            scrollTop();
            return;
        }
        leave(() => {
            setPage(next);
            setFocus(tab === undefined ? null : {page: next, tab, seq: ++focusSeq.current});
            setModal(null);
            scrollTop();
        });
    }

    return <DraftContext.Provider value={hub}><NavContext.Provider value={go}><LeaveContext.Provider value={leave}>
        <aside id="side" role="navigation" aria-label="主导航">
            <button className="logo" onClick={() => go(0)} title="nai Studio">
                <Emblem /><strong>nai</strong>
            </button>
            <div className="rail">
                {RAIL.map(entry => (
                    <button key={entry.label} className={railOf(current).label === entry.label ? 'chosen' : ''}
                        onClick={() => go(entry.pages[0])}>
                        <Icon name={entry.icon} /><span>{entry.label}</span>
                    </button>
                ))}
            </div>
            <div className="railend">
                <button className="plain" title="体验指南" onClick={() => setModal('guide')} aria-label="体验指南"><Icon name="help" /></button>
                <button className="me" title="本场概览" onClick={() => setModal('overview')}>本</button>
            </div>
        </aside>
        <main>
            <header id="top" className="between">
                <div className="headname row">
                    {current === 0
                        ? <>
                            <button className="name" onClick={() => setModal('overview')} title="本场概览">
                                <strong className="ellipsis">本场直播</strong><Icon name="down" />
                            </button>
                            <button className="modeChip" onClick={() => go(3)} title="自主直播策略">
                                <Icon name="spark" />{s.sayState}<Icon name="down" />
                            </button>
                        </>
                        : <>
                            <button className="plain back" aria-label="返回直播工作台" title="返回直播工作台" onClick={() => go(0)}>
                                <Icon name="go" />
                            </button>
                            <strong>{group.label}中心</strong>
                        </>}
                </div>
                <div className="row headtools">
                    <button className="demoLabel" onClick={() => setModal('guide')}>体验指南</button>
                    <button className="plain saveTop" title="保存本场方案" aria-label="保存本场方案" onClick={() => setModal('save')}>
                        <Icon name="save" />
                    </button>
                    <button className="plain bell" title="通知" aria-label="通知" onClick={() => setModal('notices')}>
                        <Icon name="bell" />
                    </button>
                    <i className="rule" />
                    <div className="row safety" role="group" aria-label="安全控制">
                        {(s.safety.muted || s.safety.takeover) && <button className="resume" title="解除静音与人工接管"
                            disabled={!native || s.safety.busy} onClick={() => void s.applySafety('resume')}>
                            <Icon name="play" />恢复自动
                        </button>}
                        <button className={s.safety.muted ? 'mutedNow' : ''} title="立即静音（键盘 Alt+M）"
                            disabled={!native || s.safety.busy || s.safety.muted} onClick={() => void s.applySafety('mute')}>
                            <Icon name="mute" />静音
                        </button>
                        <button className="take" title="人工接管"
                            disabled={!native || s.safety.busy || s.safety.takeover} onClick={() => void s.applySafety('takeover')}>
                            <Icon name="user" />接管
                        </button>
                        <button className="stop" title="结束本场输出与接收"
                            disabled={!native || s.safety.busy} onClick={() => void s.applySafetyEnd()}>
                            <Icon name="stop" />结束
                        </button>
                    </div>
                </div>
            </header>
            <div className="body">
                <div className="banners">
                    {!native && <p role="alert" className="banner alert">网页预览不会调用模型，请使用原生工作台。</p>}
                    {s.error && <p role="alert" className="banner alert">{s.error}</p>}
                    {s.view.kind === Kind.KIND_UNPREPARED && s.view.code in errors && <p role="alert" className="banner alert">{message(s.view.code)}</p>}
                    {s.safety.notice && <p role={safetyAlert ? 'alert' : 'status'} className={safetyAlert ? 'banner alert' : 'banner'}>{s.safety.notice}</p>}
                </div>
                {trialing
                    ? <div className="panel">
                        <PrivateTrial epoch={s.trial!} draft={s.script} onResult={s.setTrialResult} close={s.closeTrial} />
                    </div>
                    : current === 0
                        ? <LiveDesk />
                        : <div className="panel">
                            <div className="subnav">
                                {group.pages.map(id => (
                                    <button key={id} className={id === current ? 'subactive' : ''} onClick={() => go(id)}>
                                        <Icon name={ICONS[id]} />{NAMES[id]}
                                    </button>
                                ))}
                            </div>
                            {pageBody(current, focus && focus.page === current ? {tab: focus.tab, seq: focus.seq} : null)}
                        </div>}
            </div>
        </main>
        {modal === 'save' && <Modal title="保存本场方案" onClose={() => setModal(null)}>
            <p className="hint">场次草稿保存在本机数据目录；不会保存已准备的音画或运行许可。</p>
            <SavedScene script={s.script} disabled={s.view.busy || s.looping} apply={s.applyScene} />
        </Modal>}
        {modal === 'guide' && <Modal title="体验指南" onClose={() => setModal(null)}>
            <p className="hint">本工作台按夜航原型重构：左侧六入口（场控 / 方案 / 智能体 / 内容 / 复盘 / 设置）共 16 页，直播工作台为舞台、自主导演、实时互动三栏。</p>
            <p className="hint">执行仍以 V5.6.1 单引擎为基线：语音服务或数字人不可用时如实显示未准备；本机已接入弹幕桥订阅与 HTTP 入站、授权内容库轮播与故事分支投票，按用途的模型任务路由尚未接入，界面只显示真实回执，不提供假数据。</p>
            <p className="hint">安全键「静音 / 接管 / 结束 / 恢复自动」常驻顶栏，键盘 Alt+M 可随时静音。</p>
        </Modal>}
        {modal === 'notices' && <Modal title="通知中心" onClose={() => setModal(null)} footer={<>
            <button onClick={() => go(15)}>查看运行记录</button>
            <button className="solid" onClick={() => setModal(null)}>知道了</button>
        </>}>
            <p className="hint">仅汇总本机真实状态与回执，不生成模拟通知。</p>
            <div className="between line"><div className="grow">当前状态</div><Tag tone="vio">{s.sayState}</Tag></div>
            <ul>
                <li>安全闭锁：{s.safety.muted ? '已静音' : '未静音'} · {s.safety.takeover ? '人工接管' : '未接管'} · 自动播报{s.safety.autoSpeak ? '已开启' : '未开启'}</li>
                {s.setupIssues && s.setupIssues.length > 0 && <li>待处理本机依赖：{s.setupIssues.map(code => message(code)).join('；')}</li>}
            </ul>
            {s.error && <p role="alert" className="banner alert">{s.error}</p>}
            {s.safety.notice && <p role={safetyAlert ? 'alert' : 'status'} className={safetyAlert ? 'banner alert' : 'banner'}>{s.safety.notice}</p>}
            <h3>最近操作与回执（{s.logs.length}）</h3>
            {s.logs.length === 0
                ? <p className="hint">暂无本机操作回执。</p>
                : <ul>{s.logs.slice(0, 12).map((entry, index) => <li key={index}>{entry.at} · {entry.title}：{entry.detail}</li>)}</ul>}
        </Modal>}
        {modal === 'overview' && <Modal title="本场概览" onClose={() => setModal(null)}>
            <div className="between line"><div className="grow">当前状态</div><Tag tone="vio">{s.sayState}</Tag></div>
            <p className="hint">{s.status}</p>
            <div className="between line"><div className="grow">本场讲稿</div><span>{s.segments.length} 段 · {s.script.length} 字符</span></div>
            <div className="between line"><div className="grow">语音 / 画面</div><span>{s.view.ttsPrepared ? '已预热' : '未预热'} / {s.view.visualPrepared ? '已准备' : '未准备'}</span></div>
            <div className="between line"><div className="grow">已备内容</div><span>{s.view.contentPrepared ? '已准备，可重复播放' : '未准备'}</span></div>
            <div className="actions">
                <button className="solid" onClick={() => go(1)}>前往直播方案</button>
                <button onClick={() => go(10)}>系统设置</button>
            </div>
        </Modal>}
        {leaving && <Modal title="未保存的修改" onClose={cancelLeave}>
            <p>以下内容有尚未保存的编辑：{leaving.guards.map(guard => guard.label).join('、')}。</p>
            {saveError && <p role="alert" className="banner alert">{saveError}</p>}
            <p className="hint">选择「保存并离开」会先保存以上内容，保存失败将停留本页；选择「放弃并离开」会丢弃草稿；取消则保留全部草稿与焦点。</p>
            <div className="actions">
                <button className="solid" disabled={saving} onClick={() => void saveAndLeave()}>{saving ? '正在保存…' : '保存并离开'}</button>
                <button disabled={saving} onClick={discardAndLeave}>放弃并离开</button>
                <button disabled={saving} onClick={cancelLeave}>取消</button>
            </div>
        </Modal>}
        <div className="toast" hidden={!s.toastText}>{s.toastText}</div>
    </LeaveContext.Provider></NavContext.Provider></DraftContext.Provider>;
}
