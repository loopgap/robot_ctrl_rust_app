use robot_control_core::error::{AppError, AppResult};
use robot_control_core::simulation::{
    run_parameter_scan_with_progress, run_pmsm_foc_with_hooks, ScanPoint, SimulationConfig,
    SimulationRunResult,
};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;

const DEFAULT_SCAN_VALUES: &str = "60,100,140";

#[derive(Debug)]
pub struct SimulationLabState {
    pub config: SimulationConfig,
    pub duration_text: String,
    pub dt_us_text: String,
    pub speed_ref_text: String,
    pub load_torque_text: String,
    pub scan_param_idx: usize,
    pub scan_values_text: String,
    pub progress: f32,
    pub status: String,
    pub running: bool,
    pub result: Option<SimulationRunResult>,
    pub scan_results: Vec<ScanPoint>,
    result_rx: Option<Receiver<Result<SimulationRunResult, String>>>,
    scan_rx: Option<Receiver<Result<Vec<ScanPoint>, String>>>,
    progress_rx: Option<Receiver<f32>>,
    cancel_tx: Option<Sender<()>>,
}

/// UI-facing error text: keep validation messages verbatim (no
/// "Validation error:" prefix) so status lines read the same as before.
fn ui_err_text(e: AppError) -> String {
    match e {
        AppError::Validation(msg) => msg,
        other => other.to_string(),
    }
}

impl SimulationLabState {
    pub fn new() -> Self {
        let config = SimulationConfig::default();
        Self {
            duration_text: format!("{:.2}", config.duration_s),
            dt_us_text: format!("{:.0}", config.dt_ns as f64 / 1_000.0),
            speed_ref_text: format!("{:.1}", config.speed_ref),
            load_torque_text: format!("{:.2}", config.load_torque),
            config,
            scan_param_idx: 0,
            scan_values_text: DEFAULT_SCAN_VALUES.into(),
            progress: 0.0,
            status: "Ready".into(),
            running: false,
            result: None,
            scan_results: Vec::new(),
            result_rx: None,
            scan_rx: None,
            progress_rx: None,
            cancel_tx: None,
        }
    }

    pub fn scan_params() -> &'static [(&'static str, &'static str)] {
        &[
            ("speed", "Speed reference"),
            ("load", "Load torque"),
            ("kp_id", "Id proportional gain"),
            ("ki_id", "Id integral gain"),
            ("kp_iq", "Iq proportional gain"),
            ("ki_iq", "Iq integral gain"),
            ("spd_kp", "Speed proportional gain"),
            ("spd_ki", "Speed integral gain"),
        ]
    }

    pub fn selected_scan_param(&self) -> &'static str {
        Self::scan_params()
            .get(self.scan_param_idx)
            .map(|(key, _)| *key)
            .unwrap_or("speed")
    }

    pub fn sync_config_from_text(&mut self) -> AppResult<()> {
        let duration_s = parse_finite_positive(&self.duration_text, "duration_s")?;
        let dt_us = parse_finite(&self.dt_us_text, "dt_us")?;
        let speed_ref = parse_finite(&self.speed_ref_text, "speed_ref")?;
        let load_torque = parse_finite(&self.load_torque_text, "load_torque")?;
        let dt_ns = (dt_us * 1_000.0).round();
        // u64::MAX rounds up to 2^64 as f64.
        if !dt_ns.is_finite() || dt_ns >= u64::MAX as f64 {
            return Err("dt_us must resolve to a nanosecond step within u64 range".into());
        }
        let dt_ns = dt_ns as u64;
        if dt_ns == 0 {
            return Err("dt_us must resolve to a positive nanosecond step".into());
        }
        self.config.duration_s = duration_s;
        self.config.dt_ns = dt_ns;
        self.config.speed_ref = speed_ref;
        self.config.load_torque = load_torque;
        self.config.validate().map_err(ui_err_text)?;
        Ok(())
    }

    pub fn start_run(&mut self) -> AppResult<()> {
        if self.running {
            return Err("simulation is already running".into());
        }
        self.sync_config_from_text()?;
        let config = self.config.clone();
        let (result_tx, result_rx) = mpsc::channel();
        let (progress_tx, progress_rx) = mpsc::channel();
        let (cancel_tx, cancel_rx) = mpsc::channel();
        thread::Builder::new()
            .name("simulation-lab-run".into())
            .spawn(move || {
                let outcome = run_pmsm_foc_with_hooks(
                    &config,
                    || cancel_rx.try_recv().is_ok(),
                    |value| {
                        let _ = progress_tx.send(value.clamp(0.0, 1.0));
                    },
                );
                let _ = result_tx.send(outcome.map_err(ui_err_text));
            })
            .map_err(|err| format!("failed to spawn simulation worker: {err}"))?;

        self.progress = 0.0;
        self.status = "Running".into();
        self.running = true;
        self.result = None;
        self.result_rx = Some(result_rx);
        self.scan_rx = None;
        self.progress_rx = Some(progress_rx);
        self.cancel_tx = Some(cancel_tx);
        Ok(())
    }

    pub fn start_scan(&mut self) -> AppResult<()> {
        if self.running {
            return Err("simulation is already running".into());
        }
        self.sync_config_from_text()?;
        let values = parse_scan_values(&self.scan_values_text)?;
        let config = self.config.clone();
        let param = self.selected_scan_param().to_owned();
        let (scan_tx, scan_rx) = mpsc::channel();
        let (progress_tx, progress_rx) = mpsc::channel();
        thread::Builder::new()
            .name("simulation-lab-scan".into())
            .spawn(move || {
                let outcome = run_parameter_scan_with_progress(&config, &param, &values, |value| {
                    let _ = progress_tx.send(value);
                });
                let _ = scan_tx.send(outcome.map_err(ui_err_text));
            })
            .map_err(|err| format!("failed to spawn scan worker: {err}"))?;

        self.progress = 0.0;
        self.status = "Scanning".into();
        self.running = true;
        self.scan_results.clear();
        self.result_rx = None;
        self.scan_rx = Some(scan_rx);
        self.progress_rx = Some(progress_rx);
        self.cancel_tx = None;
        Ok(())
    }

    pub fn cancel(&mut self) {
        if let Some(tx) = self.cancel_tx.take() {
            let _ = tx.send(());
            self.status = "Cancellation requested".into();
        }
    }

    pub fn can_cancel(&self) -> bool {
        self.cancel_tx.is_some()
    }

    pub fn poll(&mut self) {
        if let Some(rx) = self.result_rx.take() {
            match rx.try_recv() {
                Ok(Ok(result)) => {
                    self.running = false;
                    self.status = if result.metrics.cancelled {
                        "Cancelled".into()
                    } else {
                        "Completed".into()
                    };
                    self.result = Some(result);
                    self.cancel_tx = None;
                }
                Ok(Err(err)) => {
                    self.running = false;
                    self.status = format!("Failed: {err}");
                    self.cancel_tx = None;
                }
                Err(TryRecvError::Empty) => {
                    self.result_rx = Some(rx);
                }
                Err(TryRecvError::Disconnected) => {
                    self.running = false;
                    self.status = "Simulation worker disconnected".into();
                    self.cancel_tx = None;
                }
            }
        }

        if let Some(rx) = self.scan_rx.take() {
            match rx.try_recv() {
                Ok(Ok(points)) => {
                    self.running = false;
                    self.status = "Scan completed".into();
                    self.scan_results = points;
                }
                Ok(Err(err)) => {
                    self.running = false;
                    self.status = format!("Scan failed: {err}");
                }
                Err(TryRecvError::Empty) => {
                    self.scan_rx = Some(rx);
                }
                Err(TryRecvError::Disconnected) => {
                    self.running = false;
                    self.status = "Scan worker disconnected".into();
                }
            }
        }

        // Both workers send their final progress before the result, even on cancellation.
        if let Some(rx) = &self.progress_rx {
            if let Some(value) = rx.try_iter().last() {
                self.progress = value.clamp(0.0, 1.0);
            }
            if !self.running {
                self.progress_rx = None;
            }
        }
    }

    pub fn export_csv_text(&self) -> String {
        self.result
            .as_ref()
            .map(SimulationRunResult::to_csv)
            .unwrap_or_default()
    }

    pub fn export_json_text(&self) -> String {
        self.result
            .as_ref()
            .and_then(|result| result.to_json().ok())
            .unwrap_or_default()
    }
}

impl Default for SimulationLabState {
    fn default() -> Self {
        Self::new()
    }
}

fn parse_finite(text: &str, name: &str) -> Result<f64, String> {
    let value: f64 = text
        .trim()
        .parse()
        .map_err(|_| format!("{name} must be a finite number"))?;
    if value.is_finite() {
        Ok(value)
    } else {
        Err(format!("{name} must be finite"))
    }
}

fn parse_finite_positive(text: &str, name: &str) -> Result<f64, String> {
    let value = parse_finite(text, name)?;
    if value > 0.0 {
        Ok(value)
    } else {
        Err(format!("{name} must be positive"))
    }
}

fn parse_scan_values(text: &str) -> Result<Vec<f64>, String> {
    let values: Result<Vec<_>, _> = text
        .split([',', ';', ' ', '\n', '\t'])
        .filter(|part| !part.trim().is_empty())
        .map(|part| parse_finite(part, "scan value"))
        .collect();
    let values = values?;
    if values.is_empty() {
        Err("scan values must not be empty".into())
    } else if values.len() > 32 {
        Err("scan values are capped at 32 points".into())
    } else {
        Ok(values)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_config_parses_ui_fields() {
        let mut state = SimulationLabState::new();
        state.duration_text = "0.25".into();
        state.dt_us_text = "100".into();
        state.speed_ref_text = "80".into();
        state.load_torque_text = "0.2".into();

        state.sync_config_from_text().unwrap();

        assert_eq!(state.config.dt_ns, 100_000);
        assert_eq!(state.config.duration_s, 0.25);
        assert_eq!(state.config.speed_ref, 80.0);
        assert_eq!(state.config.load_torque, 0.2);
    }

    #[test]
    fn scan_values_reject_empty_and_non_finite_inputs() {
        assert!(parse_scan_values("").is_err());
        assert!(parse_scan_values("1,NaN").is_err());
        assert_eq!(parse_scan_values("1, 2; 3").unwrap(), vec![1.0, 2.0, 3.0]);
    }

    #[test]
    fn sync_config_rejects_zero_dt() {
        let mut state = SimulationLabState::new();
        state.dt_us_text = "0.0001".into(); // rounds to 0 ns
        assert!(state.sync_config_from_text().is_err());
    }

    #[test]
    fn sync_config_rejects_unrepresentable_dt() {
        let mut state = SimulationLabState::new();
        let original_dt_ns = state.config.dt_ns;
        for text in ["1e308", "18446744073709552"] {
            state.dt_us_text = text.into();
            let error = state.sync_config_from_text().unwrap_err();
            assert!(error.to_string().contains("dt_us"), "{text}: {error}");
            assert_eq!(state.config.dt_ns, original_dt_ns);
        }
    }

    #[test]
    fn sync_config_accepts_dt_just_below_u64_limit() {
        let mut state = SimulationLabState::new();
        state.dt_us_text = "18446744073709548".into();
        state.sync_config_from_text().unwrap();
        assert_eq!(state.config.dt_ns, 18_446_744_073_709_547_520);
    }

    #[test]
    fn sync_config_rejects_negative_duration() {
        let mut state = SimulationLabState::new();
        state.duration_text = "-1.0".into();
        assert!(state.sync_config_from_text().is_err());
    }

    #[test]
    fn sync_config_rejects_infinite_values() {
        let mut state = SimulationLabState::new();
        state.speed_ref_text = "inf".into();
        assert!(state.sync_config_from_text().is_err());

        state.speed_ref_text = "100.0".into();
        state.duration_text = "NaN".into();
        assert!(state.sync_config_from_text().is_err());
    }

    #[test]
    fn parse_finite_positive_rejects_zero() {
        assert!(parse_finite_positive("0", "test").is_err());
        assert!(parse_finite_positive("-1", "test").is_err());
        assert_eq!(parse_finite_positive("1.5", "test").unwrap(), 1.5);
    }

    #[test]
    fn parse_finite_rejects_non_numeric() {
        assert!(parse_finite("abc", "test").is_err());
        assert!(parse_finite("", "test").is_err());
        assert!(parse_finite("12.34.56", "test").is_err());
    }

    #[test]
    fn parse_scan_values_delimiter_variants() {
        assert_eq!(parse_scan_values("1,2,3").unwrap(), vec![1.0, 2.0, 3.0]);
        assert_eq!(parse_scan_values("1;2;3").unwrap(), vec![1.0, 2.0, 3.0]);
        assert_eq!(parse_scan_values("1 2 3").unwrap(), vec![1.0, 2.0, 3.0]);
        assert_eq!(parse_scan_values("1\n2\n3").unwrap(), vec![1.0, 2.0, 3.0]);
        assert_eq!(parse_scan_values("1\t2\t3").unwrap(), vec![1.0, 2.0, 3.0]);
        assert_eq!(
            parse_scan_values("1, 2; 3 4").unwrap(),
            vec![1.0, 2.0, 3.0, 4.0]
        );
    }

    #[test]
    fn parse_scan_values_rejects_too_many() {
        let many: String = (0..33)
            .map(|i| format!("{}", i))
            .collect::<Vec<_>>()
            .join(",");
        assert!(parse_scan_values(&many).is_err());
    }

    #[test]
    fn parse_scan_values_accepts_max_32() {
        let max: String = (0..32)
            .map(|i| format!("{}", i))
            .collect::<Vec<_>>()
            .join(",");
        assert_eq!(parse_scan_values(&max).unwrap().len(), 32);
    }

    #[test]
    fn new_state_defaults() {
        let state = SimulationLabState::new();
        assert!(!state.running);
        assert!(state.result.is_none());
        assert!(state.scan_results.is_empty());
        assert_eq!(state.progress, 0.0);
        assert_eq!(state.status, "Ready");
        assert_eq!(state.scan_param_idx, 0);
        assert!(state.result_rx.is_none());
        assert!(state.scan_rx.is_none());
        assert!(state.progress_rx.is_none());
        assert!(state.cancel_tx.is_none());
    }

    #[test]
    fn scan_params_count() {
        assert_eq!(SimulationLabState::scan_params().len(), 8);
    }

    #[test]
    fn selected_scan_param_default() {
        let state = SimulationLabState::new();
        assert_eq!(state.selected_scan_param(), "speed");
    }

    #[test]
    fn selected_scan_param_index_bounds() {
        let mut state = SimulationLabState::new();
        state.scan_param_idx = 7; // last valid
        assert_eq!(state.selected_scan_param(), "spd_ki");

        state.scan_param_idx = 999; // out of bounds
        assert_eq!(state.selected_scan_param(), "speed"); // fallback
    }

    #[test]
    fn start_run_rejects_double_start() {
        let mut state = SimulationLabState::new();
        state.running = true;
        assert!(state.start_run().is_err());
    }

    #[test]
    fn cancel_without_run_is_noop() {
        let mut state = SimulationLabState::new();
        state.cancel(); // should not panic
        assert!(!state.can_cancel());
    }

    #[test]
    fn can_cancel_reflects_state() {
        let mut state = SimulationLabState::new();
        assert!(!state.can_cancel());
        // After start_run, cancel_tx would be set (but we'd need a real sim)
        // Test the property: can_cancel is true iff cancel_tx is Some
        let (tx, _rx) = std::sync::mpsc::channel();
        state.cancel_tx = Some(tx);
        assert!(state.can_cancel());
    }
    #[test]
    fn export_csv_text_empty_when_no_result() {
        let state = SimulationLabState::new();
        assert!(state.export_csv_text().is_empty());
    }

    #[test]
    fn export_json_text_empty_when_no_result() {
        let state = SimulationLabState::new();
        assert!(state.export_json_text().is_empty());
    }
    #[test]
    fn poll_does_not_panic_on_idle() {
        let mut state = SimulationLabState::new();
        state.poll(); // Should not panic when idle
        assert!(!state.running);
    }

    #[test]
    fn poll_preserves_partial_progress_on_cancellation() {
        let mut state = SimulationLabState::new();
        let (result_tx, result_rx) = mpsc::channel();
        let (progress_tx, progress_rx) = mpsc::channel();
        state.running = true;
        state.result_rx = Some(result_rx);
        state.progress_rx = Some(progress_rx);
        let mut remaining = 1;
        let result = run_pmsm_foc_with_hooks(
            &state.config,
            || {
                remaining -= 1;
                remaining < 0
            },
            |value| progress_tx.send(value).unwrap(),
        )
        .unwrap();
        result_tx.send(Ok(result)).unwrap();

        state.poll();
        assert_eq!(state.status, "Cancelled");
        assert_eq!(
            state.progress,
            1.0 / state.config.total_steps().unwrap() as f32
        );
        assert!(state.progress_rx.is_none());
    }

    #[test]
    fn polling_a_scan_does_not_advance_progress() {
        let mut state = SimulationLabState::new();
        let (_tx, rx) = mpsc::channel();
        state.scan_rx = Some(rx);
        state.running = true;
        state.progress = 0.5;
        state.poll();
        assert_eq!(state.progress, 0.5);
    }

    #[test]
    fn starting_a_run_discards_previous_result_and_channels() {
        let mut state = SimulationLabState::new();
        state.duration_text = "0.000001".into();
        state.result = Some(run_pmsm_foc_with_hooks(&state.config, || true, |_| {}).unwrap());
        let (stale_tx, stale_rx) = mpsc::channel();
        let (stale_progress_tx, stale_progress_rx) = mpsc::channel();
        state.result_rx = Some(stale_rx);
        state.progress_rx = Some(stale_progress_rx);
        state.progress = 1.0;

        state.start_run().unwrap();

        assert!(state.result.is_none());
        assert!(state.export_csv_text().is_empty());
        assert_eq!(state.progress, 0.0);
        assert!(stale_tx.send(Err("stale result".into())).is_err());
        assert!(stale_progress_tx.send(1.0).is_err());
    }

    #[test]
    fn starting_a_scan_discards_previous_points_and_channels() {
        let mut state = SimulationLabState::new();
        state.duration_text = "0.000001".into();
        state.scan_results.push(ScanPoint {
            param_name: "speed".into(),
            param_value: 1.0,
            final_speed: 1.0,
            speed_error_pct: 0.0,
            peak_torque: 0.0,
            settled: true,
        });
        let (stale_tx, stale_rx) = mpsc::channel();
        state.scan_rx = Some(stale_rx);
        state.progress = 1.0;

        state.start_scan().unwrap();

        assert!(state.scan_results.is_empty());
        assert_eq!(state.progress, 0.0);
        assert!(stale_tx.send(Ok(Vec::new())).is_err());
    }

    #[test]
    fn parse_finite_valid() {
        assert!((parse_finite("3.25", "test").unwrap() - 3.25).abs() < 0.01);
        assert!((parse_finite("-1.0", "test").unwrap() - (-1.0)).abs() < 0.01);
        assert!((parse_finite("0", "test").unwrap()).abs() < 0.01);
    }

    #[test]
    fn parse_finite_invalid() {
        assert!(parse_finite("abc", "test").is_err());
        assert!(parse_finite("inf", "test").is_err());
        assert!(parse_finite("nan", "test").is_err());
    }

    #[test]
    fn parse_finite_whitespace() {
        assert!((parse_finite("  42.0  ", "test").unwrap() - 42.0).abs() < 0.01);
    }

    #[test]
    fn parse_finite_positive_valid() {
        assert!((parse_finite_positive("1.0", "test").unwrap() - 1.0).abs() < 0.01);
    }

    #[test]
    fn parse_finite_positive_rejects_negative() {
        assert!(parse_finite_positive("-1.0", "test").is_err());
    }

    #[test]
    fn parse_finite_positive_rejects_zero_v2() {
        assert!(parse_finite_positive("0.0", "test").is_err());
    }
    #[test]
    fn start_scan_rejects_when_running() {
        let mut state = SimulationLabState::new();
        state.running = true;
        let result = state.start_scan();
        assert!(result.is_err());
    }
    #[test]
    fn selected_scan_param_returns_string() {
        let state = SimulationLabState::new();
        let param = state.selected_scan_param();
        assert!(!param.is_empty());
    }

    #[test]
    fn sync_config_from_text_valid_default() {
        let mut state = SimulationLabState::new();
        // Default config_text should be valid JSON
        let result = state.sync_config_from_text();
        assert!(
            result.is_ok(),
            "Default config should parse: {:?}",
            result.err()
        );
    }
}
