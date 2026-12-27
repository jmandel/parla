//! Decoding recordings and writing WAV. WAV and AIFF follow Praat's `melder_audiofiles.cpp`
//! (Paul Boersma, David Weenink, Erez Volk); the compressed formats are decoded by Symphonia.
//!
//! Files are untrusted: a size in a header is only ever compared with the bytes that are there.
use crate::{Error, Result, Sound};

/// Total over all channels. A small compressed file can expand without limit; this is 4 GB of samples.
const MAX_SAMPLES: usize = 1 << 29;

/// Decode WAV, AIFF, FLAC, MP3, OGG or M4A at the file's own sample rate (never resampled).
/// Integer samples are scaled as Praat does (16-bit: divided by 32768).
///
/// Encoders for compressed formats add silence at the start and the end. It is left out where the file tells how
/// much, as OGG and nearly all M4A files do (edit list, or the tag iTunSMPB). An edit list can also say that the audio
/// starts later; that time is then silent, as in a player. MP3 is timed as in Praat. A stream of AAC without a
/// container (.aac), and an M4A file with neither edit list nor tag, do not tell. They are decoded as they are, so
/// that the recording usually starts 1024 or 2112 samples late: any correction would be a guess.
pub fn decode(bytes: &[u8]) -> Result<Sound> {
    let sound = match (bytes.get(..4), bytes.get(8..12)) {
        (Some(b"RIFF" | b"RF64"), Some(b"WAVE" | b"CDDA")) => decode_wav(bytes),
        (Some(b"FORM"), Some(b"AIFF" | b"AIFC")) => decode_aiff(bytes),
        _ if bytes.is_empty() => Err(format_error("The file is empty.")),
        #[cfg(feature = "compressed")]
        _ => compressed::decode(bytes),
        #[cfg(not(feature = "compressed"))]
        _ => Err(format_error("Only WAV and AIFF can be opened here.")),
    }?;
    if sound.channels.iter().flatten().any(|x| !x.is_finite()) {
        return Err(format_error(
            "The recording contains samples that are not numbers.",
        ));
    }
    Ok(sound)
}

fn format_error(message: impl Into<String>) -> Error {
    Error::Format {
        message: message.into(),
        line: None,
    }
}

fn sound(sample_rate: f64, channels: Vec<Vec<f64>>) -> Result<Sound> {
    if !(1.0..=1e7).contains(&sample_rate) {
        return Err(format_error(format!(
            "The file gives an impossible sample rate ({sample_rate} Hz)."
        )));
    }
    if channels.first().is_none_or(Vec::is_empty) {
        return Err(format_error("The file contains no audio samples."));
    }
    let mut sound = Sound::new(sample_rate, channels);
    // Praat computes the duration this way, not as nx * dx.
    sound.axis.xmax = sound.axis.nx as f64 / sample_rate;
    Ok(sound)
}

// ---- Uncompressed audio ----

#[derive(Clone, Copy, Debug, PartialEq)]
enum Encoding {
    Unsigned8,
    Signed8,
    Int16,
    Int24,
    Int32,
    Float32,
    Float64,
    MuLaw,
    ALaw,
}

impl Encoding {
    /// Sample widths that are not whole bytes are padded at the low end, so only the number of bytes matters.
    fn integer(bits: u16, eight: Encoding) -> Result<Encoding> {
        match bits {
            1..=8 => Ok(eight),
            9..=16 => Ok(Encoding::Int16),
            17..=24 => Ok(Encoding::Int24),
            25..=32 => Ok(Encoding::Int32),
            _ => Err(format_error(format!(
                "Samples of {bits} bits are not supported."
            ))),
        }
    }

    fn float(bits: u16) -> Result<Encoding> {
        match bits {
            32 => Ok(Encoding::Float32),
            64 => Ok(Encoding::Float64),
            _ => Err(format_error(format!(
                "Floating-point samples of {bits} bits are not supported."
            ))),
        }
    }

    fn bytes(self) -> usize {
        match self {
            Encoding::Unsigned8 | Encoding::Signed8 | Encoding::MuLaw | Encoding::ALaw => 1,
            Encoding::Int16 => 2,
            Encoding::Int24 => 3,
            Encoding::Int32 | Encoding::Float32 => 4,
            Encoding::Float64 => 8,
        }
    }

    /// `b` holds one sample, least significant byte first.
    fn value(self, b: [u8; 8]) -> f64 {
        match self {
            Encoding::Unsigned8 => b[0] as f64 * (1.0 / 128.0) - 1.0,
            Encoding::Signed8 => b[0] as i8 as f64 * (1.0 / 128.0),
            Encoding::Int16 => i16::from_le_bytes([b[0], b[1]]) as f64 * (1.0 / 32768.0),
            Encoding::Int24 => {
                (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f64 * (1.0 / 8388608.0)
            }
            Encoding::Int32 => {
                i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64 * (1.0 / 2147483648.0)
            }
            Encoding::Float32 => f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64,
            Encoding::Float64 => f64::from_le_bytes(b),
            Encoding::MuLaw => mu_law(b[0]) as f64 * (1.0 / 32768.0),
            Encoding::ALaw => a_law(b[0]) as f64 * (1.0 / 32768.0),
        }
    }
}

/// ITU-T G.711, on a 16-bit scale.
fn mu_law(byte: u8) -> i32 {
    let b = !byte as i32;
    let magnitude = ((((b & 0x0F) << 3) + 0x84) << ((b & 0x70) >> 4)) - 0x84;
    if b & 0x80 != 0 {
        -magnitude
    } else {
        magnitude
    }
}

fn a_law(byte: u8) -> i32 {
    let b = (byte ^ 0x55) as i32;
    let step = (b & 0x0F) << 4;
    let magnitude = match (b & 0x70) >> 4 {
        0 => step + 8,
        segment => (step + 0x108) << (segment - 1),
    };
    if b & 0x80 != 0 {
        magnitude
    } else {
        -magnitude
    }
}

/// Interleaved samples. An incomplete last frame is dropped, so a truncated file gives what it contains.
/// (Praat fills the missing part with silence, up to the length that the header claims.)
fn deinterleave(
    data: &[u8],
    channels: usize,
    encoding: Encoding,
    big_endian: bool,
) -> Result<Vec<Vec<f64>>> {
    let width = encoding.bytes();
    let frames = data.len() / width / channels.max(1);
    if frames == 0 {
        return Err(format_error("The file contains no audio samples."));
    }
    if frames * channels > MAX_SAMPLES {
        return Err(too_long());
    }
    (0..channels)
        .map(|channel| {
            let mut out = Vec::new();
            out.try_reserve_exact(frames).map_err(|_| too_long())?;
            out.extend(data.chunks_exact(width * channels).map(|frame| {
                let sample = &frame[channel * width..][..width];
                let mut le = [0; 8];
                le[..width].copy_from_slice(sample);
                if big_endian {
                    le[..width].reverse();
                }
                encoding.value(le)
            }));
            Ok(out)
        })
        .collect()
}

fn too_long() -> Error {
    format_error("The recording is too long to open.")
}

/// The chunks of a RIFF or IFF file; the last one is cut off where the file ends.
struct Chunks<'a> {
    rest: &'a [u8],
    big_endian: bool,
}

impl<'a> Iterator for Chunks<'a> {
    type Item = (&'a [u8], u32, &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        let (id, tail) = self.rest.split_at_checked(4)?;
        let (size, body) = tail.split_at_checked(4)?;
        let size = [size[0], size[1], size[2], size[3]];
        let size = if self.big_endian {
            u32::from_be_bytes(size)
        } else {
            u32::from_le_bytes(size)
        };
        let here = body.len().min(size as usize);
        // Chunks start at even positions.
        self.rest = &body[body.len().min(here + (here & 1))..];
        Some((id, size, &body[..here]))
    }
}

fn u16_at(b: &[u8], at: usize, big_endian: bool) -> Option<u16> {
    let b = [*b.get(at)?, *b.get(at + 1)?];
    Some(if big_endian {
        u16::from_be_bytes(b)
    } else {
        u16::from_le_bytes(b)
    })
}

fn decode_wav(bytes: &[u8]) -> Result<Sound> {
    let mut format = None;
    let mut data = None;
    for (id, _, body) in (Chunks {
        rest: &bytes[12..],
        big_endian: false,
    }) {
        match id {
            b"fmt " => format = Some(wav_format(body)?),
            b"data" => data = Some(body),
            _ => {}
        }
        // A size of 0xFFFFFFFF ("until the end of the file") leaves nothing to look for.
        if format.is_some() && data.is_some() {
            break;
        }
    }
    let (rate, channels, encoding) =
        format.ok_or_else(|| format_error("This WAV file is damaged: it has no format chunk."))?;
    let data =
        data.ok_or_else(|| format_error("This WAV file is damaged: it has no data chunk."))?;
    sound(rate, deinterleave(data, channels, encoding, false)?)
}

fn wav_format(body: &[u8]) -> Result<(f64, usize, Encoding)> {
    let short = || format_error("This WAV file is damaged: its format chunk is too short.");
    let field = |at| u16_at(body, at, false).ok_or_else(short);
    let channels = field(2)? as usize;
    if channels == 0 {
        return Err(format_error("This WAV file is damaged: it has 0 channels."));
    }
    let rate = field(4)? as u32 | (field(6)? as u32) << 16;
    let bits = match field(14)? {
        0 => 16,
        bits => bits,
    };
    let tag = match field(0)? {
        0xFFFE => field(24)?,
        tag => tag,
    };
    let encoding = match tag {
        1 => Encoding::integer(bits, Encoding::Unsigned8)?,
        3 => Encoding::float(bits)?,
        6 => Encoding::ALaw,
        7 => Encoding::MuLaw,
        _ => {
            return Err(format_error(format!(
                "This WAV file is compressed in a way that is not supported (type {tag})."
            )))
        }
    };
    Ok((rate as f64, channels, encoding))
}

fn decode_aiff(bytes: &[u8]) -> Result<Sound> {
    let aifc = &bytes[8..12] == b"AIFC";
    let mut common = None;
    let mut data = None;
    for (id, _, body) in (Chunks {
        rest: &bytes[12..],
        big_endian: true,
    }) {
        match id {
            b"COMM" => common = Some(aiff_common(body, aifc)?),
            b"SSND" => {
                let offset = match body.get(..4) {
                    Some(b) => u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize,
                    None => 0,
                };
                data = Some(body.get(8..).and_then(|b| b.get(offset..)).unwrap_or(&[]));
            }
            _ => {}
        }
        if common.is_some() && data.is_some() {
            break;
        }
    }
    let common =
        common.ok_or_else(|| format_error("This AIFF file is damaged: it has no common chunk."))?;
    let mut data =
        data.ok_or_else(|| format_error("This AIFF file is damaged: it has no sound data."))?;
    let claimed = common
        .frames
        .checked_mul(common.channels * common.encoding.bytes());
    if let Some(claimed) = claimed.filter(|&n| n < data.len()) {
        data = &data[..claimed];
    }
    let channels = deinterleave(data, common.channels, common.encoding, common.big_endian)?;
    sound(common.rate, channels)
}

struct AiffCommon {
    channels: usize,
    frames: usize,
    rate: f64,
    encoding: Encoding,
    big_endian: bool,
}

fn aiff_common(body: &[u8], aifc: bool) -> Result<AiffCommon> {
    let short = || format_error("This AIFF file is damaged: its common chunk is too short.");
    let field = |at| u16_at(body, at, true).ok_or_else(short);
    let channels = field(0)? as usize;
    if channels == 0 {
        return Err(format_error(
            "This AIFF file is damaged: it has 0 channels.",
        ));
    }
    let frames = (field(2)? as usize) << 16 | field(4)? as usize;
    let bits = field(6)?;
    let rate = extended(body.get(8..18).ok_or_else(short)?);
    let compression = if aifc {
        body.get(18..22).ok_or_else(short)?
    } else {
        b"NONE"
    };
    let integer = |big_endian| Ok((Encoding::integer(bits, Encoding::Signed8)?, big_endian));
    let (encoding, big_endian) = match compression {
        b"NONE" | b"twos" => integer(true),
        b"sowt" => integer(false),
        b"fl32" | b"FL32" => Ok((Encoding::Float32, true)),
        b"fl64" | b"FL64" => Ok((Encoding::Float64, true)),
        b"ulaw" | b"ULAW" => Ok((Encoding::MuLaw, true)),
        b"alaw" | b"ALAW" => Ok((Encoding::ALaw, true)),
        other => Err(format_error(format!(
            "This AIFF file is compressed in a way that is not supported (type \"{}\").",
            String::from_utf8_lossy(other).escape_debug()
        ))),
    }?;
    Ok(AiffCommon {
        channels,
        frames,
        rate,
        encoding,
        big_endian,
    })
}

/// An 80-bit floating-point number, most significant byte first. Not a number when out of range.
fn extended(b: &[u8]) -> f64 {
    let exponent = (b[0] as i32 & 0x7F) << 8 | b[1] as i32;
    let mantissa = b[2..10].iter().fold(0u64, |m, &x| m << 8 | x as u64);
    if b[0] & 0x80 != 0 || exponent == 0x7FFF {
        return f64::NAN;
    }
    mantissa as f64 * 2f64.powi(exponent - 16383 - 63)
}

#[cfg(feature = "compressed")]
mod compressed;
#[cfg(feature = "compressed")]
mod mp4;

// ---- Writing ----

/// 16-bit PCM WAV; also returns how many samples had to be clipped.
pub fn encode_wav(sound: &Sound) -> (Vec<u8>, usize) {
    let channels = sound.channels.len();
    let rate = (sound.sample_rate() - 0.5).ceil() as u32;
    let data_size = 2 * channels * sound.axis.nx;
    // Praat writes the extensible header for more than two channels.
    let extensible = channels > 2;
    let format_size = if extensible { 40 } else { 16 };

    let mut out = Vec::with_capacity(28 + format_size + data_size);
    out.extend(b"RIFF");
    out.extend((20 + format_size as u32 + data_size as u32).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend((format_size as u32).to_le_bytes());
    out.extend(if extensible { 0xFFFEu16 } else { 1 }.to_le_bytes());
    out.extend((channels as u16).to_le_bytes());
    out.extend(rate.to_le_bytes());
    out.extend((rate * 2 * channels as u32).to_le_bytes());
    out.extend((2 * channels as u16).to_le_bytes());
    out.extend(16u16.to_le_bytes());
    if extensible {
        out.extend(22u16.to_le_bytes());
        out.extend(16u16.to_le_bytes());
        out.extend(0u32.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(b"\x00\x00\x00\x00\x10\x00\x80\x00\x00\xAA\x00\x38\x9B\x71");
    }
    out.extend(b"data");
    out.extend((data_size as u32).to_le_bytes());

    let mut clipped = 0;
    for i in 0..sound.axis.nx {
        for channel in &sound.channels {
            let value = (channel[i] * 32768.0).round();
            if !(-32768.0..=32767.0).contains(&value) {
                clipped += 1;
            }
            // The cast saturates.
            out.extend((value as i16).to_le_bytes());
        }
    }
    (out, clipped)
}
