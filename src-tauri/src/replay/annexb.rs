//! The stream's parameter sets, found in a keyframe the encoder wrote (Annex B: units after
//! 00 00 01 start codes). An MP4 needs them in its header; an encoder that doesn't hand them
//! over in its media type has them at the head of every keyframe.

use crate::capture::video::Codec;

/// The parameter sets of `frame`, each after a four-byte start code, in the order they came:
/// SPS and PPS for H.264, VPS, SPS and PPS for HEVC. `None` — the frame has none.
pub fn parameter_sets(frame: &[u8], codec: Codec) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    for unit in units(frame) {
        let Some(&head) = unit.first() else {
            continue;
        };
        let wanted = match codec {
            Codec::H264 => matches!(head & 0x1f, 7 | 8),
            Codec::Hevc => matches!((head >> 1) & 0x3f, 32..=34),
        };
        if wanted {
            out.extend_from_slice(&[0, 0, 0, 1]);
            out.extend_from_slice(unit);
        }
    }
    (!out.is_empty()).then_some(out)
}

/// The units between start codes. A three-byte code's leading zero belongs to no unit: the
/// trailing zeros of a unit before a four-byte code are cut off.
fn units(data: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            starts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    starts
        .iter()
        .enumerate()
        .map(|(n, &from)| {
            let mut to = starts.get(n + 1).map_or(data.len(), |&next| next - 3);
            while to > from && data[to - 1] == 0 {
                to -= 1;
            }
            &data[from..to]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn h264_keeps_sps_and_pps_and_drops_the_picture() {
        let frame = [
            0, 0, 0, 1, 0x67, 1, 2, 3, // SPS
            0, 0, 1, 0x68, 4, 5, // PPS after a three-byte code
            0, 0, 0, 1, 0x65, 9, 9, 9, // IDR slice
        ];
        assert_eq!(
            parameter_sets(&frame, Codec::H264),
            Some(vec![0, 0, 0, 1, 0x67, 1, 2, 3, 0, 0, 0, 1, 0x68, 4, 5])
        );
    }

    #[test]
    fn hevc_keeps_vps_sps_and_pps() {
        let frame = [
            0, 0, 0, 1, 0x40, 1, 7, // VPS (32)
            0, 0, 0, 1, 0x42, 1, 8, // SPS (33)
            0, 0, 0, 1, 0x44, 1, 9, // PPS (34)
            0, 0, 0, 1, 0x26, 1, 0, // IDR (19)
        ];
        let sets = parameter_sets(&frame, Codec::Hevc).expect("sets");
        assert_eq!(sets.len(), 3 * 7);
        assert_eq!(&sets[4..7], &[0x40, 1, 7]);
        assert_eq!(&sets[18..21], &[0x44, 1, 9]);
    }

    #[test]
    fn a_frame_without_sets_has_none() {
        assert_eq!(parameter_sets(&[0, 0, 1, 0x41, 1, 2], Codec::H264), None);
        assert_eq!(parameter_sets(&[], Codec::H264), None);
    }
}
