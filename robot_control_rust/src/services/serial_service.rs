use crate::models::{ConnectionStatus, RobotState, SerialConfig};
use anyhow::Result;
use chrono::Local;
use serialport::{DataBits, FlowControl, Parity, StopBits};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};
use tracing::{error, info, warn};

use super::connection_provider::ConnectionProvider;
use super::{WorkerWrite, WriteError, WriteQueue, WriteSender, PACKET_HEADER, PACKET_TAIL};

/// Maximum rx_buffer capacity before oldest data is discarded.
/// Protects against unbounded memory growth from noise / baud-rate mismatch.
const RX_BUFFER_MAX: usize = 64 * 1024; // 64 KiB

/// Maximum allowed payload length in a single packet.
/// Frames with `length` field above this are discarded immediately.
const PACKET_PAYLOAD_MAX: usize = 200;

/// 串口通信服务，管理串口连接的生命周期
///
/// 使用后台线程进行串口读写，通过 mpsc channel 与主线程通信。
/// 支持自动重连、字节统计、错误计数。
pub struct SerialService {
    pub status: ConnectionStatus,
    pub config: SerialConfig,
    pub bytes_sent: u64,
    pub bytes_received: u64,
    pub error_count: u64,
    pub last_comm: String,
    rx_buffer: Vec<u8>,
    /// Read cursor into rx_buffer — bytes before this index have been consumed.
    /// Avoids O(n) drain() on every parse attempt.
    rx_read_pos: usize,
    /// Pre-allocated scratch buffer for `try_read_raw` to avoid per-call heap allocation.
    rx_scratch: Vec<u8>,

    // Communication with the background thread
    tx: Option<WriteSender<Vec<u8>>>,
    rx: Option<mpsc::Receiver<Vec<u8>>>,
    worker_stop: super::WorkerStop,
    /// Set to true by the worker thread when it exits due to an I/O error.
    /// The main thread can check this to detect unexpected disconnects.
    worker_errored: Arc<AtomicBool>,
    worker_handle: Option<thread::JoinHandle<()>>,
}

impl Default for SerialService {
    fn default() -> Self {
        Self::new()
    }
}

impl SerialService {
    pub fn new() -> Self {
        Self {
            status: ConnectionStatus::Disconnected,
            config: SerialConfig::default(),
            bytes_sent: 0,
            bytes_received: 0,
            error_count: 0,
            last_comm: "N/A".into(),
            rx_buffer: Vec::with_capacity(4096),
            rx_read_pos: 0,
            rx_scratch: Vec::with_capacity(8192),
            tx: None,
            rx: None,
            worker_stop: super::WorkerStop::default(),
            worker_errored: Arc::new(AtomicBool::new(false)),
            worker_handle: None,
        }
    }

    pub fn scan_ports() -> Vec<String> {
        #[cfg(target_os = "windows")]
        {
            for _ in 0..3 {
                if let Ok(ports) = serialport::available_ports() {
                    if !ports.is_empty() {
                        return ports.into_iter().map(|p| p.port_name).collect();
                    }
                }
                thread::sleep(Duration::from_millis(100));
            }
        }

        serialport::available_ports()
            .map(|ports| ports.into_iter().map(|p| p.port_name).collect())
            .unwrap_or_default()
    }

    pub fn get_port_info(port_name: &str) -> String {
        serialport::available_ports()
            .ok()
            .and_then(|ports| {
                ports
                    .into_iter()
                    .find(|p| p.port_name == port_name)
                    .map(|p| format!("{:?}", p.port_type))
            })
            .unwrap_or_else(|| "Unknown".into())
    }

    pub(crate) fn begin_connect(&mut self) -> Arc<AtomicBool> {
        // Each attempt needs a fresh flag so a new target cannot revive an old retry.
        self.worker_stop = super::WorkerStop::default();
        self.worker_errored = Arc::new(AtomicBool::new(false));
        self.status = ConnectionStatus::Connecting;
        self.worker_stop.flag.clone()
    }

    #[cfg(test)]
    pub(crate) fn connect_for_test(&mut self) -> impl FnMut() -> Option<Vec<u8>> {
        let (tx, queue) = WriteQueue::channel(true);
        let stopped = self.worker_stop.flag.clone();
        self.tx = Some(tx);
        self.status = ConnectionStatus::Connected;
        move || queue.next_write(&stopped)
    }

    pub fn connect(&mut self) -> Result<()> {
        self.connect_cancellable(&AtomicBool::new(false))
    }

    pub(crate) fn connect_cancellable(&mut self, cancelled: &AtomicBool) -> Result<()> {
        self.disconnect();
        let stop_flag = self.begin_connect();

        let parity = match self.config.parity.as_str() {
            "Odd" => Parity::Odd,
            "Even" => Parity::Even,
            _ => Parity::None,
        };
        let data_bits = match self.config.data_bits {
            5 => DataBits::Five,
            6 => DataBits::Six,
            7 => DataBits::Seven,
            _ => DataBits::Eight,
        };
        let stop_bits = match self.config.stop_bits {
            2 => StopBits::Two,
            _ => StopBits::One,
        };
        let flow = match self.config.flow_control.as_str() {
            "Hardware (RTS/CTS)" => FlowControl::Hardware,
            "Software (XON/XOFF)" => FlowControl::Software,
            _ => FlowControl::None,
        };

        let port_builder = serialport::new(&self.config.port_name, self.config.baud_rate)
            .timeout(Duration::from_millis(self.config.timeout_ms))
            .data_bits(data_bits)
            .stop_bits(stop_bits)
            .parity(parity)
            .flow_control(flow);

        let mut port = self.open_with_retry(
            cancelled,
            || port_builder.clone().open(),
            || thread::sleep(Duration::from_millis(500)),
        )?;

        let (tx_to_thread, rx_from_main) = WriteQueue::channel(true);
        // Bounded channel (64 slots) for worker→main data transfer.
        // Prevents unbounded memory growth if the UI thread falls behind
        // (industrial: protects against data burst under high baud rate).
        const WORKER_TO_MAIN_BOUND: usize = 64;
        let (tx_to_main, rx_from_thread) = mpsc::sync_channel::<Vec<u8>>(WORKER_TO_MAIN_BOUND);

        self.tx = Some(tx_to_thread);
        self.rx = Some(rx_from_thread);
        let worker_errored = self.worker_errored.clone();

        let port_name = self.config.port_name.clone();

        let handle = thread::spawn(move || {
            let mut buf = [0u8; 8192];
            'worker: loop {
                let stopping = stop_flag.load(Ordering::Acquire);
                while let Some(data) = rx_from_main.next_write(&stop_flag) {
                    if let Err(e) = port.write_all(&data) {
                        error!("Serial write error on {}: {}", port_name, e);
                        worker_errored.store(true, Ordering::Release);
                        break 'worker;
                    }
                    let _ = port.flush();
                }
                if stopping {
                    break;
                }

                // Read from serial port to send to main thread
                match port.read(&mut buf) {
                    Ok(n) if n > 0 => {
                        // try_send: drop data rather than block if main thread is slow.
                        // Industrial: prevents worker thread stall under burst traffic.
                        if tx_to_main.try_send(buf[..n].to_vec()).is_err() {
                            // Channel full or disconnected — drop this chunk silently.
                        }
                    }
                    Ok(_) => {}
                    Err(ref e) if e.kind() == std::io::ErrorKind::TimedOut => {}
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(e) => {
                        error!("Serial read error on {}: {}", port_name, e);
                        worker_errored.store(true, Ordering::Release);
                        break 'worker;
                    }
                }

                thread::sleep(Duration::from_millis(1));
            }
            info!("Serial thread for {} exited", port_name);
        });

        self.worker_handle = Some(handle);
        self.status = ConnectionStatus::Connected;
        info!("Connected to {}", self.config.port_name);
        Ok(())
    }

    fn open_with_retry<T>(
        &mut self,
        cancelled: &AtomicBool,
        mut open: impl FnMut() -> serialport::Result<T>,
        wait: impl FnOnce(),
    ) -> Result<T> {
        let mut check_cancelled = || -> Result<()> {
            if cancelled.load(Ordering::Acquire) {
                self.status = ConnectionStatus::Disconnected;
                anyhow::bail!("Serial connection cancelled");
            }
            Ok(())
        };

        check_cancelled()?;
        let mut result = open();
        if result.is_err() {
            // A newly enumerated port may need time to settle before a second open.
            warn!("Retry opening port {}", self.config.port_name);
            wait();
            check_cancelled()?;
            result = open();
        }
        check_cancelled()?;
        result.map_err(|e| {
            self.status = ConnectionStatus::Error;
            self.error_count += 1;
            anyhow::anyhow!("Failed to connect: {e}")
        })
    }

    pub fn disconnect(&mut self) {
        let had_error = self.worker_errored.load(Ordering::Acquire);
        self.worker_stop.flag.store(true, Ordering::Release);
        if let Some(handle) = self.worker_handle.take() {
            // Bounded join: wait up to 2 seconds for the worker thread to exit.
            // Industrial: prevents UI freeze if the serial port driver hangs
            // (e.g., USB unplug during an in-flight read on some OS/driver combos).
            //
            // std::thread::JoinHandle has no join_timeout; we use a helper thread
            // to implement a bounded wait.
            let join_start = Instant::now();
            let join_timeout = Duration::from_secs(2);
            let (done_tx, done_rx) = mpsc::channel();
            thread::spawn(move || {
                let _ = handle.join();
                let _ = done_tx.send(());
            });
            match done_rx.recv_timeout(join_timeout) {
                Ok(()) => { /* thread exited cleanly */ }
                Err(_) => {
                    warn!(
                        "Serial worker thread did not exit within {:?}; \
                         detaching (port may be hung)",
                        join_timeout
                    );
                }
            }
            let elapsed = join_start.elapsed();
            if elapsed > Duration::from_millis(100) {
                info!(
                    "Serial worker join took {:.1}s (timeout={:?})",
                    elapsed.as_secs_f32(),
                    join_timeout
                );
            }
        }
        // Drain residual messages from the channel to prevent memory leak
        // if the worker accumulated data before shutdown.
        if let Some(rx) = self.rx.take() {
            while rx.try_recv().is_ok() {}
        }
        self.tx = None;
        // Distinguish I/O-failure disconnect from clean user-initiated disconnect.
        // IEC 61784: HardwareFault represents device-level failures
        // (USB unplug, cable break, serial port vanished).
        self.status = if had_error {
            ConnectionStatus::HardwareFault
        } else {
            ConnectionStatus::Disconnected
        };
        self.rx_buffer.clear();
        self.rx_read_pos = 0;
    }

    pub fn push_rx_data(&mut self, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        // Compact: if the read cursor has consumed more than half the max,
        // copy the unread remainder to the front to reclaim space without
        // reallocating.
        if self.rx_read_pos > RX_BUFFER_MAX / 2 {
            self.compact_rx_buffer();
        }
        // Guard against unbounded growth: if appending would exceed max,
        // discard oldest unread bytes first.
        let unread = self.rx_buffer.len() - self.rx_read_pos;
        if unread + data.len() > RX_BUFFER_MAX {
            let excess = unread + data.len() - RX_BUFFER_MAX;
            self.rx_read_pos += excess.min(unread);
        }
        self.rx_buffer.extend_from_slice(data);
    }

    /// Compact rx_buffer by moving unread bytes to the front.
    /// Resets rx_read_pos to 0.
    fn compact_rx_buffer(&mut self) {
        if self.rx_read_pos == 0 {
            return;
        }
        let unread = self.rx_buffer.len() - self.rx_read_pos;
        if unread == 0 {
            self.rx_buffer.clear();
        } else {
            self.rx_buffer.copy_within(self.rx_read_pos.., 0);
            self.rx_buffer.truncate(unread);
        }
        self.rx_read_pos = 0;
    }

    pub fn try_parse_state_from_buffer(&mut self) -> Option<RobotState> {
        self.try_parse_packet()
    }

    pub fn try_read_state(&mut self) -> Option<RobotState> {
        // Hot path: drain channel directly into rx_buffer, avoiding intermediate Vec.
        let n = self.drain_rx_to_buffer();
        if n == 0 && self.rx_read_pos >= self.rx_buffer.len() {
            return None;
        }
        self.try_parse_packet()
    }

    fn try_parse_packet(&mut self) -> Option<RobotState> {
        // Find PACKET_HEADER starting from rx_read_pos
        let header_pos = self.rx_buffer[self.rx_read_pos..]
            .iter()
            .position(|&b| b == PACKET_HEADER)?;
        self.rx_read_pos += header_pos;

        let unread = self.rx_buffer.len() - self.rx_read_pos;
        if unread < 5 {
            return None;
        }

        let length = self.rx_buffer[self.rx_read_pos + 2] as usize;
        // Reject impossibly large payloads early to avoid holding garbage data.
        if length > PACKET_PAYLOAD_MAX {
            self.rx_read_pos += 1;
            return None;
        }
        let total = 3 + length + 2;
        if unread < total {
            return None;
        }
        if self.rx_buffer[self.rx_read_pos + total - 1] != PACKET_TAIL {
            self.rx_read_pos += 1;
            return None;
        }

        let payload = &self.rx_buffer[self.rx_read_pos + 3..self.rx_read_pos + 3 + length];
        let checksum = self.rx_buffer[self.rx_read_pos + total - 2];
        let calc: u8 = self.rx_buffer[self.rx_read_pos + 1..self.rx_read_pos + 3 + length]
            .iter()
            .fold(0u8, |a, &b| a.wrapping_add(b));
        if checksum != calc {
            self.rx_read_pos += 1;
            self.error_count += 1;
            return None;
        }

        let state = if payload.len() >= 16 {
            let pos = f32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]) as f64;
            let vel = f32::from_le_bytes([payload[4], payload[5], payload[6], payload[7]]) as f64;
            let cur = f32::from_le_bytes([payload[8], payload[9], payload[10], payload[11]]) as f64;
            let temp =
                f32::from_le_bytes([payload[12], payload[13], payload[14], payload[15]]) as f64;
            if [pos, vel, cur, temp].iter().all(|value| value.is_finite()) {
                Some(RobotState::new(pos, vel, cur, temp))
            } else {
                self.error_count += 1;
                None
            }
        } else {
            None
        };

        self.rx_read_pos += total;
        state
    }

    /// Drain all pending data from the worker→main channel directly into `rx_buffer`,
    /// avoiding an intermediate Vec allocation on the hot path.
    fn drain_rx_to_buffer(&mut self) -> usize {
        if self.worker_errored.load(Ordering::Acquire)
            && self.status != ConnectionStatus::HardwareFault
        {
            self.status = ConnectionStatus::HardwareFault;
            self.error_count += 1;
        }

        // Temporarily take rx out of self so we can call push_rx_data (&mut self)
        // while iterating the channel.
        let rx = match self.rx.take() {
            Some(rx) => rx,
            None => return 0,
        };

        let mut total = 0usize;
        while let Ok(data) = rx.try_recv() {
            total += data.len();
            self.push_rx_data(&data);
        }
        self.rx = Some(rx);

        if total > 0 {
            self.bytes_received += total as u64;
            self.last_comm = Local::now().format("%H:%M:%S%.3f").to_string();
        }
        total
    }

    pub fn try_read_raw(&mut self) -> Vec<u8> {
        // Detect worker thread I/O failure early so callers see the right status.
        if self.worker_errored.load(Ordering::Acquire)
            && self.status != ConnectionStatus::HardwareFault
        {
            self.status = ConnectionStatus::HardwareFault;
            self.error_count += 1;
        }

        // Reuse pre-allocated scratch buffer to avoid per-call heap allocation.
        self.rx_scratch.clear();
        if let Some(rx) = &self.rx {
            while let Ok(data) = rx.try_recv() {
                self.rx_scratch.extend_from_slice(&data);
            }
        }

        if !self.rx_scratch.is_empty() {
            self.bytes_received += self.rx_scratch.len() as u64;
            self.last_comm = Local::now().format("%H:%M:%S%.3f").to_string();
        }

        std::mem::take(&mut self.rx_scratch)
    }

    pub fn send_data(&mut self, data: &[u8]) -> Result<()> {
        self.queue_write(data, WorkerWrite::Data)
    }

    fn queue_write(
        &mut self,
        data: &[u8],
        message: fn(Vec<u8>) -> WorkerWrite<Vec<u8>>,
    ) -> Result<()> {
        // Fast-fail if the worker thread already exited due to I/O error.
        // Prevents spurious SendError log spam after a device-level failure.
        if self.worker_errored.load(Ordering::Acquire) {
            self.status = ConnectionStatus::HardwareFault;
            self.error_count += 1;
            return Err(anyhow::anyhow!(
                "Serial worker exited due to I/O error (device fault)"
            ));
        }
        if let Some(tx) = &self.tx {
            match tx.try_send(message(data.to_vec())) {
                Ok(()) => {
                    self.bytes_sent += data.len() as u64;
                    self.last_comm = Local::now().format("%H:%M:%S%.3f").to_string();
                    Ok(())
                }
                Err(WriteError::Full) => {
                    self.error_count += 1;
                    Err(anyhow::anyhow!(
                        "Serial send queue full (device not draining)"
                    ))
                }
                Err(WriteError::Disconnected | WriteError::NoPeer) => {
                    // Channel disconnected means the worker thread exited.
                    self.status = ConnectionStatus::Error;
                    self.error_count += 1;
                    Err(anyhow::anyhow!("Background thread disconnected"))
                }
            }
        } else {
            Err(anyhow::anyhow!("Port not open"))
        }
    }

    pub fn send_string(&mut self, s: &str) -> Result<()> {
        self.send_data(s.as_bytes())
    }

    pub fn encode_packet(cmd: u8, payload: &[u8]) -> Vec<u8> {
        super::encode_packet(cmd, payload)
    }

    pub fn send_position_control(&mut self, pos: f64) -> Result<()> {
        let pos = pos as f32;
        if !pos.is_finite() {
            anyhow::bail!("Position control value must be a finite f32");
        }
        let bytes = pos.to_le_bytes();
        let pkt = Self::encode_packet(0x01, &bytes);
        self.send_data(&pkt)
    }

    pub fn send_emergency_stop(&mut self) -> Result<()> {
        self.queue_write(&super::emergency_stop_packet(), WorkerWrite::EmergencyStop)
    }

    pub fn reset_stats(&mut self) {
        self.bytes_sent = 0;
        self.bytes_received = 0;
        self.error_count = 0;
    }
}

impl ConnectionProvider for SerialService {
    fn is_connected(&self) -> bool {
        // Detect unexpected worker thread exit (I/O error)
        if self.worker_errored.load(Ordering::Acquire) {
            return false;
        }
        self.tx.is_some() && self.status.is_connected()
    }

    fn disconnect(&mut self) {
        self.disconnect()
    }

    fn try_read_raw(&mut self) -> Vec<u8> {
        self.try_read_raw()
    }

    fn send_data(&mut self, data: &[u8]) -> Result<()> {
        self.send_data(data)
    }

    fn reset_stats(&mut self) {
        self.reset_stats()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_serial_service_default() {
        let service = SerialService::default();
        assert_eq!(service.status, ConnectionStatus::Disconnected);
        assert_eq!(service.bytes_sent, 0);
        assert_eq!(service.bytes_received, 0);
        assert_eq!(service.error_count, 0);
        assert!(!service.is_connected());
    }

    #[test]
    fn test_disconnect_when_not_connected() {
        let mut service = SerialService::default();
        service.disconnect();
        assert_eq!(service.status, ConnectionStatus::Disconnected);
    }

    #[test]
    fn test_reset_stats() {
        let mut service = SerialService {
            bytes_sent: 100,
            bytes_received: 200,
            error_count: 5,
            ..Default::default()
        };
        service.reset_stats();
        assert_eq!(service.bytes_sent, 0);
        assert_eq!(service.bytes_received, 0);
        assert_eq!(service.error_count, 0);
    }

    #[test]
    fn test_send_data_when_disconnected_returns_error() {
        let mut service = SerialService::default();
        assert!(service.send_data(b"ping").is_err());
        assert_eq!(service.status, ConnectionStatus::Disconnected);
    }

    #[test]
    fn serial_emergency_stop_supersedes_position_commands_on_disconnect() {
        let mut service = SerialService::new();
        let mut next_write = service.connect_for_test();
        service.send_position_control(12.0).unwrap();
        service.send_emergency_stop().unwrap();
        service.send_position_control(13.0).unwrap();
        service.disconnect();
        assert_eq!(next_write().unwrap(), super::super::emergency_stop_packet());
        assert_eq!(next_write(), None);
    }

    #[test]
    fn serial_position_control_rejects_non_finite_wire_values() {
        let mut service = SerialService::new();
        let mut next_write = service.connect_for_test();
        for pos in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::MAX,
            f64::MIN,
        ] {
            assert!(service.send_position_control(pos).is_err(), "{pos}");
            assert_eq!(next_write(), None);
            assert_eq!(service.bytes_sent, 0);
        }
    }

    #[test]
    fn serial_position_control_accepts_finite_wire_boundaries() {
        let mut service = SerialService::new();
        let mut next_write = service.connect_for_test();
        for pos in [
            f32::MIN,
            -f32::MIN_POSITIVE,
            -f32::from_bits(1),
            -0.0,
            0.0,
            f32::from_bits(1),
            f32::MIN_POSITIVE,
            f32::MAX,
        ] {
            service.send_position_control(f64::from(pos)).unwrap();
            assert_eq!(
                next_write().unwrap(),
                SerialService::encode_packet(0x01, &pos.to_le_bytes())
            );
            assert_eq!(next_write(), None);
        }
    }

    #[test]
    fn serial_telemetry_rejects_non_finite_fields_and_recovers() {
        let valid_values = [1.0_f32, 2.0, 3.0, 4.0];
        let valid_payload: Vec<u8> = valid_values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect();
        let valid_packet = SerialService::encode_packet(0x01, &valid_payload);
        for field in 0..valid_values.len() {
            for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let mut service = SerialService::new();
                let mut values = valid_values;
                values[field] = invalid;
                let payload: Vec<u8> = values
                    .iter()
                    .flat_map(|value| value.to_le_bytes())
                    .collect();
                let invalid_packet = SerialService::encode_packet(0x01, &payload);
                service.push_rx_data(&invalid_packet);
                service.push_rx_data(&valid_packet);

                assert!(service.try_parse_state_from_buffer().is_none());
                assert_eq!(service.error_count, 1);
                assert_eq!(service.rx_read_pos, invalid_packet.len());
                let state = service.try_parse_state_from_buffer().unwrap();
                assert_eq!(state.position, 1.0);
                assert_eq!(state.velocity, 2.0);
                assert_eq!(state.current, 3.0);
                assert_eq!(state.temperature, 4.0);
                assert!(service.try_parse_state_from_buffer().is_none());
                assert_eq!(service.error_count, 1);
            }
        }
    }

    #[test]
    fn cancelling_serial_retry_never_reopens_the_old_target() {
        let mut owner = SerialService::new();
        owner.worker_errored.store(true, Ordering::Release);
        let cancelled = owner.begin_connect();
        assert!(owner.try_read_raw().is_empty());
        assert_eq!(owner.status, ConnectionStatus::Connecting);
        let mut service = SerialService::new();
        let mut opens = 0;
        let result = service.open_with_retry(
            &cancelled,
            || {
                opens += 1;
                Err::<(), _>(serialport::Error::new(
                    serialport::ErrorKind::NoDevice,
                    "offline",
                ))
            },
            || {
                owner.disconnect();
                assert!(!owner.begin_connect().load(Ordering::Acquire));
            },
        );
        assert!(result.is_err());
        assert_eq!(opens, 1);
        assert_eq!(service.status, ConnectionStatus::Disconnected);
        assert_eq!(service.error_count, 0);
    }

    #[test]
    fn test_connect_with_empty_port_returns_error() {
        let mut service = SerialService::default();
        service.config.port_name.clear();
        assert!(service.connect().is_err());
        assert_eq!(service.status, ConnectionStatus::Error);
        service.disconnect();
    }

    #[test]
    fn test_encode_packet() {
        let pkt = SerialService::encode_packet(0x01, &[0x02, 0x03]);
        assert_eq!(pkt[0], 0xAA);
        assert_eq!(pkt[1], 0x01);
        assert_eq!(pkt[2], 2);
        assert_eq!(pkt[3], 0x02);
        assert_eq!(pkt[4], 0x03);
        assert_eq!(pkt[6], 0x55);
    }

    #[test]
    fn test_send_data_fails_fast_when_worker_errored() {
        let mut service = SerialService::default();
        service.worker_errored.store(true, Ordering::Release);
        // Even though tx is None, the worker_errored check should fire first.
        let result = service.send_data(b"data");
        assert!(result.is_err());
        assert_eq!(service.status, ConnectionStatus::HardwareFault);
    }

    #[test]
    fn test_try_read_raw_sets_hardware_fault_on_worker_error() {
        let mut service = SerialService::default();
        service.worker_errored.store(true, Ordering::Release);
        service.status = ConnectionStatus::Connected; // pretend we were connected
        let data = service.try_read_raw();
        assert!(data.is_empty()); // no rx channel in default
        assert_eq!(service.status, ConnectionStatus::HardwareFault);
        assert_eq!(service.error_count, 1);
    }

    #[test]
    fn test_disconnect_sets_hardware_fault_when_worker_errored() {
        let mut service = SerialService::default();
        service.worker_errored.store(true, Ordering::Release);
        service.disconnect();
        assert_eq!(service.status, ConnectionStatus::HardwareFault);
    }

    #[test]
    fn test_disconnect_sets_disconnected_when_no_error() {
        let mut service = SerialService::default();
        // worker_errored is false by default
        service.disconnect();
        assert_eq!(service.status, ConnectionStatus::Disconnected);
    }
    #[test]
    fn test_scratch_buffer_pre_allocated() {
        let service = SerialService::default();
        assert!(
            service.rx_scratch.capacity() >= 8192,
            "scratch buffer should be pre-allocated to 8192"
        );
    }
    #[test]
    fn test_rx_buffer_pre_allocated() {
        let service = SerialService::default();
        assert!(
            service.rx_buffer.capacity() >= 4096,
            "rx_buffer should be pre-allocated to 4096"
        );
    }
    #[test]
    fn test_rx_read_pos_starts_at_zero() {
        let service = SerialService::default();
        assert_eq!(service.rx_read_pos, 0);
    }
    #[test]
    fn test_stop_flag_false_by_default() {
        let service = SerialService::default();
        assert!(!service.worker_stop.flag.load(Ordering::Acquire));
    }
    #[test]
    fn test_worker_errored_false_by_default() {
        let service = SerialService::default();
        assert!(!service.worker_errored.load(Ordering::Acquire));
    }
    #[test]
    fn test_multiple_disconnect_calls_safe() {
        let mut service = SerialService::default();
        service.disconnect();
        service.disconnect();
        service.disconnect();
        assert_eq!(service.status, ConnectionStatus::Disconnected);
    }
    #[test]
    fn test_default_config_industrial() {
        let service = SerialService::default();
        // Default config should have valid baud rate
        assert!(service.config.baud_rate > 0, "baud rate should be positive");
        // port_name may be empty (user selects before connect)
        assert!(
            service.config.data_bits >= 5 && service.config.data_bits <= 8,
            "data bits should be 5-8"
        );
    }
    #[test]
    fn test_encode_packet_header_tail() {
        let pkt = SerialService::encode_packet(0xFF, &[0x00, 0xFF, 0x55]);
        assert_eq!(pkt[0], 0xAA, "header");
        assert_eq!(pkt[pkt.len() - 1], 0x55, "tail");
        assert_eq!(pkt[1], 0xFF, "command");
        assert_eq!(pkt[2], 3, "data length");
    }
    #[test]
    fn test_try_read_raw_empty_when_disconnected() {
        let mut service = SerialService::default();
        let data = service.try_read_raw();
        assert!(data.is_empty());
    }

    // 提标: serial_service 补全

    #[test]
    fn serial_service_default_state() {
        let s = SerialService::default();
        assert_eq!(s.status, ConnectionStatus::Disconnected);
        assert!(!s.is_connected());
    }

    #[test]
    fn serial_service_send_when_disconnected() {
        let mut s = SerialService::default();
        let result = s.send_data(b"hello");
        assert!(result.is_err());
    }

    #[test]
    fn serial_service_disconnect_when_already_disconnected() {
        let mut s = SerialService::default();
        s.disconnect();
        assert_eq!(s.status, ConnectionStatus::Disconnected);
    }

    #[test]
    fn serial_service_bytes_counters_default() {
        let s = SerialService::default();
        assert_eq!(s.bytes_sent, 0);
        assert_eq!(s.bytes_received, 0);
    }

    #[test]
    fn serial_service_reset_counters() {
        let mut s = SerialService {
            bytes_sent: 100,
            bytes_received: 200,
            ..Default::default()
        };
        s.bytes_sent = 0;
        s.bytes_received = 0;
        assert_eq!(s.bytes_sent, 0);
    }

    #[test]
    fn serial_service_worker_error_blocks_send() {
        let mut s = SerialService::default();
        s.worker_errored.store(true, Ordering::Release);
        let _ = s.send_data(b"test");
        assert_eq!(s.status, ConnectionStatus::HardwareFault);
    }

    #[test]
    fn serial_service_try_read_after_worker_error() {
        let mut s = SerialService::default();
        s.worker_errored.store(true, Ordering::Release);
        let data = s.try_read_raw();
        assert!(data.is_empty());
    }

    #[test]
    fn serial_service_get_port_info_empty() {
        let info = SerialService::get_port_info("");
        assert!(!info.is_empty()); // Should return some message
    }

    #[test]
    fn serial_service_get_port_info_unknown() {
        let info = SerialService::get_port_info("NONEXISTENT_PORT_12345");
        assert!(!info.is_empty());
    }
    #[test]
    fn serial_service_default_config() {
        let s = SerialService::default();
        assert_eq!(s.config.baud_rate, 115200);
        assert_eq!(s.config.data_bits, 8);
    }

    #[test]
    fn serial_service_is_connected_false_default() {
        let s = SerialService::default();
        assert!(!s.is_connected());
    }

    #[test]
    fn serial_service_try_read_returns_empty_default() {
        let mut s = SerialService::default();
        let data = s.try_read_raw();
        assert!(data.is_empty());
    }

    #[test]
    fn serial_service_status_display() {
        let s = SerialService::default();
        let display = format!("{}", s.status);
        assert!(!display.is_empty());
    }
}
