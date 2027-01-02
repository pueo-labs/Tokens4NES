//! 16-bit WAV files: recordings out, samples in.

/// Sound as 16-bit samples. Stereo samples alternate left and right.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sound {
    pub rate: u32,
    pub channels: u16,
    pub samples: Vec<i16>,
}

/// Write `sound` as a WAV file.
pub fn write(sound: &Sound) -> Result<Vec<u8>, String> {
    let Sound {
        rate,
        channels,
        samples,
    } = sound;
    if *rate == 0 || !(1..=8).contains(channels) {
        return Err("a WAV file needs a sample rate and 1 to 8 channels".into());
    }
    if !samples.len().is_multiple_of(usize::from(*channels)) {
        return Err("the last moment of sound is missing a channel".into());
    }
    let frame = channels * 2;
    let too_long = "this sound is too long for a WAV file";
    let bytes = u32::try_from(samples.len() * 2).map_err(|_| too_long)?;
    let all = bytes.checked_add(36).ok_or(too_long)?;
    let per_second = rate
        .checked_mul(u32::from(frame))
        .ok_or("the sample rate is too high")?;

    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend(b"RIFF");
    out.extend(all.to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(channels.to_le_bytes());
    out.extend(rate.to_le_bytes());
    out.extend(per_second.to_le_bytes());
    out.extend(frame.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    out.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
    Ok(out)
}

/// Read a WAV file. Anything but plain 16-bit sound is refused by name.
pub fn read(bytes: &[u8]) -> Result<Sound, String> {
    if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err("this is not a WAV file".into());
    }
    let mut format = None;
    let mut rest = &bytes[12..];
    while let Some((head, body)) = rest.split_at_checked(8) {
        let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        let data = body.get(..size).ok_or("this WAV file is cut short")?;
        match &head[..4] {
            b"fmt " => format = Some(read_format(data)?),
            b"data" => {
                let (channels, rate) = format.ok_or("this WAV file has sound before its format")?;
                if !size.is_multiple_of(usize::from(channels) * 2) {
                    return Err("this WAV file is cut short".into());
                }
                let samples = data
                    .as_chunks()
                    .0
                    .iter()
                    .map(|two| i16::from_le_bytes(*two))
                    .collect();
                return Ok(Sound {
                    rate,
                    channels,
                    samples,
                });
            }
            _ => {}
        }
        // Blocks start on even addresses. The last one may lack its padding.
        rest = body.get(size + size % 2..).unwrap_or_default();
    }
    Err("this WAV file holds no sound".into())
}

fn read_format(data: &[u8]) -> Result<(u16, u32), String> {
    if data.len() < 16 {
        return Err("this WAV file is cut short".into());
    }
    let word = |at: usize| u16::from_le_bytes([data[at], data[at + 1]]);
    let rate = u32::from_le_bytes([data[4], data[5], data[6], data[7]]);
    let (mut kind, channels, frame, bits) = (word(0), word(2), word(12), word(14));
    if kind == 0xfffe && data.len() >= 26 {
        kind = word(24); // The long form keeps the real kind here.
    }
    if kind != 1 || bits != 16 {
        return Err("save this WAV as 16-bit PCM".into());
    }
    if rate == 0 || !(1..=8).contains(&channels) || frame != channels * 2 {
        return Err("this WAV file has a damaged format block".into());
    }
    Ok((channels, rate))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stereo() -> Sound {
        Sound {
            rate: 44_100,
            channels: 2,
            samples: vec![0, -1, i16::MAX, i16::MIN, 258, -300],
        }
    }

    #[test]
    fn what_is_written_reads_back() {
        let bytes = write(&stereo()).unwrap();
        assert_eq!(bytes.len(), 44 + 12);
        assert_eq!(read(&bytes).unwrap(), stereo());
        let mono = Sound {
            channels: 1,
            samples: Vec::new(),
            ..stereo()
        };
        assert_eq!(read(&write(&mono).unwrap()).unwrap(), mono);
    }

    #[test]
    fn skips_blocks_it_does_not_know() {
        let bytes = write(&stereo()).unwrap();
        let mut noted = bytes[..12].to_vec();
        noted.extend(b"LIST\x03\0\0\0abc\0");
        noted.extend(&bytes[12..]);
        assert_eq!(read(&noted).unwrap(), stereo());
    }

    #[test]
    fn refuses_damage_and_other_formats() {
        let bytes = write(&stereo()).unwrap();
        for end in 0..bytes.len() {
            assert!(read(&bytes[..end]).is_err(), "cut at {end}");
        }
        for (at, value) in [(20, 3), (34, 24), (22, 0), (24, 0), (32, 2)] {
            let mut bad = bytes.clone();
            bad[at] = value;
            bad[at + 1] = 0;
            assert!(read(&bad).is_err(), "byte {at}");
        }
    }

    #[test]
    fn refuses_to_write_nonsense() {
        let odd = Sound {
            samples: vec![1, 2, 3],
            ..stereo()
        };
        assert!(write(&odd).is_err());
        let silent = Sound {
            rate: 0,
            ..stereo()
        };
        assert!(write(&silent).is_err());
    }
}
