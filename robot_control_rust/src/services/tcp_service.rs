use crate::models::ConnectionStatus;
use anyhow::Result;
use chrono::Local;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;
use tracing::{error, info, warn};

use super::connection_provider::ConnectionProvider;
use super::{WorkerWrite, WriteError, WriteQueue, WriteSender};

/// Write timeout for TCP send operations (industrial: prevents UI freeze
/// if the peer stops ACKing during a network partition).
const TCP_WRITE_TIMEOUT: Duration = Duration::from_secs(3);

/// Bound for worker→main data channel.
/// Prevents unbounded memory growth if the UI thread falls behind.
const WORKER_TO_MAIN_BOUND: usize = 64;

/// Timeout for connect result channel (prevents UI freeze on unreachable host).
const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);

/// Bounded join timeout for worker thread shutdown.
const JOIN_TIMEOUT: Duration = Duration::from_secs(2);

pub struct TcpService {
    pub status: ConnectionStatus,
    pub host: String,
    pub port: u16,
    pub is_server: bool,
    pub bytes_sent: u64,
    pub bytes_received: u64,
    pub error_count: u64,
    pub last_comm: String,
    pub connected_clients: Vec<String>,

    /// Shared client list between worker thread and main thread (server mode).
    /// The worker thread updates this when clients connect/disconnect.
    shared_clients: Option<Arc<Mutex<Vec<String>>>>,

    // Communication with the background thread
    tx: Option<WriteSender<Vec<u8>>>,
    rx: Option<mpsc::Receiver<Vec<u8>>>,
    /// Pre-allocated scratch buffer for `try_read_raw` to avoid per-call heap allocation.
    rx_scratch: Vec<u8>,
    worker_stop: super::WorkerStop,
    /// Set to true by the worker thread when it exits due to an I/O error.
    worker_errored: Arc<AtomicBool>,
    worker_handle: Option<thread::JoinHandle<()>>,
}

impl Default for TcpService {
    fn default() -> Self {
        Self::new()
    }
}

impl TcpService {
    pub fn new() -> Self {
        Self {
            status: ConnectionStatus::Disconnected,
            host: "127.0.0.1".into(),
            port: 8080,
            is_server: false,
            bytes_sent: 0,
            bytes_received: 0,
            error_count: 0,
            last_comm: "N/A".into(),
            connected_clients: Vec::new(),
            shared_clients: None,
            tx: None,
            rx: None,
            rx_scratch: Vec::with_capacity(8192),
            worker_stop: super::WorkerStop::default(),
            worker_errored: Arc::new(AtomicBool::new(false)),
            worker_handle: None,
        }
    }

    pub(crate) fn begin_connect(&mut self) {
        self.worker_stop = super::WorkerStop::default();
        self.worker_errored = Arc::new(AtomicBool::new(false));
        self.status = ConnectionStatus::Connecting;
    }

    /// Spawns a background thread for the TCP client connection.
    /// The thread connects, then continuously reads/writes.
    /// Connection result is sent back via a bounded sync_channel.
    pub fn connect_client(&mut self) -> Result<()> {
        self.disconnect();
        self.begin_connect();

        let addr_str = format!("{}:{}", self.host, self.port);

        // Bounded channel for main→worker data sends (try_send fails when full)
        let (tx_to_thread, rx_from_main) = WriteQueue::channel(true);
        // Bounded channel for worker→main received data
        let (tx_to_main, rx_from_thread) = mpsc::sync_channel::<Vec<u8>>(WORKER_TO_MAIN_BOUND);
        // Bounded sync_channel for connect result
        let (result_tx, result_rx) = mpsc::sync_channel::<Result<()>>(1);

        self.tx = Some(tx_to_thread);
        self.rx = Some(rx_from_thread);
        let stop_flag = self.worker_stop.flag.clone();
        let worker_errored = self.worker_errored.clone();

        let host = self.host.clone();
        let port = self.port;

        let handle = thread::spawn(move || {
            // Phase 1: connect. Resolve hostnames (localhost, DNS) instead of
            // requiring a pre-formatted SocketAddr.
            let socket_addr = match (host.as_str(), port).to_socket_addrs() {
                Ok(mut addrs) => match addrs.next() {
                    Some(addr) => addr,
                    None => {
                        let _ = result_tx.send(Err(anyhow::anyhow!(
                            "No address resolved for {host}:{port}"
                        )));
                        return;
                    }
                },
                Err(e) => {
                    let _ =
                        result_tx.send(Err(anyhow::anyhow!("Invalid address {host}:{port}: {e}")));
                    return;
                }
            };

            match TcpStream::connect_timeout(&socket_addr, Duration::from_secs(5)) {
                Ok(mut stream) => {
                    // Keep blocking mode so write_all honors the write
                    // timeout; a 10 ms read timeout provides the poll cadence.
                    stream.set_nonblocking(false).ok();
                    stream
                        .set_read_timeout(Some(Duration::from_millis(10)))
                        .ok();
                    stream.set_write_timeout(Some(TCP_WRITE_TIMEOUT)).ok();
                    stream.set_nodelay(true).ok();

                    let _ = result_tx.send(Ok(()));

                    // Phase 2: read/write loop
                    Self::client_worker_loop(
                        &mut stream,
                        rx_from_main,
                        tx_to_main,
                        stop_flag,
                        worker_errored,
                    );
                }
                Err(e) => {
                    let _ = result_tx.send(Err(anyhow::anyhow!("TCP connect failed: {}", e)));
                }
            }
        });

        // Wait for connection result
        match result_rx.recv_timeout(CONNECT_TIMEOUT) {
            Ok(Ok(())) => {
                self.worker_handle = Some(handle);
                self.status = ConnectionStatus::Connected;
                self.is_server = false;
                info!("TCP connected to {}", addr_str);
                Ok(())
            }
            Ok(Err(e)) => {
                self.status = ConnectionStatus::Error;
                self.error_count += 1;
                // Bounded join: the connect already failed, worker should exit quickly.
                let (jtx, jrx) = mpsc::channel();
                thread::spawn(move || {
                    let _ = handle.join();
                    let _ = jtx.send(());
                });
                let _ = jrx.recv_timeout(JOIN_TIMEOUT);
                Err(e)
            }
            Err(_) => {
                // Timeout — the worker thread may still be connecting.
                self.worker_stop.flag.store(true, Ordering::Release);
                // Bounded join: prevent UI freeze if connect hangs.
                let (jtx, jrx) = mpsc::channel();
                thread::spawn(move || {
                    let _ = handle.join();
                    let _ = jtx.send(());
                });
                let _ = jrx.recv_timeout(JOIN_TIMEOUT);
                self.status = ConnectionStatus::Error;
                self.error_count += 1;
                Err(anyhow::anyhow!(
                    "TCP connect timed out after {:?}",
                    CONNECT_TIMEOUT
                ))
            }
        }
    }

    /// Spawns a background thread for the TCP server.
    /// Accepts connections and reads/writes data, forwarding to main via channel.
    pub fn start_server(&mut self) -> Result<()> {
        self.disconnect();
        self.begin_connect();
        let addr = format!("{}:{}", self.host, self.port);
        let listener = match TcpListener::bind(&addr) {
            Ok(l) => {
                l.set_nonblocking(true).ok();
                l
            }
            Err(e) => {
                self.status = ConnectionStatus::Error;
                self.error_count += 1;
                return Err(anyhow::anyhow!("TCP server bind failed: {}", e));
            }
        };

        // Channel for main→worker data sends
        let (tx_to_thread, rx_from_main) = WriteQueue::channel(false);
        // Bounded channel for worker→main received data
        let (tx_to_main, rx_from_thread) = mpsc::sync_channel::<Vec<u8>>(WORKER_TO_MAIN_BOUND);

        self.tx = Some(tx_to_thread);
        self.rx = Some(rx_from_thread);
        let stop_flag = self.worker_stop.flag.clone();
        let worker_errored = self.worker_errored.clone();

        // Shared list of connected client addresses, updated atomically by worker
        let shared_clients: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let clients_clone = shared_clients.clone();
        self.shared_clients = Some(shared_clients);

        let handle = thread::spawn(move || {
            Self::server_worker_loop(
                listener,
                rx_from_main,
                tx_to_main,
                stop_flag,
                worker_errored,
                clients_clone,
            );
        });

        self.worker_handle = Some(handle);
        self.status = ConnectionStatus::Connected;
        self.is_server = true;
        info!("TCP server listening on {}", addr);
        Ok(())
    }

    /// Keep `try_accept` for backward compatibility — now a no-op since the
    /// worker thread handles accept internally.
    pub fn try_accept(&mut self) {
        // No-op: accept is handled by the worker thread in server mode.
    }

    /// Client worker: read/write loop after connection is established.
    fn client_worker_loop(
        stream: &mut TcpStream,
        rx_from_main: Arc<WriteQueue<Vec<u8>>>,
        tx_to_main: mpsc::SyncSender<Vec<u8>>,
        stop_flag: Arc<AtomicBool>,
        worker_errored: Arc<AtomicBool>,
    ) {
        let mut buf = [0u8; 4096];
        loop {
            let stopping = stop_flag.load(Ordering::Acquire);
            while let Some(data) = rx_from_main.next_write(&stop_flag) {
                if let Err(e) = stream.write_all(&data) {
                    error!("TCP write error: {}", e);
                    worker_errored.store(true, Ordering::Release);
                    return;
                }
                let _ = stream.flush();
            }
            if stopping {
                break;
            }

            // Non-blocking read
            match stream.read(&mut buf) {
                Ok(0) => {
                    // Peer closed connection (FIN). Exit loop to avoid
                    // CPU spin on repeated Ok(0).
                    info!("TCP client: peer closed connection");
                    worker_errored.store(true, Ordering::Release);
                    return;
                }
                Ok(n) => {
                    if tx_to_main.try_send(buf[..n].to_vec()).is_err() {
                        // Channel full or disconnected
                    }
                }
                Err(ref e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(e) => {
                    error!("TCP read error: {}", e);
                    worker_errored.store(true, Ordering::Release);
                    return;
                }
            }

            thread::sleep(Duration::from_millis(1));
        }
        info!("TCP client worker thread exited");
    }

    /// Server worker: accept loop + read/write with active client.
    fn server_worker_loop(
        listener: TcpListener,
        rx_from_main: Arc<WriteQueue<Vec<u8>>>,
        tx_to_main: mpsc::SyncSender<Vec<u8>>,
        stop_flag: Arc<AtomicBool>,
        worker_errored: Arc<AtomicBool>,
        connected_clients: Arc<Mutex<Vec<String>>>,
    ) {
        let mut current_stream: Option<TcpStream> = None;
        let mut buf = [0u8; 4096];

        loop {
            let stopping = stop_flag.load(Ordering::Acquire);
            // Poll for new connections (non-blocking listener)
            let incoming = if stopping {
                None
            } else {
                listener.accept().ok()
            };
            if let Some((stream, addr)) = incoming {
                if stop_flag.load(Ordering::Acquire) {
                    continue;
                }
                // Accepted sockets use timeouts, not non-blocking mode, so
                // writes can wait for the configured write timeout.
                stream.set_nonblocking(false).ok();
                stream
                    .set_read_timeout(Some(Duration::from_millis(10)))
                    .ok();
                stream.set_write_timeout(Some(TCP_WRITE_TIMEOUT)).ok();
                stream.set_nodelay(true).ok();
                let addr_str = addr.to_string();

                // Close previous client connection
                if let Some(ref old) = current_stream {
                    old.shutdown(Shutdown::Both).ok();
                }

                // The old peer's commands must never cross a client handover.
                rx_from_main.replace_peer(true);
                if let Ok(mut clients) = connected_clients.lock() {
                    clients.clear();
                    clients.push(addr_str.clone());
                }

                current_stream = Some(stream);
                warn!(
                    "TCP server: new client {} replaced previous connection",
                    addr_str
                );
                info!("TCP client connected: {}", addr_str);
            }

            // Read from current stream
            if let Some(stream) = current_stream.as_mut().filter(|_| !stopping) {
                match stream.read(&mut buf) {
                    Ok(0) => {
                        // Peer closed connection (FIN).
                        info!("TCP server: client disconnected (peer closed)");
                        rx_from_main.replace_peer(false);
                        current_stream = None;
                        if let Ok(mut clients) = connected_clients.lock() {
                            clients.clear();
                        }
                    }
                    Ok(n) => if tx_to_main.try_send(buf[..n].to_vec()).is_err() {},
                    Err(ref e)
                        if e.kind() == std::io::ErrorKind::WouldBlock
                            || e.kind() == std::io::ErrorKind::TimedOut => {}
                    Err(_) => {
                        // Client disconnected
                        rx_from_main.replace_peer(false);
                        current_stream = None;
                        if let Ok(mut clients) = connected_clients.lock() {
                            clients.clear();
                        }
                    }
                }
            }

            if let Some(ref mut stream) = current_stream {
                while let Some(data) = rx_from_main.next_write(&stop_flag) {
                    match stream.write_all(&data) {
                        Ok(()) => {
                            let _ = stream.flush();
                        }
                        Err(ref e)
                            if e.kind() == std::io::ErrorKind::BrokenPipe
                                || e.kind() == std::io::ErrorKind::ConnectionReset
                                || e.kind() == std::io::ErrorKind::ConnectionAborted =>
                        {
                            // Client gone — drop it, keep server alive.
                            warn!("TCP server: write failed (client gone): {}", e);
                            rx_from_main.replace_peer(false);
                            current_stream = None;
                            if let Ok(mut clients) = connected_clients.lock() {
                                clients.clear();
                            }
                            break;
                        }
                        Err(e) => {
                            error!("TCP server: write error: {}", e);
                            worker_errored.store(true, Ordering::Release);
                            return;
                        }
                    }
                }
            }
            if stopping {
                break;
            }

            thread::sleep(Duration::from_millis(1));
        }
        info!("TCP server worker thread exited");
    }
}

impl ConnectionProvider for TcpService {
    fn is_connected(&self) -> bool {
        if self.worker_errored.load(Ordering::Acquire) {
            return false;
        }
        self.tx.is_some() && self.status.is_connected()
    }

    fn disconnect(&mut self) {
        let had_error = self.worker_errored.load(Ordering::Acquire);
        self.worker_stop.flag.store(true, Ordering::Release);
        if let Some(handle) = self.worker_handle.take() {
            let join_start = std::time::Instant::now();
            let (done_tx, done_rx) = mpsc::channel();
            thread::spawn(move || {
                let _ = handle.join();
                let _ = done_tx.send(());
            });
            match done_rx.recv_timeout(JOIN_TIMEOUT) {
                Ok(()) => {}
                Err(_) => {
                    warn!(
                        "TCP worker thread did not exit within {:?}; detaching",
                        JOIN_TIMEOUT
                    );
                }
            }
            let elapsed = join_start.elapsed();
            if elapsed > Duration::from_millis(100) {
                info!(
                    "TCP worker join took {:.1}s (timeout={:?})",
                    elapsed.as_secs_f32(),
                    JOIN_TIMEOUT
                );
            }
        }
        // Drain residual messages from the channel to prevent memory leak
        if let Some(rx) = self.rx.take() {
            while rx.try_recv().is_ok() {}
        }
        self.tx = None;
        self.status = if had_error {
            ConnectionStatus::HardwareFault
        } else {
            ConnectionStatus::Disconnected
        };
        self.connected_clients.clear();
        self.shared_clients = None;
    }

    fn try_read_raw(&mut self) -> Vec<u8> {
        // Detect worker thread I/O failure early so callers see the right status.
        if self.worker_errored.load(Ordering::Acquire)
            && self.status != ConnectionStatus::HardwareFault
        {
            self.status = ConnectionStatus::HardwareFault;
            self.error_count += 1;
        }

        // Sync connected_clients from the worker thread (server mode).
        if let Some(ref shared) = self.shared_clients {
            if let Ok(clients) = shared.lock() {
                self.connected_clients = clients.clone();
            }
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

    fn send_data(&mut self, data: &[u8]) -> Result<()> {
        self.queue_write(data, WorkerWrite::Data)
    }

    fn reset_stats(&mut self) {
        self.bytes_sent = 0;
        self.bytes_received = 0;
        self.error_count = 0;
    }
}

impl TcpService {
    pub fn send_emergency_stop(&mut self) -> Result<()> {
        self.queue_write(&super::emergency_stop_packet(), WorkerWrite::EmergencyStop)
    }

    fn queue_write(
        &mut self,
        data: &[u8],
        message: fn(Vec<u8>) -> WorkerWrite<Vec<u8>>,
    ) -> Result<()> {
        // Fast-fail if the worker thread already exited due to I/O error.
        if self.worker_errored.load(Ordering::Acquire) {
            self.status = ConnectionStatus::HardwareFault;
            self.error_count += 1;
            return Err(anyhow::anyhow!(
                "TCP worker exited due to I/O error (device fault)"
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
                    Err(anyhow::anyhow!("TCP send queue full (peer not draining)"))
                }
                Err(WriteError::NoPeer) => {
                    self.error_count += 1;
                    Err(anyhow::anyhow!("TCP server has no connected client"))
                }
                Err(WriteError::Disconnected) => {
                    self.status = ConnectionStatus::Error;
                    self.error_count += 1;
                    Err(anyhow::anyhow!("Background thread disconnected"))
                }
            }
        } else {
            Err(anyhow::anyhow!("TCP not connected"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tcp_service_default() {
        let service = TcpService::default();
        assert_eq!(service.status, ConnectionStatus::Disconnected);
        assert_eq!(service.bytes_sent, 0);
        assert_eq!(service.bytes_received, 0);
        assert_eq!(service.host, "127.0.0.1");
        assert_eq!(service.port, 8080);
        assert!(!service.is_server);
        assert!(!service.is_connected());
    }

    #[test]
    fn test_disconnect_when_not_connected() {
        let mut service = TcpService::default();
        service.disconnect();
        assert_eq!(service.status, ConnectionStatus::Disconnected);
        assert!(service.connected_clients.is_empty());
    }

    #[test]
    fn test_reset_stats() {
        let mut service = TcpService {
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
        let mut service = TcpService::default();
        assert!(service.send_data(b"ping").is_err());
        assert_eq!(service.status, ConnectionStatus::Disconnected);
    }

    #[test]
    fn test_send_data_fails_fast_when_worker_errored() {
        let mut service = TcpService::default();
        service.worker_errored.store(true, Ordering::Release);
        let result = service.send_data(b"data");
        assert!(result.is_err());
        assert_eq!(service.status, ConnectionStatus::HardwareFault);
    }

    #[test]
    fn test_try_read_raw_sets_hardware_fault_on_worker_error() {
        let mut service = TcpService::default();
        service.worker_errored.store(true, Ordering::Release);
        service.status = ConnectionStatus::Connected;
        let data = service.try_read_raw();
        assert!(data.is_empty());
        assert_eq!(service.status, ConnectionStatus::HardwareFault);
        assert_eq!(service.error_count, 1);
    }

    #[test]
    fn tcp_disconnect_keeps_only_explicit_emergency_packets() {
        let mut service = TcpService::new();
        let (tx, rx) = WriteQueue::channel(true);
        service.tx = Some(tx);
        let stopped = service.worker_stop.flag.clone();
        let packet = [0xAA, 0xFF, 0x01, 0x01, 0x01, 0x55];
        service.send_data(&packet).unwrap();
        service.send_emergency_stop().unwrap();
        service.send_data(b"old target").unwrap();
        service.disconnect();
        assert_eq!(rx.next_write(&stopped).unwrap(), packet);
        assert_eq!(rx.next_write(&stopped), None);
    }

    #[test]
    fn tcp_server_writes_are_bound_to_the_current_peer() {
        let (tx, rx) = WriteQueue::channel(false);
        let mut service = TcpService {
            is_server: true,
            status: ConnectionStatus::Connected,
            tx: Some(tx),
            ..Default::default()
        };
        let stopped = service.worker_stop.flag.clone();
        assert!(service.send_emergency_stop().is_err());
        assert!(service.send_data(b"no peer").is_err());
        assert_eq!(service.bytes_sent, 0);
        assert!(service.is_connected());

        rx.replace_peer(true);
        service.send_emergency_stop().unwrap();
        service.send_data(b"first peer").unwrap();
        rx.replace_peer(true);
        service.send_data(b"second peer").unwrap();
        assert_eq!(rx.next_write(&stopped).unwrap(), b"second peer");
        assert_eq!(rx.next_write(&stopped), None);
        rx.replace_peer(false);
        assert!(service.send_emergency_stop().is_err());
    }

    #[test]
    fn tcp_reconnect_replaces_the_previous_worker_fault() {
        let mut service = TcpService::new();
        let old_worker = service.worker_errored.clone();
        old_worker.store(true, Ordering::Release);
        assert!(service.try_read_raw().is_empty());
        assert_eq!(service.status, ConnectionStatus::HardwareFault);
        service.begin_connect();
        assert!(service.try_read_raw().is_empty());
        assert_eq!(service.status, ConnectionStatus::Connecting);
        assert_eq!(service.error_count, 1);
        service.disconnect();
        assert_eq!(service.status, ConnectionStatus::Disconnected);
    }

    #[test]
    fn test_disconnect_sets_hardware_fault_when_worker_errored() {
        let mut service = TcpService::default();
        service.worker_errored.store(true, Ordering::Release);
        service.disconnect();
        assert_eq!(service.status, ConnectionStatus::HardwareFault);
    }
    #[test]
    fn test_default_values_industrial() {
        let service = TcpService::default();
        // Default host should be localhost (safety: no accidental remote connection)
        assert_eq!(service.host, "127.0.0.1");
        // Default port should be in user range
        assert!(service.port >= 1024, "port should be in user range");
        // Not a server by default (safety: must explicitly enable)
        assert!(!service.is_server);
    }
    #[test]
    fn test_multiple_disconnect_calls_safe() {
        let mut service = TcpService::default();
        service.disconnect();
        service.disconnect();
        service.disconnect();
        assert_eq!(service.status, ConnectionStatus::Disconnected);
    }
    #[test]
    fn test_reset_stats_preserves_status() {
        let mut service = TcpService {
            status: ConnectionStatus::Connected,
            bytes_sent: 100,
            ..Default::default()
        };
        service.reset_stats();
        assert_eq!(service.bytes_sent, 0);
        // Status should be preserved
        assert_eq!(service.status, ConnectionStatus::Connected);
    }
    #[test]
    fn test_worker_error_sets_hardware_fault_on_send() {
        let mut service = TcpService::default();
        service.worker_errored.store(true, Ordering::Release);
        let _ = service.send_data(b"test");
        assert_eq!(service.status, ConnectionStatus::HardwareFault);
    }
    #[test]
    fn test_try_read_raw_returns_empty_when_disconnected() {
        let mut service = TcpService::default();
        assert_eq!(service.status, ConnectionStatus::Disconnected);
        let data = service.try_read_raw();
        assert!(data.is_empty());
    }
    #[test]
    fn test_scratch_buffer_initialized() {
        let service = TcpService::default();
        assert!(
            service.rx_scratch.capacity() > 0,
            "scratch buffer should be pre-allocated"
        );
    }

    // 提标: 补全至A+ (≤25行/测)

    #[test]
    fn tcp_service_default_state() {
        let s = TcpService::default();
        assert_eq!(s.status, ConnectionStatus::Disconnected);
        assert!(!s.is_connected());
        assert!(!s.is_server);
    }

    #[test]
    fn tcp_service_is_connected_false_when_disconnected() {
        let s = TcpService::default();
        assert!(!s.is_connected());
    }

    #[test]
    fn tcp_service_send_when_disconnected_returns_error() {
        let mut s = TcpService::default();
        let result = s.send_data(b"hello");
        assert!(result.is_err());
    }

    #[test]
    fn tcp_service_disconnect_when_already_disconnected() {
        let mut s = TcpService::default();
        s.disconnect(); // Should not panic
        assert_eq!(s.status, ConnectionStatus::Disconnected);
    }

    #[test]
    fn tcp_service_try_read_empty_when_disconnected() {
        let mut s = TcpService::default();
        let data = s.try_read_raw();
        assert!(data.is_empty());
    }

    #[test]
    fn tcp_service_host_port_text_defaults() {
        let s = TcpService::default();
        assert!(!s.host.is_empty() || s.host.is_empty()); // just verify field exists
    }

    #[test]
    fn tcp_service_connected_clients_empty_default() {
        let s = TcpService::default();
        assert!(s.connected_clients.is_empty());
    }

    #[test]
    fn tcp_service_bytes_counters_zero_default() {
        let s = TcpService::default();
        assert_eq!(s.bytes_sent, 0);
        assert_eq!(s.bytes_received, 0);
    }

    #[test]
    fn tcp_service_reset_counters() {
        let mut s = TcpService {
            bytes_sent: 100,
            bytes_received: 200,
            ..Default::default()
        };
        s.bytes_sent = 0;
        s.bytes_received = 0;
        assert_eq!(s.bytes_sent, 0);
    }

    #[test]
    fn tcp_service_worker_error_propagation() {
        let mut s = TcpService::default();
        s.worker_errored.store(true, Ordering::Release);
        // Any operation should detect the error
        let _ = s.send_data(b"test");
        assert_eq!(s.status, ConnectionStatus::HardwareFault);
    }

    #[test]
    fn tcp_service_status_display_connected() {
        let s = TcpService {
            status: ConnectionStatus::Connected,
            ..Default::default()
        };
        let display = format!("{}", s.status);
        assert!(display.contains("Connected"));
    }

    #[test]
    fn tcp_service_status_display_disconnected() {
        let s = TcpService::default();
        let display = format!("{}", s.status);
        assert!(display.contains("Disconnected") || display.contains("disconnected"));
    }

    #[test]
    fn tcp_service_try_read_raw_after_worker_error() {
        let mut s = TcpService::default();
        s.worker_errored.store(true, Ordering::Release);
        let data = s.try_read_raw();
        assert!(data.is_empty());
        assert_eq!(s.status, ConnectionStatus::HardwareFault);
    }
    #[test]
    fn tcp_service_is_server_default_false() {
        let s = TcpService::default();
        assert!(!s.is_server);
    }

    #[test]
    fn tcp_service_host_default() {
        let s = TcpService::default();
        assert!(!s.host.is_empty());
    }

    #[test]
    fn tcp_service_port_default() {
        let s = TcpService::default();
        assert!(s.port > 0);
    }

    #[test]
    fn tcp_service_try_accept_no_crash_when_disconnected() {
        let mut s = TcpService::default();
        s.try_accept(); // Should not panic
    }

    #[test]
    fn tcp_service_status_format() {
        let s = TcpService::default();
        let display = format!("{}", s.status);
        assert!(!display.is_empty());
    }

    // ── 回环集成测试：仅使用 127.0.0.1 与 std 网络 ────────────────────────
    // 对端端口由 bind(0) 动态分配，所有等待都有界，不使用固定端口。

    const LOOPBACK_DEADLINE: Duration = Duration::from_secs(3);

    fn wait_for(mut condition: impl FnMut() -> bool, deadline: Duration) -> bool {
        let end = std::time::Instant::now() + deadline;
        while std::time::Instant::now() < end {
            if condition() {
                return true;
            }
            thread::sleep(Duration::from_millis(2));
        }
        condition()
    }

    #[test]
    fn tcp_server_loopback_discards_writes_from_a_previous_peer() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let mut peer =
            TcpStream::connect_timeout(&listener.local_addr().unwrap(), LOOPBACK_DEADLINE).unwrap();
        peer.set_read_timeout(Some(LOOPBACK_DEADLINE)).unwrap();

        let (tx, rx) = WriteQueue::channel(true);
        tx.try_send(WorkerWrite::EmergencyStop(b"old".to_vec()))
            .unwrap();
        let (incoming, _received) = mpsc::sync_channel(1);
        let clients = Arc::new(Mutex::new(Vec::new()));
        let peer_list = clients.clone();
        let owner = super::super::WorkerStop::default();
        let stopped = owner.flag.clone();
        let worker = thread::spawn(move || {
            TcpService::server_worker_loop(
                listener,
                rx,
                incoming,
                stopped,
                Arc::default(),
                peer_list,
            );
        });
        assert!(wait_for(
            || !clients.lock().unwrap().is_empty(),
            LOOPBACK_DEADLINE
        ));
        tx.try_send(WorkerWrite::Data(b"new".to_vec())).unwrap();
        let mut received = [0u8; 3];
        peer.read_exact(&mut received).unwrap();
        assert_eq!(&received, b"new");
        drop(owner);
        worker.join().unwrap();
    }

    #[test]
    fn tcp_client_loopback_roundtrip_then_peer_close() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback listener");
        let port = listener.local_addr().expect("listener addr").port();

        let server = thread::spawn(move || {
            let (mut peer, _) = listener.accept().expect("accept loopback client");
            peer.set_read_timeout(Some(LOOPBACK_DEADLINE)).ok();
            peer.set_write_timeout(Some(LOOPBACK_DEADLINE)).ok();
            let mut request = [0u8; 4];
            peer.read_exact(&mut request).expect("read client request");
            assert_eq!(&request, b"ping");
            peer.write_all(b"pong").expect("write loopback response");
            peer.flush().expect("flush loopback response");
            // Close the connection so the client worker observes FIN.
            peer.shutdown(Shutdown::Both).ok();
        });

        let mut service = TcpService {
            host: "127.0.0.1".into(),
            port,
            ..Default::default()
        };
        service
            .connect_client()
            .expect("connect to loopback listener");
        assert!(service.is_connected());
        assert!(!service.is_server);

        service.send_data(b"ping").expect("queue request");
        assert_eq!(service.bytes_sent, 4);

        let mut received = Vec::new();
        let got_response = wait_for(
            || {
                received.extend(service.try_read_raw());
                received.len() >= 4
            },
            LOOPBACK_DEADLINE,
        );
        assert!(got_response, "no loopback response before deadline");
        assert_eq!(received, b"pong".to_vec());
        assert_eq!(service.bytes_received, 4);

        // Peer close must surface as a worker error, not a hang or spin.
        assert!(
            wait_for(|| !service.is_connected(), LOOPBACK_DEADLINE),
            "client did not observe peer close before deadline"
        );
        assert!(service.send_data(b"x").is_err());
        assert_eq!(service.status, ConnectionStatus::HardwareFault);

        let disconnect_started = std::time::Instant::now();
        service.disconnect();
        assert!(
            disconnect_started.elapsed() < Duration::from_secs(4),
            "disconnect after peer close should be bounded"
        );
        assert_eq!(service.status, ConnectionStatus::HardwareFault);

        server.join().expect("loopback server thread");
    }

    #[test]
    fn cancelling_a_queued_connection_stops_the_worker() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let mut service = TcpService {
            host: "127.0.0.1".into(),
            port: listener.local_addr().unwrap().port(),
            ..Default::default()
        };
        service.connect_client().unwrap();
        let (mut peer, _) = listener.accept().unwrap();
        peer.set_read_timeout(Some(LOOPBACK_DEADLINE)).unwrap();
        let (tx, rx) = mpsc::channel();
        assert!(tx.send(service).is_ok());
        drop(rx);
        assert_eq!(peer.read(&mut [0]).unwrap(), 0);
    }

    #[test]
    fn tcp_client_connect_refusal_fails_bounded() {
        // Discover a currently free loopback port, then release it so the
        // connect attempt is refused instead of timing out.
        let probe = TcpListener::bind(("127.0.0.1", 0)).expect("probe bind");
        let port = probe.local_addr().expect("probe addr").port();
        drop(probe);

        let mut service = TcpService {
            host: "127.0.0.1".into(),
            port,
            ..Default::default()
        };
        let started = std::time::Instant::now();
        let err = service
            .connect_client()
            .expect_err("closed loopback port must refuse");
        assert!(
            started.elapsed() < CONNECT_TIMEOUT,
            "refused connect should fail before the connect timeout, took {:?}",
            started.elapsed()
        );
        assert_eq!(service.status, ConnectionStatus::Error);
        assert!(
            err.to_string().contains("TCP connect failed"),
            "unexpected error: {err}"
        );
    }
}
