//! UI 临时状态：输入框、开关、下拉与仅用于界面交互的字段。
//!
//! 只有真正需要跨重启保留的字段才会被 `UserPreferences` 读写；
//! 其余字段属于每次启动重建的界面状态。

use super::DisplayMode;

pub struct UiState {
    // PID 文本框
    pub kp_text: String,
    pub ki_text: String,
    pub kd_text: String,
    pub setpoint_text: String,
    pub output_limit_text: String,
    pub integral_limit_text: String,
    pub preset_name: String,
    pub preset_desc: String,

    // 终端
    pub send_text: String,
    pub send_hex: bool,
    pub auto_scroll: bool,
    pub display_mode: DisplayMode,
    pub auto_newline: bool,
    pub send_with_newline: bool,
    pub newline_type: String,
    pub repeat_send: bool,
    pub repeat_interval_ms: u32,
    pub auto_reconnect_enabled: bool,
    pub auto_reconnect_interval_ms: u32,
    pub quick_cmd_1: String,
    pub quick_cmd_2: String,
    pub quick_cmd_3: String,

    // Modbus
    pub modbus_slave_id_text: String,
    pub modbus_start_addr_text: String,
    pub modbus_quantity_text: String,
    pub modbus_write_values_text: String,
    pub modbus_fn_idx: usize,

    // CANopen
    pub canopen_node_id_text: String,
    pub canopen_nmt_cmd_idx: usize,
    pub canopen_sdo_action_idx: usize,
    pub canopen_index_text: String,
    pub canopen_subidx_text: String,
    pub canopen_payload_text: String,
    pub canopen_pdo_cobid_text: String,
    pub canopen_pdo_data_text: String,
    pub canopen_heartbeat_ms_text: String,
    pub canopen_decode_input: String,

    // CANopen PDO decode / analyze
    pub canopen_pdo_decode_hex: String,
    pub canopen_analyze_cobid_text: String,
    pub canopen_analyze_data_text: String,

    // Multi-protocol CAN
    pub canopen_protocol_idx: usize, // 0=CAN 2.0, 1=CAN FD, 2=EtherCAT CoE
    pub canopen_fd_data_text: String,
    pub canopen_ecat_write: bool,
    pub canopen_ecat_analyze_hex: String,

    // CAN
    pub can_id_text: String,
    pub can_data_text: String,
    pub can_extended: bool,
    pub can_fd: bool,

    // Packet Builder
    pub packet_template_idx: usize,

    // Connections
    pub conn_type_idx: usize,
    pub serial_baud_idx: usize,

    // TCP/UDP
    pub tcp_host: String,
    pub tcp_port_text: String,
    pub tcp_is_server: bool,
    pub udp_local_port_text: String,
    pub udp_remote_host: String,
    pub udp_remote_port_text: String,

    // NN
    pub nn_learning_rate_text: String,
    pub nn_auto_train: bool,
    pub nn_train_frame_counter: u64,

    // CAN advanced parameters
    pub can_bitrate_idx: usize,
    pub can_data_bitrate_idx: usize,
    pub can_sample_point_idx: usize,
    pub can_data_sample_point_idx: usize,
    pub can_sjw_idx: usize,
    pub can_data_sjw_idx: usize,

    // USB protocol settings
    pub usb_protocol_idx: usize,
    pub usb_speed_idx: usize,
    pub usb_vid_text: String,
    pub usb_pid_text: String,

    // Packet parser state
    pub parser_enabled: bool,
    pub parser_template_idx: usize,
    pub parser_auto_parse: bool,
    pub parser_hex_input: String,
    pub parser_last_auto_input: String,
    pub parser_last_auto_template_idx: usize,
    pub packet_builder_tab: usize, // 0=Builder, 1=Parser

    // Protocol analysis filters
    pub analysis_protocol_idx: usize,
    pub analysis_filter_tx: bool,
    pub analysis_filter_rx: bool,
    pub analysis_filter_info: bool,
    pub analysis_query: String,

    // Data visualization settings
    pub viz_add_channel_name: String,
    pub viz_add_source_idx: usize,
    pub viz_add_type_idx: usize,
    pub viz_source_type: usize, // 0=RobotState, 1=PacketField
    pub viz_pkt_template_idx: usize,

    // LLM settings
    pub llm_api_url: String,
    pub llm_api_key: String,
    pub llm_model_name: String,
    pub llm_temperature_text: String,
    pub llm_last_response: String,
    pub llm_loading: bool,

    // Sidebar
    pub sidebar_expanded: bool,

    // Motion level: 0=Extreme, 1=Standard, 2=Native, 3=Optimized
    pub motion_level_idx: usize,

    // UI scale percentage
    pub ui_scale_percent: u32,

    // Preference autosave interval in seconds
    pub prefs_autosave_interval_sec: u32,

    // Update checks
    pub update_channel: String,
    pub update_manifest_url: String,
    pub update_check_timeout_ms: u32,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            kp_text: "1.000".into(),
            ki_text: "0.100".into(),
            kd_text: "0.010".into(),
            setpoint_text: "0.000".into(),
            output_limit_text: "100.0".into(),
            integral_limit_text: "100.0".into(),
            preset_name: String::new(),
            preset_desc: String::new(),
            send_text: String::new(),
            send_hex: false,
            auto_scroll: true,
            display_mode: DisplayMode::Hex,
            auto_newline: false,
            send_with_newline: true,
            newline_type: "\\r\\n".into(),
            repeat_send: false,
            repeat_interval_ms: 1000,
            auto_reconnect_enabled: false,
            auto_reconnect_interval_ms: 2000,
            quick_cmd_1: "status".into(),
            quick_cmd_2: "help".into(),
            quick_cmd_3: "reboot".into(),
            modbus_slave_id_text: "1".into(),
            modbus_start_addr_text: "0".into(),
            modbus_quantity_text: "10".into(),
            modbus_write_values_text: String::new(),
            modbus_fn_idx: 2,
            canopen_node_id_text: "1".into(),
            canopen_nmt_cmd_idx: 0,
            canopen_sdo_action_idx: 0,
            canopen_index_text: "0x1000".into(),
            canopen_subidx_text: "0x00".into(),
            canopen_payload_text: "11 22 33 44".into(),
            canopen_pdo_cobid_text: "0x181".into(),
            canopen_pdo_data_text: "01 02 03 04 05 06 07 08".into(),
            canopen_heartbeat_ms_text: "1000".into(),
            canopen_decode_input: "80 00 01 00 00 00 00 00".into(),
            canopen_pdo_decode_hex: String::new(),
            canopen_analyze_cobid_text: "0x605".into(),
            canopen_analyze_data_text: "40 00 10 01 00 00 00 00".into(),
            canopen_protocol_idx: 0,
            canopen_fd_data_text: String::new(),
            canopen_ecat_write: false,
            canopen_ecat_analyze_hex: String::new(),
            can_id_text: "0x100".into(),
            can_data_text: "00 01 02 03 04 05 06 07".into(),
            can_extended: false,
            can_fd: false,
            packet_template_idx: 0,
            conn_type_idx: 0,
            serial_baud_idx: 12,
            tcp_host: "127.0.0.1".into(),
            tcp_port_text: "8080".into(),
            tcp_is_server: false,
            udp_local_port_text: "9000".into(),
            udp_remote_host: "127.0.0.1".into(),
            udp_remote_port_text: "9001".into(),
            nn_learning_rate_text: "0.01".into(),
            nn_auto_train: false,
            nn_train_frame_counter: 0,
            can_bitrate_idx: 6,           // 500 kbps
            can_data_bitrate_idx: 2,      // 2 Mbps
            can_sample_point_idx: 4,      // 87.5%
            can_data_sample_point_idx: 0, // 75.0%
            can_sjw_idx: 0,
            can_data_sjw_idx: 0,
            usb_protocol_idx: 0,
            usb_speed_idx: 1,
            usb_vid_text: "0483".into(),
            usb_pid_text: "5740".into(),
            parser_enabled: false,
            parser_template_idx: 0,
            parser_auto_parse: true,
            parser_hex_input: String::new(),
            parser_last_auto_input: String::new(),
            parser_last_auto_template_idx: 0,
            packet_builder_tab: 0,
            analysis_protocol_idx: 0,
            analysis_filter_tx: true,
            analysis_filter_rx: true,
            analysis_filter_info: false,
            analysis_query: String::new(),
            viz_add_channel_name: String::new(),
            viz_add_source_idx: 0,
            viz_add_type_idx: 0,
            viz_source_type: 0,
            viz_pkt_template_idx: 0,
            llm_api_url: "https://api.openai.com/v1/chat/completions".into(),
            llm_api_key: String::new(),
            llm_model_name: "gpt-4o-mini".into(),
            llm_temperature_text: "0.3".into(),
            llm_last_response: String::new(),
            llm_loading: false,
            sidebar_expanded: true,
            motion_level_idx: 2,
            ui_scale_percent: 150,
            prefs_autosave_interval_sec: 3,
            update_channel: "stable-0.1".into(),
            update_manifest_url: String::new(),
            update_check_timeout_ms: 1500,
        }
    }
}
