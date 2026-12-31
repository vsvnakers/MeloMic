# MeloMic

> Route local music playback (e.g. NetEase Cloud Music, QQ Music, Spotify) directly into your voice chat microphone without echo.
>
> 在本地播放音乐时，将指定播放器的音频与物理麦克风实时混音并输出至虚拟麦克风，使微信、QQ、Discord 或游戏语音中的对方能够听到背景音乐，同时避免对方人声回传造成回声。

## 核心特性

- **单文件可执行程序**：基于 Rust 原生桌面框架（`egui` / `eframe`）构建，无控制台窗口、无外部运行时依赖，开箱即用。
- **进程级音频捕获（零回声）**：基于 Windows 原生 WASAPI Process Loopback，仅捕获指定音乐播放器进程树，不捕获聊天软件输出，从源头避免回声与啸叫。
- **活跃音频会话识别**：通过 Windows Audio Session 自动检测正在播放音频的应用，并优先置顶展示。
- **独立音量与实时电平监测**：本地监听音量与推送至语音的音乐音量相互独立，提供 28 段实时电平表及一键静音控制。
- **自动闪避（Audio Ducking）**：检测到麦克风人声输入时平滑压低背景音乐，说话结束后自动恢复，支持实时调节保留比例与触发灵敏度。
- **低延迟与防削波保护**：采用无锁环形缓冲区水位控制防止时钟漂移累积延迟，输出端内置 `tanh` 软限幅避免破音。
- **本地配置持久化**：自动保存上次选择的音源应用、音频设备及混音参数至 `%APPDATA%\MeloMic\settings.json`。

## 工作原理

```text
[音乐播放器 (如网易云音乐)] ──(WASAPI 进程级捕获，无回声)──┐
                                                             ├──> [MeloMic 实时混音 + 自动闪避] ──> [VB-Cable 虚拟声卡] ──> [语音软件]
[物理麦克风] ────────────────────────────────────────────────┘
```

## 快速使用（Windows 10 Build 20348+ / Windows 11）

1. **获取程序**：前往 [Releases](https://github.com/vsvnakers/MeloMic/releases) 下载单文件 `MeloMic.exe`。
2. **安装虚拟声卡（一次性）**：安装免费轻量的 [VB-Cable](https://vb-audio.com/Cable/)，完成后系统将新增 `CABLE Input`（播放设备）与 `CABLE Output`（录音设备）。
3. **启动并配置 `MeloMic.exe`**：
   - 在「音乐来源」中选择目标播放器（如网易云音乐）。
   - 确认「我的麦克风」为物理麦克风，「虚拟声卡」为 `CABLE Input`。
   - 点击底部「开始把音乐传进麦克风」。
4. **配置语音软件**：
   - 在微信、QQ、Discord、KOOK 或游戏内语音设置中，将麦克风输入设备切换为 `CABLE Output (VB-Audio Virtual Cable)`。

> 说明：建议在 Windows 声音设置中将 `CABLE Input` 与 `CABLE Output` 的默认格式均设为 `48000 Hz`，以获得最低延迟与最佳音质。

## 从源码编译

需要 Rust 1.78+（Windows MSVC 工具链）：

```bash
git clone https://github.com/vsvnakers/MeloMic.git
cd MeloMic
cargo build --release
```

编译完成后，独立可执行文件位于 `target/release/MeloMic.exe`。

## 项目结构

```text
MeloMic/
├── Cargo.toml
├── LICENSE
├── README.md
├── HANDOFF.md              # 架构约定与后续演进路线图
└── src/
    ├── lib.rs              # 核心库导出
    ├── main.rs             # Windows GUI 桌面入口（Release 无控制台窗口）
    ├── ui.rs               # 深色桌面控制台 UI
    ├── config.rs           # 无锁原子状态 SharedMixerState 与配置持久化
    ├── process.rs          # 进程树根 PID 与 WASAPI 活跃音频会话检测
    └── audio/
        ├── mod.rs          # 内部统一音频格式定义（48kHz / Stereo / f32）
        ├── devices.rs      # 设备枚举与虚拟声卡自动检测
        ├── capture.rs      # Windows WASAPI Process Loopback 捕获
        ├── resample.rs     # 重采样与声道转换
        ├── mixer.rs        # DSP 混音器、自动闪避、软限幅与电平监测
        └── engine.rs       # 音频管线总控与防漂移水位保护
```

## License

MIT
