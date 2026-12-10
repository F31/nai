# V6.0 弹幕接入配置

在「设置 → 直播弹幕接入」选择平台，填写对应应用和直播标识。可以先检查格式，再保存草稿。切换平台会读取该平台保存的配置，检查不写入，保存采用原子替换。

默认平台为抖音直播伴侣互动工具，填写应用 App ID 与直播间 ID。Twitch 和 YouTube 分别提供 EventSub 及直播聊天的配置字段。界面参考行业工具独立选择平台、输入身份、呈现连接状态的方式。[Streamlabs 连接说明](https://cdn.streamlabs.com/chatbot/Documentation_Twitch.pdf) · [抖音直播伴侣 SDK](https://developer.open-douyin.com/docs/resource/zh-CN/live-interactive-tools/development/tutorial/live-tool-guide) · [Twitch EventSub](https://dev.twitch.tv/docs/eventsub/reference/chat) · [YouTube 直播聊天 API](https://developers.google.com/youtube/data/reference/rest/v3/liveChatMessages/streamList)

状态区分别展示配置是否保存、授权是否验证和连接情况。这一轮没有凭据输入或远程连接操作，配置文件只保存应用与直播标识。平台凭据由后续获准适配器接入系统凭据存储。
