//! Lock-free single-producer/single-consumer ring buffer for real-time audio callbacks.

use rtrb::RingBuffer;
pub use rtrb::{Consumer, Producer};

/// Creates a bounded lock-free PCM ring buffer avoiding heap allocations on audio threads.
pub fn create_audio_ring<T>(capacity: usize) -> (Producer<T>, Consumer<T>) {
    RingBuffer::new(capacity.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_buffer_preserves_fifo_order() {
        let (mut tx, mut rx) = create_audio_ring::<f32>(4);
        assert!(tx.push(0.25).is_ok());
        assert!(tx.push(-0.5).is_ok());
        assert_eq!(rx.pop().ok(), Some(0.25));
        assert_eq!(rx.pop().ok(), Some(-0.5));
        assert!(rx.pop().is_err());
    }
}
