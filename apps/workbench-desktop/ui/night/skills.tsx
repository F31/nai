// Skills page (智能体 / 技能管理): read-only run state for each skill sourced
// from existing status commands. The page never toggles or grants a skill;
// operator-facing configuration stays on each owning page.
import { useEffect, useState } from 'react';
import { message, native } from './core';
import { useGo } from './nav';
import { SKILL_META, SKILL_ORDER, buildSkills, skillCounts } from './skills-model';
import type { SkillKey, SkillRaw, SkillRow } from './skills-model';
import { Card, Icon, Line, Note, PageTitle, Tag } from './ui';
import { invoke, type CommandName } from './api';

interface Source {
    key: SkillKey;
    field: 'qa' | 'inbox' | 'library' | 'story' | 'memory' | 'safety' | 'evidence';
    command: CommandName;
    payload: Record<string, unknown>;
    pick?: (value: unknown) => unknown;
}

const SOURCES: Source[] = [
    {key: 'qa', field: 'qa', command: 'confirmed_faq_catalog', payload: {request: {action: 'read'}}},
    {key: 'interact', field: 'inbox', command: 'live_inbox', payload: {action: 'status'}},
    {key: 'library', field: 'library', command: 'narrative_library', payload: {request: {action: 'list'}}},
    {key: 'story', field: 'story', command: 'story_skill', payload: {request: {action: 'status'}}},
    {key: 'memory', field: 'memory', command: 'memory', payload: {request: {action: 'status'}}},
    {key: 'unattended', field: 'safety', command: 'unattended_safety', payload: {request: {action: 'status'}}},
    {key: 'evidence', field: 'evidence', command: 'session_evidence', payload: {request: {action: 'status'}},
        pick: value => (value as {view?: unknown} | null)?.view ?? null},
];

async function readSkills(): Promise<SkillRaw> {
    const raw: SkillRaw = {};
    const errors: Partial<Record<SkillKey, string>> = {};
    const host = native;
    if (!host) return raw;
    const target = raw as unknown as Record<string, unknown>;
    for (const source of SOURCES) {
        try {
            const value = await invoke<unknown>(source.command, source.payload);
            target[source.field] = source.pick ? source.pick(value) : value;
        } catch (reason) {
            errors[source.key] = message(reason);
        }
    }
    raw.errors = errors;
    return raw;
}

function SkillCard({row}: {row: SkillRow}) {
    const go = useGo();
    return <Card className={'skillcard skill-' + row.key} title={row.name} action={<Tag tone={row.tone}>{row.stateText}</Tag>}>
        <Line label={<><b>输入</b><p>{row.input}</p></>} />
        <Line label={<><b>权限</b><p>{row.permission}</p></>} />
        <Line label={<><b>成本</b><p>{row.cost}</p></>} />
        <Line label={<><b>依赖</b><p>{row.dependency}</p></>} />
        <Line label={<><b>停用原因</b>{row.state === 'error'
            ? <p role="alert">{row.blocked}</p>
            : <p>{row.blocked || '无'}</p>}</>} />
        <div className="between">
            <small>{row.detail}</small>
            <button type="button" className="link" onClick={() => go(row.page, row.tab)}>前往配置 <Icon name="go" /></button>
        </div>
    </Card>;
}

export function SkillsPage() {
    const go = useGo();
    const [rows, setRows] = useState<SkillRow[] | null>(null);
    const [loading, setLoading] = useState(false);
    const [stamp, setStamp] = useState('');
    const [attempt, setAttempt] = useState(0);

    useEffect(() => {
        if (!native) return;
        let active = true;
        setLoading(true);
        void readSkills().then(raw => {
            if (!active) return;
            setRows(buildSkills(raw));
            setStamp(new Date().toLocaleTimeString('zh-CN', {hour12: false}));
        }).finally(() => {
            if (active) setLoading(false);
        });
        return () => { active = false; };
    }, [attempt]);

    const counts = rows ? skillCounts(rows) : null;
    return <>
        <PageTitle title="技能管理" />
        <div className="col">
            <Card title="技能运行态" action={
                <button type="button" className="link" disabled={!native || loading}
                    onClick={() => setAttempt(value => value + 1)}>{loading ? '读取中…' : '刷新'}</button>
            }>
                <p className="hint">逐项列出输入、权限、成本、依赖和停用原因；状态来自各技能在本机的实时快照。模型不能自行授权或扩大技能权限，开关与授权只在对应页面由操作员显式完成。</p>
                {!native && <Note>技能运行态仅在桌面宿主可读取；网页预览只显示技能索引。</Note>}
                {native && loading && !rows && <p role="status">正在读取本机技能状态…</p>}
                {counts && <div className="row wrap">
                    <Tag tone="green">可用 {counts.ready}</Tag>
                    <Tag tone={counts.blocked ? 'amber' : ''}>受限 {counts.blocked}</Tag>
                    {counts.error > 0 && <Tag tone="pink">读取失败 {counts.error}</Tag>}
                    <small>共 {counts.total} 项{stamp ? ' · 读取时点 ' + stamp : ''}</small>
                </div>}
            </Card>
            {native && rows
                ? <div className="cols">{rows.map(row => <SkillCard key={row.key} row={row} />)}</div>
                : <Card title="本场可用技能">
                    {SKILL_ORDER.map(key => {
                        const meta = SKILL_META[key];
                        return <Line key={key} label={<><b>{meta.name}</b><p>{meta.detail}</p></>}>
                            <button type="button" className="link" onClick={() => go(meta.page, meta.tab)}>前往 <Icon name="go" /></button>
                        </Line>;
                    })}
                    <Line label={<b>紧急停止与输出检查</b>}><Tag tone="green">始终启用</Tag></Line>
                </Card>}
            <Note>停用原因只展示本机状态推导出的阻断项，不在本页提供第二份开关；需要启用或调整时前往对应页面。</Note>
        </div>
    </>;
}
