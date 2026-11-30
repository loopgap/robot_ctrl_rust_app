use serde::{Deserialize, Serialize};

use super::UiState;
use crate::i18n::Language;
use crate::models::{ConnectionType, Preset, SerialConfig};

#[derive(Debug, Clone, Default)]
pub struct AppMetrics {
    pub connect_attempts: u64,
    pub connect_failures: u64,
    pub llm_requests: u64,
    pub llm_success: u64,
    pub llm_failures: u64,
}

#[derive(Debug, Clone)]
pub struct SystemCheckItem {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

pub fn parse_port(text: &str, label: &str) -> Result<u16, String> {
    let port: u16 = text
        .trim()
        .parse()
        .map_err(|_| format!("{} must be 1-65535", label))?;
    if port == 0 {
        return Err(format!("{} must be 1-65535", label));
    }
    Ok(port)
}

pub const DEFAULT_UPDATE_DOC_URL: &str =
    "https://github.com/loopgap/robot_ctrl_rust_app/blob/main/docs/src/README.md";
/// No default remote manifest: a placeholder URL must never be trusted or
/// silently used. Configure one explicitly or use the local docs fallback.
pub const DEFAULT_UPDATE_MANIFEST_URL: &str = "";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct VersionTriplet {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct UpdateManifest {
    pub latest_version: String,
    pub channel: String,
    pub notes_url: String,
    pub min_supported_version: String,
}

pub fn parse_version_triplet(text: &str) -> Option<VersionTriplet> {
    let normalized = text
        .trim()
        .trim_start_matches('v')
        .split('-')
        .next()
        .unwrap_or_default();
    let mut parts = normalized.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    Some(VersionTriplet {
        major,
        minor,
        patch,
    })
}

pub fn path_to_file_url(path: &std::path::Path) -> String {
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let mut raw = canonical.to_string_lossy().replace('\\', "/");
    if let Some(stripped) = raw.strip_prefix("//?/") {
        raw = stripped.to_string();
    }
    if !raw.starts_with('/') {
        raw = format!("/{raw}");
    }
    let escaped = raw
        .replace('%', "%25")
        .replace(' ', "%20")
        .replace('#', "%23")
        .replace('?', "%3F");
    format!("file://{escaped}")
}

pub fn resolve_local_help_url() -> Option<String> {
    use std::path::PathBuf;
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            candidates.push(exe_dir.join("help_index.html"));
            candidates.push(exe_dir.join("help").join("index.html"));
            candidates.push(exe_dir.join("docs").join("index.html"));
            for ancestor in exe_dir.ancestors().take(4) {
                candidates.push(ancestor.join("help_index.html"));
                candidates.push(ancestor.join("docs").join("help").join("index.html"));
                candidates.push(ancestor.join("docs").join("index.html"));
                candidates.push(ancestor.join("docs").join("book").join("index.html"));
                candidates.push(ancestor.join("docs").join("site").join("index.html"));
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        candidates.push(PathBuf::from("/usr/share/rust-tools-suite/help_index.html"));
        candidates.push(PathBuf::from("/usr/share/rust-tools-suite/docs/index.html"));
        candidates.push(PathBuf::from(
            "/usr/share/rust-tools-suite/docs/book/index.html",
        ));
        candidates.push(PathBuf::from(
            "/usr/share/doc/rust-tools-suite/help_index.html",
        ));
        candidates.push(PathBuf::from(
            "/usr/share/doc/rust-tools-suite/docs/index.html",
        ));
        candidates.push(PathBuf::from(
            "/usr/share/doc/rust-tools-suite/docs/book/index.html",
        ));
    }
    candidates.push(PathBuf::from("help_index.html"));
    candidates.push(PathBuf::from("docs").join("help").join("index.html"));
    candidates.push(PathBuf::from("docs").join("index.html"));
    candidates.push(PathBuf::from("docs").join("book").join("index.html"));
    candidates.push(PathBuf::from("docs").join("site").join("index.html"));
    candidates
        .into_iter()
        .find(|path| path.exists())
        .map(|path| path_to_file_url(&path))
}

pub fn valid_http_url(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        Some(trimmed.to_string())
    } else {
        None
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UserPreferences {
    pub schema_version: u32,
    pub language: Language,
    pub dark_mode: bool,
    pub high_contrast: bool,
    pub active_tab_idx: usize,
    pub presets: Vec<Preset>,
    pub active_conn: ConnectionType,
    pub serial_config: SerialConfig,
    /// Persisted UI fields; flattened so the on-disk JSON keeps the original
    /// flat key names. Transient `UiState` fields are skipped by serde.
    #[serde(flatten)]
    pub ui: UiState,
}

impl Default for UserPreferences {
    fn default() -> Self {
        Self {
            schema_version: 2,
            language: Language::Chinese,
            dark_mode: true,
            high_contrast: false,
            active_tab_idx: 0,
            presets: Preset::defaults(),
            active_conn: ConnectionType::Serial,
            serial_config: SerialConfig::default(),
            ui: UiState::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_triplet_parse_basic() {
        let v = parse_version_triplet("1.2.3").unwrap();
        assert_eq!(v.major, 1);
        assert_eq!(v.minor, 2);
        assert_eq!(v.patch, 3);
    }

    #[test]
    fn version_triplet_parse_v_prefix() {
        let v = parse_version_triplet("v10.20.30").unwrap();
        assert_eq!(v.major, 10);
    }

    #[test]
    fn version_triplet_parse_suffix() {
        let v = parse_version_triplet("1.0.0-beta").unwrap();
        assert_eq!(v.major, 1);
        assert_eq!(v.patch, 0);
    }

    #[test]
    fn version_triplet_invalid() {
        assert!(parse_version_triplet("not-a-version").is_none());
        assert!(parse_version_triplet("").is_none());
        assert!(parse_version_triplet("1.2").is_none());
    }

    #[test]
    fn valid_http_url_accepts() {
        assert!(valid_http_url("https://example.com").is_some());
        assert!(valid_http_url("http://localhost").is_some());
    }

    #[test]
    fn valid_http_url_rejects() {
        assert!(valid_http_url("ftp://x").is_none());
        assert!(valid_http_url("").is_none());
        assert!(valid_http_url("not a url").is_none());
    }

    #[test]
    fn parse_port_valid() {
        assert_eq!(parse_port("8080", "port").unwrap(), 8080);
    }

    #[test]
    fn parse_port_zero() {
        assert!(parse_port("0", "port").is_err());
    }

    #[test]
    fn parse_port_overflow() {
        assert!(parse_port("99999", "port").is_err());
    }

    #[test]
    fn user_preferences_default_schema() {
        let p = UserPreferences::default();
        assert_eq!(p.schema_version, 2);
    }

    #[test]
    fn user_preferences_serde_roundtrip() {
        let p = UserPreferences::default();
        let json = serde_json::to_string(&p).unwrap();
        let restored: UserPreferences = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.schema_version, p.schema_version);
        assert_eq!(restored.dark_mode, p.dark_mode);
    }

    #[test]
    fn legacy_flat_json_loads_into_ui_state() {
        let legacy = r#"{
            "schema_version": 1,
            "language": "English",
            "dark_mode": false,
            "high_contrast": true,
            "sidebar_expanded": false,
            "motion_level_idx": 3,
            "active_tab_idx": 2,
            "tcp_host": "10.0.0.9",
            "tcp_port_text": "1234",
            "display_mode": "Ascii",
            "ui_scale_percent": 250,
            "quick_cmd_1": "ping",
            "parser_auto_parse": false,
            "llm_api_key": "must-not-load"
        }"#;
        let prefs: UserPreferences = serde_json::from_str(legacy).unwrap();
        assert_eq!(prefs.schema_version, 1);
        assert_eq!(prefs.language, Language::English);
        assert!(!prefs.dark_mode);
        assert!(prefs.high_contrast);
        assert_eq!(prefs.active_tab_idx, 2);
        assert!(!prefs.ui.sidebar_expanded);
        assert_eq!(prefs.ui.motion_level_idx, 3);
        assert_eq!(prefs.ui.tcp_host, "10.0.0.9");
        assert_eq!(prefs.ui.tcp_port_text, "1234");
        assert_eq!(prefs.ui.display_mode, crate::app::DisplayMode::Ascii);
        assert_eq!(prefs.ui.ui_scale_percent, 250);
        assert_eq!(prefs.ui.quick_cmd_1, "ping");
        assert!(!prefs.ui.parser_auto_parse);
        // Skipped fields keep their defaults even if stale JSON contains them.
        assert!(prefs.ui.llm_api_key.is_empty());
        assert_eq!(prefs.ui.kp_text, "1.000");
    }

    #[test]
    fn flat_json_loads_directly_into_ui_state() {
        let ui: UiState = serde_json::from_str(
            r#"{
                "tcp_host": "10.0.0.5",
                "ui_scale_percent": 250,
                "display_mode": "Ascii",
                "auto_scroll": false,
                "llm_api_key": "stale"
            }"#,
        )
        .unwrap();
        assert_eq!(ui.tcp_host, "10.0.0.5");
        assert_eq!(ui.ui_scale_percent, 250);
        assert_eq!(ui.display_mode, crate::app::DisplayMode::Ascii);
        assert!(!ui.auto_scroll);
        assert_eq!(ui.motion_level_idx, 2);
        assert!(ui.llm_api_key.is_empty());
        assert_eq!(ui.kp_text, "1.000");
    }

    #[test]
    fn serialized_preferences_keep_flat_keys_and_skip_transient_fields() {
        let mut prefs = UserPreferences::default();
        prefs.ui.llm_api_key = "sk-secret".into();
        prefs.ui.kp_text = "9.999".into();
        prefs.ui.send_text = "secret payload".into();
        prefs.ui.parser_hex_input = "DE AD".into();
        prefs.ui.parser_last_auto_input = "deadbeef".into();
        prefs.ui.parser_last_auto_template_idx = 3;
        prefs.ui.nn_train_frame_counter = 42;
        prefs.ui.viz_add_channel_name = "temperature".into();
        prefs.ui.llm_last_response = "response body".into();
        prefs.ui.llm_loading = true;
        prefs.ui.modbus_slave_id_text = "9".into();

        let value = serde_json::to_value(&prefs).unwrap();
        let map = value.as_object().unwrap();
        let expected: std::collections::BTreeSet<&str> = [
            "schema_version",
            "language",
            "dark_mode",
            "high_contrast",
            "active_tab_idx",
            "presets",
            "active_conn",
            "serial_config",
            "sidebar_expanded",
            "motion_level_idx",
            "auto_newline",
            "auto_reconnect_enabled",
            "auto_reconnect_interval_ms",
            "quick_cmd_1",
            "quick_cmd_2",
            "quick_cmd_3",
            "send_hex",
            "auto_scroll",
            "send_with_newline",
            "newline_type",
            "repeat_send",
            "repeat_interval_ms",
            "display_mode",
            "parser_auto_parse",
            "can_id_text",
            "can_data_text",
            "can_extended",
            "can_fd",
            "packet_template_idx",
            "tcp_host",
            "tcp_port_text",
            "tcp_is_server",
            "udp_local_port_text",
            "udp_remote_host",
            "udp_remote_port_text",
            "can_bitrate_idx",
            "can_data_bitrate_idx",
            "can_sample_point_idx",
            "can_data_sample_point_idx",
            "can_sjw_idx",
            "can_data_sjw_idx",
            "usb_protocol_idx",
            "usb_speed_idx",
            "usb_vid_text",
            "usb_pid_text",
            "parser_enabled",
            "parser_template_idx",
            "packet_builder_tab",
            "analysis_protocol_idx",
            "analysis_filter_tx",
            "analysis_filter_rx",
            "analysis_filter_info",
            "llm_api_url",
            "llm_model_name",
            "llm_temperature_text",
            "ui_scale_percent",
            "prefs_autosave_interval_sec",
            "update_channel",
            "update_manifest_url",
            "update_check_timeout_ms",
        ]
        .into_iter()
        .collect();
        let actual: std::collections::BTreeSet<&str> = map.keys().map(String::as_str).collect();
        assert_eq!(actual, expected);

        let text = serde_json::to_string(&prefs).unwrap();
        for forbidden in [
            "\"ui\"",
            "llm_api_key",
            "sk-secret",
            "kp_text",
            "send_text",
            "secret payload",
            "parser_hex_input",
            "parser_last_auto_input",
            "parser_last_auto_template_idx",
            "nn_train_frame_counter",
            "viz_add_channel_name",
            "llm_last_response",
            "llm_loading",
            "modbus_slave_id_text",
        ] {
            assert!(
                !text.contains(forbidden),
                "serialized preferences must not contain {forbidden}"
            );
        }
    }

    #[test]
    fn ui_scale_250_roundtrips_through_preferences_json() {
        let mut prefs = UserPreferences::default();
        prefs.ui.ui_scale_percent = 250;
        let json = serde_json::to_string(&prefs).unwrap();
        let restored: UserPreferences = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.ui.ui_scale_percent, 250);
    }
}
