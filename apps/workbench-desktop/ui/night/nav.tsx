// Navigation model of the V6.1 night studio shell (docs/nai-studio-night.html).
// Rail entries open the first page of their section; the sub-navigation lists
// every page inside the current section.
import { createContext, useContext } from 'react';

export const RAIL = [
    {label: '场控', icon: 'radio', pages: [0]},
    {label: '方案', icon: 'plan', pages: [1, 2]},
    {label: '智能体', icon: 'spark', pages: [3, 11, 12, 4]},
    {label: '内容', icon: 'folder', pages: [13, 14, 5, 6]},
    {label: '复盘', icon: 'chart', pages: [7, 15]},
    {label: '设置', icon: 'gear', pages: [8, 9, 10]},
] as const;

export const NAMES = [
    '直播工作台', '直播方案', '私有彩排', '自主直播策略', '记忆中心', '知识库', '媒体素材', '直播复盘',
    '直播平台', '模型配置', '系统设置', '角色与人设', '技能管理', '内容库', 'AI 创作', '运行记录',
];

export const ICONS = [
    'live', 'plan', 'mic', 'spark', 'memory', 'book', 'folder', 'chart',
    'radio', 'model', 'gear', 'user', 'edit', 'book', 'spark', 'clock',
];

export function railOf(page: number) {
    return RAIL.find(entry => (entry.pages as readonly number[]).includes(page)) ?? RAIL[0];
}

export type PageFocus = {tab: string; seq: number};

/** Navigate to a page; an optional tab id opens that page on a specific tab. */
export const NavContext = createContext<(page: number, tab?: string) => void>(() => {});
export const useGo = () => useContext(NavContext);
