//! RFC 7845 Ogg/Opus container muxer and reader (pure Rust, zero `unsafe`).

use std::io::Cursor;

use ogg::reading::PacketReader;
use ogg::writing::{PacketWriteEndInfo, PacketWriter};

/// Serial number used for single-track voice-message Ogg streams.
const DEFAULT_SERIAL: u32 = 1;
const OPUS_HEAD_MAGIC: &[u8] = b"OpusHead";
const OPUS_TAGS_MAGIC: &[u8] = b"OpusTags";
const VENDOR_STRING: &[u8] = b"messenger-rs";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OggOpusStream {
    pub channels: u8,
    pub pre_skip: u16,
    pub input_sample_rate: u32,
    pub packets: Vec<Vec<u8>>,
    pub last_granule_position: u64,
}

impl OggOpusStream {
    /// Computes stream duration in milliseconds from the final 48 kHz granule position.
    pub fn duration_ms(&self) -> u32 {
        let effective = self
            .last_granule_position
            .saturating_sub(u64::from(self.pre_skip));
        u32::try_from(effective / 48).unwrap_or(u32::MAX)
    }
}

/// Wraps raw Opus audio packets into an RFC 7845-compliant Ogg/Opus stream.
pub fn wrap_opus_packets_in_ogg(
    packets: &[Vec<u8>],
    input_sample_rate: u32,
    channels: u8,
    pre_skip: u16,
    samples_per_packet_48k: u64,
) -> Result<Vec<u8>, String> {
    if channels == 0 || channels > 2 {
        return Err("channels must be 1 or 2".to_owned());
    }
    let mut out = Cursor::new(Vec::new());
    let mut writer = PacketWriter::new(&mut out);

    // 1. Identification header (`OpusHead`, 19 bytes for channel mapping family 0).
    let mut head = Vec::with_capacity(19);
    head.extend_from_slice(OPUS_HEAD_MAGIC);
    head.push(1); // version
    head.push(channels);
    head.extend_from_slice(&pre_skip.to_le_bytes());
    head.extend_from_slice(&input_sample_rate.to_le_bytes());
    head.extend_from_slice(&0_i16.to_le_bytes()); // output gain
    head.push(0); // mapping family 0
    writer
        .write_packet(head, DEFAULT_SERIAL, PacketWriteEndInfo::EndPage, 0)
        .map_err(|e| e.to_string())?;

    // 2. Comment header (`OpusTags`).
    let mut tags = Vec::with_capacity(16 + VENDOR_STRING.len());
    tags.extend_from_slice(OPUS_TAGS_MAGIC);
    let vendor_len = u32::try_from(VENDOR_STRING.len()).unwrap_or(0);
    tags.extend_from_slice(&vendor_len.to_le_bytes());
    tags.extend_from_slice(VENDOR_STRING);
    tags.extend_from_slice(&0_u32.to_le_bytes()); // user comment count = 0
    writer
        .write_packet(tags, DEFAULT_SERIAL, PacketWriteEndInfo::EndPage, 0)
        .map_err(|e| e.to_string())?;

    // 3. Audio packets with 48 kHz granule positions.
    let mut granule = u64::from(pre_skip);
    for (idx, packet) in packets.iter().enumerate() {
        granule = granule.saturating_add(samples_per_packet_48k);
        let end_info = if idx + 1 == packets.len() {
            PacketWriteEndInfo::EndStream
        } else {
            PacketWriteEndInfo::NormalPacket
        };
        writer
            .write_packet(packet.clone(), DEFAULT_SERIAL, end_info, granule)
            .map_err(|e| e.to_string())?;
    }
    Ok(out.into_inner())
}

/// Parses an Ogg/Opus container, validating `OpusHead` and extracting audio packets.
pub fn parse_ogg_opus_packets(bytes: &[u8]) -> Result<OggOpusStream, String> {
    let mut reader = PacketReader::new(Cursor::new(bytes));
    let head_pkt = reader
        .read_packet()
        .map_err(|e| format!("failed reading Ogg head: {e}"))?
        .ok_or_else(|| "empty Ogg stream".to_owned())?;
    if head_pkt.data.len() < 19 || !head_pkt.data.starts_with(OPUS_HEAD_MAGIC) {
        return Err("missing valid OpusHead packet".to_owned());
    }
    let channels = head_pkt.data[9];
    let pre_skip = u16::from_le_bytes([head_pkt.data[10], head_pkt.data[11]]);
    let input_sample_rate = u32::from_le_bytes([
        head_pkt.data[12],
        head_pkt.data[13],
        head_pkt.data[14],
        head_pkt.data[15],
    ]);

    let tags_pkt = reader
        .read_packet()
        .map_err(|e| format!("failed reading Ogg tags: {e}"))?
        .ok_or_else(|| "missing OpusTags packet".to_owned())?;
    if !tags_pkt.data.starts_with(OPUS_TAGS_MAGIC) {
        return Err("invalid OpusTags packet".to_owned());
    }

    let mut packets = Vec::new();
    let mut last_granule_position = 0_u64;
    while let Some(pkt) = reader
        .read_packet()
        .map_err(|e| format!("failed reading Ogg audio packet: {e}"))?
    {
        last_granule_position = last_granule_position.max(pkt.absgp_page());
        packets.push(pkt.data);
    }

    Ok(OggOpusStream {
        channels,
        pre_skip,
        input_sample_rate,
        packets,
        last_granule_position,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ogg_opus_mux_and_parse_roundtrip() -> Result<(), String> {
        let frames = vec![vec![0xF8, 0xFF, 0xFE]; 50]; // 50 x 20ms = 1000ms
        let muxed = wrap_opus_packets_in_ogg(&frames, 48_000, 1, 312, 960)?;
        assert!(muxed.starts_with(b"OggS"));

        let parsed = parse_ogg_opus_packets(&muxed)?;
        assert_eq!(parsed.channels, 1);
        assert_eq!(parsed.pre_skip, 312);
        assert_eq!(parsed.input_sample_rate, 48_000);
        assert_eq!(parsed.packets.len(), 50);
        assert_eq!(parsed.duration_ms(), 1000);
        Ok(())
    }
}
