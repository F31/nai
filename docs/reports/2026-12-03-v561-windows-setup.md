# V5.6.1 Windows 首轮安装准备

## 交付

Windows 启动脚本检查音画桌面、控制进程和音频执行程序，再启动现行工作台。复制脚本使用一个新运行目录，拒绝覆盖现有目录。默认数据根为 `%LOCALAPPDATA%\nai-v561`，也可在启动时显式指定。桌面使用 V5.6.1 存储建立 `config.json`、`nai.db`、素材、日志与录像目录。自动生成配置、WebView 数据及模型临时文件位于数据根缓存，会话证据位于日志目录。

旧数据库沿用只读拒绝。手动资产导入在读取文件前拒绝带父目录分量的来源路径，并记入 `logs/asset-import.log`。拒绝日志记录原因和时间。桌面启动时显示可识别的缺项提示，包括缺少 FlashHead Lite、VAE、Python 依赖及不兼容数据根。

## Windows 证据

- 原生工作台冒烟使用新复制的三程序目录和临时 `LOCALAPPDATA`，显式传入已有音画配置。首轮 2811 ms 观察到原生窗口，六项数据根入口均存在。旧根场景中原生窗口已打开，旧 `foundation.sqlite` 指纹和文件清单保持原样。该场景验证存储拒绝边界，未核对 WebView 文案截图。
- 三个程序均从当前工作树离线重新构建，随后用相同流程复验。2565 ms 观察到原生窗口，六项数据根入口均存在。三程序和装配配置的完整 SHA-256 记录在 `target-windows/round-one-aa7d7faf-78a7-4ca0-aab9-7bbc481f039f/first-launch.json`。
- 启动脚本测试覆盖三个可执行文件分别缺失，均在初始化数据前拒绝并报告文件名。14 项 V5.6.1 存储定向测试通过，含父目录源路径拒绝、拒绝日志及旧库完整性。单独的 Windows 符号链接测试创建夹具时收到 OS 1314，复验排除该项。另一次创建 NTFS 联接夹具时也收到拒绝访问。
- 组合使用 768×768 / 4 步配置。实际配置端点的健康查询未得到响应。未调用模型、删除或移动模型权重、关闭用户进程或启动 OBS 录制。

## MSI 与已安装工作台复验

- `scripts/build-v561-msi.py` 使用 Windows x64 CPython 3.12 将同一构建目录的三个程序打包成每用户 MSI，默认安装至 `%LOCALAPPDATA%\nai-v561-programs` 并创建开始菜单入口。包仅含程序。部署形象、模型、语音服务和 OBS 使用本机合法素材与既有配置。构建以运行目录和新 MSI 路径为参数。本次产物来自 Windows debug 构建，未签名。
- Windows Installer 静默安装退出 0。最终组合在隔离 E 盘程序目录安装，三个程序与构建目录的 SHA-256 一致，开始菜单快捷方式已创建。默认数据根用临时 `LOCALAPPDATA` 验证，未传装配配置。打开原生窗口耗时 7893 ms。先前测试包经 MSI 卸载后，原生程序已移除，隔离业务数据仍存在。现行测试组合保留。
- 同一最终安装组合选用隔离装配，TTS 指向已停止监听的回环端口，权重路径指向空缺目录，OBS 实际未运行。原生工作台分别给出三项提示及修复说明。未移动真实权重、停止服务、调用模型或开始录制。
- 对照复验使用既有完整装配，在同一安装版只显示 OBS 未运行提示。该轮 Windows 和 WSL 直连真实 CosyVoice `/health` 均返回 `ok`、空闲及 24000 Hz，容器已在运行。对照原生结果保存在同目录 `native-configured-checks.json`。
- 工具证据目录为 `target-windows/v561-install-verified-d3c3fa87-194c-4779-9e63-4e3c6a965fec/`，含 `nai-v561.msi`、`install.log`、`installed-first-launch.json`、`native-setup-checks.json`。MSI SHA-256 为 `99430BC94D485F6BF6AC5EB1420A000041A9311BC85F8DE188EE5EDBA68CDEE9`。
- 5 项运行时定向测试、工作台 UI 测试、Windows 离线构建、OpenSpec strict 和注册表校验通过。

## TTS 口径与剩余验收

既有 [ADR 0195](../adr/0195-cosyvoice3-current-tts-deployment.md) 已明确当前部署路线为 Fun-CosyVoice3-0.5B。注册表及 Schema 已同步部署名称、命令和环境标签 `real-local-tts`。后续按实际服务版本、音频和人工听感取证。本轮未安装或切换语音服务。

| 项目 | 本轮状态 |
| --- | --- |
| SETUP-01 | 阻塞。修正版 MSI 默认交互安装与原生首次打开通过。当前可用提交内存 6.24 GiB，低于当前 FlashHead 加载组合约 16 GiB 的实测前提，音画预热至待机待验证。 |
| SETUP-02 | 通过。安装版分别在语音端口不可达、权重缺失、隔离 OBS 退出后启动，每次仅显示对应缺项与修复指引。 |
| SETUP-03 | 通过。真实 Windows 工作台使用默认路径初始化数据根。设置页输入含 `..` 的绝对路径，点击导入后拒绝，日志记录 `ASSET_IMPORT_REJECTED PARENT_COMPONENT`，素材目录保持空。改用同一文件的合法绝对路径并重新确认使用权后成功，SQLite 只读查询与复制文件的 SHA-256 一致。 |

原生导入证据保存在 `target-windows/setup-import-ui-6e6dc551-4634-46d1-b281-819db0cceb6a/import-acceptance.json`，包括默认根目录清单、拒绝日志和素材登记。当前入口支持由操作者明确确认权利的本地 Markdown 和纯文本知识文件。

## 每用户安装包复验

包含文档导入的初版 MSI 在 Windows Installer 基本界面模式下触发管理员凭据提示，交互复验超时。构建脚本据 [Microsoft 每用户安装说明](https://learn.microsoft.com/en-us/windows/win32/msi/authoring-packages-without-the-uac-dialog-box) 设置 MSI 摘要的免提权位，并拒绝全用户安装。对新包只读复核得到 WordCount=10、PageCount=400 以及 `NOT ALLUSERS` 安装条件。已取消由本轮启动、日志核实身份的旧测试客户端，另一安装任务仍占用 Windows Installer，修正版两次尝试均返回 1618。修正版 MSI 在 `target-windows/v561-msi-per-user-24b89d50-c434-456c-8d29-df7777ce0389/`，SHA-256 为 `E3B7B34BF26269655A49BD6C9B07A231690D3C6DF4ED64DB851D38EC3208CC44`。完整交互式安装等待 Windows Installer 可用后复验。

占用解除后，复验前核对并替换了先前已登记的测试安装。修正版用 `msiexec /i` 默认交互级别安装退出 0，日志确认无需提权。从启动安装到首次出现原生窗口为 39678 ms，默认数据根六项入口齐全。证据见 `target-windows/v561-msi-per-user-24b89d50-c434-456c-8d29-df7777ce0389/install-resumed.log` 和 `install-first-launch.json`。

同一安装版逐项验证依赖故障。实际 CosyVoice 保持运行，语音缺项用独立未监听回环端口，权重缺项用仅在本轮装配中指定的空缺目录，OBS 缺项则关闭本轮的便携副本。原生提示、输入记录与截图位于同目录的 `dependency-isolation/`、`dependency-isolation-resumed/` 和 `dependency-screens/`。初次 OBS 副本的自动更新使权重测试失去隔离前提，相关失败尝试保留，后续仅关闭副本的自动更新并重测。

OpenSpec 持续跟踪首次预热后的待机证据。注册表 2 项 passed，1 项 blocked，31 项 pending。

## CosyVoice 健康检查与短句证据

工作台的启动检查读取真实装配的语音地址，复用语音适配器的回环健康检查。请求明确禁用代理和跳转，超时 1 秒，健康回执有 4 KiB 上限。界面分别提示离线、忙碌和健康回执无效。健康端点必须返回 24 kHz 的有效回执才能显示检查通过。9 项适配器定向测试通过，覆盖其他 HTTP 服务、错误采样率、忙碌和空闲，并确认健康检查只发 GET。受限 shell 禁止本地测试端口，授权后在 Windows 复验通过。

Windows 前端和桌面离线构建通过。最新原生工作台指向返回 HTTP 200 HTML 的本机夹具，实际显示“本机语音服务未通过健康检查”，证据见 `target-windows/v561-health-native-c6c8b11c-3874-4948-a087-70129a5782c8/native.json`。本轮沿用已安装测试包，未重新打包或替换安装。

另用同一现行 CosyVoice3 容器发起一次本地真实合成。文本为“这是第一句。”。应用结束回执验证通过，27840 样本，24 kHz 单声道 16 位 PCM，编码为 1.16 秒 WAV。首 PCM 10396 ms。产物与容器镜像身份见 `target-windows/v561-tts-acceptance-766f5696-b843-43c1-94c4-4a45be133661/`。本轮未打开扬声器，TTS-01 保持 pending，等待人工试听。

本轮可用提交内存 3.83 GiB，未发起 FlashHead 预热，SETUP-01 继续 blocked。
## 一键讲解入口的 Windows 增量复验

工作台主屏提供“一键开始本机讲解”和“停止”，原有逐步操作进入彩排区。编排由 Rust 宿主串行发出原有媒体控制命令，按匹配序号的准备与备播成功事件推进。启动动作只使用本机输出。协议、OBS 授权和设备执行门沿用现行契约。

4 项宿主测试、1 项界面测试和 Windows 桌面离线构建通过。以未监听的本机语音端口测试原生工作台，点击后显示“语音预热失败”，隔离数据根仅生成预热记录，无内容准备或播放目录。原生证据见 `target-windows/one-click-failure-c7fccafe-9b0c-4d0d-91c3-42c2bcab12bb/native.json`。本轮未调用真实模型，未更新 MSI 和注册表，成功路径的设备播放及 FAQ 归位留在活动变更中。
## V6.0 私有试播入口复验

ADR 0206 定义私有试播边界。朗读通过既有本机试听宿主接线，控制面提供打断和退出，试播与本机讲解互斥。示例提问不调用 LLM，确认显示后才保存当前对象，退出清空。Windows 原生实测先问“A 款有什么规格”，再问“它能放洗碗机吗”，第二轮展示“建议手洗”、示例依据与 A 款上下文。证据为 `target-windows/v60-private-trial-e7494ecc-5087-43c5-9361-008fcee3d5ef/native.json`。未对本轮试听调用真实 TTS，也未验证设备打断及私有口型。本轮 Windows 端构建和专门上下文单测通过，仍沿用原正式验收状态。

后续真实设备验证中，原流式探针报告在 42240 样本耗尽时缺少可播放数据。私有模式改为完整收到有界单句和服务端结束回执，再提交设备播放。工作台复用已有试听 Protobuf 回执，显示实际样本数及安全错误码。Windows 真实 CosyVoice 短句和默认设备完成 35520/35520 样本，全程约 9.625 秒。另一次在准备阶段发出停止，子进程返回取消且未产生完成回执。证据位于 `target-windows/v60-trial-audio-676052be-4b5e-40ff-bdbc-8346f9a0ebe4/`。该取消覆盖软件阶段，已起播后的打断及硬件静音时延另验。预检可用提交内存 4.92 GiB，未启动 FlashHead 私有预览。

## 私有试听播放中打断

桌面区分语音准备与本机播放。试听子进程在校验首次非零设备播放样本后发送一次起播状态，继续使用既有紧急取消与子进程清退。开发启动器纳入试听程序完整性检查。

Windows 原生子进程收到真实 CosyVoice 短句，约 11.53 秒出现起播回执，此时已播放 442/79680 个样本。探针立即发送停止，181.59 ms 后收到取消，子进程退出码 0，无完播回执。记录位于 `target-windows/v60-playback-stop-727f79a4-0cfb-4101-9368-e3cf6710b3a2/native-stop.json`。耗时从探针发送停止到收到软件取消，硬件静音时延仍待测。

本轮四次探针共三次本机真实合成。首次误传工作台配置，合成前失败。长句超过私有试听六秒上限，短句首次调用因探针传入相对音频程序路径被拒，保留三次失败记录。成功时改用音频程序绝对路径。前端、Windows 桌面及试听子进程构建通过，宿主 16 项和界面 1 项检查通过。本轮未用桌面按钮实测起播后打断，未打包安装，34 项正式验收维持 2 通过、1 阻塞、31 待验。

## 提交前清理

退役旧的 `start-v561-voice.ps1`。其控制程序和 `--config` 参数属于早期试听工作台，现行入口为 `scripts/v561-start.ps1`。保留仍有调用方的试听、旧桌面 CI 和历史证据。

清理 `target-windows/build/debug/incremental` 下 12 月 1 日前的可重建缓存。逐目录核对实际路径、重解析点及修改时间，共删除 224 个目录、5.52 GiB 逻辑文件大小。保留近期构建、运行目录、安装包、模型、缓存工具链、凭据和验收产物。
