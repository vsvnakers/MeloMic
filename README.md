# 🎵 MeloMic

> Drop your local music straight into any voice chat microphone — **echo-free**.
>
> 本地放歌（网易云音乐 / QQ音乐 / Spotify 等）时，让微信 / QQ / Discord / 游戏语音里的朋友也能清晰听到你的 BGM，**彻底告别回声**。

## ✨ 核心特性

- **单文件 `.exe` 即点即用**：纯 Rust 原生 GUI（`egui` / `eframe` GPU 加速），无黑框、零运行时依赖、双击直接运行。
- **真正零回声（WASAPI 进程级捕获）**：只抓取你选中的音乐播放器进程（如 `cloudmusic.exe`），绝不抓取聊天软件声音，从根源消除回声与啸叫。
- **正在播放自动识别**：自动扫描 Windows Audio Session，正在放歌的软件自动带「播放中」高亮标签置顶显示。
- **独立音量 + 实时 28 段 LED 电平表**：本地耳机听歌音量与传给朋友的 BGM 音量完全解耦，一键静音音乐推送或闭麦。
- **说话自动闪避（Audio Ducking）**：开口说话时自动柔和压低音乐，说完自动平滑恢复，支持灵敏度与保留比例实时调节。
- **低延迟防漂移 + 软限幅防爆音**：无锁环形缓冲水位保护 + `tanh` 软限幅，连麦几小时依然稳定清晰。
- **自动记忆配置**：自动保存上次选中的音乐应用、麦克风、虚拟声卡与混音参数到 `%APPDATA%\MeloMic\settings.json`。

## 🔌 工作原理

```text
[网易云音乐 / Spotify] ──(WASAPI 进程级抓音，0回声)──┐
                                                      ├──> [MeloMic 实时混音 + 说话自动闪避] ──> [VB-Cable 虚拟声卡] ──> [微信 / QQ / Discord]
[你的物理麦克风] ─────────────────────────────────────┘
```

## 🚀 快速使用（Windows 10 Build 20348+ / Windows 11）

1. **下载运行**：前往 [Releases](https://github.com/vsvnakers/MeloMic/releases) 下载单文件 `MeloMic.exe`（无需安装，双击即用）。
2. **安装虚拟声卡（一次性）**：下载并安装免费轻量的 **[VB-Cable](https://vb-audio.com/Cable/)**（安装后系统会出现 `CABLE Input` 与 `CABLE Output`）。
3. **打开 `MeloMic.exe`**：
   - 音乐来源：点击快捷胶囊选中「网易云音乐」（或其他正在播放的播放器）。
   - 麦克风与虚拟声卡：程序会自动选中默认物理麦和 `CABLE Input`。
   - 点击底部 **「▶ 开始把音乐传进麦克风」**。
4. **在聊天软件里切换麦克风**：
   - 打开微信 / QQ / Discord / KOOK / 游戏语音设置，将麦克风（输入设备）选为 **`CABLE Output (VB-Audio Virtual Cable)`** 即可！

> 💡 小贴士：在 Windows 声音设置中将 `CABLE Input` 与 `CABLE Output` 采样率都设为 **48000 Hz** 可获得最低延迟和最佳音质。

## 🛠️ 从源码编译

需要 Rust 1.78+（Windows MSVC 工具链）：

```bash
git clone https://github.com/vsvnakers/MeloMic.git
cd MeloMic
cargo build --release
```

编译完成后，独立可执行文件位于 `target/release/MeloMic.exe`。

## 📁 项目结构

```text
MeloMic/
├── Cargo.toml
├── LICENSE
├── README.md
├── HANDOFF.md              # 架构约定与后续演进路线图
└── src/
    ├── lib.rs              # 核心库导出
    ├── main.rs             # Windows GUI 桌面入口（Release 无黑框）
    ├── ui.rs               # Midnight Audio Studio 深色声学控制台 UI
    ├── config.rs           # 无锁原子状态 SharedMixerState & 配置持久化
    ├── process.rs          # 进程树根 PID + WASAPI 活跃音频会话检测
    └── audio/
        ├── mod.rs          # 内部统一格式定义（48kHz / Stereo / f32）
        ├── devices.rs      # 设备枚举与 VB-Cable 自动检测
        ├── capture.rs      # Windows WASAPI Process Loopback 捕获
        ├── resample.rs     # 重采样与声道转换
        ├── mixer.rs        # DSP 混音器 + 说话闪避 + 软限幅 + 电平表
        └── engine.rs       # 音频管线总控 + 防漂移水位保护
```

## 📄 License

MIT
