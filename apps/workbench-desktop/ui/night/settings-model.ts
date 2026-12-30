// Read-only facts shown on 设置 → 系统设置: which keyboard shortcuts are
// actually bound by the shell, and how the single data root is laid out.
// Kept as plain data (no React/native imports) so tests can assert that no
// unbound shortcut or fake data-location control is advertised.

export interface ShortcutRow {
    keys: string;
    title: string;
    detail: string;
}

export const SHORTCUT_ROWS: ShortcutRow[] = [
    {
        keys: 'Alt+M',
        title: '立即静音（紧急静音）',
        detail: '任意页面与弹窗打开时均生效；静音后须结束本场并重新开播才恢复输出；未收到回执时显示「未收到静音回执，状态未知。」',
    },
];

export const SHORTCUT_NOTE = '当前仅此一项键盘快捷键；界面不提供自定义或改键，其余操作请使用顶栏安全键与页面按钮。';

export const DATA_ROOT_ENTRIES = [
    'config.json（本机配置，脱敏保存）',
    'nai.db（SQLite 设置、策略修订、内容库、记忆与证据）',
    'assets/（肖像、音色、知识文档与素材）',
    'logs/',
    'recordings/',
    'cache/',
];

export const DATA_ROOT_ARGUMENT = '--data-root <目录>';

export const DATA_ROOT_NOTES = [
    '数据根由启动参数 --data-root 指定；未指定时使用默认本机数据目录。',
    '切换数据根不会自动迁移旧数据；不兼容的数据库会拒绝打开并提示需要新的 nai-workbench 数据目录。',
    '本页不读取或显示数据根绝对路径，也不提供迁移、清理或删除操作。',
];
