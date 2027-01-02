pub mod animation;
pub mod connection_manager;
pub mod control_engine;
pub mod external_services;
pub mod log_manager;
pub mod navigation;
pub mod protocol_hub;
pub mod simulation_lab;
pub mod types;
pub mod ui_state;
pub mod visualization_store;

pub use navigation::{ActiveTab, NAV_GROUPS};
pub use ui_state::UiState;

use connection_manager::ConnectionManager;
use control_engine::ControlEngine;
use external_services::ExternalServices;
use log_manager::LogManager;
use protocol_hub::ProtocolHub;
use simulation_lab::SimulationLabState;
use visualization_store::VisualizationStore;

use crate::i18n::{Language, Tr};
use crate::models::data_channel::RobotStateField;
use crate::models::*;

use crate::services::*;
use robot_control_core::error::{AppError, AppResult};

use std::fs::{metadata, OpenOptions};
use std::io::{BufWriter, Write};

use std::path::{Path, PathBuf};
use std::sync::mpsc::TryRecvError;
use std::thread;
use std::time::{Duration, Instant};
use tracing::{error, info, warn};

// 日志条目

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub timestamp: String,
    pub direction: LogDirection,
    pub data: Vec<u8>,
    pub display_mode: DisplayMode,
    pub channel: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogDirection {
    Tx,
    Rx,
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum DisplayMode {
    #[default]
    Hex,
    Ascii,
    Mixed,
}

impl LogEntry {
    /// Approximate heap footprint used by the log memory budget.
    pub fn stored_size(&self) -> usize {
        self.data.len() + self.timestamp.len() + self.channel.len() + 64
    }

    pub fn format_data(&self) -> String {
        let mut buf = String::with_capacity(self.data.len() * 3);
        self.format_data_to(&mut buf);
        buf
    }

    /// Write formatted data into an existing buffer, avoiding per-call allocation.
    pub fn format_data_to(&self, buf: &mut String) {
        self.format_bytes_to(&self.data, buf);
    }

    pub(crate) fn format_bytes_to(&self, data: &[u8], buf: &mut String) {
        use std::fmt::Write;
        match self.display_mode {
            DisplayMode::Hex => {
                for (i, b) in data.iter().enumerate() {
                    if i > 0 {
                        buf.push(' ');
                    }
                    let _ = write!(buf, "{:02X}", b);
                }
            }
            DisplayMode::Ascii => {
                buf.push_str(&String::from_utf8_lossy(data));
            }
            DisplayMode::Mixed => {
                for (i, b) in data.iter().enumerate() {
                    if i > 0 {
                        buf.push(' ');
                    }
                    let _ = write!(buf, "{:02X}", b);
                }
                buf.push_str(" | ");
                for &b in data {
                    if b.is_ascii_graphic() || b == b' ' {
                        buf.push(b as char);
                    } else {
                        buf.push('.');
                    }
                }
            }
        }
    }
}

// Main application state

pub const MIN_UI_SCALE_PERCENT: u32 = 80;
pub const MAX_UI_SCALE_PERCENT: u32 = 250;
pub const DEFAULT_UI_SCALE_PERCENT: u32 = 150;
pub const UI_SCALE_STEP_PERCENT: i32 = 10;

pub struct AppState {
    // === 子模块 ===
    pub conn: ConnectionManager,
    pub control: ControlEngine,
    pub protocol: ProtocolHub,
    pub viz: VisualizationStore,
    pub log: LogManager,
    pub external: ExternalServices,
    pub simulation: SimulationLabState,

    // === 保留：纯 UI 状态 ===
    pub active_tab: ActiveTab,
    pub language: Language,
    pub ui: UiState,
    pub status_message: String,
    pub dark_mode: bool,
    pub build_version: &'static str,
    pub system_checks: Vec<SystemCheckItem>,
    pub metrics: AppMetrics,
    pub last_error_time: String,

    // === 保留：更新检查 ===
    pub update_latest_version: String,
    pub update_status_detail: String,
    pub update_available: bool,
    pub update_notes_url: String,
    pub update_last_checked_at: String,

    // === 保留：后台任务计时 ===
    last_background_tick_instant: Instant,
    error_burst_count: u32,
    last_error_burst_instant: Option<Instant>,
    resource_status: String,
    /// Set to true when data affecting resource_status changes.
    /// `refresh_resource_status` only rebuilds the string when this is true.
    pub(crate) resource_status_dirty: bool,
    platform_support_note: Option<String>,

    // === Theme ===
    pub theme: crate::views::ui_kit::AppTheme,
    pub high_contrast: bool,
    /// Timestamp when theme transition animation started (for fade overlay).
    pub theme_transition_start: Option<f64>,

    // === Animation System ===
    pub anim: crate::app::animation::AnimationManager,
}

const LOG_FILE_MAX_BYTES: u64 = 5 * 1024 * 1024;
const MAX_PENDING_LOG_LINES: usize = 10_000;
const PORT_SCAN_COOLDOWN_MS: u64 = 5_000;

#[derive(Debug, Clone, Copy)]
pub struct PerformanceProfile {
    pub repaint_interval_ms: u64,
    pub io_poll_interval_ms: u64,
    pub background_task_interval_ms: u64,
    pub max_log_entries: usize,
    pub max_pending_log_lines: usize,
    pub max_state_history: usize,
    pub max_frame_entries: usize,
    pub max_chart_points: usize,
    pub max_protocol_log_entries: usize,
    pub max_parsed_packets: usize,
    pub error_burst_threshold: u32,
    pub reconnect_backoff_base_ms: u64,
    pub auto_downgrade_allowed: bool,
}

impl PerformanceProfile {
    pub fn for_motion_level(idx: usize) -> Self {
        match idx {
            0 => Self {
                repaint_interval_ms: 8,
                io_poll_interval_ms: 8,
                background_task_interval_ms: 120,
                max_log_entries: 8_000,
                max_pending_log_lines: 10_000,
                max_state_history: 4_000,
                max_frame_entries: 10_000,
                max_chart_points: 4_000,
                max_protocol_log_entries: 320,
                max_parsed_packets: 320,
                error_burst_threshold: 6,
                reconnect_backoff_base_ms: 1_000,
                auto_downgrade_allowed: true,
            },
            1 => Self {
                repaint_interval_ms: 16,
                io_poll_interval_ms: 16,
                background_task_interval_ms: 180,
                max_log_entries: 4_000,
                max_pending_log_lines: 6_000,
                max_state_history: 2_000,
                max_frame_entries: 6_000,
                max_chart_points: 2_000,
                max_protocol_log_entries: 200,
                max_parsed_packets: 200,
                error_burst_threshold: 8,
                reconnect_backoff_base_ms: 1_500,
                auto_downgrade_allowed: false,
            },
            2 => Self {
                repaint_interval_ms: 33,
                io_poll_interval_ms: 33,
                background_task_interval_ms: 250,
                max_log_entries: 2_000,
                max_pending_log_lines: 3_000,
                max_state_history: 1_200,
                max_frame_entries: 3_000,
                max_chart_points: 1_000,
                max_protocol_log_entries: 120,
                max_parsed_packets: 120,
                error_burst_threshold: 10,
                reconnect_backoff_base_ms: 2_500,
                auto_downgrade_allowed: false,
            },
            _ => Self {
                repaint_interval_ms: 66,
                io_poll_interval_ms: 66,
                background_task_interval_ms: 400,
                max_log_entries: 1_000,
                max_pending_log_lines: 1_500,
                max_state_history: 600,
                max_frame_entries: 1_000,
                max_chart_points: 400,
                max_protocol_log_entries: 80,
                max_parsed_packets: 80,
                error_burst_threshold: 12,
                reconnect_backoff_base_ms: 4_000,
                auto_downgrade_allowed: false,
            },
        }
    }
}

// Re-export types from types module
pub use types::{
    parse_port, parse_version_triplet, resolve_local_help_url, valid_http_url, AppMetrics,
    SystemCheckItem, UpdateManifest, UserPreferences, VersionTriplet, DEFAULT_UPDATE_DOC_URL,
    DEFAULT_UPDATE_MANIFEST_URL,
};

impl AppState {
    // 初始化与配置
    pub fn new() -> Self {
        let control = ControlEngine::new();
        let pid = control.algorithms[0]
            .as_any()
            .downcast_ref::<PidController>()
            .cloned()
            .unwrap_or_default();
        let ui = UiState {
            kp_text: format!("{:.3}", pid.kp),
            ki_text: format!("{:.3}", pid.ki),
            kd_text: format!("{:.3}", pid.kd),
            setpoint_text: format!("{:.3}", pid.setpoint),
            output_limit_text: format!("{:.1}", pid.output_limit),
            integral_limit_text: format!("{:.1}", pid.integral_limit),
            ..Default::default()
        };

        let mut conn = ConnectionManager::new();
        conn.available_ports = Vec::new();

        let mut s = Self {
            conn,
            control,
            protocol: ProtocolHub::new(),
            viz: VisualizationStore::new(),
            log: LogManager::new(),
            external: ExternalServices::new(),
            simulation: SimulationLabState::new(),
            active_tab: ActiveTab::Dashboard,
            language: Language::Chinese,
            ui,
            status_message: "Ready".into(),
            dark_mode: true,
            build_version: env!("CARGO_PKG_VERSION"),
            system_checks: Vec::new(),
            metrics: AppMetrics::default(),
            last_error_time: "N/A".into(),
            update_latest_version: env!("CARGO_PKG_VERSION").into(),
            update_status_detail: "Update check not started".into(),
            update_available: false,
            update_notes_url: String::new(),
            update_last_checked_at: "N/A".into(),
            resource_status: "Balanced".into(),
            resource_status_dirty: true,
            platform_support_note: None,
            last_background_tick_instant: Instant::now(),
            error_burst_count: 0,
            last_error_burst_instant: None,
            theme: crate::views::ui_kit::AppTheme::dark(),
            high_contrast: false,
            theme_transition_start: None,
            anim: crate::app::animation::AnimationManager::new(),
        };
        if let Ok(api_key) = std::env::var("LLM_API_KEY") {
            if !api_key.trim().is_empty() {
                s.ui.llm_api_key = api_key;
            }
        }
        s.load_user_preferences();
        s.apply_performance_profile();
        s.platform_support_note = s.detect_platform_support_note();
        s.refresh_resource_status();
        s.refresh_ports();
        s.run_system_check();
        s
    }

    pub fn performance_profile(&self) -> PerformanceProfile {
        PerformanceProfile::for_motion_level(self.ui.motion_level_idx)
    }

    pub fn repaint_interval_ms(&self) -> u64 {
        self.performance_profile().repaint_interval_ms
    }

    pub fn reduced_motion(&self) -> bool {
        self.ui.motion_level_idx == 3
    }

    fn trim_vec<T>(items: &mut Vec<T>, max_len: usize) {
        if items.len() > max_len {
            items.drain(..items.len() - max_len);
        }
    }

    pub fn apply_performance_profile(&mut self) {
        let profile = self.performance_profile();
        self.log.enforce_limits(profile.max_log_entries.max(1));
        Self::trim_vec(
            &mut self.conn.pending_log_lines,
            profile.max_pending_log_lines.max(1),
        );
        Self::trim_vec(
            &mut self.control.state_history,
            profile.max_state_history.max(1),
        );
        Self::trim_vec(
            &mut self.protocol.parsed_packets,
            profile.max_parsed_packets.max(1),
        );
        Self::trim_vec(
            &mut self.protocol.modbus_response_log,
            profile.max_protocol_log_entries.max(1),
        );
        Self::trim_vec(
            &mut self.protocol.canopen_log,
            profile.max_protocol_log_entries.max(1),
        );
        self.conn
            .can
            .set_max_frames(profile.max_frame_entries.max(1));
        for buffer in &mut self.viz.channel_buffers {
            buffer.set_max_points(profile.max_chart_points.max(1));
        }
        self.resource_status_dirty = true;
        self.refresh_resource_status();
    }

    pub fn refresh_resource_status(&mut self) {
        if !self.resource_status_dirty {
            return;
        }
        self.resource_status_dirty = false;
        let profile = self.performance_profile();
        use std::fmt::Write;
        let mut s = String::with_capacity(80);
        let _ = write!(
            s,
            "{}ms | logs {}/{} | state {}/{} | can {}/{}",
            profile.repaint_interval_ms,
            self.log.log_entries.len(),
            profile.max_log_entries,
            self.control.state_history.len(),
            profile.max_state_history,
            self.conn.can.frames.len(),
            self.conn.can.max_frame_capacity(),
        );
        self.resource_status = s;
    }

    fn detect_platform_support_note(&self) -> Option<String> {
        #[cfg(target_os = "windows")]
        {
            return Some("Supported baseline: Windows 8+".into());
        }
        #[cfg(target_os = "linux")]
        {
            return Some("Supported baseline: Ubuntu 20.04+".into());
        }
        #[allow(unreachable_code)]
        Some("Supported baseline: Windows 8+ / Ubuntu 20.04+".into())
    }
    pub fn user_prefs_path() -> std::path::PathBuf {
        #[cfg(target_os = "windows")]
        {
            if let Ok(appdata) = std::env::var("APPDATA") {
                return std::path::PathBuf::from(appdata)
                    .join("robot_control_rust")
                    .join("preferences.json");
            }
        }
        #[cfg(target_os = "macos")]
        {
            if let Ok(home) = std::env::var("HOME") {
                return std::path::PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join("robot_control_rust")
                    .join("preferences.json");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            return std::path::PathBuf::from(home)
                .join(".config")
                .join("robot_control_rust")
                .join("preferences.json");
        }
        std::path::PathBuf::from("preferences.json")
    }

    fn log_file_path() -> PathBuf {
        let mut p = Self::user_prefs_path();
        p.pop();
        p.push("logs");
        p.push("app.log");
        p
    }

    fn rotate_log_if_needed(path: &PathBuf) -> std::io::Result<()> {
        if let Ok(meta) = metadata(path) {
            if meta.len() > LOG_FILE_MAX_BYTES {
                let mut backup = path.clone();
                backup.set_extension("log.1");
                // Windows rename does not replace an existing destination.
                if backup.exists() {
                    std::fs::remove_file(&backup)?;
                }
                std::fs::rename(path, backup)?;
            }
        }
        Ok(())
    }

    fn append_log(&mut self, entry: &LogEntry) {
        use std::fmt::Write;
        let mut line = String::with_capacity(64 + entry.data.len() * 3);
        let _ = write!(
            line,
            "{} [{}] [{}] ",
            entry.timestamp,
            entry.channel,
            match entry.direction {
                LogDirection::Tx => "TX",
                LogDirection::Rx => "RX",
                LogDirection::Info => "INFO",
            },
        );
        entry.format_data_to(&mut line);
        self.conn.pending_log_lines.push(line);
        let max_pending = self
            .performance_profile()
            .max_pending_log_lines
            .max(MAX_PENDING_LOG_LINES / 8);
        Self::trim_vec(&mut self.conn.pending_log_lines, max_pending);
    }

    pub fn flush_pending_logs(&mut self) {
        if self.conn.pending_log_lines.is_empty() {
            return;
        }
        let path = Self::log_file_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(e) = Self::rotate_log_if_needed(&path) {
            warn!("Log rotate failed ({}): {}", path.display(), e);
            return;
        }
        let mut file = match OpenOptions::new().create(true).append(true).open(&path) {
            Ok(f) => f,
            Err(e) => {
                warn!("Log file open failed ({}): {}", path.display(), e);
                return;
            }
        };
        let mut writer = BufWriter::new(&mut file);
        for line in &self.conn.pending_log_lines {
            if let Err(e) = writeln!(writer, "{line}") {
                warn!("Log write failed ({}): {}", path.display(), e);
                return;
            }
        }
        if let Err(e) = writer.flush() {
            warn!("Log flush failed ({}): {}", path.display(), e);
            return;
        }
        // Only clear after the whole batch reached the OS buffer.
        self.conn.pending_log_lines.clear();
        self.conn.last_log_flush_instant = Instant::now();
    }

    pub fn report_error(&mut self, message: impl Into<String>) {
        let message = message.into();
        let now = Instant::now();
        let profile = self.performance_profile();
        if self
            .last_error_burst_instant
            .is_some_and(|last| now.duration_since(last) <= Duration::from_secs(5))
        {
            self.error_burst_count = self.error_burst_count.saturating_add(1);
        } else {
            self.error_burst_count = 1;
        }
        self.last_error_burst_instant = Some(now);
        self.last_error_time = chrono::Local::now().format("%H:%M:%S").to_string();
        self.status_message = message.clone();
        self.resource_status_dirty = true;
        self.refresh_resource_status();
        if self.error_burst_count >= profile.error_burst_threshold {
            self.status_message = format!("{} | burst {}", message, self.error_burst_count);
        }
        self.add_info_log(&format!("Error: {}", message));
        error!(target: "app", message = %self.status_message, "ui_error");
    }

    pub fn report_channel_overflow(&mut self, dropped: usize) {
        self.viz.channel_overflow_events = self
            .viz
            .channel_overflow_events
            .saturating_add(dropped as u64);
        warn!(target: "buffers", dropped = dropped, total = self.viz.channel_overflow_events, "channel_overflow");
    }

    fn push_check(&mut self, name: &str, ok: bool, detail: impl Into<String>) {
        self.system_checks.push(SystemCheckItem {
            name: name.to_string(),
            ok,
            detail: detail.into(),
        });
    }

    // 错误报告与系统检查
    pub fn run_system_check(&mut self) {
        self.system_checks.clear();

        let prefs_path = Self::user_prefs_path();
        let prefs_parent = prefs_path.parent().map(|p| p.to_path_buf());
        let prefs_ok = prefs_parent
            .as_ref()
            .map(|p| std::fs::create_dir_all(p).is_ok())
            .unwrap_or(false);
        self.push_check(
            "Preferences path",
            prefs_ok,
            prefs_path.display().to_string(),
        );

        let log_path = Self::log_file_path();
        let log_parent = log_path.parent().map(|p| p.to_path_buf());
        let log_ok = log_parent
            .as_ref()
            .map(|p| std::fs::create_dir_all(p).is_ok())
            .unwrap_or(false);
        self.push_check("Log path", log_ok, log_path.display().to_string());

        let llm_ok = !self.ui.llm_api_url.trim().is_empty();
        self.push_check("LLM API URL", llm_ok, self.ui.llm_api_url.clone());

        let serial_ok = !self.conn.available_ports.is_empty() || self.conn.port_scan_in_progress;
        let serial_detail = if self.conn.port_scan_in_progress {
            "scanning serial ports".to_string()
        } else {
            format!("{} ports detected", self.conn.available_ports.len())
        };
        self.push_check("Serial ports", serial_ok, serial_detail);

        info!(
            target: "self_check",
            checks = self.system_checks.len(),
            ok = self.system_checks.iter().filter(|c| c.ok).count(),
            "system_check_completed"
        );
    }

    pub fn documentation_url(&self) -> String {
        if let Some(url) = resolve_local_help_url() {
            return url;
        }
        if let Ok(url) = std::env::var("ROBOT_CONTROL_UPDATE_URL") {
            if let Some(valid) = valid_http_url(&url) {
                return valid;
            }
        }
        DEFAULT_UPDATE_DOC_URL.to_string()
    }

    pub fn update_doc_url(&self) -> String {
        if !self.update_notes_url.trim().is_empty() {
            return self.update_notes_url.trim().to_string();
        }
        if let Ok(url) = std::env::var("ROBOT_CONTROL_UPDATE_URL") {
            if let Some(valid) = valid_http_url(&url) {
                return valid;
            }
        }
        self.documentation_url()
    }

    pub fn update_manifest_url(&self) -> String {
        let configured = self.ui.update_manifest_url.trim();
        if configured.starts_with("http://") || configured.starts_with("https://") {
            return configured.to_string();
        }
        if let Ok(url) = std::env::var("ROBOT_CONTROL_UPDATE_MANIFEST_URL") {
            let trimmed = url.trim();
            if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
                return trimmed.to_string();
            }
        }
        DEFAULT_UPDATE_MANIFEST_URL.to_string()
    }

    fn pre_1x_hint(current: VersionTriplet, latest: VersionTriplet) -> &'static str {
        if current.major == 0 && latest.major == 0 {
            if latest.minor > current.minor {
                "pre-1.0 minor upgrade (feature/breaking-ready)"
            } else if latest.patch > current.patch {
                "pre-1.0 patch upgrade (bugfix)"
            } else {
                "pre-1.0 same-version"
            }
        } else {
            "standard semver"
        }
    }

    fn fetch_update_manifest(
        manifest_url: &str,
        timeout_ms: u64,
    ) -> Result<UpdateManifest, String> {
        let timeout = timeout_ms.clamp(500, 10_000);
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_millis(timeout)))
            .build();
        let agent: ureq::Agent = config.into();
        let mut response = agent
            .get(manifest_url)
            .call()
            .map_err(|e| format!("HTTP request failed: {e}"))?;
        let text = response
            .body_mut()
            .read_to_string()
            .map_err(|e| format!("Failed to read HTTP response body: {e}"))?;
        serde_json::from_str::<UpdateManifest>(&text).map_err(|e| format!("JSON parse failed: {e}"))
    }

    fn safe_update_notes_url(&self, raw: &str) -> String {
        let candidate = raw.trim();
        if candidate.starts_with("https://") {
            candidate.to_string()
        } else {
            self.update_doc_url()
        }
    }

    fn evaluate_update_manifest(
        &self,
        manifest: &UpdateManifest,
    ) -> Result<(bool, String, String, String), String> {
        let latest_raw = manifest.latest_version.trim();
        if latest_raw.is_empty() {
            return Err("manifest.latest_version is empty".into());
        }
        let current = parse_version_triplet(self.build_version)
            .ok_or_else(|| format!("invalid current version: {}", self.build_version))?;
        let latest = parse_version_triplet(latest_raw)
            .ok_or_else(|| format!("invalid latest version in manifest: {}", latest_raw))?;

        let configured_channel = self.ui.update_channel.trim();
        let manifest_channel = manifest.channel.trim();
        if !configured_channel.is_empty()
            && configured_channel != "all"
            && !manifest_channel.is_empty()
            && configured_channel != manifest_channel
        {
            return Ok((
                false,
                format!(
                    "Channel mismatch (current={}, manifest={})",
                    configured_channel, manifest_channel
                ),
                self.update_doc_url(),
                latest_raw.to_string(),
            ));
        }

        if !manifest.min_supported_version.trim().is_empty() {
            if let Some(min_supported) = parse_version_triplet(&manifest.min_supported_version) {
                if current < min_supported {
                    let url = self.safe_update_notes_url(&manifest.notes_url);
                    return Ok((
                        true,
                        format!(
                            "Current version {} is below minimum supported {}",
                            self.build_version, manifest.min_supported_version
                        ),
                        url,
                        latest_raw.to_string(),
                    ));
                }
            }
        }

        let available = latest > current;
        let hint = Self::pre_1x_hint(current, latest);
        let detail = if available {
            format!(
                "Update available: {} -> {} ({})",
                self.build_version, latest_raw, hint
            )
        } else {
            format!("Already latest: {} ({})", self.build_version, hint)
        };
        let url = self.safe_update_notes_url(&manifest.notes_url);
        Ok((available, detail, url, latest_raw.to_string()))
    }

    pub fn update_status_summary(&self) -> String {
        format!(
            "Current {} | Latest {} | Channel {}",
            self.build_version, self.update_latest_version, self.ui.update_channel
        )
    }

    pub fn trigger_update_check(&mut self) {
        self.update_last_checked_at = chrono::Local::now().format("%H:%M:%S").to_string();
        let manifest_url = self.update_manifest_url();
        if manifest_url.trim().is_empty() {
            self.update_available = false;
            self.update_status_detail = "No update manifest configured".into();
            self.status_message = self.update_status_detail.clone();
            return;
        }
        let timeout_ms = self.ui.update_check_timeout_ms;
        let (tx, rx) = std::sync::mpsc::channel();
        self.external.update_result_rx = Some(rx);
        self.status_message = "Checking for updates...".into();

        thread::spawn(move || {
            let result = Self::fetch_update_manifest(&manifest_url, u64::from(timeout_ms));
            let _ = tx.send(result);
        });
    }

    fn apply_update_result(&mut self, result: Result<UpdateManifest, String>) {
        let manifest_url = self.update_manifest_url();
        match result {
            Ok(manifest) => match self.evaluate_update_manifest(&manifest) {
                Ok((available, detail, target_url, latest_version)) => {
                    self.update_available = available;
                    self.update_latest_version = latest_version;
                    self.update_status_detail = detail.clone();
                    self.update_notes_url = target_url.clone();
                    self.status_message = detail.clone();
                    self.add_info_log(&format!("Update: {}", detail));
                    info!(
                        target: "app",
                        url = %target_url,
                        version = self.build_version,
                        latest = %self.update_latest_version,
                        available = self.update_available,
                        "update_check_completed"
                    );
                }
                Err(e) => {
                    self.update_available = false;
                    self.update_status_detail = format!("Update check failed to evaluate: {}", e);
                    self.status_message = self.update_status_detail.clone();
                    self.add_info_log(&format!("Update warning: {}", self.update_status_detail));
                    warn!(target: "app", error = %e, "update_check_evaluate_failed");
                }
            },
            Err(e) => {
                self.update_available = false;
                self.update_status_detail = format!(
                    "Update check fallback to docs (manifest unavailable): {}",
                    e
                );
                self.status_message = self.update_status_detail.clone();
                self.add_info_log(&format!("Update warning: {}", self.update_status_detail));
                warn!(target: "app", error = %e, url = %manifest_url, "update_manifest_fetch_failed");
            }
        }
    }

    pub fn system_check_summary(&self) -> (usize, usize) {
        let total = self.system_checks.len();
        let ok = self.system_checks.iter().filter(|c| c.ok).count();
        (ok, total)
    }

    // 用户偏好设置
    fn to_user_preferences(&self) -> UserPreferences {
        let active_tab_idx = ActiveTab::all()
            .iter()
            .position(|t| *t == self.active_tab)
            .unwrap_or(0);
        let mut ui = self.ui.clone();
        ui.motion_level_idx = ui.motion_level_idx.min(3);
        ui.ui_scale_percent = ui
            .ui_scale_percent
            .clamp(MIN_UI_SCALE_PERCENT, MAX_UI_SCALE_PERCENT);
        UserPreferences {
            schema_version: 2,
            language: self.language,
            dark_mode: self.dark_mode,
            high_contrast: self.high_contrast,
            active_tab_idx,
            presets: self.control.presets.clone(),
            active_conn: self.conn.active_conn,
            serial_config: self.conn.serial.config.clone(),
            ui,
        }
    }

    fn apply_user_preferences(&mut self, prefs: UserPreferences) {
        // Restoring preferences also replaces the protocol and its endpoint.
        self.connection_settings_changed();
        self.language = prefs.language;
        self.dark_mode = prefs.dark_mode;
        self.high_contrast = prefs.high_contrast;
        self.rebuild_theme();
        // Only persisted fields are copied; transient UI state (input buffers,
        // LLM key/runtime, parser scratch, ...) stays as it is.
        self.ui.apply_persisted(&prefs.ui);
        self.active_tab = *ActiveTab::all()
            .get(prefs.active_tab_idx)
            .unwrap_or(&ActiveTab::Dashboard);
        self.control.presets = prefs.presets;
        self.conn.active_conn = prefs.active_conn;
        self.conn.serial.config = prefs.serial_config;
    }

    /// Rebuild `theme` from current `dark_mode` and `high_contrast` settings.
    pub fn rebuild_theme(&mut self) {
        let base = if self.dark_mode {
            crate::views::ui_kit::AppTheme::dark()
        } else {
            crate::views::ui_kit::AppTheme::light()
        };
        self.theme = if self.high_contrast {
            base.high_contrast()
        } else {
            base
        };
    }

    fn load_user_preferences_from_path(&mut self, path: &std::path::Path) {
        let backup_path = path.with_extension("json.bak");
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(_) => match std::fs::read_to_string(&backup_path) {
                Ok(text) => text,
                Err(_) => return,
            },
        };

        match serde_json::from_str::<UserPreferences>(&text) {
            Ok(prefs) => {
                self.apply_user_preferences(prefs);
                self.status_message = "Preferences loaded".into();
            }
            Err(e) => {
                let ts = chrono::Local::now().format("%Y%m%d_%H%M%S").to_string();
                let mut corrupt = path.to_path_buf();
                if let Some(ext) = path.extension() {
                    corrupt.set_extension(format!("{}.corrupt_{}", ext.to_string_lossy(), ts));
                } else {
                    corrupt.set_extension(format!("corrupt_{ts}"));
                }
                let _ = std::fs::copy(path, &corrupt);
                // Try the last known-good backup before falling back to defaults.
                if let Ok(backup_text) = std::fs::read_to_string(&backup_path) {
                    if let Ok(prefs) = serde_json::from_str::<UserPreferences>(&backup_text) {
                        self.apply_user_preferences(prefs);
                        self.report_error(format!(
                            "Preferences parse failed; recovered backup: {e}"
                        ));
                        return;
                    }
                }
                self.report_error(format!("Preferences parse failed: {e}"));
            }
        }
    }

    pub fn load_user_preferences(&mut self) {
        let path = Self::user_prefs_path();
        self.load_user_preferences_from_path(&path);
    }

    fn save_user_preferences_to_path(&mut self, path: &std::path::Path) {
        match serde_json::to_string_pretty(&self.to_user_preferences()) {
            Ok(text) => {
                if let Err(e) = Self::write_preferences_snapshot(path, &text) {
                    self.report_error(format!("Preferences save failed: {e}"));
                }
            }
            Err(e) => {
                self.report_error(format!("Preferences serialize failed: {e}"));
            }
        }
    }

    pub fn save_user_preferences(&mut self) {
        let path = Self::user_prefs_path();
        self.save_user_preferences_to_path(&path);
    }

    pub fn preferences_snapshot(&self) -> AppResult<(PathBuf, String)> {
        let text = serde_json::to_string_pretty(&self.to_user_preferences())
            .map_err(|e| format!("Preferences serialize failed: {}", e))?;
        Ok((Self::user_prefs_path(), text))
    }

    pub fn write_preferences_snapshot(path: &Path, text: &str) -> AppResult<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Preferences create dir failed: {e}"))?;
        }

        // Unique temp name: the autosave worker and on_exit may race.
        let tmp_path = path.with_extension(format!(
            "json.tmp.{}.{}",
            std::process::id(),
            chrono::Local::now()
                .timestamp_nanos_opt()
                .unwrap_or_default()
        ));
        std::fs::write(&tmp_path, text).map_err(|e| format!("Preferences save failed: {e}"))?;

        if path.exists() {
            let bak_path = path.with_extension("json.bak");
            let _ = std::fs::copy(path, &bak_path);
        }

        // Preferred atomic replace. Fall back to copy for platforms/filesystems
        // where rename cannot replace an existing file.
        match std::fs::rename(&tmp_path, path) {
            Ok(()) => Ok(()),
            Err(rename_err) => match std::fs::copy(&tmp_path, path) {
                Ok(_) => {
                    let _ = std::fs::remove_file(&tmp_path);
                    Ok(())
                }
                Err(copy_err) => {
                    let _ = std::fs::remove_file(&tmp_path);
                    Err(format!(
                        "Preferences commit failed (rename: {rename_err}; copy: {copy_err})"
                    )
                    .into())
                }
            },
        }
    }

    pub fn reset_user_preferences(&mut self) {
        let defaults = UserPreferences::default();
        self.apply_user_preferences(defaults);
        self.status_message = "Preferences reset to defaults".into();
    }

    /// Shorthand for current language
    pub fn lang(&self) -> Language {
        self.language
    }

    fn csv_escape(value: &str) -> String {
        let mut escaped = value.replace('"', "\"\"");
        if matches!(
            escaped.trim_start().chars().next(),
            Some('=' | '+' | '-' | '@' | '\t' | '\r')
        ) {
            escaped.insert(0, '\'');
        }
        format!("\"{escaped}\"")
    }

    pub fn export_logs_csv(&self) -> AppResult<std::path::PathBuf> {
        let mut export_dir = Self::user_prefs_path();
        export_dir.pop();
        export_dir.push("exports");
        std::fs::create_dir_all(&export_dir)
            .map_err(|e| format!("create export dir failed: {}", e))?;

        let file_name = format!("logs_{}.csv", chrono::Local::now().format("%Y%m%d_%H%M%S"));
        let file_path = export_dir.join(file_name);

        let mut csv = String::from("timestamp,channel,direction,display_mode,data\n");
        for entry in &self.log.log_entries {
            let direction = match entry.direction {
                LogDirection::Tx => "TX",
                LogDirection::Rx => "RX",
                LogDirection::Info => "INFO",
            };
            let display_mode = match entry.display_mode {
                DisplayMode::Hex => "HEX",
                DisplayMode::Ascii => "ASCII",
                DisplayMode::Mixed => "MIXED",
            };

            csv.push_str(&format!(
                "{},{},{},{},{}\n",
                Self::csv_escape(&entry.timestamp),
                Self::csv_escape(&entry.channel),
                Self::csv_escape(direction),
                Self::csv_escape(display_mode),
                Self::csv_escape(&entry.format_data())
            ));
        }

        std::fs::write(&file_path, csv).map_err(|e| format!("write export file failed: {}", e))?;
        Ok(file_path)
    }

    // 连接管理与通信
    pub fn refresh_ports(&mut self) {
        if self.conn.port_scan_in_progress {
            return;
        }
        let now = Instant::now();
        if let Some(last) = self.conn.last_port_scan_request_at {
            if now.duration_since(last) < Duration::from_millis(PORT_SCAN_COOLDOWN_MS) {
                self.status_message = Tr::scan_cooldown(
                    (PORT_SCAN_COOLDOWN_MS as f32 - now.duration_since(last).as_millis() as f32)
                        / 1000.0,
                    self.lang(),
                );
                return;
            }
        }

        let (tx, rx) = std::sync::mpsc::channel();
        self.conn.last_port_scan_request_at = Some(now);
        self.conn.port_scan_in_progress = true;
        self.conn.port_scan_rx = Some(rx);
        self.status_message = Tr::scanning_ports(self.lang()).into();

        std::thread::spawn(move || {
            let ports = SerialService::scan_ports();
            let _ = tx.send(ports);
        });
    }

    fn apply_scanned_ports(&mut self, ports: Vec<String>) {
        let lang = self.lang();
        self.conn.available_ports = ports;
        // A scan must never redirect a live connection or its retry to another device.
        let keep_target = matches!(
            self.conn.active_conn,
            ConnectionType::Serial | ConnectionType::Usb | ConnectionType::ModbusRtu
        ) && (self.conn.serial_connect_in_progress
            || self.active_status().is_connected()
            || self.reconnect_armed());
        let selected = &mut self.conn.serial.config.port_name;
        if self.conn.available_ports.is_empty() {
            if !keep_target {
                selected.clear();
            }
            self.status_message = Tr::no_ports_found(lang).into();
        } else if keep_target || self.conn.available_ports.contains(selected) {
            self.status_message = Tr::found_ports(self.conn.available_ports.len(), lang);
        } else {
            selected.clone_from(&self.conn.available_ports[0]);
            self.status_message = Tr::port_selected(selected, lang);
        }
    }

    pub fn total_bytes_sent(&self) -> u64 {
        self.conn.total_bytes_sent()
    }

    pub fn total_bytes_received(&self) -> u64 {
        self.conn.total_bytes_received()
    }

    pub fn total_errors(&self) -> u64 {
        self.conn.total_errors()
    }

    pub fn is_any_connected(&self) -> bool {
        self.conn.is_any_connected()
    }

    pub fn active_status(&self) -> ConnectionStatus {
        self.conn.active_status()
    }

    pub fn last_comm(&self) -> &str {
        self.conn.last_comm()
    }

    pub fn link_health_text(&self) -> String {
        self.conn.link_health_text()
    }

    pub fn reconnect_paused(&self) -> bool {
        self.conn.reconnect_paused()
    }

    pub fn reconnect_armed(&self) -> bool {
        self.conn.reconnect_armed()
    }

    pub fn reconnect_countdown_text(&self) -> Option<String> {
        Some(self.conn.reconnect_countdown_text())
    }

    fn clear_reconnect_schedule(&mut self) {
        self.conn.clear_reconnect_schedule();
    }

    fn arm_auto_reconnect(&mut self) {
        self.conn.arm_auto_reconnect();
    }

    pub fn set_auto_reconnect_enabled(&mut self, enabled: bool) {
        self.ui.auto_reconnect_enabled = enabled;
        if enabled && self.active_status().is_connected() {
            self.conn.resume_auto_reconnect();
            self.arm_auto_reconnect();
        } else {
            self.clear_reconnect_schedule();
        }
    }

    pub fn pause_auto_reconnect(&mut self) {
        self.conn.pause_auto_reconnect();
        let message = Tr::retry_paused(self.lang());
        self.status_message = message.into();
        self.add_info_log(message);
    }

    pub fn resume_auto_reconnect(&mut self) {
        if !self.conn.reconnect_armed() {
            self.status_message = Tr::retry_arms_hint(self.lang()).into();
            return;
        }
        self.conn.resume_auto_reconnect();
        self.conn.next_reconnect_at = None;
        let message = Tr::retry_resumed(self.lang());
        self.status_message = message.into();
        self.add_info_log(message);
    }

    pub fn set_active_connection(&mut self, conn: ConnectionType) {
        if self.conn.active_conn == conn {
            return;
        }
        self.connection_settings_changed();
        self.conn.set_active_connection(conn);
    }

    pub fn set_serial_port(&mut self, port: &str) {
        if self.conn.serial.config.port_name != port {
            self.connection_settings_changed();
            port.clone_into(&mut self.conn.serial.config.port_name);
        }
    }

    pub fn set_baud_rate(&mut self, baud_rate: u32) {
        if self.conn.serial.config.baud_rate != baud_rate {
            self.connection_settings_changed();
            self.conn.serial.config.baud_rate = baud_rate;
        }
    }

    pub fn connection_settings_changed(&mut self) {
        if self.is_any_connected()
            || self.control.is_running
            || self.conn.serial_connect_in_progress
            || self.conn.tcp_connect_in_progress
            || self.conn.reconnect_armed()
        {
            // A pending retry belongs to the previous target, just like a live worker.
            self.disconnect_active();
        }
        self.status_message = Tr::target_changed(self.lang()).into();
    }

    pub fn maintain_connection(&mut self) {
        // Only an established session owns a receive timestamp. Consume it once so
        // an offline simulation started after a fault can keep running.
        if self.active_status().is_error() && self.conn.last_rx_instant.take().is_some() {
            self.stop_control();
            if !self.control.current_state.emergency_stop {
                self.report_error(Tr::control_link_lost(self.lang()));
            }
        }

        let profile = self.performance_profile();
        let now = Instant::now();

        if !self.ui.auto_reconnect_enabled || !self.conn.reconnect_armed() {
            self.clear_reconnect_schedule();
            return;
        }
        if self.conn.reconnect_paused() {
            self.conn.reset_reconnect_progress();
            return;
        }

        self.conn.last_connection_check_instant = now;

        if self.conn.serial_connect_in_progress
            && matches!(
                self.conn.active_conn,
                ConnectionType::Serial | ConnectionType::Usb | ConnectionType::ModbusRtu
            )
        {
            return;
        }

        if self.conn.tcp_connect_in_progress
            && matches!(
                self.conn.active_conn,
                ConnectionType::Tcp | ConnectionType::ModbusTcp
            )
        {
            return;
        }

        let supported = matches!(
            self.conn.active_conn,
            ConnectionType::Serial
                | ConnectionType::Usb
                | ConnectionType::ModbusRtu
                | ConnectionType::Tcp
                | ConnectionType::ModbusTcp
                | ConnectionType::Udp
        );
        if !supported {
            return;
        }

        if self.active_status().is_connected() {
            // Connected is healthy: clear pending backoff but stay armed.
            self.conn.reset_reconnect_progress();
            return;
        }

        if matches!(
            self.conn.active_conn,
            ConnectionType::Serial | ConnectionType::Usb | ConnectionType::ModbusRtu
        ) && self.conn.serial.config.port_name.trim().is_empty()
        {
            self.conn.reset_reconnect_progress();
            self.status_message = Tr::choose_serial_port(self.lang()).into();
            return;
        }

        if self.conn.next_reconnect_at.is_some_and(|next| next > now) {
            return;
        }

        // Exponential backoff: base interval × 2^attempts, capped at 60 seconds.
        // After 10 consecutive failures, require a manual connection.
        const MAX_RECONNECT_ATTEMPTS: u32 = 10;
        const BACKOFF_CAP_MS: u64 = 60_000;

        if self.conn.reconnect_attempts >= MAX_RECONNECT_ATTEMPTS {
            let message = Tr::retry_exhausted(MAX_RECONNECT_ATTEMPTS, self.lang());
            self.add_info_log(&message);
            self.clear_reconnect_schedule();
            self.status_message = message;
            return;
        }

        let mut interval_ms = (self.ui.auto_reconnect_interval_ms as u64).clamp(500, 30_000);
        interval_ms = interval_ms.max(profile.reconnect_backoff_base_ms.max(500));
        // Exponential backoff multiplier: 2^attempts, capped at 2^6 = 64×.
        // Combined with BACKOFF_CAP_MS, this gives a smooth progression:
        // 2s → 4s → 8s → 16s → 32s → 60s → 60s …
        interval_ms = interval_ms
            .saturating_mul(1u64 << self.conn.reconnect_attempts.min(6))
            .min(BACKOFF_CAP_MS);

        if self.error_burst_count >= profile.error_burst_threshold {
            interval_ms = interval_ms.saturating_mul(2).min(BACKOFF_CAP_MS);
            if profile.auto_downgrade_allowed && self.ui.motion_level_idx == 0 {
                self.ui.motion_level_idx = 1;
                self.apply_performance_profile();
                self.add_info_log(
                    "Performance downgraded to Standard after repeated connection errors",
                );
            }
        }

        self.conn.reconnect_attempts += 1;
        self.conn.next_reconnect_at = Some(now + Duration::from_millis(interval_ms));
        let _ = self.connect_active();
    }

    pub fn connect_active(&mut self) -> AppResult<()> {
        self.conn.reconnect_paused_by_user = false;
        self.metrics.connect_attempts += 1;
        let result = self.start_active_connection().map_err(AppError::Other);
        match &result {
            Ok(()) => self.update_connection_progress(),
            Err(e) => self.report_connect_failure(e),
        }
        result
    }

    fn start_active_connection(&mut self) -> Result<(), String> {
        match self.conn.active_conn {
            ConnectionType::Serial | ConnectionType::Usb | ConnectionType::ModbusRtu => {
                if self.conn.serial.config.port_name.trim().is_empty() {
                    return Err(Tr::choose_serial_port(self.lang()).into());
                }

                if !self.conn.available_ports.is_empty()
                    && !self
                        .conn
                        .available_ports
                        .iter()
                        .any(|p| p == &self.conn.serial.config.port_name)
                {
                    return Err(Tr::serial_port_unavailable(self.lang()).into());
                }

                self.start_serial_connect_worker()
            }
            ConnectionType::Tcp | ConnectionType::ModbusTcp => {
                self.conn.tcp.host = self.ui.tcp_host.trim().to_string();
                if self.conn.tcp.host.is_empty() {
                    return Err("TCP host required".into());
                }
                self.conn.tcp.port = parse_port(&self.ui.tcp_port_text, "TCP port")?;
                self.conn.tcp.is_server = self.ui.tcp_is_server;
                self.start_tcp_connect_worker()
            }
            ConnectionType::Udp => {
                self.conn.udp.local_port =
                    parse_port(&self.ui.udp_local_port_text, "UDP local port")?;
                self.conn.udp.remote_addr = self.ui.udp_remote_host.trim().to_string();
                self.conn.udp.remote_port =
                    parse_port(&self.ui.udp_remote_port_text, "UDP remote port")?;
                if self.conn.udp.remote_addr.is_empty() {
                    return Err("UDP remote host required".into());
                }
                self.conn
                    .udp
                    .bind()
                    .map_err(|e| format!("UDP bind failed: {e}"))
            }
            ConnectionType::Can | ConnectionType::CanFd => {
                self.conn.can.is_running = true;
                Ok(())
            }
        }
    }

    fn report_connect_failure(&mut self, error: impl std::fmt::Display) {
        self.metrics.connect_failures += 1;
        self.report_error(format!(
            "{} ({}): {error}",
            Tr::connect_failed(self.lang()),
            self.conn.active_conn
        ));
    }

    fn update_connection_progress(&mut self) {
        // Starting a serial or TCP worker only schedules the attempt.
        if self.active_status() == ConnectionStatus::Connecting {
            self.status_message =
                format!("{} {}", self.conn.active_conn, Tr::connecting(self.lang()));
            return;
        }
        // Offline runs and previous sessions never authorize output on a new link.
        self.stop_control();
        self.conn.last_rx_instant = Some(Instant::now());
        self.conn.reset_reconnect_progress();
        self.error_burst_count = 0;
        self.arm_auto_reconnect();
        info!(target: "connection", connection = %self.conn.active_conn, "connect_success");
        let message = format!("{}: {}", Tr::connected(self.lang()), self.conn.active_conn);
        self.add_info_log(&message);
        self.status_message = message;
    }

    fn start_serial_connect_worker(&mut self) -> Result<(), String> {
        if self.conn.serial_connect_in_progress {
            return Err("Serial connect already in progress".into());
        }

        let cfg = self.conn.serial.config.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.conn.serial_connect_rx = Some(rx);
        self.conn.serial_connect_in_progress = true;
        let cancelled = self.conn.serial.begin_connect();

        thread::spawn(move || {
            let mut svc = SerialService::new();
            svc.config = cfg;
            let result = svc
                .connect_cancellable(&cancelled)
                .map(|_| svc)
                .map_err(|e| format!("Serial port open failed: {e}"));
            let _ = tx.send(result);
        });

        Ok(())
    }

    fn start_tcp_connect_worker(&mut self) -> Result<(), String> {
        if self.conn.tcp_connect_in_progress {
            return Err("TCP connect already in progress".into());
        }

        let host = self.conn.tcp.host.clone();
        let port = self.conn.tcp.port;
        let is_server = self.conn.tcp.is_server;
        let (tx, rx) = std::sync::mpsc::channel();
        self.conn.tcp_connect_rx = Some(rx);
        self.conn.tcp_connect_in_progress = true;
        self.conn.tcp.begin_connect();

        thread::spawn(move || {
            let mut svc = TcpService::new();
            svc.host = host;
            svc.port = port;
            svc.is_server = is_server;
            let result = if is_server {
                svc.start_server()
            } else {
                svc.connect_client()
            };
            let result = result
                .map(|()| svc)
                .map_err(|e| format!("TCP connect failed: {e}"));
            let _ = tx.send(result);
        });

        Ok(())
    }

    pub fn disconnect_active(&mut self) {
        self.stop_control();
        self.status_message = Tr::disconnected(self.lang()).into();
        self.conn.reconnect_armed = false;
        self.conn.reconnect_paused_by_user = true;
        self.conn.clear_reconnect_schedule();
        self.conn.last_rx_instant = None;
        self.conn.serial_connect_in_progress = false;
        self.conn.serial_connect_rx = None;
        self.conn.tcp_connect_in_progress = false;
        self.conn.tcp_connect_rx = None;
        match self.conn.active_conn {
            ConnectionType::Serial | ConnectionType::Usb | ConnectionType::ModbusRtu => {
                self.conn.serial.disconnect()
            }
            ConnectionType::Tcp | ConnectionType::ModbusTcp => self.conn.tcp.disconnect(),
            ConnectionType::Udp => self.conn.udp.close(),
            ConnectionType::Can | ConnectionType::CanFd => {
                self.conn.can.is_running = false;
            }
        }
    }

    pub fn send_data(&mut self, data: &[u8]) -> AppResult<()> {
        let result = match self.conn.active_conn {
            ConnectionType::Serial | ConnectionType::Usb | ConnectionType::ModbusRtu => self
                .conn
                .serial
                .send_data(data)
                .map_err(|e| format!("Serial send failed: {e}")),
            ConnectionType::Tcp | ConnectionType::ModbusTcp => self
                .conn
                .tcp
                .send_data(data)
                .map_err(|e| format!("TCP send failed: {e}")),
            ConnectionType::Udp => self
                .conn
                .udp
                .send_default(data)
                .map_err(|e| format!("UDP send failed: {e}")),
            ConnectionType::Can | ConnectionType::CanFd => {
                let id =
                    u32::from_str_radix(self.ui.can_id_text.trim().trim_start_matches("0x"), 16)
                        .unwrap_or(0x100);
                self.conn
                    .can
                    .send_frame(crate::services::can_service::CanFrame {
                        id,
                        extended: self.ui.can_extended || id > 0x7FF,
                        fd: self.conn.active_conn == ConnectionType::CanFd,
                        data: data.to_vec(),
                        ..Default::default()
                    });
                Ok(())
            }
        }
        .map_err(AppError::Other);

        if result.is_ok() {
            self.add_log(LogDirection::Tx, data, &self.conn.active_conn.to_string());
        } else if let Err(e) = &result {
            self.report_error(format!("Send failed ({}): {}", self.conn.active_conn, e));
        }
        result
    }

    pub fn poll_data(&mut self) {
        let profile = self.performance_profile();
        let now = Instant::now();
        if now.duration_since(self.conn.last_io_poll_instant)
            < Duration::from_millis(profile.io_poll_interval_ms)
        {
            return;
        }
        self.conn.last_io_poll_instant = now;

        // Collect raw data from all connected interfaces for packet parsing
        let mut all_raw: Vec<u8> = Vec::new();

        // Drain all services unconditionally: `try_read_raw` also observes a
        // worker-thread I/O failure that flips `is_connected()` to false.
        let serial_raw = self.conn.serial.try_read_raw();
        if self.conn.serial.is_connected() && !serial_raw.is_empty() {
            self.conn.last_rx_instant = Some(now);
            self.error_burst_count = 0; // Successful RX clears burst state
            self.add_log(LogDirection::Rx, &serial_raw, "Serial");
            self.conn.serial.push_rx_data(&serial_raw);
            all_raw.extend_from_slice(&serial_raw);
        }

        let tcp_data = self.conn.tcp.try_read_raw();
        if self.conn.tcp.is_connected() && !tcp_data.is_empty() {
            self.conn.last_rx_instant = Some(now);
            self.error_burst_count = 0;
            self.add_log(LogDirection::Rx, &tcp_data, "TCP");
            all_raw.extend_from_slice(&tcp_data);
        }

        if self.conn.active_conn == ConnectionType::ModbusRtu && !serial_raw.is_empty() {
            self.process_modbus_response(&serial_raw, false);
        }
        if self.conn.active_conn == ConnectionType::ModbusTcp && !tcp_data.is_empty() {
            self.process_modbus_response(&tcp_data, true);
        }

        let udp_data = self.conn.udp.try_read_raw();
        if self.conn.udp.is_connected() && !udp_data.is_empty() {
            self.conn.last_rx_instant = Some(now);
            self.error_burst_count = 0;
            self.add_log(LogDirection::Rx, &udp_data, "UDP");
            all_raw.extend_from_slice(&udp_data);
        }

        // Try to parse raw data with registered packet templates
        if !all_raw.is_empty() && !self.protocol.packet_templates.is_empty() {
            // Templates can be edited in place (same count), so rebuild from
            // the current UI state rather than only comparing counts.
            self.protocol.sync_packet_parser();
            if let Some(parsed) = self.protocol.packet_parser.try_parse(&all_raw) {
                if parsed.checksum_ok {
                    self.feed_parsed_to_channels(&parsed);
                }
                self.protocol.parsed_packets.push(parsed);
                Self::trim_vec(&mut self.protocol.parsed_packets, 200);
            }
        }

        if self.conn.serial.is_connected() {
            while let Some(state) = self.conn.serial.try_parse_state_from_buffer() {
                let mut s = state;
                s.emergency_stop = self.control.current_state.emergency_stop;
                if self.control.is_running {
                    let output = self.compute_active_algorithm(s.position, s.velocity);
                    s.pid_output = output;
                    s.error = self.get_active_setpoint() - s.position;
                    if let Err(e) = self.conn.serial.send_position_control(output) {
                        self.report_error(format!("Position control send failed: {e}"));
                    }
                }
                self.control.current_state = s.clone();
                self.feed_robot_state_to_channels(&s);
                self.control.state_history.push(s);
                Self::trim_vec(
                    &mut self.control.state_history,
                    profile.max_state_history.max(1),
                );
            }
        }

        self.resource_status_dirty = true;
        self.refresh_resource_status();
    }
    fn add_log(&mut self, dir: LogDirection, data: &[u8], channel: &str) {
        self.log
            .add_log_bytes(dir, data, self.ui.display_mode, channel);
        self.append_log(&LogEntry {
            timestamp: chrono::Local::now().format("%H:%M:%S%.3f").to_string(),
            direction: dir,
            data: data.to_vec(),
            display_mode: self.ui.display_mode,
            channel: channel.into(),
        });
        self.resource_status_dirty = true;
        self.refresh_resource_status();
    }

    pub fn add_info_log(&mut self, msg: &str) {
        self.log
            .add_log_with_display_mode(LogDirection::Info, msg, DisplayMode::Ascii, "System");
        self.append_log(&LogEntry {
            timestamp: chrono::Local::now().format("%H:%M:%S%.3f").to_string(),
            direction: LogDirection::Info,
            data: msg.as_bytes().to_vec(),
            display_mode: DisplayMode::Ascii,
            channel: "System".into(),
        });
        self.resource_status_dirty = true;
        self.refresh_resource_status();
    }

    // Control actions

    fn stop_control(&mut self) {
        self.control.is_running = false;
        self.control.current_state.pid_output = 0.0;
        self.reset_active_algorithm();
    }

    pub fn toggle_running(&mut self) {
        if self.control.is_running {
            self.stop_control();
            self.status_message = Tr::control_stopped(self.lang()).into();
        } else {
            self.control.toggle_running();
            self.reset_active_algorithm();
            self.status_message = Tr::control_started(self.lang()).into();
        }
    }

    pub fn emergency_stop(&mut self) {
        self.control.emergency_stop();

        let mut queued = false;
        let mut errors = Vec::new();
        let mut enqueue = |channel: &str, send: &mut dyn FnMut() -> anyhow::Result<()>| {
            const ATTEMPTS: usize = 3;
            for attempt in 1..=ATTEMPTS {
                match send() {
                    Ok(()) => {
                        queued = true;
                        return;
                    }
                    Err(e) if attempt < ATTEMPTS => {
                        warn!("E-Stop {channel} attempt {attempt}/{ATTEMPTS} failed: {e}");
                        thread::sleep(Duration::from_millis(50));
                    }
                    Err(e) => errors.push(format!("{channel}: {e}")),
                }
            }
        };
        if self.conn.serial.is_connected() {
            enqueue("Serial", &mut || self.conn.serial.send_emergency_stop());
        }
        if self.conn.tcp.is_connected() {
            enqueue("TCP", &mut || self.conn.tcp.send_emergency_stop());
        }
        if self.conn.udp.is_connected() {
            enqueue("UDP", &mut || self.conn.udp.send_emergency_stop());
        }

        // A simulated CAN broadcast cannot confirm a physical stop.
        if self.conn.can.is_running {
            let stop = canopen::build_nmt(0, canopen::NmtCommand::StopRemoteNode);
            self.conn
                .can
                .send_frame(crate::services::can_service::CanFrame {
                    id: u32::from(stop.cob_id),
                    data: stop.data,
                    ..Default::default()
                });
            self.add_info_log("CANopen NMT stop frame recorded (simulator only)");
        }

        let lang = self.lang();
        let message = match (queued, errors.is_empty()) {
            (false, true) => Tr::estop_local(lang),
            (true, true) => Tr::estop_queued(lang),
            (true, false) => Tr::estop_partial(lang),
            (false, false) => Tr::estop_failed(lang),
        };
        if errors.is_empty() {
            self.status_message = message.into();
            self.add_info_log(message);
        } else {
            self.report_error(format!("{} {}", message, errors.join("; ")));
        }
    }

    // Control algorithm dispatch

    /// Compute the output with the active control algorithm.
    pub fn compute_active_algorithm(&mut self, position: f64, velocity: f64) -> f64 {
        self.control.compute_dual(position, velocity)
    }

    pub fn get_active_setpoint(&self) -> f64 {
        self.control.setpoint()
    }

    pub fn reset_active_algorithm(&mut self) {
        self.control.reset_active();
    }

    // Neural-network tuning

    pub fn nn_suggest_params(&mut self) {
        self.control.nn_suggest_params();
    }

    pub fn nn_train_step(&mut self) {
        let errors: Vec<f64> = self.control.state_history.iter().map(|s| s.error).collect();
        if errors.len() < 20 {
            return;
        }
        let features = NeuralNetwork::extract_features(&errors);
        let performance =
            1.0 / (1.0 + errors.iter().map(|e| e.abs()).sum::<f64>() / errors.len() as f64);
        let pid = self.control.pid();
        let target = vec![
            (pid.kp / 5.0).clamp(0.0, 1.0) * performance,
            (pid.ki / 2.0).clamp(0.0, 1.0) * performance,
            (pid.kd / 1.0).clamp(0.0, 1.0) * performance,
        ];
        let loss = self.control.nn.train_step(&features, &target);
        self.status_message = format!(
            "NN Training - Loss: {:.6}, Epoch: {}",
            loss, self.control.nn.training_epochs
        );
    }

    pub fn apply_nn_params(&mut self) {
        if !self.control.has_nn_suggestion() {
            self.report_error("No valid PID suggestion is available; generate a suggestion first");
            return;
        }
        let kp = self.control.nn_suggested_kp;
        let ki = self.control.nn_suggested_ki;
        let kd = self.control.nn_suggested_kd;
        self.control.apply_nn_params();
        self.ui.kp_text = format!("{:.3}", kp);
        self.ui.ki_text = format!("{:.3}", ki);
        self.ui.kd_text = format!("{:.3}", kd);
        self.status_message = "Applied suggested PID parameters".into();
    }

    // Parsed packet data feeds visualization channels

    fn process_modbus_response(&mut self, raw: &[u8], tcp: bool) {
        let response = if tcp {
            ModbusFrame::parse_tcp_response(raw)
        } else {
            ModbusFrame::parse_rtu_response(raw)
        };
        let Some(response) = response else {
            return;
        };
        if response.is_error {
            let line = format!(
                "[RX {}] exception {}: {}",
                if tcp { "TCP" } else { "RTU" },
                response.error_code.unwrap_or_default(),
                response.error_description().unwrap_or("unknown")
            );
            self.protocol.modbus_response_log.push(line.clone());
            self.add_info_log(&line);
            return;
        }

        if matches!(response.function_code, 0x01..=0x04) {
            let registers = response.as_registers();
            if !registers.is_empty() {
                let start = self.protocol.modbus_frame.start_address as usize;
                let end = start.saturating_add(registers.len());
                if self.protocol.modbus_registers.len() < end {
                    self.protocol.modbus_registers.resize(end, 0);
                }
                self.protocol.modbus_registers[start..end].copy_from_slice(&registers);
            }
        }
        self.protocol.modbus_response_log.push(format!(
            "[RX {}] function 0x{:02X}, {} bytes",
            if tcp { "TCP" } else { "RTU" },
            response.function_code,
            response.data.len()
        ));
    }

    /// Feed a freshly received RobotState into every RobotState-backed chart
    /// channel. Called at the data source, not once per frame.
    pub fn feed_robot_state_to_channels(&mut self, state: &RobotState) {
        let mut dropped_total = 0usize;
        while self.viz.channel_buffers.len() < self.viz.data_channels.len() {
            self.viz.channel_buffers.push(TimeSeriesBuffer::default());
        }
        for (i, ch) in self.viz.data_channels.iter().enumerate() {
            if !ch.enabled {
                continue;
            }
            if let DataSource::RobotState(field) = &ch.source {
                let value = match field {
                    RobotStateField::Position => state.position,
                    RobotStateField::Velocity => state.velocity,
                    RobotStateField::Current => state.current,
                    RobotStateField::Temperature => state.temperature,
                    RobotStateField::Error => state.error,
                    RobotStateField::PidOutput => state.pid_output,
                };
                dropped_total += self.viz.channel_buffers[i].push_with_overflow(value);
            }
        }
        if dropped_total > 0 {
            self.report_channel_overflow(dropped_total);
        }
    }

    pub fn feed_parsed_to_channels(&mut self, parsed: &ParsedPacket) {
        let mut dropped_total = 0usize;
        for (i, ch) in self.viz.data_channels.iter().enumerate() {
            if !ch.enabled {
                continue;
            }
            if let DataSource::PacketField {
                ref template_name,
                ref field_name,
            } = ch.source
            {
                if *template_name == parsed.template_name {
                    if let Some(val) = parsed.field_value(field_name) {
                        while self.viz.channel_buffers.len() <= i {
                            self.viz.channel_buffers.push(TimeSeriesBuffer::default());
                        }
                        let dropped = self.viz.channel_buffers[i].push_with_overflow(val);
                        if dropped > 0 {
                            dropped_total += dropped;
                        }
                    }
                }
            }
        }
        if dropped_total > 0 {
            self.report_channel_overflow(dropped_total);
        }
    }

    /// Create a visualization channel from a parsed packet field.
    pub fn add_channel_from_parsed_field(
        &mut self,
        template_name: &str,
        field_name: &str,
        viz_type: crate::models::VizType,
    ) {
        if let Some((idx, _)) = self.viz.data_channels.iter().enumerate().find(|(_, ch)| {
            matches!(
                &ch.source,
                DataSource::PacketField { template_name: t, field_name: f }
                    if t == template_name && f == field_name
            )
        }) {
            self.viz.data_channels[idx].enabled = true;
            self.status_message = format!(
                "Packet field channel already exists: {}/{}",
                template_name, field_name
            );
            return;
        }

        let colors = [
            [65, 155, 255],
            [255, 165, 0],
            [255, 100, 100],
            [255, 100, 255],
            [255, 50, 50],
            [100, 255, 100],
            [200, 200, 50],
            [100, 200, 200],
            [180, 100, 255],
            [255, 200, 100],
            [100, 200, 100],
            [200, 150, 80],
        ];
        let c = colors[self.viz.data_channels.len() % colors.len()];
        let name = format!("{}/{}", template_name, field_name);
        let ch = DataChannel::new(
            &name,
            DataSource::PacketField {
                template_name: template_name.into(),
                field_name: field_name.into(),
            },
            viz_type,
            c,
        );
        self.viz.data_channels.push(ch);
        self.viz.channel_buffers.push(TimeSeriesBuffer::default());

        // Backfill existing parsed packet values.
        let buf_idx = self.viz.channel_buffers.len() - 1;
        let mut dropped_total = 0usize;
        for pkt in &self.protocol.parsed_packets {
            if pkt.template_name == template_name {
                if let Some(val) = pkt.field_value(field_name) {
                    let dropped = self.viz.channel_buffers[buf_idx].push_with_overflow(val);
                    if dropped > 0 {
                        dropped_total += dropped;
                    }
                }
            }
        }
        if dropped_total > 0 {
            self.report_channel_overflow(dropped_total);
        }
    }

    /// Return all numeric parsed packet fields as (template_name, field_name).
    pub fn available_packet_fields(&self) -> Vec<(String, String)> {
        let mut fields = Vec::new();
        for pkt in &self.protocol.parsed_packets {
            for f in &pkt.fields {
                if f.value_f64.is_some() {
                    let pair = (pkt.template_name.clone(), f.name.clone());
                    if !fields.contains(&pair) {
                        fields.push(pair);
                    }
                }
            }
        }
        fields
    }

    // LLM-assisted tuning

    /// Request PID tuning suggestions from the configured LLM API.
    pub fn llm_suggest_params(&mut self) {
        use crate::services::llm_service::LlmService;
        if self.ui.llm_loading {
            self.status_message = "LLM request is already running".into();
            return;
        }
        let errors: Vec<f64> = self.control.state_history.iter().map(|s| s.error).collect();
        if errors.len() < 10 {
            self.report_error("Need at least 10 data points for LLM analysis");
            return;
        }

        let api_key = if self.ui.llm_api_key.trim().is_empty() {
            std::env::var("LLM_API_KEY").unwrap_or_default()
        } else {
            self.ui.llm_api_key.clone()
        };

        if api_key.trim().is_empty() {
            self.report_error("LLM API key is empty (and LLM_API_KEY env not set)");
            return;
        }

        let api_url = self.ui.llm_api_url.clone();
        let model = self.ui.llm_model_name.clone();
        let current_params = {
            let pid = self.control.pid();
            crate::services::llm_service::PidParams {
                kp: pid.kp,
                ki: pid.ki,
                kd: pid.kd,
                setpoint: pid.setpoint,
            }
        };

        self.ui.llm_loading = true;
        self.metrics.llm_requests += 1;
        self.ui.llm_last_response = "Requesting LLM...".into();
        self.status_message = "LLM request started".into();
        info!(target: "llm", model = %model, api_url = %api_url, "llm_request_started");

        let (tx, rx) = std::sync::mpsc::channel();
        self.external.llm_result_rx = Some(rx);

        std::thread::spawn(move || {
            let llm = LlmService::new(api_url, api_key, model);
            let result = llm
                .suggest_pid_params(&current_params, &errors)
                .map_err(|e| format!("LLM service error: {e}"));
            let _ = tx.send(result);
        });
    }

    pub fn poll_background_tasks(&mut self) {
        self.simulation.poll();
        let now = Instant::now();
        let min_tick_ms = self
            .performance_profile()
            .background_task_interval_ms
            .max(120);
        let interval = Duration::from_millis(min_tick_ms);
        if self.conn.pending_log_lines.len() >= 100
            || now.duration_since(self.conn.last_log_flush_instant) >= interval
        {
            self.flush_pending_logs();
        }
        if now.duration_since(self.last_background_tick_instant) < interval {
            return;
        }
        self.last_background_tick_instant = now;

        if let Some(rx) = self.conn.serial_connect_rx.take() {
            match rx.try_recv() {
                Ok(result) => {
                    self.conn.serial_connect_in_progress = false;
                    match result {
                        Ok(serial) => {
                            self.conn.serial = serial;
                            self.update_connection_progress();
                        }
                        Err(e) => {
                            self.conn.serial.status = ConnectionStatus::Error;
                            self.report_connect_failure(e);
                        }
                    }
                }
                Err(TryRecvError::Empty) => {
                    self.conn.serial_connect_rx = Some(rx);
                }
                Err(TryRecvError::Disconnected) => {
                    self.conn.serial_connect_in_progress = false;
                    self.conn.serial.status = ConnectionStatus::Error;
                    self.report_connect_failure("Serial connect worker disconnected unexpectedly");
                }
            }
        }

        if let Some(rx) = self.conn.tcp_connect_rx.take() {
            match rx.try_recv() {
                Ok(result) => {
                    self.conn.tcp_connect_in_progress = false;
                    match result {
                        Ok(tcp) => {
                            self.conn.tcp = tcp;
                            self.update_connection_progress();
                        }
                        Err(e) => {
                            self.conn.tcp.status = ConnectionStatus::Error;
                            self.report_connect_failure(e);
                        }
                    }
                }
                Err(TryRecvError::Empty) => {
                    self.conn.tcp_connect_rx = Some(rx);
                }
                Err(TryRecvError::Disconnected) => {
                    self.conn.tcp_connect_in_progress = false;
                    self.conn.tcp.status = ConnectionStatus::Error;
                    self.report_connect_failure("TCP connect worker disconnected unexpectedly");
                }
            }
        }

        if let Some(rx) = self.conn.port_scan_rx.take() {
            match rx.try_recv() {
                Ok(ports) => {
                    self.conn.port_scan_in_progress = false;
                    self.apply_scanned_ports(ports);
                }
                Err(TryRecvError::Empty) => {
                    self.conn.port_scan_rx = Some(rx);
                }
                Err(TryRecvError::Disconnected) => {
                    self.conn.port_scan_in_progress = false;
                    self.report_error("Serial port scan worker disconnected unexpectedly");
                }
            }
        }

        if let Some(rx) = self.external.llm_result_rx.take() {
            match rx.try_recv() {
                Ok(result) => {
                    self.ui.llm_loading = false;
                    match result {
                        Ok(suggested)
                            if self.control.set_nn_suggestion(
                                suggested.kp,
                                suggested.ki,
                                suggested.kd,
                            ) =>
                        {
                            self.metrics.llm_success += 1;
                            self.ui.llm_last_response = suggested.reasoning.clone();
                            self.status_message = format!(
                                "LLM suggested: Kp={:.4} Ki={:.4} Kd={:.4}",
                                suggested.kp, suggested.ki, suggested.kd
                            );
                            self.add_info_log("LLM suggestion completed");
                            info!(target: "llm", "llm_request_success");
                        }
                        Ok(_) => {
                            self.metrics.llm_failures += 1;
                            self.ui.llm_last_response = "Error: invalid PID suggestion".into();
                            self.report_error("LLM returned an invalid PID suggestion");
                        }
                        Err(e) => {
                            self.metrics.llm_failures += 1;
                            self.ui.llm_last_response = format!("Error: {}", e);
                            self.report_error(format!("LLM error: {}", e));
                        }
                    }
                }
                Err(TryRecvError::Empty) => {
                    self.external.llm_result_rx = Some(rx);
                }
                Err(TryRecvError::Disconnected) => {
                    self.ui.llm_loading = false;
                    self.metrics.llm_failures += 1;
                    self.report_error("LLM worker disconnected unexpectedly");
                }
            }
        }

        if let Some(rx) = self.external.update_result_rx.take() {
            match rx.try_recv() {
                Ok(result) => self.apply_update_result(result),
                Err(TryRecvError::Empty) => {
                    self.external.update_result_rx = Some(rx);
                }
                Err(TryRecvError::Disconnected) => {
                    self.report_error("Update-check worker disconnected unexpectedly");
                }
            }
        }

        // TCP-only stale-link watchdog. Serial unplugs are reported by the
        // worker itself, and a quiet UDP link is not evidence of a dead peer.
        const STALE_RX_TIMEOUT: Duration = Duration::from_secs(60);
        let tcp_watchdog = matches!(
            self.conn.active_conn,
            ConnectionType::Tcp | ConnectionType::ModbusTcp
        );
        if tcp_watchdog && self.is_any_connected() {
            if let Some(last_rx) = self.conn.last_rx_instant {
                if last_rx.elapsed() > STALE_RX_TIMEOUT {
                    warn!(
                        "Connection watchdog: no RX for >{:.0}s, disconnecting stale TCP link",
                        STALE_RX_TIMEOUT.as_secs_f32()
                    );
                    self.add_info_log(&format!(
                        "Watchdog: no data received for >{}s — auto-disconnecting stale TCP connection",
                        STALE_RX_TIMEOUT.as_secs()
                    ));
                    let paused = self.conn.reconnect_paused();
                    self.disconnect_active();
                    // Watchdog disconnect is not a user request: keep auto-reconnect eligible.
                    self.conn.reconnect_paused_by_user = paused;
                    if self.ui.auto_reconnect_enabled {
                        self.arm_auto_reconnect();
                    }
                }
            }
        }

        self.apply_performance_profile();
        self.resource_status_dirty = true;
        self.refresh_resource_status();
    }

    pub fn reset_counters(&mut self) {
        self.conn.reset_counters();
    }

    // Chart data
}

#[cfg(test)]
mod tests {
    use super::{
        parse_port, parse_version_triplet, valid_http_url, AppState, DisplayMode, LogDirection,
        LogEntry, UiState, UserPreferences, LOG_FILE_MAX_BYTES, MAX_UI_SCALE_PERCENT,
    };
    use crate::i18n::Language;
    use crate::models::{ConnectionStatus, ConnectionType};
    use crate::services::{SerialService, TcpService};
    use std::fs;
    use std::io::Write;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    fn unique_temp_file(name: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("{}_{}", name, nanos))
    }

    #[test]
    fn pid_suggestions_require_a_successful_result_before_application() {
        use crate::services::llm_service::SuggestedParams;

        let mut state = AppState::new();
        state.apply_nn_params();
        assert_eq!(state.control.pid().kp, 1.0);
        assert_eq!(state.control.pid().ki, 0.1);
        assert_eq!(state.control.pid().kd, 0.01);
        assert!(!state.control.has_nn_suggestion());

        for (result, ready) in [
            (Err("provider unavailable".to_string()), false),
            (
                Ok(SuggestedParams {
                    kp: f64::NAN,
                    ki: 0.0,
                    kd: 0.0,
                    reasoning: String::new(),
                }),
                false,
            ),
            (
                Ok(SuggestedParams {
                    kp: 0.0,
                    ki: 0.0,
                    kd: 0.0,
                    reasoning: "Valid zero gains".into(),
                }),
                true,
            ),
            (Err("later request failed".to_string()), true),
        ] {
            let (tx, rx) = std::sync::mpsc::channel();
            tx.send(result).unwrap();
            state.external.llm_result_rx = Some(rx);
            state.ui.llm_loading = true;
            state.last_background_tick_instant =
                Instant::now().checked_sub(Duration::from_secs(1)).unwrap();
            state.poll_background_tasks();
            assert!(!state.ui.llm_loading);
            assert_eq!(state.control.has_nn_suggestion(), ready);
            assert_eq!(state.control.pid().kp, 1.0);
        }
        state.apply_nn_params();
        assert_eq!(state.control.pid().kp, 0.0);
        assert_eq!(state.control.pid().ki, 0.0);
        assert_eq!(state.control.pid().kd, 0.0);
        assert_eq!(state.ui.kp_text, "0.000");
    }

    #[test]
    fn connection_editor_preserves_workbench_selection() {
        let mut state = AppState::new();
        let ctx = egui::Context::default();
        state.conn.serial.config.baud_rate = 123_456;
        for kind in [
            ConnectionType::Tcp,
            ConnectionType::Udp,
            ConnectionType::Serial,
        ] {
            state.set_active_connection(kind);
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    crate::views::connections::show(ui, &mut state);
                });
            });
            assert_eq!(state.conn.active_conn, kind);
            assert_eq!(state.conn.serial.config.baud_rate, 123_456);
        }
    }

    #[test]
    fn background_poll_finishes_simulation_without_rendering_the_lab() {
        let mut state = AppState::new();
        state
            .simulation
            .start_run()
            .expect("start offline simulation");
        let deadline = Instant::now() + Duration::from_secs(5);
        while state.simulation.running && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
            state.poll_background_tasks();
        }
        assert!(!state.simulation.running);
        assert!(state.simulation.result.is_some());
        assert_eq!(state.simulation.progress, 1.0);
    }

    #[test]
    fn switching_target_cancels_pending_connection() {
        let mut state = AppState::new();
        state.set_active_connection(ConnectionType::Serial);
        let cancelled = state.conn.serial.begin_connect();
        state.conn.serial_connect_in_progress = true;
        let (tx, rx) = std::sync::mpsc::channel();
        state.conn.serial_connect_rx = Some(rx);
        state.set_active_connection(ConnectionType::Tcp);
        assert!(!state.conn.serial_connect_in_progress);
        assert!(cancelled.load(std::sync::atomic::Ordering::Acquire));
        assert!(tx.send(Err("stale result".into())).is_err());
    }

    #[test]
    fn serial_sessions_require_an_explicit_control_start() {
        let mut state = AppState::new();
        state.conn.port_scan_rx = None;
        state.set_active_connection(ConnectionType::Serial);
        state.set_serial_port("offline-a");
        state.toggle_running();
        assert!(state.control.is_running);
        state.set_serial_port("offline-b");
        assert!(!state.control.is_running);

        for reconnect in [false, true] {
            state.conn.reconnect_armed = reconnect;
            state.conn.serial_connect_in_progress = true;
            state.conn.serial.status = ConnectionStatus::Connecting;
            state.toggle_running();
            let (tx, rx) = std::sync::mpsc::channel();
            state.conn.serial_connect_rx = Some(rx);
            let mut serial = SerialService::new();
            serial.status = ConnectionStatus::Connected;
            assert!(tx.send(Ok(serial)).is_ok());
            state.last_background_tick_instant -= Duration::from_secs(1);
            state.poll_background_tasks();

            assert_eq!(state.active_status(), ConnectionStatus::Connected);
            assert!(!state.control.is_running);
            state.toggle_running();
            assert!(state.control.is_running);
            state.disconnect_active();
            assert!(!state.control.is_running);
        }
    }

    #[test]
    fn switching_target_disarms_a_disconnected_retry() {
        let mut state = AppState::new();
        state.set_active_connection(ConnectionType::Serial);
        state.conn.arm_auto_reconnect();
        state.conn.reconnect_attempts = 3;
        state.conn.next_reconnect_at = Some(Instant::now());

        state.set_active_connection(ConnectionType::Serial);
        assert!(state.reconnect_armed());
        state.set_active_connection(ConnectionType::Tcp);
        assert!(!state.reconnect_armed());
        assert!(state.conn.next_reconnect_at.is_none());
        assert_eq!(state.conn.reconnect_attempts, 0);
    }

    #[test]
    fn serial_scan_never_redirects_an_active_or_armed_target() {
        let mut state = AppState::new();
        state.set_active_connection(ConnectionType::Serial);
        state.set_serial_port("COM3");
        state.conn.serial_connect_in_progress = true;
        state.apply_scanned_ports(vec!["COM4".into()]);
        assert_eq!(state.conn.serial.config.port_name, "COM3");

        state.conn.serial_connect_in_progress = false;
        state.conn.serial.status = ConnectionStatus::Connected;
        state.apply_scanned_ports(Vec::new());
        assert_eq!(state.conn.serial.config.port_name, "COM3");

        state.conn.serial.status = ConnectionStatus::Disconnected;
        state.conn.arm_auto_reconnect();
        state.apply_scanned_ports(vec!["COM4".into()]);
        assert_eq!(state.conn.serial.config.port_name, "COM3");
        assert_eq!(state.conn.available_ports, ["COM4"]);
        state.set_serial_port("COM3");
        assert!(state.reconnect_armed());
        state.set_serial_port("COM4");
        assert!(!state.reconnect_armed());

        state.conn.arm_auto_reconnect();
        let baud = state.conn.serial.config.baud_rate;
        state.set_baud_rate(baud);
        assert!(state.reconnect_armed());
        state.set_baud_rate(if baud == 9600 { 115_200 } else { 9600 });
        assert!(!state.reconnect_armed());
    }

    fn complete_tcp_attempt(state: &mut AppState, result: Result<TcpService, String>) {
        let (tx, rx) = std::sync::mpsc::channel();
        state.conn.port_scan_rx = None;
        state.conn.tcp_connect_rx = Some(rx);
        state.conn.tcp_connect_in_progress = true;
        state.conn.tcp.begin_connect();
        let before = state.log.info_count;
        state.update_connection_progress();
        assert_eq!(state.log.info_count, before);
        assert!(state.conn.last_rx_instant.is_none());

        assert!(tx.send(result).is_ok());
        state.last_background_tick_instant -= Duration::from_secs(1);
        state.poll_background_tasks();
        assert!(!state.conn.tcp_connect_in_progress);
    }

    #[test]
    fn tcp_success_is_recorded_once_after_the_worker_finishes() {
        let mut state = AppState::new();
        state.language = Language::English;
        state.conn.active_conn = ConnectionType::Tcp;
        state.conn.reconnect_attempts = 2;
        state.conn.next_reconnect_at = Some(Instant::now());
        let before = state.log.info_count;
        let mut tcp = TcpService::new();
        tcp.status = ConnectionStatus::Connected;
        complete_tcp_attempt(&mut state, Ok(tcp));

        assert_eq!(state.log.info_count, before + 1);
        assert_eq!(state.status_message, "Connected: TCP");
        assert!(state.conn.last_rx_instant.is_some());
        assert!(state.reconnect_armed());
        assert!(state.conn.next_reconnect_at.is_none());
        assert_eq!(state.conn.reconnect_attempts, 0);
    }

    #[test]
    fn simulated_estop_records_the_broadcast_and_reports_local_control_only() {
        let mut state = AppState::new();
        state.language = Language::Chinese;
        state.conn.can.is_running = true;
        state.toggle_running();
        state.emergency_stop();
        assert!(!state.control.is_running);
        assert!(state.control.current_state.emergency_stop);
        assert_eq!(state.control.current_state.pid_output, 0.0);
        assert_eq!(state.status_message, "仅停止本地控制，未连接设备。");
        let stop = state.conn.can.frames.last().unwrap();
        assert_eq!(stop.id, 0);
        assert_eq!(stop.data, [0x02, 0x00]);
    }

    #[test]
    fn serial_feedback_preserves_estop_until_explicit_restart() {
        let mut state = AppState::new();
        let mut next_write = state.conn.serial.connect_for_test();
        state.emergency_stop();
        assert_eq!(
            next_write().unwrap(),
            SerialService::encode_packet(0xFF, &[0x01])
        );
        let payload: Vec<u8> = [12.0_f32, 3.0, 1.0, 30.0]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
        let packet = SerialService::encode_packet(0x02, &payload);

        for stopped in [true, false] {
            if !stopped {
                state.toggle_running();
            }
            state.conn.serial.push_rx_data(&packet);
            state.conn.last_io_poll_instant -= Duration::from_secs(1);
            state.poll_data();

            assert_eq!(state.control.current_state.position, 12.0);
            assert_eq!(state.control.current_state.emergency_stop, stopped);
            assert_eq!(state.control.is_running, !stopped);
            assert_eq!(
                state.control.state_history.last().unwrap().emergency_stop,
                stopped
            );
            assert_eq!(next_write().is_some(), !stopped);
        }
    }

    #[test]
    fn rejected_targets_report_one_failure_per_attempt() {
        let mut state = AppState::new();
        state.conn.serial.config.port_name = "missing".into();
        state.conn.available_ports = vec!["other".into()];
        state.ui.tcp_port_text = "0".into();
        state.ui.udp_local_port_text = "70000".into();
        for kind in [
            ConnectionType::Serial,
            ConnectionType::Tcp,
            ConnectionType::Udp,
        ] {
            state.set_active_connection(kind);
            let before = state.log.info_count;
            let error = state.connect_active().unwrap_err();
            assert!(state.status_message.contains(&error.to_string()));
            assert_eq!(state.log.info_count, before + 1);
        }
        assert_eq!(state.metrics.connect_attempts, 3);
        assert_eq!(state.metrics.connect_failures, 3);
    }

    #[test]
    fn lost_connection_workers_report_once_and_clear_pending_state() {
        for kind in [ConnectionType::Serial, ConnectionType::Tcp] {
            let mut state = AppState::new();
            state.conn.active_conn = kind;
            state.conn.port_scan_rx = None;
            if kind == ConnectionType::Serial {
                state.conn.serial_connect_in_progress = true;
                state.conn.serial_connect_rx = Some(std::sync::mpsc::channel().1);
            } else {
                state.conn.tcp_connect_in_progress = true;
                state.conn.tcp_connect_rx = Some(std::sync::mpsc::channel().1);
            }
            for _ in 0..2 {
                state.last_background_tick_instant -= Duration::from_secs(1);
                state.poll_background_tasks();
            }
            assert_eq!(state.active_status(), ConnectionStatus::Error);
            assert!(!state.conn.serial_connect_in_progress && !state.conn.tcp_connect_in_progress);
            assert_eq!(state.metrics.connect_failures, 1);
        }
    }

    #[test]
    fn tcp_failure_preserves_only_an_existing_retry_schedule() {
        for retry in [false, true] {
            let mut state = AppState::new();
            state.conn.active_conn = ConnectionType::ModbusTcp;
            state.ui.auto_reconnect_enabled = true;
            let next = retry.then(|| Instant::now() + Duration::from_secs(30));
            if retry {
                state.conn.arm_auto_reconnect();
                state.conn.reconnect_attempts = 3;
                state.conn.next_reconnect_at = next;
            }
            complete_tcp_attempt(&mut state, Err("offline".into()));

            assert_eq!(state.active_status(), ConnectionStatus::Error);
            assert_eq!(state.metrics.connect_failures, 1);
            assert_eq!(state.reconnect_armed(), retry);
            assert_eq!(state.conn.next_reconnect_at, next);
            assert_eq!(state.conn.reconnect_attempts, if retry { 3 } else { 0 });
        }
    }

    #[test]
    fn test_parse_port_valid() {
        assert_eq!(parse_port("8080", "TCP port").unwrap(), 8080);
    }

    #[test]
    fn test_parse_port_invalid() {
        assert!(parse_port("0", "TCP port").is_err());
        assert!(parse_port("70000", "TCP port").is_err());
        assert!(parse_port("abc", "TCP port").is_err());
    }

    #[test]
    fn test_parse_version_triplet_supports_v_prefix_and_suffix() {
        let v = parse_version_triplet("v0.1.7-beta.1").expect("version parsed");
        assert_eq!(v.major, 0);
        assert_eq!(v.minor, 1);
        assert_eq!(v.patch, 7);
        assert!(parse_version_triplet("0.1").is_none());
    }

    #[test]
    fn test_preferences_roundtrip_custom_path() {
        let path = unique_temp_file("prefs_roundtrip.json");

        let mut s1 = AppState::new();
        s1.ui.tcp_host = "192.168.1.10".into();
        s1.ui.tcp_port_text = "12345".into();
        s1.conn.active_conn = crate::models::ConnectionType::Tcp;
        s1.save_user_preferences_to_path(&path);

        let mut s2 = AppState::new();
        s2.load_user_preferences_from_path(&path);

        assert_eq!(s2.ui.tcp_host, "192.168.1.10");
        assert_eq!(s2.ui.tcp_port_text, "12345");
        assert_eq!(s2.conn.active_conn, crate::models::ConnectionType::Tcp);

        let _ = fs::remove_file(path);
    }

    #[test]
    fn test_preferences_roundtrip_extended_fields() {
        let path = unique_temp_file("prefs_extended_roundtrip.json");

        let mut s1 = AppState::new();
        s1.ui.motion_level_idx = 3;
        s1.ui.usb_protocol_idx = 9;
        s1.ui.usb_speed_idx = 4;
        s1.ui.can_bitrate_idx = 8;
        s1.ui.parser_auto_parse = false;
        s1.ui.analysis_protocol_idx = 7;
        s1.ui.analysis_filter_info = true;
        s1.ui.ui_scale_percent = 125;
        s1.ui.prefs_autosave_interval_sec = 9;
        s1.ui.update_channel = "preview-0.1".into();
        s1.ui.update_manifest_url = "https://example.com/manifest.json".into();
        s1.ui.update_check_timeout_ms = 2600;
        s1.save_user_preferences_to_path(&path);

        let mut s2 = AppState::new();
        s2.load_user_preferences_from_path(&path);

        assert_eq!(s2.ui.motion_level_idx, 3);
        assert_eq!(s2.ui.usb_protocol_idx, 9);
        assert_eq!(s2.ui.usb_speed_idx, 4);
        assert_eq!(s2.ui.can_bitrate_idx, 8);
        assert!(!s2.ui.parser_auto_parse);
        assert_eq!(s2.ui.analysis_protocol_idx, 7);
        assert!(s2.ui.analysis_filter_info);
        assert_eq!(s2.ui.ui_scale_percent, 125);
        assert_eq!(s2.ui.prefs_autosave_interval_sec, 9);
        assert_eq!(s2.ui.update_channel, "preview-0.1");
        assert_eq!(
            s2.ui.update_manifest_url,
            "https://example.com/manifest.json"
        );
        assert_eq!(s2.ui.update_check_timeout_ms, 2600);

        let _ = fs::remove_file(path);
    }

    #[test]
    fn test_ui_matrix_optimized_motion_reduces_scheduled_work() {
        let mut state = AppState::new();
        state.ui.motion_level_idx = 2;
        let native = state.performance_profile();
        assert!(!state.reduced_motion());

        state.ui.motion_level_idx = 3;
        let optimized = state.performance_profile();
        assert!(state.reduced_motion());
        assert_eq!(state.repaint_interval_ms(), 66);
        assert!(optimized.repaint_interval_ms > native.repaint_interval_ms);
        assert!(optimized.background_task_interval_ms > native.background_task_interval_ms);
        assert!(optimized.max_chart_points < native.max_chart_points);
    }

    #[test]
    fn test_reset_user_preferences_restores_defaults() {
        let mut s = AppState::new();
        s.dark_mode = false;
        s.ui.sidebar_expanded = false;
        s.ui.motion_level_idx = 3;
        s.ui.tcp_host = "10.0.0.8".into();

        s.reset_user_preferences();

        assert!(s.dark_mode);
        assert!(s.ui.sidebar_expanded);
        assert_eq!(s.ui.motion_level_idx, 2);
        assert_eq!(s.ui.ui_scale_percent, 150);
        assert_eq!(s.ui.tcp_host, "127.0.0.1");
    }

    #[test]
    fn test_user_preferences_defaults_match_ui_defaults() {
        let prefs = UserPreferences::default();
        let ui = UiState::default();

        assert_eq!(prefs.ui.can_id_text, ui.can_id_text);
        assert_eq!(prefs.ui.can_data_text, ui.can_data_text);
        assert_eq!(prefs.ui.can_bitrate_idx, ui.can_bitrate_idx);
        assert_eq!(prefs.ui.can_sample_point_idx, ui.can_sample_point_idx);
        assert_eq!(
            prefs.ui.can_data_sample_point_idx,
            ui.can_data_sample_point_idx
        );
        assert_eq!(prefs.ui.usb_speed_idx, ui.usb_speed_idx);
        assert_eq!(prefs.ui.usb_vid_text, ui.usb_vid_text);
        assert_eq!(prefs.ui.usb_pid_text, ui.usb_pid_text);
        assert_eq!(prefs.ui.llm_temperature_text, ui.llm_temperature_text);
        assert_eq!(prefs.ui.ui_scale_percent, ui.ui_scale_percent);
    }

    #[test]
    fn test_preferences_preserves_max_ui_scale_roundtrip() {
        let path = unique_temp_file("prefs_ui_scale_max.json");

        let mut s1 = AppState::new();
        s1.ui.ui_scale_percent = MAX_UI_SCALE_PERCENT;
        s1.save_user_preferences_to_path(&path);

        let mut s2 = AppState::new();
        s2.load_user_preferences_from_path(&path);

        assert_eq!(s2.ui.ui_scale_percent, MAX_UI_SCALE_PERCENT);

        let _ = fs::remove_file(path);
    }

    #[test]
    fn test_apply_preferences_preserves_transient_ui_state() {
        let mut s = AppState::new();
        s.ui.llm_api_key = "env-loaded-key".into();
        s.ui.kp_text = "9.999".into();
        s.ui.send_text = "draft".into();
        s.ui.parser_last_auto_input = "deadbeef".into();
        s.ui.parser_last_auto_template_idx = 4;
        s.ui.nn_train_frame_counter = 77;
        s.ui.viz_add_channel_name = "temperature".into();
        s.ui.llm_last_response = "old response".into();
        s.ui.modbus_slave_id_text = "12".into();

        let mut prefs = UserPreferences::default();
        prefs.ui.tcp_host = "10.9.8.7".into();
        prefs.ui.ui_scale_percent = 250;
        prefs.ui.motion_level_idx = 99;

        s.apply_user_preferences(prefs);

        assert_eq!(s.ui.tcp_host, "10.9.8.7");
        assert_eq!(s.ui.ui_scale_percent, 250);
        assert_eq!(s.ui.motion_level_idx, 3);
        assert_eq!(s.ui.llm_api_key, "env-loaded-key");
        assert_eq!(s.ui.kp_text, "9.999");
        assert_eq!(s.ui.send_text, "draft");
        assert_eq!(s.ui.parser_last_auto_input, "deadbeef");
        assert_eq!(s.ui.parser_last_auto_template_idx, 4);
        assert_eq!(s.ui.nn_train_frame_counter, 77);
        assert_eq!(s.ui.viz_add_channel_name, "temperature");
        assert_eq!(s.ui.llm_last_response, "old response");
        assert_eq!(s.ui.modbus_slave_id_text, "12");
    }

    #[test]
    fn test_apply_preferences_clamps_persisted_values() {
        let mut s = AppState::new();
        let mut prefs = UserPreferences::default();
        prefs.ui.ui_scale_percent = 999;
        prefs.ui.auto_reconnect_interval_ms = 1;
        prefs.ui.repeat_interval_ms = 999_999;
        prefs.ui.prefs_autosave_interval_sec = 0;
        prefs.ui.update_check_timeout_ms = 1;

        s.apply_user_preferences(prefs);

        assert_eq!(s.ui.ui_scale_percent, MAX_UI_SCALE_PERCENT);
        assert_eq!(s.ui.auto_reconnect_interval_ms, 500);
        assert_eq!(s.ui.repeat_interval_ms, 60_000);
        assert_eq!(s.ui.prefs_autosave_interval_sec, 1);
        assert_eq!(s.ui.update_check_timeout_ms, 500);
    }

    #[test]
    fn test_legacy_flat_preferences_file_loads_and_keeps_transient_ui() {
        let path = unique_temp_file("prefs_legacy_flat.json");
        let legacy = r#"{
            "schema_version": 2,
            "language": "English",
            "dark_mode": false,
            "high_contrast": true,
            "sidebar_expanded": false,
            "motion_level_idx": 3,
            "active_tab_idx": 0,
            "display_mode": "Ascii",
            "tcp_host": "10.0.0.9",
            "ui_scale_percent": 250
        }"#;
        fs::write(&path, legacy).unwrap();

        let mut s = AppState::new();
        s.ui.llm_api_key = "env-key".into();
        s.ui.kp_text = "8.000".into();
        s.ui.send_text = "unsent".into();
        s.load_user_preferences_from_path(&path);

        assert_eq!(s.language, crate::i18n::Language::English);
        assert!(!s.dark_mode);
        assert!(s.high_contrast);
        assert!(!s.ui.sidebar_expanded);
        assert_eq!(s.ui.motion_level_idx, 3);
        assert_eq!(s.ui.display_mode, DisplayMode::Ascii);
        assert_eq!(s.ui.tcp_host, "10.0.0.9");
        assert_eq!(s.ui.ui_scale_percent, 250);
        assert_eq!(s.ui.llm_api_key, "env-key");
        assert_eq!(s.ui.kp_text, "8.000");
        assert_eq!(s.ui.send_text, "unsent");

        let _ = fs::remove_file(path);
    }

    #[test]
    fn test_saved_preferences_file_never_contains_llm_key_or_transient_state() {
        let path = unique_temp_file("prefs_no_secret.json");
        let mut s = AppState::new();
        s.ui.llm_api_key = "sk-top-secret".into();
        s.ui.send_text = "draft payload".into();
        s.ui.kp_text = "4.2".into();

        s.save_user_preferences_to_path(&path);

        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("llm_api_key"));
        assert!(!text.contains("sk-top-secret"));
        assert!(!text.contains("send_text"));
        assert!(!text.contains("draft payload"));
        assert!(!text.contains("kp_text"));
        assert!(text.contains("\"tcp_host\""));
        assert!(text.contains("\"ui_scale_percent\""));

        let _ = fs::remove_file(path);
    }

    #[test]
    fn test_can_status_reflects_running_state() {
        let mut s = AppState::new();
        s.conn.active_conn = crate::models::ConnectionType::Can;
        assert_eq!(
            s.active_status(),
            crate::models::ConnectionStatus::Disconnected
        );
        s.conn.can.is_running = true;
        assert_eq!(
            s.active_status(),
            crate::models::ConnectionStatus::Connected
        );
        assert!(s.is_any_connected());
    }

    #[test]
    fn test_connected_maintenance_keeps_auto_reconnect_armed() {
        let mut s = AppState::new();
        s.conn.active_conn = crate::models::ConnectionType::Tcp;
        s.conn.tcp.status = crate::models::ConnectionStatus::Connected;
        s.ui.auto_reconnect_enabled = true;
        s.conn.arm_auto_reconnect();
        s.conn.reconnect_attempts = 4;
        s.conn.next_reconnect_at = Some(Instant::now());

        s.maintain_connection();

        assert!(s.conn.reconnect_armed());
        assert_eq!(s.conn.reconnect_attempts, 0);
        assert!(s.conn.next_reconnect_at.is_none());
    }

    #[test]
    fn test_connect_disconnect_can_channel() {
        let mut s = AppState::new();
        s.conn.active_conn = crate::models::ConnectionType::CanFd;
        s.connect_active().unwrap();
        assert!(s.conn.can.is_running);
        assert_eq!(
            s.active_status(),
            crate::models::ConnectionStatus::Connected
        );
        s.disconnect_active();
        assert!(!s.conn.can.is_running);
        assert_eq!(
            s.active_status(),
            crate::models::ConnectionStatus::Disconnected
        );
    }

    #[test]
    fn test_serial_status_mapping_and_link_health() {
        let mut s = AppState::new();
        s.conn.active_conn = crate::models::ConnectionType::Serial;

        s.conn.serial.status = crate::models::ConnectionStatus::Connecting;
        assert_eq!(
            s.active_status(),
            crate::models::ConnectionStatus::Connecting
        );
        assert_eq!(s.link_health_text(), "Connecting");

        s.conn.serial.status = crate::models::ConnectionStatus::Error;
        assert_eq!(s.active_status(), crate::models::ConnectionStatus::Error);
        assert_eq!(s.link_health_text(), "Error");

        s.conn.serial.status = crate::models::ConnectionStatus::Disconnected;
        s.conn.pause_auto_reconnect();
        assert_eq!(s.link_health_text(), "Offline (manual)");
    }

    #[test]
    fn test_serial_is_any_connected_reflects_serial_service() {
        let mut s = AppState::new();
        s.conn.serial.status = crate::models::ConnectionStatus::Disconnected;
        assert!(!s.is_any_connected());

        s.conn.serial.status = crate::models::ConnectionStatus::Connected;
        assert!(!s.is_any_connected());

        s.conn.serial.status = crate::models::ConnectionStatus::Connected;
        s.conn.active_conn = crate::models::ConnectionType::Serial;
        assert_eq!(
            s.active_status(),
            crate::models::ConnectionStatus::Connected
        );
    }

    #[test]
    fn test_serial_auto_reconnect_throttled_by_interval() {
        let mut s = AppState::new();
        s.conn.active_conn = crate::models::ConnectionType::Serial;
        s.ui.auto_reconnect_enabled = true;
        s.ui.auto_reconnect_interval_ms = 3000;
        s.conn.arm_auto_reconnect();
        s.conn.resume_auto_reconnect();
        s.conn.serial.config.port_name = "missing-test-port".into();
        s.conn.available_ports = vec!["other-test-port".into()];
        s.conn.port_scan_in_progress = false;

        let before_attempts = s.metrics.connect_attempts;
        s.maintain_connection();
        let after_first = s.metrics.connect_attempts;
        assert_eq!(after_first, before_attempts + 1);
        assert!(s.conn.next_reconnect_at.is_some());

        s.maintain_connection();
        let after_second = s.metrics.connect_attempts;
        assert_eq!(after_second, after_first);
    }

    #[test]
    fn test_serial_auto_reconnect_respects_manual_pause() {
        let mut s = AppState::new();
        s.conn.active_conn = crate::models::ConnectionType::Serial;
        s.ui.auto_reconnect_enabled = true;
        s.conn.arm_auto_reconnect();
        s.pause_auto_reconnect();
        s.conn.next_reconnect_at = Some(std::time::Instant::now());

        let before_attempts = s.metrics.connect_attempts;
        s.maintain_connection();

        assert_eq!(s.metrics.connect_attempts, before_attempts);
        assert!(s.conn.next_reconnect_at.is_none());
        assert!(s.reconnect_armed());
        assert!(s.reconnect_paused());
        s.resume_auto_reconnect();
        assert!(!s.reconnect_paused());
    }

    #[test]
    fn test_serial_auto_reconnect_requires_prior_success() {
        let mut s = AppState::new();
        s.conn.active_conn = crate::models::ConnectionType::Serial;
        s.set_auto_reconnect_enabled(true);
        assert!(!s.reconnect_armed());
        s.conn.serial.config.port_name = "missing-test-port".into();
        s.conn.available_ports = vec!["other-test-port".into()];

        let before_attempts = s.metrics.connect_attempts;
        s.maintain_connection();
        assert_eq!(s.metrics.connect_attempts, before_attempts);
        assert!(s.conn.next_reconnect_at.is_none());

        s.conn.arm_auto_reconnect();
        s.maintain_connection();
        assert_eq!(s.metrics.connect_attempts, before_attempts + 1);
    }

    #[test]
    fn test_connect_active_requires_manual_port_refresh() {
        let mut s = AppState::new();
        s.language = Language::English;
        s.conn.active_conn = crate::models::ConnectionType::Serial;
        s.conn.serial.config.port_name.clear();
        s.conn.port_scan_in_progress = false;

        let err = s.connect_active().unwrap_err();
        assert!(err.to_string().contains("Refresh ports"));
        s.language = Language::Chinese;
        let err = s.connect_active().unwrap_err();
        assert!(err.to_string().contains("刷新端口"));
        assert!(!s.conn.port_scan_in_progress);
        s.apply_scanned_ports(Vec::new());
        assert_eq!(s.status_message, "未发现串口设备。");
        s.apply_scanned_ports(vec!["offline-a".into()]);
        assert_eq!(s.status_message, "已自动选择串口 offline-a");
        s.set_active_connection(ConnectionType::Tcp);
        assert_eq!(s.status_message, "连接目标已更改。");
    }

    #[test]
    fn test_manual_disconnect_disarms_reconnect() {
        let mut s = AppState::new();
        s.conn.arm_auto_reconnect();
        s.conn.resume_auto_reconnect();
        s.conn.next_reconnect_at = Some(std::time::Instant::now());

        s.disconnect_active();

        assert!(!s.conn.reconnect_armed());
        assert!(s.conn.reconnect_paused());
        assert!(s.conn.next_reconnect_at.is_none());
    }

    #[test]
    fn test_rotate_log_if_needed_creates_backup() {
        let path = unique_temp_file("app.log");
        let mut f = fs::File::create(&path).unwrap();
        let bytes = vec![b'x'; (LOG_FILE_MAX_BYTES as usize) + 1];
        f.write_all(&bytes).unwrap();

        AppState::rotate_log_if_needed(&path).expect("log rotation");

        let mut backup = path.clone();
        backup.set_extension("log.1");
        assert!(backup.exists());

        let _ = fs::remove_file(path);
        let _ = fs::remove_file(backup);
    }

    #[test]
    fn test_valid_http_url_valid() {
        assert!(valid_http_url("https://example.com").is_some());
        assert!(valid_http_url("http://localhost:3000").is_some());
    }

    #[test]
    fn test_valid_http_url_invalid() {
        assert!(valid_http_url("not-a-url").is_none());
        assert!(valid_http_url("ftp://example.com").is_none());
    }

    #[test]
    fn test_valid_http_url_with_whitespace() {
        assert!(valid_http_url("  https://example.com  ").is_some());
    }

    #[test]
    fn test_csv_escape_simple() {
        assert_eq!(AppState::csv_escape("hello"), "\"hello\"");
    }

    #[test]
    fn test_csv_escape_with_comma() {
        assert_eq!(AppState::csv_escape("a,b"), "\"a,b\"");
    }

    #[test]
    fn test_csv_escape_with_quotes() {
        assert_eq!(AppState::csv_escape("a\"b"), "\"a\"\"b\"");
    }

    #[test]
    fn test_trim_vec_within_limit() {
        let mut v = vec![1, 2, 3];
        AppState::trim_vec(&mut v, 5);
        assert_eq!(v, vec![1, 2, 3]);
    }

    #[test]
    fn test_trim_vec_exceeds_limit() {
        let mut v = vec![1, 2, 3, 4, 5, 6];
        AppState::trim_vec(&mut v, 3);
        assert_eq!(v, vec![4, 5, 6]);
    }

    #[test]
    fn test_trim_vec_exact_limit() {
        let mut v = vec![1, 2, 3];
        AppState::trim_vec(&mut v, 3);
        assert_eq!(v, vec![1, 2, 3]);
    }

    #[test]
    fn test_trim_vec_one_over() {
        let mut v = vec![1, 2, 3, 4];
        AppState::trim_vec(&mut v, 3);
        assert_eq!(v, vec![2, 3, 4]);
    }

    #[test]
    fn test_parse_version_triplet_with_v_prefix() {
        let result = parse_version_triplet("v1.2.3");
        assert!(result.is_some());
        let v = result.unwrap();
        assert_eq!(v.major, 1);
        assert_eq!(v.minor, 2);
        assert_eq!(v.patch, 3);
    }

    #[test]
    fn test_parse_version_triplet_with_suffix() {
        let result = parse_version_triplet("1.2.3-beta.1");
        assert!(result.is_some());
        let v = result.unwrap();
        assert_eq!(v.major, 1);
        assert_eq!(v.minor, 2);
        assert_eq!(v.patch, 3);
    }

    #[test]
    fn test_parse_version_triplet_invalid() {
        let result = parse_version_triplet("abc");
        assert!(result.is_none());
    }
    #[test]
    fn test_log_entry_hex_mode() {
        let entry = LogEntry {
            timestamp: "12:00:00.000".into(),
            direction: LogDirection::Tx,
            data: vec![0x48, 0x65, 0x6C],
            display_mode: DisplayMode::Hex,
            channel: "Test".into(),
        };
        let formatted = entry.format_data();
        assert_eq!(formatted, "48 65 6C");
    }

    #[test]
    fn test_log_entry_ascii_mode() {
        let entry = LogEntry {
            timestamp: "12:00:00.000".into(),
            direction: LogDirection::Rx,
            data: b"Hello".to_vec(),
            display_mode: DisplayMode::Ascii,
            channel: "Test".into(),
        };
        assert_eq!(entry.format_data(), "Hello");
    }

    #[test]
    fn test_log_entry_mixed_mode() {
        let entry = LogEntry {
            timestamp: "12:00:00.000".into(),
            direction: LogDirection::Info,
            data: b"AB".to_vec(),
            display_mode: DisplayMode::Mixed,
            channel: "Test".into(),
        };
        let formatted = entry.format_data();
        // Should contain hex and ASCII separated by |
        assert!(formatted.contains("41 42"));
        assert!(formatted.contains(" | "));
        assert!(formatted.contains("AB"));
    }

    #[test]
    fn test_log_entry_mixed_non_printable() {
        let entry = LogEntry {
            timestamp: "12:00:00.000".into(),
            direction: LogDirection::Rx,
            data: vec![0x00, 0x01, 0xFF],
            display_mode: DisplayMode::Mixed,
            channel: "Test".into(),
        };
        let formatted = entry.format_data();
        // Non-printable bytes should be replaced with '.'
        assert!(formatted.contains("00 01 FF"));
        assert!(formatted.contains(" | ..."));
    }

    #[test]
    fn test_log_entry_empty_data() {
        let make_entry = |mode: DisplayMode| LogEntry {
            timestamp: "12:00:00.000".into(),
            direction: LogDirection::Info,
            data: vec![],
            display_mode: mode,
            channel: "Test".into(),
        };
        assert_eq!(make_entry(DisplayMode::Hex).format_data(), "");
        assert_eq!(make_entry(DisplayMode::Ascii).format_data(), "");
        // Mixed mode still outputs " | " even for empty data
        let mixed = make_entry(DisplayMode::Mixed).format_data();
        assert!(mixed.contains(" | "), "Mixed empty: {:?}", mixed);
    }

    #[test]
    fn test_log_entry_single_byte_hex() {
        let entry = LogEntry {
            timestamp: "12:00:00.000".into(),
            direction: LogDirection::Tx,
            data: vec![0xFF],
            display_mode: DisplayMode::Hex,
            channel: "Test".into(),
        };
        assert_eq!(entry.format_data(), "FF");
    }

    #[test]
    fn test_log_entry_format_data_to_reuses_buffer() {
        let entry = LogEntry {
            timestamp: "12:00:00.000".into(),
            direction: LogDirection::Tx,
            data: b"Test".to_vec(),
            display_mode: DisplayMode::Ascii,
            channel: "Test".into(),
        };
        let mut buf = String::new();
        entry.format_data_to(&mut buf);
        assert_eq!(buf, "Test");
        // Second call appends
        entry.format_data_to(&mut buf);
        assert_eq!(buf, "TestTest");
    }
    #[test]
    fn test_log_direction_variants() {
        assert_ne!(LogDirection::Tx, LogDirection::Rx);
        assert_ne!(LogDirection::Rx, LogDirection::Info);
        assert_ne!(LogDirection::Tx, LogDirection::Info);
    }

    #[test]
    fn test_log_direction_copy() {
        let d = LogDirection::Tx;
        let d2 = d;
        assert_eq!(d, d2); // Copy, not move
    }
    #[test]
    fn test_display_mode_variants() {
        assert_ne!(DisplayMode::Hex, DisplayMode::Ascii);
        assert_ne!(DisplayMode::Ascii, DisplayMode::Mixed);
        assert_ne!(DisplayMode::Hex, DisplayMode::Mixed);
    }

    #[test]
    fn test_display_mode_copy() {
        let m = DisplayMode::Hex;
        let m2 = m;
        assert_eq!(m, m2);
    }

    #[test]
    fn test_display_mode_serialization() {
        let modes = [DisplayMode::Hex, DisplayMode::Ascii, DisplayMode::Mixed];
        for mode in &modes {
            let json = serde_json::to_string(mode).unwrap();
            let restored: DisplayMode = serde_json::from_str(&json).unwrap();
            assert_eq!(*mode, restored);
        }
    }
    #[test]
    fn test_log_entry_clone() {
        let entry = LogEntry {
            timestamp: "12:00:00.000".into(),
            direction: LogDirection::Tx,
            data: vec![1, 2, 3],
            display_mode: DisplayMode::Hex,
            channel: "CAN".into(),
        };
        let cloned = entry.clone();
        assert_eq!(cloned.timestamp, entry.timestamp);
        assert_eq!(cloned.direction, entry.direction);
        assert_eq!(cloned.data, entry.data);
        assert_eq!(cloned.display_mode, entry.display_mode);
        assert_eq!(cloned.channel, entry.channel);
    }

    #[test]
    fn test_log_entry_debug_format() {
        let entry = LogEntry {
            timestamp: "12:00:00.000".into(),
            direction: LogDirection::Info,
            data: vec![0x41],
            display_mode: DisplayMode::Ascii,
            channel: "SYS".into(),
        };
        let debug = format!("{:?}", entry);
        assert!(debug.contains("LogEntry"));
        assert!(debug.contains("Info"));
        assert!(debug.contains("SYS"));
    }
}
