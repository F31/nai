# 本机纯语音分段播放

## 范围

数据库选定的 audiocpp 纯语音会话和新建的默认纯语音配置使用 24 kHz、单段最多 240000 个采样、整条最多 480000 个采样、最多 8 段，共用 45 秒操作期限。新建纯语音默认地址为 127.0.0.1:8080/v1。未自动改写独立旧配置。视频和其他提供方沿用原限额。模型仍优先简短回答。

超过 12 字时按现有分句器处理句末标点，较长分句可在中文逗号、后随空白的英文逗号断开。不会按固定长度截断小数或型号。单段默认最长 80 字，无安全断点的超限文本拒绝。各段按顺序合成并核对长度，全部成功后才交给同一设备流，PCM 有效载荷上限 960000 字节。开始后继续使用独立租约、设备时钟和停止命令。任何段失败都不会提交前缀，也不会将部分播放标为已回答。

## 实测和取舍

首次尝试边播边预取，设备开始播放后出现 WORKBENCH_ERROR_IO_FAILED。普通设备流要求未封口时持续供给音频，预取管线等待上一段实际播放完才提交下一段，两者存在欠载风险。未单独证明该次错误的唯一原因。本轮改用整条验证后一次播放，首声需要等待全部合成。未修改通用讲解与视频路径。

使用 Windows debug 工作台私有控制入口、原有 Protobuf、真实本机 8080 与音频设备。合成两句固定文本，不使用观众内容或付费 LLM。最终版本三次执行结果如下。

| 模式 | 观察结果 |
| --- | --- |
| complete | 284342 个采样全部播放，约 11.85 秒。首次观察设备播放 2067 ms，终态 13900 ms。 |
| stop | 播放 200 个采样后发出停止，收到 STOP_REQUESTED 与 CANCELLED，停止到软件终态 19 ms。 |
| cancel | PREPARING 时取消，未出现 PLAYING，4 ms 后收到取消回执。 |

上述时间是单次观察。测试文本重复，可能命中服务端缓存，不代表新文本首声性能。软件回执不能测量扬声器物理静音。未开启直播间、自动回复、视频或推流。

## 复核

在 Windows 仓库根目录加载项目缓存后，运行以下命令。前两项使用本机音频设备。完整播放用例要求结果超过 6 秒。

```powershell
. ./scripts/use-project-build-cache.ps1
node --experimental-transform-types scripts/check-v561-segmented-voice.mjs complete
node --experimental-transform-types scripts/check-v561-segmented-voice.mjs stop
node --experimental-transform-types scripts/check-v561-segmented-voice.mjs cancel
```

Windows 控制台编译成功。引擎定向测试 3 通过，桌面测试 78 通过、5 忽略。链接遇到 LNK1104 后重试通过。登记校验 34 ACC，状态不变。真实弹幕长回复同场和连续稳定性仍待验收。
