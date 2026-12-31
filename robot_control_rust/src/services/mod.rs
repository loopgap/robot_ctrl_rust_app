pub mod can_service;
pub mod connection_provider;
#[cfg(feature = "llm")]
pub mod llm_service;
#[cfg(feature = "mcp")]
pub mod mcp_server;
#[cfg(feature = "hardware")]
pub mod serial_service;
pub mod tcp_service;
pub mod udp_service;

pub use can_service::CanService;
pub use connection_provider::ConnectionProvider;
#[cfg(feature = "hardware")]
pub use serial_service::SerialService;
pub use tcp_service::TcpService;
pub use udp_service::UdpService;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

const PACKET_HEADER: u8 = 0xAA;
const PACKET_TAIL: u8 = 0x55;

fn encode_packet(cmd: u8, payload: &[u8]) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(payload.len() + 5);
    pkt.push(PACKET_HEADER);
    pkt.push(cmd);
    pkt.push(payload.len() as u8);
    pkt.extend_from_slice(payload);
    let checksum: u8 = pkt[1..].iter().fold(0u8, |a, &b| a.wrapping_add(b));
    pkt.push(checksum);
    pkt.push(PACKET_TAIL);
    pkt
}

fn emergency_stop_packet() -> Vec<u8> {
    encode_packet(0xFF, &[0x01])
}

// Cancelling a connection can drop the queued service before disconnect is called.
// Only the service owns this guard. The I/O thread gets a clone of the flag.
#[derive(Default)]
struct WorkerStop {
    flag: Arc<AtomicBool>,
}

impl Drop for WorkerStop {
    fn drop(&mut self) {
        self.flag.store(true, Ordering::Release);
    }
}

enum WorkerWrite<T> {
    Data(T),
    EmergencyStop(T),
}

const MAIN_TO_WORKER_BOUND: usize = 1024;

#[derive(Debug)]
enum WriteError {
    Full,
    Disconnected,
    NoPeer,
}

// Only the worker owns the queue. A listening TCP server has no queue until a peer connects.
struct WriteQueue<T>(Mutex<Option<VecDeque<WorkerWrite<T>>>>);
struct WriteSender<T>(Weak<WriteQueue<T>>);

impl<T> WriteQueue<T> {
    fn channel(has_peer: bool) -> (WriteSender<T>, Arc<Self>) {
        let queue = Arc::new(Self(Mutex::new(has_peer.then(VecDeque::new))));
        (WriteSender(Arc::downgrade(&queue)), queue)
    }

    fn replace_peer(&self, connected: bool) {
        let mut pending = self.0.lock().unwrap_or_else(|err| err.into_inner());
        *pending = connected.then(VecDeque::new);
    }

    fn next_write(&self, stopped: &AtomicBool) -> Option<T> {
        let mut pending = self.0.lock().ok()?;
        let queue = pending.as_mut()?;
        match queue.pop_front()? {
            WorkerWrite::Data(_) if stopped.load(Ordering::Acquire) => {
                queue.clear();
                None
            }
            WorkerWrite::Data(data) | WorkerWrite::EmergencyStop(data) => Some(data),
        }
    }
}

impl<T> WriteSender<T> {
    fn try_send(&self, message: WorkerWrite<T>) -> Result<(), WriteError> {
        let receiver = self.0.upgrade().ok_or(WriteError::Disconnected)?;
        let mut pending = receiver.0.lock().map_err(|_| WriteError::Disconnected)?;
        let queue = pending.as_mut().ok_or(WriteError::NoPeer)?;
        // An emergency stop supersedes every older command, even at capacity.
        if matches!(message, WorkerWrite::EmergencyStop(_)) {
            queue.clear();
        } else if queue.len() >= MAIN_TO_WORKER_BOUND {
            return Err(WriteError::Full);
        }
        queue.push_back(message);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disconnect_skips_queued_data_but_preserves_emergency_stop() {
        let (tx, rx) = WriteQueue::channel(true);
        let owner = WorkerStop::default();
        let stopped = owner.flag.clone();
        tx.try_send(WorkerWrite::Data(1)).unwrap();
        tx.try_send(WorkerWrite::Data(2)).unwrap();
        assert_eq!(rx.next_write(&stopped), Some(1));
        tx.try_send(WorkerWrite::EmergencyStop(3)).unwrap();
        tx.try_send(WorkerWrite::Data(4)).unwrap();
        drop(owner);
        assert_eq!(rx.next_write(&stopped), Some(3));
        assert_eq!(rx.next_write(&stopped), None);
    }

    #[test]
    fn emergency_stop_preempts_a_full_queue_and_keeps_new_commands_in_order() {
        let (tx, rx) = WriteQueue::channel(true);
        let stopped = AtomicBool::new(false);
        for i in 0..MAIN_TO_WORKER_BOUND {
            tx.try_send(WorkerWrite::Data(i)).unwrap();
        }
        assert!(matches!(
            tx.try_send(WorkerWrite::Data(0)),
            Err(WriteError::Full)
        ));
        tx.try_send(WorkerWrite::EmergencyStop(2000)).unwrap();
        tx.try_send(WorkerWrite::Data(2001)).unwrap();
        tx.try_send(WorkerWrite::Data(2002)).unwrap();
        assert_eq!(rx.next_write(&stopped), Some(2000));
        assert_eq!(rx.next_write(&stopped), Some(2001));
        assert_eq!(rx.next_write(&stopped), Some(2002));
        assert_eq!(rx.next_write(&stopped), None);
        drop(rx);
        assert!(matches!(
            tx.try_send(WorkerWrite::Data(0)),
            Err(WriteError::Disconnected)
        ));
    }
}
