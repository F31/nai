# 模型设置数据库与控制台存储盘点

模型目录复用当前数据根 nai.db 的 settings 表。workbench.text_models 保存文本模型列表和默认选择，workbench.speech_models 保存语音模型列表和默认选择。读取数据库优先。同根旧 JSON 仅在数据库记录缺失时解析并导入，原文件保留。并发写入检查前读值，遇到写入竞争明确拒绝。没有数据库版本变更。本轮未在真实用户的数据根启动或执行导入。

文本模型页有已保存模型下拉列表、显示名称、显式设为默认和四种服务预设（DeepSeek、通义千问北京、OpenAI、自定义）。预设可编辑。凭据输入仍是 Windows 凭据引用，API Key 不入库。语义审核在下一次任务使用数据库默认模型，音画和 TTS 运行设置按原有重载边界装配为子进程临时快照。

## 其余配置

| 内容 | 当前持久化 | 后续处置 |
| --- | --- | --- |
| 平台连接草稿 | chat-douyin.json、chat-twitch.json、chat-youtube.json | 优先迁入 SQLite 设置，平台密钥独立 |
| 视频模型目录与肖像选择 | video-model-directory.json、live-portrait-selection.json | 放入 SQLite 设置，继续校验目录与素材引用 |
| 视频库引用目录 | assets/video-references.json | 放入 SQLite，素材和外部引用路径的内容继续保留文件形式 |
| 已保存场次草稿 | local-scene 系列 JSON | 按场次实体入库，保留 FAQ 修订绑定 |
| 已确认 FAQ | confirmed-faq.json | 随知识库版本化迁入数据库，保留人工确认和撤销记录 |
| 启动配置与媒体 | config.json、cache、WAV、视频、肖像 | 配置文件仅用于启动；运行快照、素材与缓存继续使用文件 |

## 凭据方案

已有 NativeVault 能用 AEAD 保护记录并通过 Windows 凭据管理器持有加密密钥；这是可独立评估的储存方案。本轮没有迁移用户密钥。若改为数据库密文，可选择 Windows 用户绑定保护，或增加带独立恢复凭据的显式导出流程。换机不能假定只复制数据库即可解密。

预设依据：[DeepSeek API](https://api-docs.deepseek.com/) · [阿里云模型服务端点](https://www.alibabacloud.com/help/en/model-studio/beijing-access-information) · [OpenAI Chat API](https://developers.openai.com/api/reference/resources/chat)

## 验证

Windows 工作台 33 项通过，覆盖当前格式两类模型导入、数据库优先和重开、多模型及默认选择；前端类型、构建、渲染以及 OpenSpec 严格校验通过。存储 15 项通过，1 项既有符号链接测试在创建链接时因 Windows 错误 1314 缺少权限失败，取消沙箱限制重试结果相同。未调用真实模型。

## 后续增量：平台草稿与加密文本模型

平台草稿按抖音、Twitch、YouTube 分键存入 SQLite，首次可读取同根旧草稿且保留原 JSON。保存抖音配置会主动清理原有本机弹幕监听。真实平台授权与在线连接仍独立。

LLM 表单只需输入 API Key。保存时 AES-256-GCM 密文、随机数和解密引用随模型配置写入 SQLite。随机解密密钥由 Windows 用户凭据保护，端点和模型 ID 参与认证。页面加载时不返回凭据引用或密文，运行子进程仅接收密文并按需解密。已有系统凭据可在模型原服务地址与 ID 不变时通过再次保存迁移，原项保留。外部服务地址或模型 ID 更改必须输入密钥。数据库备份与换机仍需配套的密钥恢复策略。

Windows 工作台 35 项通过，覆盖平台独立读写、旧 JSON 保留、LLM 表单响应脱敏。Windows 随机测试凭据专项验证加密回读、端点或模型不符以及篡改拒绝，并清理测试凭据。前端、Windows 开发版与 OpenSpec 校验通过。未迁移用户实际凭据，未连接真实平台或模型。

## 视频设置与引用目录

视频模型目录、肖像选择、视频库引用分别进入 settings 表。旧目录、选中肖像和旧引用文件仅在各自记录缺失时读取并导入。已保存的自动目录和空引用列表是有效状态，重启不会重新导入旧值。保留素材和已有授权校验；既有运行快照继续用于视频子进程。

Windows 工作台 36 项通过，验证显式自动目录、重开数据库后肖像选择和引用列表回读、移除引用后旧文件不复活以及源视频保留。Windows 开发版与 OpenSpec 严格校验通过。未加载 FlashHead、修改用户数据或执行视频输出认证。其余场次与 FAQ 存储保持后续任务。
