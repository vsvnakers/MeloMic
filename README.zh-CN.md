<p align="center">
  <img src="assets/icon.png" alt="MeloMic" width="120" height="120">
</p>

<h1 align="center">MeloMic</h1>

<p align="center"><a href="README.md">English</a> | 简体中文</p>

将本地音乐播放器的声音与物理麦克风实时混音后输出到虚拟麦克风，在语音聊天时让对方听到背景音乐，且无回声。

## 功能

- **进程级捕获（无回声）**：基于 Windows WASAPI Process Loopback，仅捕获指定音乐播放器进程，不录入聊天软件声音。
- **自动识别播放中应用**：扫描 Windows 活跃音频会话，自动高亮正在发声的播放器（支持网易云音乐、QQ音乐、Spotify 等）。
- **独立音量与电平监测**：本地听歌与推送音量分离，内置 28 段实时电平表及一键静音/闭麦。
- **说话自动闪避（Audio Ducking）**：开口说话时自动压低背景音乐，结束后平滑恢复，支持调节保留比例与灵敏度。
- **防漂移与软限幅**：无锁环形缓冲水位保护避免延迟累积，输出端内置软限幅防破音。
- **单文件即点即用**：纯 Rust 原生桌面界面，无外部运行时依赖，自动记忆上次配置。

## 使用

1. 安装虚拟声卡 [VB-Cable](https://vb-audio.com/Cable/)。
2. 下载并运行 [Releases](https://github.com/vsvnakers/MeloMic/releases) 中的 `MeloMic.exe`。
3. 选择音乐来源、物理麦克风与 `CABLE Input`，点击开始。
4. 在聊天软件中将麦克风输入设备选为 `CABLE Output`。

## 构建

```bash
cargo build --release
```

## License

MIT
