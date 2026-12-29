// Pages 1, 3, 4, 11, 12 of the V6.1 night studio.
import { useEffect, useRef, useState } from 'react';
import { invoke } from './api';
import { message } from './core';
import { useSession } from './session';
import { useGo, type PageFocus } from './nav';
import { useDraftGuard, useLeave } from './guard';
import { Card, Choice, Icon, Line, Modal, Note, PageTitle, Tabs, Tag } from './ui';
import { ConversationSettings, GiftThanksSettings, SavedScene, SevenDomainMemoryPanel, UnattendedSafetyPanel } from './panels';
import { PolicyTrial } from './policy-trial';

export function PlanPage() {
    const s = useSession();
    const go = useGo();
    const lines = s.segments;
    const busy = s.view.busy || s.looping;
    const [edit, setEdit] = useState<{index: number; text: string} | null>(null);
    const [baseline, setBaseline] = useState(s.script);
    const savedScene = useRef({slot: 0, title: '本场方案'});
    const scriptDirty = s.script !== baseline;
    useDraftGuard('直播方案讲稿', scriptDirty, async () => {
        try {
            const slot = savedScene.current.slot || 1;
            const title = savedScene.current.title.trim() || '本场方案';
            await invoke('local_scene', {request: {action: 'save', slot, title, script: s.script}});
            setBaseline(s.script);
            return {ok: true};
        } catch (reason) {
            return {ok: false, error: `讲稿保存失败（${message(reason)}），尚未离开。`};
        }
    });

    function writeLines(next: string[]) {
        s.setScript(next.length ? next.join('\n') : '');
        if (s.segmentIndex >= next.length) s.setSegmentIndex(Math.max(0, next.length - 1));
    }
    function move(index: number, direction: number) {
        const target = index + direction;
        if (target < 0 || target >= lines.length) return;
        const next = [...lines];
        [next[index], next[target]] = [next[target], next[index]];
        writeLines(next);
        if (s.segmentIndex === index) s.setSegmentIndex(target);
        else if (s.segmentIndex === target) s.setSegmentIndex(index);
    }
    function remove(index: number) {
        if (lines.length <= 1) return;
        writeLines(lines.filter((_, at) => at !== index));
    }
    function saveSegment() {
        if (!edit) return;
        const text = edit.text.trim();
        if (!text) return;
        const next = [...lines];
        if (edit.index < 0) { next.push(text); s.setSegmentIndex(next.length - 1); }
        else next[edit.index] = text;
        writeLines(next);
        setEdit(null);
    }
    return <>
        <PageTitle title="直播方案" actions={<>
            {scriptDirty && <Tag tone="vio">讲稿未保存</Tag>}
            <button className="solid" onClick={() => go(2)}><Icon name="play" />私有彩排</button>
            <button onClick={() => go(0)}>进入场控</button>
        </>} />
        <div className="cols">
            <div className="col">
                <Card title="节目编排" action={<button className="link" disabled={busy} onClick={() => setEdit({index: -1, text: ''})}>添加节目</button>}>
                    {lines.map((line, index) => <SegmentRow key={index} line={line} index={index}
                        active={index === s.segmentIndex} busy={busy} first={index === 0} last={index === lines.length - 1}
                        onSelect={() => s.setSegmentIndex(index)} onMove={direction => move(index, direction)}
                        onEdit={() => setEdit({index, text: line})} onRemove={() => remove(index)} />)}
                    <Note>每一行是一段讲解稿；节目单与播控联动，播放时整段准备后再连续播报。</Note>
                </Card>
                <Card title="保存场次">
                    <SavedScene script={s.script} disabled={busy} apply={s.applyScene}
                        onBaseline={(script, slot, title) => { setBaseline(script); savedScene.current = {slot, title}; }} />
                    {scriptDirty && <Note>当前讲稿与已保存场次不同；离开本页时会提示保存或放弃。</Note>}
                </Card>
            </div>
            <div className="col">
                <Card title="内容来源">
                    <Choice title="授权内容库" detail="按已授权目录轮选，保留断点续讲" onClick={() => go(13)} />
                    <Choice title="AI 创作" detail="点题、分支投票与逐段审查" onClick={() => go(14)} />
                    <Choice title="知识库" detail="已确认 FAQ 与本机文档导入" onClick={() => go(5)} />
                </Card>
                <Card title="运行目标">
                    <Line label="当前状态"><Tag tone="vio">{s.sayState}</Tag></Line>
                    <Choice title="主持人与声线" detail="直播肖像、裁剪与视频模型" onClick={() => go(9, 'video')} />
                    <Choice title="直播平台" detail="本机弹幕桥与平台接入配置" onClick={() => go(8)} />
                    <Choice title="自主直播策略" detail="回复规则、互动策略与无人值守" onClick={() => go(3)} />
                    <Note>保存的场次草稿只包含讲稿；不保存已准备音画或运行许可。</Note>
                </Card>
            </div>
        </div>
        {edit && <Modal title={edit.index < 0 ? '添加节目' : '编辑节目'} onClose={() => setEdit(null)}
            footer={<>
                <button onClick={() => setEdit(null)}>取消</button>
                <button className="solid" disabled={!edit.text.trim()} onClick={saveSegment}>保存</button>
            </>}>
            <label htmlFor="segment-text">讲解稿</label>
            <textarea id="segment-text" rows={4} maxLength={1024} value={edit.text}
                onChange={event => setEdit({...edit, text: event.target.value})} />
            <p className="hint">最多 1024 个字符，建议保留完整句子。</p>
        </Modal>}
    </>;
}
function SegmentRow({line, index, active, busy, first, last, onSelect, onMove, onEdit, onRemove}: {
    line: string; index: number; active: boolean; busy: boolean; first: boolean; last: boolean;
    onSelect: () => void; onMove: (direction: number) => void; onEdit: () => void; onRemove: () => void;
}) {
    return <div className="row">
        <button className={'item grow' + (active ? ' on' : '')} disabled={busy} onClick={onSelect}>
            <span className="num">{active ? <Icon name="wave" /> : String(index + 1).padStart(2, '0')}</span>
            <span className="grow"><b>{line.slice(0, 36) || '空段'}</b><small>{line.length} 字符</small></span>
        </button>
        <button className="plain" title="上移" aria-label="上移" disabled={busy || first} onClick={() => onMove(-1)}><Icon name="up" /></button>
        <button className="plain" title="下移" aria-label="下移" disabled={busy || last} onClick={() => onMove(1)}><Icon name="down" /></button>
        <button className="plain" title="编辑" aria-label="编辑节目" disabled={busy} onClick={onEdit}><Icon name="edit" /></button>
        <button className="plain" title="移除" aria-label="移除节目" disabled={busy || (first && last)} onClick={onRemove}><Icon name="close" /></button>
    </div>;
}

const POLICY_TABS = [
    ['basic', '基础策略'], ['content', '内容选择'], ['interact', '互动规则'],
    ['create', 'AI 创作'], ['pace', '直播节奏'], ['safety', '安全与接管'],
] as const;
type PolicyTab = typeof POLICY_TABS[number][0];

export function PolicyPage({focus}: {focus?: PageFocus | null}) {
    const s = useSession();
    const go = useGo();
    const leave = useLeave();
    const [tab, setTab] = useState<PolicyTab>(() =>
        POLICY_TABS.some(([id]) => id === focus?.tab) ? focus!.tab as PolicyTab : 'basic');
    useEffect(() => {
        if (focus && POLICY_TABS.some(([id]) => id === focus.tab)) setTab(focus.tab as PolicyTab);
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [focus?.seq]);
    return <>
        <PageTitle title="自主直播策略" />
        <Tabs label="策略页签" items={POLICY_TABS} value={tab}
            onChange={next => { if (next !== tab) leave(() => setTab(next)); }} />
        <div className="cols" style={{marginTop: 16}}>
            <div className="col">
                {tab === 'basic' && <Card title="运行概览">
                    <Line label="当前状态"><Tag tone="vio">{s.sayState}</Tag></Line>
                    <p className="hint">{s.status}</p>
                    <Line label="语音预热"><span>{s.view.ttsPrepared ? '已预热' : '未预热'}</span></Line>
                    <Line label="画面准备"><span>{s.view.visualPrepared ? '已准备' : '未准备'}</span></Line>
                    <Line label="循环播放"><span>{s.looping ? '第 ' + (s.rounds + 1) + ' 轮' : '关闭'}</span></Line>
                    <div className="actions">
                        <button className="solid" onClick={() => go(0)}>进入场控</button>
                        <button onClick={() => go(1)}>打开直播方案</button>
                    </div>
                    <Note>本场运行状态来自本机引擎；开播、接管与结束始终在直播工作台与顶栏执行。</Note>
                </Card>}
                {tab === 'content' && <Card title="内容与知识">
                    <Choice title="授权内容库" detail="按授权目录轮选，保留断点续讲" onClick={() => go(13)} />
                    <Choice title="AI 创作" detail="点题、分支投票与逐段审查" onClick={() => go(14)} />
                    <Choice title="知识库" detail="已确认 FAQ 与本机文档导入" onClick={() => go(5)} />
                    <Note>内容库与创作各自只在一个页面定义，本页只做策略索引。</Note>
                </Card>}
                {tab === 'interact' && <GiftThanksSettings />}
                {tab === 'create' && <Card title="AI 创作">
                    <Choice title="故事工作室" detail="大纲、分支、额度耗尽与备用授权" onClick={() => go(14)} />
                    <Note>创作受本场模型预算限制；未接入外部模型时不伪造输出。</Note>
                </Card>}
                {tab === 'pace' && <Card title="直播节奏">
                    <Note>当前版本未接入独立的节奏参数（冷场触发、回复间隔等）。讲解与互动节奏由内容库、故事播放与无人值守安全约束直接决定，本页不提供无效的演示滑块。</Note>
                    <div className="actions">
                        <button onClick={() => go(13)}>查看内容库</button>
                        <button onClick={() => setTab('safety')}>安全与接管</button>
                    </div>
                </Card>}
                {tab === 'safety' && <UnattendedSafetyPanel />}
            </div>
            <div className="col">
                <PolicyTrial />
                <Card title="当前边界">
                    <Choice title="角色与口吻" detail="人设、互动模式与回复规则" onClick={() => go(11)} />
                    <Choice title="技能开关" detail="输入、权限、成本、依赖与停用原因" onClick={() => go(12)} />
                    <Choice title="运行记录" detail="逐请求台账与操作日志" onClick={() => go(15)} />
                </Card>
            </div>
        </div>
    </>;
}
export function MemoryPage() {
    return <>
        <PageTitle title="记忆中心" />
        <div className="col">
            <SevenDomainMemoryPanel />
        </div>
    </>;
}

export function PersonaPage() {
    const s = useSession();
    const go = useGo();
    const preview = s.visual?.preview;
    return <>
        <PageTitle title="角色与人设" actions={<button onClick={() => go(9, 'video')}><Icon name="user" />肖像与视频模型</button>} />
        <div className="cols">
            <div className="col">
                <Card title="主持人">
                    {preview
                        ? <img className="portrait" src={preview} alt="本场数字人形象预览" />
                        : <Note>尚未选择肖像；可在模型配置中选择并导入授权形象。</Note>}
                    <Choice title="肖像与声音" detail="切换形象、裁剪与音色配置" onClick={() => go(9, 'video')} />
                    <Note>角色设定不覆盖授权、安全和事实要求。</Note>
                </Card>
            </div>
            <div className="col">
                <ConversationSettings />
                <Note>本页的表达风格、回复规则、屏蔽词与拒答保存后按互动修订生效，可在「评论互动」卡内先试读草稿；自动播报与礼物致谢在「自主直播策略 → 互动规则」中配置。</Note>
            </div>
        </div>
    </>;
}
