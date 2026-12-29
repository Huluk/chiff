//! Audio in: a WAV, AIFF, FLAC or WavPack file, and halved to a working rate.

use std::io::{Cursor, Read};
use std::path::Path;

use crate::{Error, Result, fail};

/// Mono samples at `rate` Hz, full scale ±1.
#[derive(Debug, Clone, PartialEq)]
pub struct Audio {
    /// The samples.
    pub samples: Vec<f64>,
    /// Their rate in Hz.
    pub rate: u32,
}

impl Audio {
    /// The WAV file at `path` (integer of 16, 24 or 32 bits, or 32-bit
    /// float), its channels mixed to mono by their mean. Refused below
    /// 1400 Hz, where no pitch is found, and with samples not finite.
    pub fn read_wav(path: &Path) -> Result<Audio> {
        let channels = Audio::read_wav_channels(path)?;
        let count = channels.len() as f64;
        Ok(Audio {
            samples: (0..channels[0].samples.len())
                .map(|i| channels.iter().map(|c| c.samples[i]).sum::<f64>() / count)
                .collect(),
            rate: channels[0].rate,
        })
    }

    /// The channels of the WAV file at `path`, each alone, of the formats
    /// [`Audio::read_wav`] reads.
    pub fn read_wav_channels(path: &Path) -> Result<Vec<Audio>> {
        let at = |e: hound::Error| Error::new(format!("{}: {e}", path.display()));
        let bytes = std::fs::read(path).map_err(crate::io_at(path))?;
        let mut reader = hound::WavReader::new(Cursor::new(bare(bytes))).map_err(at)?;
        let spec = reader.spec();
        let channels = usize::from(spec.channels);
        if spec.sample_rate < 1400 {
            return Err(Error::new(format!(
                "{}: {} Hz, below 1400 Hz",
                path.display(),
                spec.sample_rate
            )));
        }
        let values: Vec<f64> = match (spec.sample_format, spec.bits_per_sample) {
            (hound::SampleFormat::Float, 32) => reader
                .samples::<f32>()
                .map(|s| s.map(f64::from))
                .collect::<std::result::Result<_, _>>()
                .map_err(at)?,
            (hound::SampleFormat::Int, bits @ (16 | 24 | 32)) => {
                let scale = f64::from(1u32 << (bits - 1));
                reader
                    .samples::<i32>()
                    .map(|s| s.map(|v| f64::from(v) / scale))
                    .collect::<std::result::Result<_, _>>()
                    .map_err(at)?
            }
            (format, bits) => {
                return Err(Error::new(format!(
                    "{}: {bits}-bit {format:?} samples",
                    path.display()
                )));
            }
        };
        if values.iter().any(|v| !v.is_finite()) {
            return Err(Error::new(format!(
                "{}: samples not finite",
                path.display()
            )));
        }
        Ok((0..channels)
            .map(|c| Audio {
                samples: values
                    .chunks_exact(channels)
                    .map(|frame| frame[c])
                    .collect(),
                rate: spec.sample_rate,
            })
            .collect())
    }

    /// The channels of the file at `path`, by its name a WAV or FLAC file,
    /// or an AIFF file, mixed to one; whatever its name, WavPack by how it
    /// starts, as GrandOrgue's packages name such files `.wav`.
    pub fn read_channels(path: &Path) -> Result<Vec<Audio>> {
        let mut start = [0; 4];
        let mut file = std::fs::File::open(path).map_err(crate::io_at(path))?;
        if file.read_exact(&mut start).is_ok() && &start == b"wvpk" {
            return Audio::read_wavpack_channels(path);
        }
        match path.extension().and_then(|e| e.to_str()) {
            Some("aif" | "aiff") => Ok(vec![Audio::read_aiff(path)?]),
            Some("flac") => Audio::read_flac_channels(path),
            _ => Audio::read_wav_channels(path),
        }
    }

    /// The channels of the FLAC file at `path`, each alone.
    pub fn read_flac_channels(path: &Path) -> Result<Vec<Audio>> {
        let at = |e: claxon::Error| Error::new(format!("{}: {e}", path.display()));
        let mut reader = claxon::FlacReader::open(path).map_err(at)?;
        let info = reader.streaminfo();
        let scale = f64::from(1u32 << (info.bits_per_sample - 1));
        let mut channels = vec![Vec::new(); info.channels as usize];
        for (i, value) in reader.samples().enumerate() {
            let value = f64::from(value.map_err(at)?) / scale;
            channels[i % info.channels as usize].push(value);
        }
        Ok(channels
            .into_iter()
            .map(|samples| Audio {
                samples,
                rate: info.sample_rate,
            })
            .collect())
    }

    /// The channels of the lossless WavPack file at `path`, of one or two
    /// channels of integers, each alone; refused where a checksum fails.
    pub fn read_wavpack_channels(path: &Path) -> Result<Vec<Audio>> {
        let at = |e: &dyn std::fmt::Display| Error::new(format!("{}: {e}", path.display()));
        let bytes = std::fs::read(path).map_err(crate::io_at(path))?;
        let (first, _) = oxideav_wavpack::parse_block(&bytes).map_err(|e| at(&e))?;
        let flags = first.flags();
        if flags.float_data || flags.hybrid || flags.multichannel_marker != 3 {
            return Err(at(&"not lossless integers in one or two channels"));
        }
        let rate = first.sample_rate().map_err(|e| at(&e))?;
        let rate = rate.ok_or_else(|| at(&"no sample rate"))?;
        let channels = if flags.mono { 1 } else { 2 };
        let scale = f64::from(1u32 << (8 * u32::from(flags.bytes_per_sample()) - 1));
        let (values, whole) = oxideav_wavpack::decode_stream_muted(&bytes).map_err(|e| at(&e))?;
        if !whole {
            return Err(at(&"a checksum differs"));
        }
        let channel = |c: usize| Audio {
            samples: values
                .chunks_exact(channels)
                .map(|frame| f64::from(frame[c]) / scale)
                .collect(),
            rate,
        };
        Ok((0..channels).map(channel).collect())
    }

    /// The uncompressed AIFF file at `path` (8 to 32 bits), its channels
    /// mixed to mono by their mean. Refused below 1400 Hz.
    pub fn read_aiff(path: &Path) -> Result<Audio> {
        let bytes = std::fs::read(path).map_err(crate::io_at(path))?;
        aiff(&bytes).map_err(|e| Error::new(format!("{}: {e}", path.display())))
    }

    /// This audio halved, low-passed before each step, while its rate is
    /// above 1.5 times `rate`: 44.1 kHz to 22.05 kHz, 48 kHz to 24 kHz for
    /// `rate` 22050.
    pub fn halved_to(self, rate: u32) -> Audio {
        let Audio {
            mut samples,
            rate: mut at,
        } = self;
        while f64::from(at) > f64::from(rate) * 1.5 {
            let filter = Biquad::butterworth_low_pass(0.4 * f64::from(at) / 2.0, at);
            filter.run(&mut samples);
            filter.run(&mut samples);
            samples = samples.iter().step_by(2).copied().collect();
            at /= 2;
        }
        Audio { samples, rate: at }
    }
}

fn aiff(bytes: &[u8]) -> Result<Audio> {
    let form = bytes.get(..4) == Some(b"FORM") && bytes.get(8..12) == Some(b"AIFF");
    if !form {
        return fail("not an uncompressed AIFF file");
    }
    let (mut common, mut sound) = (None, None);
    let mut at = 12;
    while let Some(head) = bytes.get(at..at + 8) {
        let size = u32::from_be_bytes([head[4], head[5], head[6], head[7]]) as usize;
        let body = &bytes[at + 8..bytes.len().min((at + 8).saturating_add(size))];
        match &head[..4] {
            b"COMM" => common = Some(body),
            b"SSND" => sound = Some(body),
            _ => {}
        }
        at = (at + 8).saturating_add(size).saturating_add(size % 2);
    }
    let (Some(common), Some(sound)) = (common, sound) else {
        return fail("an AIFF file without format or samples");
    };
    if common.len() < 18 || sound.len() < 8 {
        return fail("an AIFF file cut short");
    }
    let channels = usize::from(u16::from_be_bytes([common[0], common[1]]));
    let bits = u32::from(u16::from_be_bytes([common[6], common[7]]));
    let exponent = i32::from(u16::from_be_bytes([common[8], common[9]]) & 0x7fff) - 16_383;
    let mantissa = common[10..18]
        .iter()
        .fold(0u64, |m, &b| m << 8 | u64::from(b));
    let rate = mantissa as f64 * 2f64.powi(exponent - 63);
    if channels == 0 || !(1..=32).contains(&bits) || !(1400.0..=1e6).contains(&rate) {
        return fail(format!("{channels} channels of {bits} bits at {rate} Hz"));
    }
    let offset = u32::from_be_bytes([sound[0], sound[1], sound[2], sound[3]]) as usize;
    let width = bits.div_ceil(8) as usize;
    let samples = sound
        .get(8usize.saturating_add(offset)..)
        .unwrap_or_default()
        .chunks_exact(width * channels)
        .map(|frame| {
            let sum: f64 = frame
                .chunks_exact(width)
                .map(|s| {
                    let mut word = [0; 4];
                    word[..width].copy_from_slice(s);
                    f64::from(i32::from_be_bytes(word)) / f64::from(1u32 << 31)
                })
                .sum();
            sum / channels as f64
        })
        .collect();
    Ok(Audio {
        samples,
        rate: rate.round() as u32,
    })
}

/// A filter section y = b0 x + b1 x₁ + b2 x₂ − a1 y₁ − a2 y₂.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Biquad {
    pub(crate) b0: f64,
    pub(crate) b1: f64,
    pub(crate) b2: f64,
    pub(crate) a1: f64,
    pub(crate) a2: f64,
}

impl Biquad {
    /// Second-order Butterworth low-pass at `cutoff` Hz, by the bilinear
    /// transform.
    pub(crate) fn butterworth_low_pass(cutoff: f64, rate: u32) -> Biquad {
        Biquad::low_pass(cutoff, rate, std::f64::consts::SQRT_2)
    }

    /// The same, with `width` twice its quality.
    fn low_pass(cutoff: f64, rate: u32, width: f64) -> Biquad {
        let w = 2.0 * std::f64::consts::PI * cutoff / f64::from(rate);
        let alpha = w.sin() / width;
        let cos = w.cos();
        let a0 = 1.0 + alpha;
        let edge = 1.0 - cos;
        Biquad {
            b0: edge / 2.0 / a0,
            b1: edge / a0,
            b2: edge / 2.0 / a0,
            a1: -2.0 * cos / a0,
            a2: (1.0 - alpha) / a0,
        }
    }

    /// Second-order Butterworth high-pass at `cutoff` Hz, by the bilinear
    /// transform.
    pub(crate) fn butterworth_high_pass(cutoff: f64, rate: u32) -> Biquad {
        Biquad::high_pass(cutoff, rate, std::f64::consts::SQRT_2)
    }

    /// See [`Biquad::low_pass`].
    fn high_pass(cutoff: f64, rate: u32, width: f64) -> Biquad {
        let w = 2.0 * std::f64::consts::PI * cutoff / f64::from(rate);
        let alpha = w.sin() / width;
        let cos = w.cos();
        let a0 = 1.0 + alpha;
        let edge = 1.0 + cos;
        Biquad {
            b0: edge / 2.0 / a0,
            b1: -edge / a0,
            b2: edge / 2.0 / a0,
            a1: -2.0 * cos / a0,
            a2: (1.0 - alpha) / a0,
        }
    }

    /// The filters that make a Butterworth low-pass of twice `sections` orders
    /// when run one after another.
    pub(crate) fn steep_low_pass(cutoff: f64, rate: u32, sections: u32) -> Vec<Biquad> {
        let widths = steep_widths(sections);
        widths.map(|w| Biquad::low_pass(cutoff, rate, w)).collect()
    }

    /// The same, a high-pass.
    pub(crate) fn steep_high_pass(cutoff: f64, rate: u32, sections: u32) -> Vec<Biquad> {
        let widths = steep_widths(sections);
        widths.map(|w| Biquad::high_pass(cutoff, rate, w)).collect()
    }

    /// Runs `values` through this filter, from rest, in place.
    pub(crate) fn run(&self, values: &mut [f64]) {
        let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
        for v in values {
            let x = *v;
            let y = self.b0 * x + self.b1 * x1 + self.b2 * x2 - self.a1 * y1 - self.a2 * y2;
            x2 = x1;
            x1 = x;
            y2 = y1;
            y1 = y;
            *v = y;
        }
    }
}

/// Twice the quality of each section of a Butterworth filter.
fn steep_widths(sections: u32) -> impl Iterator<Item = f64> {
    let turn = std::f64::consts::PI / f64::from(4 * sections);
    (0..sections).map(move |k| 1.0 / (f64::from(2 * k + 1) * turn).cos())
}

/// The WAV file `bytes` with its format and its samples alone: hound loses
/// its place after any other chunk of odd length, which a byte follows that
/// its length does not count. As it is where its chunks do not add up.
fn bare(bytes: Vec<u8>) -> Vec<u8> {
    if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return bytes;
    }
    let mut kept = Vec::new();
    let mut at = 12;
    while let Some(head) = bytes.get(at..at + 8) {
        let length = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        let Some(chunk) = bytes.get(at..at + 8 + length) else {
            return bytes;
        };
        let samples = &head[..4] == b"data";
        if samples || &head[..4] == b"fmt " {
            kept.extend_from_slice(chunk);
        }
        if samples {
            let mut out = b"RIFF".to_vec();
            out.extend((kept.len() as u32 + 4).to_le_bytes());
            out.extend(b"WAVE");
            out.extend(kept);
            return out;
        }
        at += 8 + length + length % 2;
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::tests::scratch;

    #[test]
    fn reads_a_wav_mixed_to_mono() {
        let path = scratch("wav").join("stereo.wav");
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 48_000,
            bits_per_sample: 24,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&path, spec).unwrap();
        for (left, right) in [(4_194_304, 0), (-8_388_608, 4_194_304)] {
            writer.write_sample(left).unwrap();
            writer.write_sample(right).unwrap();
        }
        writer.finalize().unwrap();
        let audio = Audio::read_wav(&path).unwrap();
        assert_eq!(audio.rate, 48_000);
        assert_eq!(audio.samples, [0.25, -0.25]);

        // As written, with a chunk of odd length before the samples.
        let mut bytes = std::fs::read(&path).unwrap();
        let data = bytes.windows(4).position(|w| w == b"data").unwrap();
        bytes.splice(data..data, *b"note\x03\0\0\0abc\0");
        let length = bytes.len() as u32 - 8;
        bytes[4..8].copy_from_slice(&length.to_le_bytes());
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(Audio::read_wav(&path).unwrap(), audio);
    }

    #[test]
    fn reads_wavpack_named_wav() {
        let frame = |i: i32| [(i * 37) % 9000 - 4000, 16_384 - i];
        let values: Vec<i32> = (0..3000).flat_map(frame).collect();
        let profile = oxideav_wavpack::DecorrProfile::Normal;
        let mut bytes = oxideav_wavpack::encode_stream_stereo_best(&values, 0, 2, profile).unwrap();
        let path = scratch("wavpack").join("a.wav");
        std::fs::write(&path, &bytes).unwrap();
        let channels = Audio::read_channels(&path).unwrap();
        assert_eq!(channels.len(), 2);
        for (i, frame) in values.chunks(2).enumerate() {
            assert_eq!(channels[0].samples[i], f64::from(frame[0]) / 32_768.0);
            assert_eq!(channels[1].samples[i], f64::from(frame[1]) / 32_768.0);
        }
        let last = bytes.len() - 20;
        bytes[last] ^= 0x55;
        std::fs::write(&path, &bytes).unwrap();
        assert!(Audio::read_channels(&path).is_err());
    }

    #[test]
    fn reads_an_aiff_mixed_to_mono() {
        let mut file = b"FORM\0\0\0\0AIFFCOMM\0\0\0\x12".to_vec();
        file.extend([0, 2, 0, 0, 0, 2, 0, 16]);
        file.extend([0x40, 0x0e, 0xac, 0x44, 0, 0, 0, 0, 0, 0]);
        file.extend(b"SSND\0\0\0\x10\0\0\0\0\0\0\0\0");
        file.extend([0x40, 0, 0, 0, 0x80, 0, 0x40, 0]);
        let audio = aiff(&file).unwrap();
        assert_eq!(audio.rate, 44_100);
        assert_eq!(audio.samples, [0.25, -0.25]);
        assert!(aiff(&file[..30]).is_err());
        assert!(aiff(b"RIFF").is_err());
    }

    #[test]
    fn refuses_rates_below_1400_hz_and_samples_not_finite() {
        let dir = scratch("wav-refused");
        let write = |name: &str, rate: u32, sample: f32| {
            let path = dir.join(name);
            let spec = hound::WavSpec {
                channels: 1,
                sample_rate: rate,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            };
            let mut writer = hound::WavWriter::create(&path, spec).unwrap();
            writer.write_sample(0.5f32).unwrap();
            writer.write_sample(sample).unwrap();
            writer.finalize().unwrap();
            path
        };
        assert!(Audio::read_wav(&write("fine.wav", 1400, 0.25)).is_ok());
        assert!(Audio::read_wav(&write("slow.wav", 1399, 0.25)).is_err());
        assert!(Audio::read_wav(&write("nan.wav", 48_000, f32::NAN)).is_err());
        assert!(Audio::read_wav(&write("inf.wav", 48_000, f32::INFINITY)).is_err());
    }

    #[test]
    fn halving_keeps_what_lies_below_the_cutoff() {
        let tone = |rate: u32, hz: f64, n: usize| -> Vec<f64> {
            (0..n)
                .map(|i| (2.0 * std::f64::consts::PI * hz * i as f64 / f64::from(rate)).sin())
                .collect()
        };
        let audio = Audio {
            samples: tone(48_000, 1000.0, 48_000),
            rate: 48_000,
        }
        .halved_to(22_050);
        assert_eq!(audio.rate, 24_000);
        assert_eq!(audio.samples.len(), 24_000);
        let late = &audio.samples[1000..];
        let peak = late.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        assert!((peak - 1.0).abs() < 0.01, "{peak}");
        let above = Audio {
            samples: tone(48_000, 15_000.0, 48_000),
            rate: 48_000,
        }
        .halved_to(22_050);
        let peak = above.samples[1000..]
            .iter()
            .fold(0.0f64, |m, v| m.max(v.abs()));
        assert!(peak < 0.1, "{peak}");
        let same = Audio {
            samples: vec![0.5; 10],
            rate: 22_050,
        }
        .halved_to(22_050);
        assert_eq!(same.samples, vec![0.5; 10]);
    }
}
