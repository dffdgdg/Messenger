//! Isolated per-peer jitter buffer, packet-loss concealment, and soft-clipped mono mixer.
//!
//! Structurally eliminates the legacy .NET bug where a single shared `IOpusDecoder`
//! corrupted audio whenever two or more participants spoke simultaneously.

use std::collections::{BTreeMap, HashMap};

use crate::FRAME_SAMPLES;

const MAX_JITTER_DEPTH_FRAMES: usize = 8;
const PLC_FADE_FACTOR: f32 = 0.72;

#[derive(Debug)]
struct PeerSlot {
    next_seq: Option<u32>,
    has_played: bool,
    queue: BTreeMap<u32, Vec<f32>>,
    last_frame: [f32; FRAME_SAMPLES],
    consecutive_losses: u8,
}

impl Default for PeerSlot {
    fn default() -> Self {
        Self {
            next_seq: None,
            has_played: false,
            queue: BTreeMap::new(),
            last_frame: [0.0; FRAME_SAMPLES],
            consecutive_losses: 0,
        }
    }
}

impl PeerSlot {
    fn push_frame(&mut self, seq: u32, pcm: Vec<f32>) {
        if self.has_played
            && let Some(expected) = self.next_seq
            && seq.wrapping_sub(expected) > (u32::MAX / 2)
        {
            return; // drop late frame that already played
        }
        if self.queue.len() >= MAX_JITTER_DEPTH_FRAMES
            && let Some(oldest) = self.queue.keys().next().copied()
        {
            self.queue.remove(&oldest);
            self.next_seq = self.queue.keys().next().copied();
        }
        self.queue.insert(seq, pcm);
        self.next_seq = match (self.has_played, self.next_seq) {
            (false, Some(existing)) => Some(existing.min(seq)),
            (_, None) => Some(seq),
            (true, Some(existing)) => Some(existing),
        };
    }

    fn pull_frame(&mut self) -> [f32; FRAME_SAMPLES] {
        let Some(expected) = self.next_seq else {
            return [0.0; FRAME_SAMPLES];
        };
        self.has_played = true;

        if let Some(pcm) = self.queue.remove(&expected) {
            let mut out = [0.0_f32; FRAME_SAMPLES];
            let copy_len = pcm.len().min(FRAME_SAMPLES);
            out[..copy_len].copy_from_slice(&pcm[..copy_len]);
            self.last_frame = out;
            self.consecutive_losses = 0;
            self.next_seq = Some(expected.wrapping_add(1));
            return out;
        }

        // Packet-loss concealment: exponentially attenuate the previous frame to avoid hard clicks.
        self.consecutive_losses = self.consecutive_losses.saturating_add(1);
        self.next_seq = Some(expected.wrapping_add(1));
        if self.consecutive_losses > 5 {
            self.last_frame = [0.0; FRAME_SAMPLES];
            // After >100 ms of silence (e.g. peer muted mic or paused), resync to the next arriving
            // sequence number instead of advancing `next_seq` forever and dropping resumed speech.
            if self.queue.is_empty() {
                self.has_played = false;
                self.next_seq = None;
            }
            return self.last_frame;
        }
        for s in &mut self.last_frame {
            *s *= PLC_FADE_FACTOR;
        }
        self.last_frame
    }
}

/// Multi-peer audio pipeline keeping completely isolated state per remote participant.
#[derive(Debug, Default)]
pub struct MultiPeerAudioMixer {
    peers: HashMap<u64, PeerSlot>,
}

impl MultiPeerAudioMixer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push_peer_pcm(&mut self, peer_id: u64, seq: u32, pcm: Vec<f32>) {
        self.peers.entry(peer_id).or_default().push_frame(seq, pcm);
    }

    pub fn remove_peer(&mut self, peer_id: u64) {
        self.peers.remove(&peer_id);
    }

    pub fn active_peer_count(&self) -> usize {
        self.peers.len()
    }

    /// Mixes one 20 ms frame across all active peers with smooth soft-clipping (`tanh`).
    pub fn mix_frame_20ms(&mut self) -> [f32; FRAME_SAMPLES] {
        let mut mixed = [0.0_f32; FRAME_SAMPLES];
        for slot in self.peers.values_mut() {
            let frame = slot.pull_frame();
            for (dst, src) in mixed.iter_mut().zip(frame.iter()) {
                *dst += *src;
            }
        }
        for sample in &mut mixed {
            *sample = sample.tanh();
        }
        mixed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolates_two_simultaneous_peers_and_reorders_out_of_order_frames() {
        let mut mixer = MultiPeerAudioMixer::new();
        // Push peer 1 frames out of order while peer 2 pushes simultaneously.
        mixer.push_peer_pcm(1, 1, vec![0.25; FRAME_SAMPLES]);
        mixer.push_peer_pcm(1, 0, vec![0.5; FRAME_SAMPLES]);
        mixer.push_peer_pcm(2, 0, vec![0.2; FRAME_SAMPLES]);

        let frame0 = mixer.mix_frame_20ms();
        let expected0 = (0.5_f32 + 0.2_f32).tanh();
        assert!((frame0[0] - expected0).abs() < 1e-4);

        // Peer 2 misses seq 1 -> PLC attenuates smoothly instead of resetting to hard zero.
        let frame1 = mixer.mix_frame_20ms();
        let expected1 = (0.25_f32 + (0.2_f32 * PLC_FADE_FACTOR)).tanh();
        assert!((frame1[0] - expected1).abs() < 1e-4);

        mixer.remove_peer(2);
        assert_eq!(mixer.active_peer_count(), 1);
    }

    #[test]
    fn resyncs_immediately_after_mute_gap_and_seq_restart() {
        let mut mixer = MultiPeerAudioMixer::new();
        mixer.push_peer_pcm(1, 10, vec![0.4; FRAME_SAMPLES]);
        let _ = mixer.mix_frame_20ms();

        // Simulate 2 seconds (100 ticks) of peer muting their microphone.
        for _ in 0..100 {
            let silence = mixer.mix_frame_20ms();
            assert!(silence[0].abs() < 0.4);
        }

        // Peer unmutes and resumes right at seq 11 (which used to be permanently dropped).
        mixer.push_peer_pcm(1, 11, vec![0.5; FRAME_SAMPLES]);
        let resumed = mixer.mix_frame_20ms();
        assert!((resumed[0] - 0.5_f32.tanh()).abs() < 1e-4);

        // Simulate another silence gap followed by a client restart back to seq 0.
        for _ in 0..10 {
            let _ = mixer.mix_frame_20ms();
        }
        mixer.push_peer_pcm(1, 0, vec![0.3; FRAME_SAMPLES]);
        let restarted = mixer.mix_frame_20ms();
        assert!((restarted[0] - 0.3_f32.tanh()).abs() < 1e-4);
    }
}
