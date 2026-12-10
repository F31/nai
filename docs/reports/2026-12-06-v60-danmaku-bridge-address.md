# 本机弹幕桥地址设置

直播页「实时弹幕 → 修改转发地址」支持 IPv4 回环 HTTP 基础地址，默认 http://127.0.0.1:8796，固定路由 POST /api/danmaku。仅在接收关闭且未进入彩排时修改，保存在 nai.db 的 workbench.chat.bridge_address。直播页与彩排回读同一地址。旧版无需配置即可继续使用默认地址。

采集器 danmaku 需将 tts.dh_url 设为同一地址，使用 tts.output=dh。非默认端口要发送结构化礼物或进房时设置 tts.dh_protocol=nai_v1。新版不改写外部采集器配置。

Windows 工作台 37 项通过，包含地址格式、SQLite 回读、接收中禁止改动、实际自定义端口 HTTP 收件和关闭清队。前端类型、资源构建、OpenSpec 严格校验和 Windows 开发版构建通过。未修改用户数据、实际转发配置或运行进程，未联测真实平台。
