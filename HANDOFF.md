# MeloMic — Agent Handoff & Evolution Guide

这份文档专门写给**后续接手开发 MeloMic 的 Agent / 开发者**，帮助你在 1 分钟内掌握当前雏形的设计边界、已验证能力和推荐演进顺序。

---

## 1. 当前雏形已完成内容

本项目采用 **Library (`src/lib.rs`) + Thin CLI (`src/main.rs`)** 架构，核心引擎与界面完全解耦：

| 模块 | 职责 | 状态 |
| :--- | :--- | :--- |
| `src/config.rs` | `EngineConfig`、`MixerParams`、基于 `AtomicU32`/`AtomicBool` 的 `SharedMixerState`（无锁实时调参 + 实时峰值电平回传） | 已完成 |
| `src/process.rs` | Toolhelp32 枚举进程，识别网易云 (`cloudmusic.exe`) 等常见播放器并解析**进程树根 PID** | 已完成 |
| `src/audio/devices.rs` | 基于 `cpal` 枚举麦克风/输出设备，自动探测 `CABLE Input` 等虚拟声卡 | 已完成 |
| `src/audio/capture.rs` | Windows 原生 WASAPI Process Loopback (`ActivateAudioInterfaceAsync` + `INCLUDE_TARGET_PROCESS_TREE`)，自动转 48kHz Stereo f32 推入无锁 RingBuf | 已完成（需真机实测验证） |
| `src/audio/resample.rs` | 轻量级线性插值重采样与声道转换（含单元测试） | 已完成 |
| `src/audio/mixer.rs` | 实时双路混音 + RMS 触发的平滑 Audio Ducking（Attack 20ms / Release 280ms / Hold）+ `tanh` 软限幅（含单元测试） | 已完成 |
| `src/audio/engine.rs` | 串联 Process Loopback + 物理麦 + Mixer + 虚拟声卡输出 | 已完成 |
| `src/main.rs` | `list-devices` / `list-apps` / `run` 子命令及交互式控制台调参 | 已完成 |

---

## 2. 接手后的推荐开发优先级（Roadmap）

### Priority 1：真机联调与音频稳定性加固（自用爽用）
1. **实机测试网易云音乐 (`cloudmusic.exe`) 捕获链路**：
   - 运行 `cargo run -- list-devices` 与 `cargo run -- list-apps`，确认 VB-Cable 和网易云根 PID 正确识别。
   - **重要排查点**：部分 Electron/CEF 应用（如新版网易云/Chrome）存在多个顶层或脱离父子关系的独立进程；如果用根 PID 抓不到声音，下一步应通过 WASAPI `IAudioSessionManager2::GetSessionEnumerator` 列出**当前真正在发声的 Audio Session PID**，甚至支持同时捕获同一 exe 下的多个活跃 PID。
2. **RingBuffer 延迟/漂移控制（Clock Drift Handling）**：
   - 当前 `engine.rs` 在输出回调里直接 `pop_slice`，如果生产端（物理麦或 WASAPI 环回）与消费端（VB-Cable）的硬件时钟有微小频偏，长时间运行可能积累延迟或偶发欠载（underrun）。
   - **改进方向**：在回调中监测 `ringbuf.occupied_len()`，设定目标水位（如 20ms~40ms）；水位过高时丢弃多余旧帧（或微调重采样率），水位过低时做短淡出避免爆音（click/pop）。
3. **升级重采样器（可选）**：
   - 当前 `resample.rs` 为线性插值，48kHz 同频直通时无损，跨采样率（如 44.1kHz -> 48kHz）可替换为 `rubato` crate 提升高频听感。
4. **音乐软件重启自动重连**：
   - 当用户关闭重开网易云音乐时，监测目标进程退出并按 `exe_name` 自动重新绑定新 PID。

### Priority 2：日常体验增强
1. **全局快捷键 (`global-hotkey`)**：游戏/聊天窗口在前台时，一键静音音乐推送（如 `Ctrl+Shift+M`）或增减 BGM 音量。
2. **配置持久化**：使用 `directories` + `serde_json` 记住上次选中的麦克风、虚拟声卡、音量与闪避参数。
3. **人声降噪 / 噪声门（Noise Gate）**：
   - 防止环境底噪误触发 Ducking（当前靠 `ducking_threshold` 过滤，可升级为简单的高通滤波 + 噪声门，或集成 `nnnoiseless` RNNoise）。
4. **监听自检模式（Self-Monitor）**：提供一个“试听朋友听到的混音效果”开关（短暂输出到物理耳机，提醒用户防啸叫）。

### Priority 3：桌面 GUI（准备 GitHub 开源发版）
推荐将当前仓库升级为 **Cargo Workspace**，新增 **Tauri v2** 前端（轻量、安装包仅几 MB）：
```text
MeloMic/
├── crates/melomic-core/   # 直接迁移当前的 src/ lib
└── apps/desktop/          # Tauri v2 + React/Vue + Tailwind
```
- UI 只需要极简的一屏设计：
  - 音乐来源选择卡片（带应用图标 / 活跃发声绿点）
  - 物理麦 & 虚拟声卡下拉框（未安装 VB-Cable 时显示一键下载引导卡片）
  - 音乐推送音量 & 麦克风音量滑块 + 实时跳动电平条（直接轮询 `SharedMixerState::levels()`）
  - 说话闪避开关 + 灵敏度滑块
  - 系统托盘图标（最小化到托盘后台运行）

---

## 3. 架构约定（给后续 Agent）

- **实时音频回调零锁零分配原则**：`cpal` 音频回调与 WASAPI 捕获线程严禁加 `Mutex`、严禁打网络/文件 I/O、尽量避免 `Vec` 扩容；UI 与引擎通信一律走 `SharedMixerState` 原子变量或无锁队列。
- **`capture.rs` 中的 `PROPVARIANT` 安全约束**：`AUDIOCLIENT_ACTIVATION_PARAMS` 位于栈上，`PROPVARIANT` 必须包在 `ManuallyDrop` 中，避免退出作用域时 `PropVariantClear` 调用 `CoTaskMemFree` 导致堆损坏崩溃。
- **验证命令**：每次修改后运行 `cargo test` 与 `cargo clippy --all-targets`。
