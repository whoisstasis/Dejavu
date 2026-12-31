use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::config;

const INITIAL_CHECK_DELAY: Duration = Duration::from_secs(15);
const CHECK_INTERVAL: Duration = Duration::from_secs(4 * 3600);
const TRAY_IDLE_POLL_INTERVAL: Duration = Duration::from_secs(30);
const TRAY_IDLE_TICKS_REQUIRED: u32 = 2;
const WAIT_IDLE_POLL_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UpdatePhase {
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Ready,
    WaitingIdle,
    Installing,
    Error,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdaterSnapshot {
    pub current_version: String,
    pub auto_update: bool,
    pub phase: UpdatePhase,
    pub version: Option<String>,
    pub notes: String,
    pub progress: u8,
    pub error: Option<String>,
    pub checked_at: Option<u64>,
    pub dismissed_version: Option<String>,
}

impl Default for UpdaterSnapshot {
    fn default() -> Self {
        Self {
            current_version: String::new(),
            auto_update: true,
            phase: UpdatePhase::Idle,
            version: None,
            notes: String::new(),
            progress: 0,
            error: None,
            checked_at: None,
            dismissed_version: None,
        }
    }
}

struct UpdaterState {
    snapshot: UpdaterSnapshot,
    pending: Option<Update>,
    downloaded: Option<Vec<u8>>,
    in_flight: bool,
    autostart_launch: bool,
}

impl Default for UpdaterState {
    fn default() -> Self {
        Self {
            snapshot: UpdaterSnapshot::default(),
            pending: None,
            downloaded: None,
            in_flight: false,
            autostart_launch: false,
        }
    }
}

static STATE: OnceLock<Mutex<UpdaterState>> = OnceLock::new();

fn state() -> &'static Mutex<UpdaterState> {
    STATE.get_or_init(|| Mutex::new(UpdaterState::default()))
}

fn lock_state() -> std::sync::MutexGuard<'static, UpdaterState> {
    state().lock().unwrap_or_else(|e| e.into_inner())
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn emit_snapshot(app: &tauri::AppHandle, snap: &UpdaterSnapshot) {
    let _ = app.emit("updater-state", snap);
}

fn is_busy() -> bool {
    crate::capture::status().running || crate::is_exporting()
}

pub(crate) fn calc_progress(got: u64, total: Option<u64>) -> u8 {
    match total {
        Some(t) if t > 0 => ((got.saturating_mul(100)) / t).min(100) as u8,
        _ => 0,
    }
}

pub(crate) fn should_auto_install_in_tray(
    auto_update: bool,
    autostart_launch: bool,
    phase: UpdatePhase,
    window_visible: bool,
    busy: bool,
    gaming: bool,
) -> bool {
    auto_update
        && autostart_launch
        && phase == UpdatePhase::Ready
        && !window_visible
        && !busy
        && !gaming
}

pub fn init(app: tauri::AppHandle, autostart_launch: bool) {
    {
        let mut st = lock_state();
        st.snapshot.current_version = app.package_info().version.to_string();
        st.snapshot.auto_update = config::get_auto_update(&app);
        st.autostart_launch = autostart_launch;
    }

    let check_app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(INITIAL_CHECK_DELAY).await;
        loop {
            let _ = check(check_app.clone(), false).await;
            tokio::time::sleep(CHECK_INTERVAL).await;
        }
    });

    let idle_app = app;
    tauri::async_runtime::spawn(async move {
        let mut idle_ticks: u32 = 0;
        loop {
            tokio::time::sleep(TRAY_IDLE_POLL_INTERVAL).await;
            let window_visible = idle_app
                .get_webview_window("main")
                .and_then(|w| w.is_visible().ok())
                .unwrap_or(false);
            let gaming = crate::detect::current_game_pid().is_some();
            let busy = is_busy();

            let eligible = {
                let st = lock_state();
                should_auto_install_in_tray(
                    st.snapshot.auto_update,
                    st.autostart_launch,
                    st.snapshot.phase,
                    window_visible,
                    busy,
                    gaming,
                )
            };

            if eligible {
                idle_ticks = idle_ticks.saturating_add(1);
                if idle_ticks >= TRAY_IDLE_TICKS_REQUIRED {
                    idle_ticks = 0;
                    log::info!("updater: installing ready update while idle in tray");
                    run_install(idle_app.clone());
                }
            } else {
                idle_ticks = 0;
            }
        }
    });
}

pub fn snapshot() -> UpdaterSnapshot {
    lock_state().snapshot.clone()
}

pub fn dismiss_prompt(app: &tauri::AppHandle) -> UpdaterSnapshot {
    let snap = {
        let mut st = lock_state();
        if st.snapshot.version.is_some() {
            st.snapshot.dismissed_version = st.snapshot.version.clone();
        }
        st.snapshot.clone()
    };
    emit_snapshot(app, &snap);
    snap
}

pub fn set_auto_update(app: &tauri::AppHandle, enabled: bool) -> Result<UpdaterSnapshot, String> {
    config::set_auto_update(app, enabled)?;
    let (snap, should_download) = {
        let mut st = lock_state();
        st.snapshot.auto_update = enabled;
        let should_download =
            enabled && st.snapshot.phase == UpdatePhase::Available && st.pending.is_some() && !st.in_flight;
        (st.snapshot.clone(), should_download)
    };
    emit_snapshot(app, &snap);
    if should_download {
        let handle = app.clone();
        tauri::async_runtime::spawn(async move {
            let _ = download_pending(handle).await;
        });
    }
    Ok(snap)
}

async fn download_pending(app: tauri::AppHandle) -> Result<UpdaterSnapshot, String> {
    let (update, start_snap) = {
        let mut st = lock_state();
        if st.downloaded.is_some() {
            st.snapshot.phase = UpdatePhase::Ready;
            st.snapshot.progress = 100;
            st.snapshot.error = None;
            return Ok(st.snapshot.clone());
        }
        let Some(update) = st.pending.clone() else {
            return Err("No hay actualización pendiente".into());
        };
        if st.in_flight {
            return Ok(st.snapshot.clone());
        }
        st.in_flight = true;
        st.snapshot.phase = UpdatePhase::Downloading;
        st.snapshot.progress = 0;
        st.snapshot.error = None;
        (update, st.snapshot.clone())
    };
    emit_snapshot(&app, &start_snap);

    let progress_app = app.clone();
    let got = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let last_pct = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(0));
    let got_cb = got.clone();
    let last_pct_cb = last_pct.clone();

    let result = update
        .download(
            move |chunk_len, content_length| {
                let total_got =
                    got_cb.fetch_add(chunk_len as u64, std::sync::atomic::Ordering::Relaxed)
                        + chunk_len as u64;
                let pct = calc_progress(total_got, content_length);
                let prev = last_pct_cb.swap(pct, std::sync::atomic::Ordering::Relaxed);
                if pct != prev {
                    let snap = {
                        let mut st = lock_state();
                        st.snapshot.progress = pct;
                        st.snapshot.clone()
                    };
                    emit_snapshot(&progress_app, &snap);
                }
            },
            || {},
        )
        .await;

    match result {
        Ok(bytes) => {
            let snap = {
                let mut st = lock_state();
                st.in_flight = false;
                st.downloaded = Some(bytes);
                st.snapshot.phase = UpdatePhase::Ready;
                st.snapshot.progress = 100;
                st.snapshot.error = None;
                st.snapshot.clone()
            };
            log::info!(
                "updater: downloaded and verified version {}",
                snap.version.as_deref().unwrap_or("?")
            );
            emit_snapshot(&app, &snap);
            Ok(snap)
        }
        Err(e) => {
            let msg = e.to_string();
            log::warn!("updater: download failed: {msg}");
            let snap = {
                let mut st = lock_state();
                st.in_flight = false;
                st.downloaded = None;
                st.snapshot.phase = UpdatePhase::Error;
                st.snapshot.error = Some(msg.clone());
                st.snapshot.clone()
            };
            emit_snapshot(&app, &snap);
            Err(msg)
        }
    }
}

pub async fn check(app: tauri::AppHandle, manual: bool) -> UpdaterSnapshot {
    let (should_run, start_snap) = {
        let mut st = lock_state();
        if st.in_flight
            || matches!(
                st.snapshot.phase,
                UpdatePhase::Checking
                    | UpdatePhase::Downloading
                    | UpdatePhase::WaitingIdle
                    | UpdatePhase::Installing
            )
        {
            return st.snapshot.clone();
        }
        if !manual && !st.snapshot.auto_update {
            return st.snapshot.clone();
        }
        st.in_flight = true;
        if manual {
            st.snapshot.phase = UpdatePhase::Checking;
            st.snapshot.error = None;
        }
        (true, st.snapshot.clone())
    };
    if !should_run {
        return start_snap;
    }
    if manual {
        emit_snapshot(&app, &start_snap);
    }

    let check_res = match app.updater() {
        Ok(updater) => updater.check().await,
        Err(e) => Err(e),
    };

    match check_res {
        Ok(Some(update)) => {
            let (auto_download, snap) = {
                let mut st = lock_state();
                let checked_at = now_secs();
                st.snapshot.checked_at = Some(checked_at);

                let already_ready = st.downloaded.is_some()
                    && st.snapshot.version.as_deref() == Some(update.version.as_str());
                if already_ready {
                    st.in_flight = false;
                    st.snapshot.phase = UpdatePhase::Ready;
                    (false, st.snapshot.clone())
                } else {
                    st.pending = Some(update.clone());
                    st.downloaded = None;
                    st.snapshot.version = Some(update.version.clone());
                    st.snapshot.notes = update.body.clone().unwrap_or_default();
                    st.snapshot.progress = 0;
                    st.snapshot.error = None;
                    st.in_flight = false;
                    if st.snapshot.auto_update {
                        (true, st.snapshot.clone())
                    } else {
                        st.snapshot.phase = UpdatePhase::Available;
                        (false, st.snapshot.clone())
                    }
                }
            };

            if auto_download {
                match download_pending(app.clone()).await {
                    Ok(done) => done,
                    Err(_) => snapshot(),
                }
            } else {
                emit_snapshot(&app, &snap);
                snap
            }
        }
        Ok(None) => {
            let snap = {
                let mut st = lock_state();
                st.in_flight = false;
                st.snapshot.checked_at = Some(now_secs());
                if !matches!(st.snapshot.phase, UpdatePhase::Ready | UpdatePhase::WaitingIdle) {
                    if manual {
                        st.snapshot.phase = UpdatePhase::UpToDate;
                        st.snapshot.error = None;
                    } else if matches!(st.snapshot.phase, UpdatePhase::Idle | UpdatePhase::Error) {
                        st.snapshot.phase = UpdatePhase::Idle;
                    }
                }
                st.snapshot.clone()
            };
            emit_snapshot(&app, &snap);
            snap
        }
        Err(e) => {
            let msg = e.to_string();
            log::warn!("updater: check failed: {msg}");
            let snap = {
                let mut st = lock_state();
                st.in_flight = false;
                if manual {
                    st.snapshot.phase = UpdatePhase::Error;
                    st.snapshot.error = Some(msg);
                } else if st.snapshot.phase == UpdatePhase::Checking {
                    st.snapshot.phase = UpdatePhase::Idle;
                }
                st.snapshot.clone()
            };
            if manual {
                emit_snapshot(&app, &snap);
            }
            snap
        }
    }
}

pub async fn install(app: tauri::AppHandle) -> Result<UpdaterSnapshot, String> {
    let needs_download = {
        let st = lock_state();
        if st.snapshot.phase == UpdatePhase::Installing {
            return Ok(st.snapshot.clone());
        }
        st.downloaded.is_none()
    };

    if needs_download {
        download_pending(app.clone()).await?;
    }

    let ready = {
        let st = lock_state();
        st.pending.is_some() && st.downloaded.is_some()
    };
    if !ready {
        return Err("No hay actualización descargada".into());
    }

    if is_busy() {
        let snap = {
            let mut st = lock_state();
            if st.snapshot.phase == UpdatePhase::WaitingIdle {
                return Ok(st.snapshot.clone());
            }
            st.snapshot.phase = UpdatePhase::WaitingIdle;
            st.snapshot.error = None;
            st.snapshot.clone()
        };
        emit_snapshot(&app, &snap);

        let watch_app = app.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(WAIT_IDLE_POLL_INTERVAL).await;
                let still_waiting = lock_state().snapshot.phase == UpdatePhase::WaitingIdle;
                if !still_waiting {
                    break;
                }
                if !is_busy() {
                    run_install(watch_app);
                    break;
                }
            }
        });

        Ok(snap)
    } else {
        Ok(run_install(app))
    }
}

pub fn cancel_deferred_install(app: &tauri::AppHandle) -> UpdaterSnapshot {
    let snap = {
        let mut st = lock_state();
        if st.snapshot.phase == UpdatePhase::WaitingIdle {
            st.snapshot.phase = UpdatePhase::Ready;
        }
        st.snapshot.clone()
    };
    emit_snapshot(app, &snap);
    snap
}

fn run_install(app: tauri::AppHandle) -> UpdaterSnapshot {
    let (to_install, snap) = {
        let mut st = lock_state();
        if st.snapshot.phase == UpdatePhase::Installing {
            return st.snapshot.clone();
        }
        let (Some(update), Some(bytes)) = (st.pending.clone(), st.downloaded.clone()) else {
            return st.snapshot.clone();
        };
        st.snapshot.phase = UpdatePhase::Installing;
        st.snapshot.progress = 100;
        st.snapshot.error = None;
        (Some((update, bytes)), st.snapshot.clone())
    };
    emit_snapshot(&app, &snap);

    if let Some((update, bytes)) = to_install {
        let handle = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            crate::capture::stop_replay();
            let _ = crate::capture::stop();
            if let Err(e) = update.install(&bytes) {
                let msg = e.to_string();
                log::error!("updater: install failed: {msg}");
                let snap = {
                    let mut st = lock_state();
                    st.snapshot.phase = UpdatePhase::Error;
                    st.snapshot.error = Some(msg);
                    st.snapshot.clone()
                };
                emit_snapshot(&handle, &snap);
            }
        });
    }

    snap
}

#[cfg(test)]
mod tests {
    use super::{calc_progress, should_auto_install_in_tray, UpdatePhase};

    #[test]
    fn calc_progress_handles_edge_cases() {
        assert_eq!(calc_progress(50, None), 0);
        assert_eq!(calc_progress(50, Some(0)), 0);
        assert_eq!(calc_progress(0, Some(100)), 0);
        assert_eq!(calc_progress(25, Some(100)), 25);
        assert_eq!(calc_progress(100, Some(100)), 100);
        assert_eq!(calc_progress(150, Some(100)), 100);
    }

    #[test]
    fn should_auto_install_in_tray_requires_all_safe_conditions() {
        assert!(should_auto_install_in_tray(
            true,
            true,
            UpdatePhase::Ready,
            false,
            false,
            false
        ));
        assert!(!should_auto_install_in_tray(
            false,
            true,
            UpdatePhase::Ready,
            false,
            false,
            false
        ));
        assert!(!should_auto_install_in_tray(
            true,
            false,
            UpdatePhase::Ready,
            false,
            false,
            false
        ));
        assert!(!should_auto_install_in_tray(
            true,
            true,
            UpdatePhase::Available,
            false,
            false,
            false
        ));
        assert!(!should_auto_install_in_tray(
            true,
            true,
            UpdatePhase::Ready,
            true,
            false,
            false
        ));
        assert!(!should_auto_install_in_tray(
            true,
            true,
            UpdatePhase::Ready,
            false,
            true,
            false
        ));
        assert!(!should_auto_install_in_tray(
            true,
            true,
            UpdatePhase::Ready,
            false,
            false,
            true
        ));
    }
}
