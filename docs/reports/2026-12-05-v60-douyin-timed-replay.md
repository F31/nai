# V6.0 授权房间离线回放与核权

本轮只处理合成评论。直播页「抖音合成评论回放」可加载计时与撤权例子，纯语音配置也可使用。通过显式单调毫秒时钟计算 30 秒窗口，拒绝未来消息和同参与者晚到的旧消息。撤权清除主题，拒绝同代次评论；重连须提高代次，同房已读事件继续去重。原无时钟样例保留既有行为。回放仅使用临时 FAQ 记忆，未发起播放、模型或网络调用。

Rust 三项回放、Node 三项定向检查、前端类型检查、Vite、Windows EXE 与 OpenSpec strict 通过。回放覆盖正常 FAQ、时序、拒绝与切房后的澄清。未进行原生窗口点击验证。

## 正式接入需要的证据

- 抖音开放平台创建并启用目标互动工具，确认应用已获评论数据权限及数字人用途适用性。应用权限、用户配置和本地回放各自记录。[互动工具接入指南](https://developer.open-douyin.com/docs/resource/zh-CN/live-interactive-tools/introduction/interactive-tools-guide)
- 在获准调试账号及房间启动 Windows 直播伴侣互动工具，记录真实订阅成功及 OPEN_LIVE_DATA 评论回调。原始数据截取前先限定范围，证据使用脱敏值。[开发者指南](https://developer.open-douyin.com/docs/resource/zh-CN/live-interactive-tools/development/tutorial/live-tool-guide) · [官方调试说明](https://developer.open-douyin.com/docs/resource/zh-CN/live-interactive-tools/development/ide/live-debug/)
- 核实房间身份来自可信连接，不从评论正文或房间号文本推断。先验证只读，再独立核实语音输出及文字发送权限。文字发送接口与许可尚未证实。

实际应用和房间权限未获核验，正式接入与平台收音验收保持未通过。V5.6.1 34 ACC/M0 无变动。
