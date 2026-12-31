//! 应用装配与场次编排内核（S1，ADR 0215 起以绞杀者方式从桌面壳迁入）。
//!
//! 本 crate 只承载纯策略、回复结算与讲稿计划：不依赖 Tauri、SQLite、任何具体模型 SDK
//! 或进程宿主。宿主、适配器与桌面壳反向依赖这里，具体实现经端口注入。
pub mod conversation;
pub mod director_driver;
pub mod inbox;
pub mod narration;
pub mod reply;
pub mod safety;
