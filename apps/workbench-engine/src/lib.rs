//! Current single-room assembly components. No legacy foundation engine startup.
// 设备面模块（外部 PCM / 直播控制 / 待机画面 / 呈现 / 时钟 / 就绪计划 / 头像流）的
// 真实消费者都在 `#[cfg(windows)]` 代码或 Windows-only bin 里；Linux 门控只编译
// 平台中立单测，于是这些项在该平台必然报 dead_code/unused_imports。这是平台差异，
// 不是死代码判据退化：Windows 侧仍以 -D warnings 全量检查。把豁免只在 not(windows)
// 侧收敛到 crate 根一处，Windows 侧判据一字不改。
#![cfg_attr(not(windows), allow(dead_code, unused_imports))]
pub mod audio;
pub mod avatar;
pub mod display;
pub mod live;
pub mod obs;
pub mod shell_storage;
pub mod speech;
