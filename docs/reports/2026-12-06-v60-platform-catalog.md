# 直播平台配置与本机收件排查

平台配置对齐 danmaku 的抖音、哔哩哔哩、YouTube、微信视频号和快手。各平台使用独立的 SQLite 配置项。既有抖音和 YouTube 草稿可读，隐藏 Twitch 入口并保留原草稿。登录 Cookie 由 danmaku 管理。

现场排查时，danmaku 正在监听回环 8796，NAI 正在监听 18876，且没有从 NAI 到 8796 的连接。danmaku 磁盘配置为语音桥输出。把 NAI 切回默认自动接入后，可订阅 8796 接收抖音评论；保留 18876 时，应在 danmaku 配置数字人 HTTP 转发。此次排查未修改运行中的两端配置。

OpenSpec、JSON Schema 样例、界面回归、TypeScript、Vite 和 Windows 构建通过。Windows 平台配置测试 2 项通过，覆盖数据库回读、旧配置读取及错误字段拒绝。
