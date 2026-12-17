//! Mono 16-bit WAV bytes.

/// Encodes mono samples as a 16-bit PCM WAV file. Values outside -1 to 1 are limited,
/// and values that are not numbers become silence.
pub fn encode(samples: &[f32], rate: u32) -> Vec<u8> {
    let bytes = (samples.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + samples.len() * 2);
    v.extend(b"RIFF");
    v.extend((36 + bytes).to_le_bytes());
    v.extend(b"WAVEfmt ");
    v.extend(16u32.to_le_bytes());
    v.extend(1u16.to_le_bytes()); // PCM
    v.extend(1u16.to_le_bytes()); // one channel
    v.extend(rate.to_le_bytes());
    v.extend(rate.saturating_mul(2).to_le_bytes());
    v.extend(2u16.to_le_bytes());
    v.extend(16u16.to_le_bytes());
    v.extend(b"data");
    v.extend(bytes.to_le_bytes());
    for s in samples {
        let s = if s.is_nan() { 0.0 } else { s.clamp(-1.0, 1.0) };
        v.extend(((s * 32767.0).round() as i16).to_le_bytes());
    }
    v
}

/// Reads 16-bit PCM WAV bytes. Returns the samples and the rate. Several channels are
/// averaged into one. Other formats give an error message.
pub fn decode(bytes: &[u8]) -> Result<(Vec<f32>, u32), &'static str> {
    if bytes.get(0..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err("not a WAV file");
    }
    let u16_at = |i: usize| bytes.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |i: usize| bytes.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let mut at = 12;
    let mut form: Option<(usize, u32)> = None;
    while let (Some(id), Some(len)) = (bytes.get(at..at + 4), u32_at(at + 4)) {
        let body = at + 8;
        if id == b"fmt " {
            let (Some(kind), Some(ch), Some(rate), Some(bits)) = (u16_at(body), u16_at(body + 2), u32_at(body + 4), u16_at(body + 14))
            else {
                return Err("the format chunk is cut short");
            };
            if kind != 1 || bits != 16 || ch == 0 {
                return Err("only 16-bit PCM is supported");
            }
            form = Some((usize::from(ch), rate));
        } else if id == b"data" {
            let (ch, rate) = form.ok_or("the data comes before the format")?;
            // A file that was cut off still gives the samples it has.
            let end = body.saturating_add(len as usize).min(bytes.len());
            let data = &bytes[body..end];
            let out = data
                .chunks_exact(2 * ch)
                .map(|f| f.as_chunks::<2>().0.iter().map(|b| f32::from(i16::from_le_bytes(*b)) / 32767.0).sum::<f32>() / ch as f32)
                .collect();
            return Ok((out, rate));
        }
        // Chunks start on even offsets.
        let Some(next) = body.checked_add(len as usize).and_then(|n| n.checked_add(len as usize & 1)) else {
            break;
        };
        at = next;
    }
    Err("no audio data found")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_header() {
        let s: Vec<f32> = (0..500).map(|i| (i as f32 * 0.1).sin() * 0.7).collect();
        let b = encode(&s, 22_050);
        assert_eq!(b.len(), 44 + 1000);
        assert_eq!(&b[4..8], &(1036u32).to_le_bytes());
        let (r, rate) = decode(&b).unwrap();
        assert_eq!(rate, 22_050);
        assert_eq!(r.len(), s.len());
        assert!(r.iter().zip(&s).all(|(a, b)| (a - b).abs() < 1.0 / 32_000.0));
    }

    #[test]
    fn limits_loud_and_bad_values() {
        let (r, _) = decode(&encode(&[3.0, -3.0, f32::NAN, f32::INFINITY], 8000)).unwrap();
        assert_eq!(r, [1.0, -1.0, 0.0, 1.0]);
    }

    #[test]
    fn bad_bytes_give_errors() {
        assert!(decode(b"").is_err());
        assert!(decode(b"RIFF....WAVE").is_err());
        let good = encode(&[0.1; 10], 8000);
        for n in 0..good.len() {
            // Must never panic, whatever the length.
            let _ = decode(&good[..n]);
        }
        let mut huge = good.clone();
        huge[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode(&huge).is_err());
    }

    #[test]
    fn skips_other_chunks_and_mixes_channels() {
        let mut b = b"RIFF\0\0\0\0WAVELIST".to_vec();
        b.extend(3u32.to_le_bytes());
        b.extend([1, 2, 3, 0]);
        b.extend(b"fmt ");
        b.extend(16u32.to_le_bytes());
        b.extend([1, 0, 2, 0]);
        b.extend(8000u32.to_le_bytes());
        b.extend(32_000u32.to_le_bytes());
        b.extend([4, 0, 16, 0]);
        b.extend(b"data");
        b.extend(4u32.to_le_bytes());
        b.extend(32767i16.to_le_bytes());
        b.extend(0i16.to_le_bytes());
        assert_eq!(decode(&b).unwrap(), (vec![0.5], 8000));
    }
}
