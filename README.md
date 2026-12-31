<p align="center">
  <img src="assets/icon.png" alt="MeloMic" width="120" height="120">
</p>

<h1 align="center">MeloMic</h1>

<p align="center">English | <a href="README.zh-CN.md">简体中文</a></p>

Mix audio from a local music player with your physical microphone in real time and output to a virtual microphone, allowing friends in voice chat to hear your background music without echo.

## Features

- **Per-App Audio Capture (Echo-Free)**: Uses Windows WASAPI Process Loopback to capture only the selected music player process tree, excluding voice chat audio.
- **Active Audio Session Detection**: Scans Windows audio sessions and highlights players currently outputting audio (NetEase Cloud Music, QQ Music, Spotify, etc.).
- **Independent Gain & Live Metering**: Decouples local listening volume from broadcast BGM volume, with 28-segment real-time level meters and one-click mute controls.
- **Automatic Speech Ducking**: Smoothly lowers background music while you speak and restores it afterward, with adjustable ducking ratio and trigger sensitivity.
- **Drift Control & Soft Limiting**: Lock-free ring buffer watermark management prevents latency drift; built-in soft limiter prevents clipping.
- **Standalone Native Binary**: Built with pure Rust (`egui` / `eframe`), zero external runtime dependencies, with persistent user settings.

## Usage

1. Install [VB-Cable](https://vb-audio.com/Cable/).
2. Download and run `MeloMic.exe` from [Releases](https://github.com/vsvnakers/MeloMic/releases).
3. Select your music source, physical microphone, and `CABLE Input`, then start mixing.
4. Select `CABLE Output` as the microphone input in your voice chat app.

## Build

```bash
cargo build --release
```

## License

MIT
