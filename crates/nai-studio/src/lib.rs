//! 夜航工作台领域库：纯业务状态机与端口定义，不依赖 Tauri、SQLite 或桌面壳。
//!
//! 依赖方向：`apps/workbench-desktop` → `nai-studio` → (`nai-contracts`, `nai-runtime-core`)；
//! 宿主 `nai-workbench-host` 实现本库的试听与许可端口并反向依赖本库。
//! 具体存储实现位于 `adapters/storage-sqlite`，通过各域 `*Store` 端口注入。

pub mod avatar_stage;
pub mod danmaku_bridge;
pub mod faq;
pub mod gift_thanks;
pub mod live_director;
pub mod narrative_library;
pub mod playback_checkpoint;
pub mod scene;
pub mod session_evidence;
pub mod seven_domain_memory;
pub mod storytelling_skill;
pub mod trial;
pub mod unattended_safety;
pub mod viewer_memory;
