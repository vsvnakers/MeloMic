use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Well-known music / media players prioritized in process listing.
const KNOWN_MUSIC_APPS: &[(&str, &str)] = &[
    ("cloudmusic.exe", "网易云音乐"),
    ("qqmusic.exe", "QQ音乐"),
    ("spotify.exe", "Spotify"),
    ("kugou.exe", "酷狗音乐"),
    ("kwmusic.exe", "酷我音乐"),
    ("yesplaymusic.exe", "YesPlayMusic"),
    ("lx-music-desktop.exe", "落雪音乐"),
    ("applemusic.exe", "Apple Music"),
    ("foobar2000.exe", "foobar2000"),
    ("musicbee.exe", "MusicBee"),
    ("aimp.exe", "AIMP"),
    ("potplayermini64.exe", "PotPlayer"),
    ("vlc.exe", "VLC 播放器"),
    ("chrome.exe", "Google Chrome"),
    ("msedge.exe", "Microsoft Edge"),
    ("firefox.exe", "Firefox"),
];

/// Summarized candidate application for Process Loopback capture.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CandidateApp {
    /// Top-level root PID of this application's process tree.
    pub root_pid: u32,
    /// Exact PID observed in an active/inactive Windows Audio Session (if any).
    pub audio_session_pid: Option<u32>,
    /// True if this application is currently outputting audio right now.
    pub is_playing_audio: bool,
    /// Executable file name (e.g. `cloudmusic.exe`).
    pub exe_name: String,
    /// Friendly display label if it matches a known music/media app.
    pub friendly_name: Option<String>,
    /// Number of running processes sharing this executable name.
    pub process_count: usize,
    /// All PIDs belonging to this executable name.
    pub all_pids: Vec<u32>,
    /// True if this exe is in the known music/media player list.
    pub is_known_music_app: bool,
}

impl CandidateApp {
    /// Preferred PID for WASAPI Process Loopback capture.
    ///
    /// If Windows reports a specific child process holding an active audio session
    /// (common in Chromium/CEF players like NetEase Cloud Music or Chrome), targeting
    /// that PID with `INCLUDE_TARGET_PROCESS_TREE` guarantees we capture its audio.
    pub fn preferred_capture_pid(&self) -> u32 {
        self.audio_session_pid.unwrap_or(self.root_pid)
    }

    pub fn display_label(&self) -> String {
        match &self.friendly_name {
            Some(label) => format!("{label} ({})", self.exe_name),
            None => self.exe_name.clone(),
        }
    }
}

#[derive(Debug, Clone)]
struct RawProcess {
    pid: u32,
    parent_pid: u32,
    exe_name: String,
}

#[derive(Debug, Default)]
struct AudioSessionSnapshot {
    active_pids: HashSet<u32>,
    inactive_pids: HashSet<u32>,
}

/// Enumerate running user applications grouped by executable name, enriched with
/// live WASAPI Audio Session information so currently-playing music apps rise to the top.
pub fn list_candidate_apps() -> Result<Vec<CandidateApp>> {
    let raw = enumerate_raw_processes()?;
    let sessions = enumerate_audio_sessions();
    let self_pid = std::process::id();

    let mut grouped: HashMap<String, Vec<RawProcess>> = HashMap::new();
    for proc_info in raw {
        if proc_info.pid == 0 || proc_info.pid == self_pid {
            continue;
        }
        grouped
            .entry(proc_info.exe_name.to_lowercase())
            .or_default()
            .push(proc_info);
    }

    let mut candidates = Vec::new();
    for (exe_lower, mut procs) in grouped {
        procs.sort_by_key(|p| p.pid);
        let pid_set: HashSet<u32> = procs.iter().map(|p| p.pid).collect();

        let root_pid = procs
            .iter()
            .find(|p| !pid_set.contains(&p.parent_pid))
            .map(|p| p.pid)
            .unwrap_or(procs[0].pid);

        let active_pid = procs
            .iter()
            .find(|p| sessions.active_pids.contains(&p.pid))
            .map(|p| p.pid);
        let inactive_pid = procs
            .iter()
            .find(|p| sessions.inactive_pids.contains(&p.pid))
            .map(|p| p.pid);

        let is_playing_audio = active_pid.is_some();
        let audio_session_pid = active_pid.or(inactive_pid);

        let exe_name = procs[0].exe_name.clone();
        let friendly_name = KNOWN_MUSIC_APPS
            .iter()
            .find(|(k, _)| *k == exe_lower)
            .map(|(_, label)| (*label).to_string());

        let is_known_music_app = friendly_name.is_some();
        let all_pids = procs.iter().map(|p| p.pid).collect();

        candidates.push(CandidateApp {
            root_pid,
            audio_session_pid,
            is_playing_audio,
            exe_name,
            friendly_name,
            process_count: procs.len(),
            all_pids,
            is_known_music_app,
        });
    }

    // Sort priority:
    // 1. Currently playing audio + known music app
    // 2. Known music app (ordered by KNOWN_MUSIC_APPS)
    // 3. Any other app currently playing audio / holding an audio session
    // 4. Alphabetical by exe name
    candidates.sort_by(|a, b| {
        let tier = |c: &CandidateApp| -> u8 {
            if c.is_playing_audio && c.is_known_music_app {
                0
            } else if c.is_known_music_app {
                1
            } else if c.is_playing_audio {
                2
            } else if c.audio_session_pid.is_some() {
                3
            } else {
                4
            }
        };
        let rank = |name: &str| {
            let lower = name.to_lowercase();
            KNOWN_MUSIC_APPS
                .iter()
                .position(|(k, _)| *k == lower)
                .unwrap_or(usize::MAX)
        };
        tier(a)
            .cmp(&tier(b))
            .then_with(|| rank(&a.exe_name).cmp(&rank(&b.exe_name)))
            .then_with(|| a.exe_name.to_lowercase().cmp(&b.exe_name.to_lowercase()))
    });

    Ok(candidates)
}

/// Find the best matching application by partial exe name or friendly label.
pub fn find_app_by_query(query: &str) -> Result<Option<CandidateApp>> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Ok(None);
    }
    let apps = list_candidate_apps()?;
    Ok(apps.into_iter().find(|app| {
        app.exe_name.to_lowercase().contains(&q)
            || app
                .friendly_name
                .as_deref()
                .map(|f| f.to_lowercase().contains(&q))
                .unwrap_or(false)
    }))
}

#[cfg(windows)]
fn enumerate_audio_sessions() -> AudioSessionSnapshot {
    use windows::core::Interface;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, AudioSessionStateActive, AudioSessionStateInactive,
        IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    let mut snap = AudioSessionSnapshot::default();

    unsafe {
        let hr_init = CoInitializeEx(None, COINIT_MULTITHREADED);
        let did_init = hr_init.is_ok();

        let _ = (|| -> windows::core::Result<()> {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
            let session_enum = manager.GetSessionEnumerator()?;
            let count = session_enum.GetCount()?;

            for i in 0..count {
                if let Ok(ctrl) = session_enum.GetSession(i) {
                    let state = ctrl.GetState().ok();
                    if let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() {
                        if let Ok(pid) = ctrl2.GetProcessId() {
                            if pid != 0 {
                                if state == Some(AudioSessionStateActive) {
                                    snap.active_pids.insert(pid);
                                } else if state == Some(AudioSessionStateInactive) {
                                    snap.inactive_pids.insert(pid);
                                }
                            }
                        }
                    }
                }
            }
            Ok(())
        })();

        if did_init {
            CoUninitialize();
        }
    }

    snap
}

#[cfg(not(windows))]
fn enumerate_audio_sessions() -> AudioSessionSnapshot {
    AudioSessionSnapshot::default()
}

#[cfg(windows)]
fn enumerate_raw_processes() -> Result<Vec<RawProcess>> {
    use anyhow::Context;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let mut result = Vec::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
            .context("CreateToolhelp32Snapshot failed")?;

        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };

        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe_name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                result.push(RawProcess {
                    pid: entry.th32ProcessID,
                    parent_pid: entry.th32ParentProcessID,
                    exe_name,
                });

                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }

        let _ = CloseHandle(snapshot);
    }
    Ok(result)
}

#[cfg(not(windows))]
fn enumerate_raw_processes() -> Result<Vec<RawProcess>> {
    anyhow::bail!("Process enumeration is currently only implemented on Windows")
}
