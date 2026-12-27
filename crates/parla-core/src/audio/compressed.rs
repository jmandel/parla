//! FLAC, MP3, OGG and M4A by Symphonia; the timing of MP3 is that of Praat's `mp3.cpp` (Erez Volk).
use super::{format_error, mp4, sound, too_long, MAX_SAMPLES};
use crate::{Result, Sound};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as CodecError;
use symphonia::core::formats::{probe::Hint, TrackType};
use symphonia::core::io::MediaSourceStream;

/// Praat's allowance for the silence that MP3 encoders and decoders put first (`mp3.cpp`), so that
/// times in an annotation mean the same in both programs.
const MP3_DELAY: usize = 529 + 96;

/// Praat's MP3 decoder (libmad) reads a frame only if at least this many bytes follow it, so that the
/// last frame of most files is lost. Doing the same gives recordings the same duration.
const MP3_GUARD: usize = 8;

/// Whether the first MP3 frame holds information about the file instead of audio. Praat reads it as a frame of silence.
fn starts_with_info_frame(bytes: &[u8]) -> bool {
    let tag = match bytes {
        [b'I', b'D', b'3', _, _, _, a, b, c, d, ..] => {
            10 + [a, b, c, d]
                .iter()
                .fold(0, |n, &&x| n << 7 | (x & 0x7F) as usize)
        }
        _ => 0,
    };
    let rest = bytes.get(tag..).unwrap_or(&[]);
    let start = rest
        .windows(2)
        .position(|w| w[0] == 0xFF && w[1] & 0xE0 == 0xE0)
        .unwrap_or(0);
    // The header and side information before the tag take at most 38 bytes.
    let head = &rest[start..rest.len().min(start + 42)];
    head.windows(4)
        .any(|w| matches!(w, b"Xing" | b"Info" | b"VBRI"))
}

pub fn decode(bytes: &[u8]) -> Result<Sound> {
    let unknown = || {
        format_error("This is not a recording that can be opened. WAV, AIFF, FLAC, MP3, OGG and M4A are supported.")
    };
    // Symphonia needs to own its input.
    let source = std::io::Cursor::new(bytes.to_vec());
    let stream = MediaSourceStream::new(Box::new(source), Default::default());
    let mut reader = symphonia::default::get_probe()
        .probe(&Hint::new(), stream, Default::default(), Default::default())
        .map_err(|_| unknown())?;
    let track = reader
        .default_track(TrackType::Audio)
        .ok_or_else(|| format_error("No audio that can be read was found in this file. Record with Record here, or convert the file to WAV or FLAC."))?;
    let track_id = track.id;
    let parameters = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| format_error("No audio that can be read was found in this file. Record with Record here, or convert the file to WAV or FLAC."))?;
    let is_mp3 = reader.format_info().short_name == "mp3";
    let is_mp4 = reader.format_info().short_name == "isomp4";
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(
            parameters,
            &AudioDecoderOptions::default().gapless(!is_mp3),
        )
        .map_err(|_| format_error("The audio in this file is compressed in a way that is not supported. Record with Record here, or convert the file to WAV or FLAC."))?;

    let mut rate = 0;
    let mut channels: Vec<Vec<f64>> = Vec::new();
    let mut block: Vec<Vec<f64>> = Vec::new();
    // Packets that could not be decoded before the first good one.
    let mut missing = 0;
    let mut info_frame = 0;
    let mut unread_by_praat = 0;
    // A file that ends too early gives what it contains.
    while let Ok(Some(packet)) = reader.next_packet() {
        if packet.track_id != track_id {
            continue;
        }
        if is_mp3 {
            let last = (0..MP3_GUARD.min(bytes.len()))
                .any(|after| bytes[..bytes.len() - after].ends_with(&packet.data));
            unread_by_praat = if last { packet.dur.get() as usize } else { 0 };
        }
        let audio = match decoder.decode(&packet) {
            Ok(audio) => audio,
            Err(CodecError::DecodeError(_) | CodecError::IoError(_)) => {
                // Silence instead, so that everything after it keeps its time.
                let frames = (packet.dur.get() as usize).min(1 << 16);
                missing += frames;
                for channel in &mut channels {
                    channel.resize(channel.len() + frames, 0.0);
                }
                continue;
            }
            Err(_) => break,
        };
        audio.copy_to_vecs_planar(&mut block);
        if channels.is_empty() {
            rate = audio.spec().rate();
            channels = vec![vec![0.0; missing]; block.len()];
            info_frame = block.first().map_or(0, Vec::len);
        }
        if rate != audio.spec().rate() || channels.len() != block.len() {
            return Err(format_error(
                "The sample rate or the number of channels changes within this file.",
            ));
        }
        if (channels[0].len() + block[0].len()) * channels.len() > MAX_SAMPLES {
            return Err(too_long());
        }
        for (channel, new) in channels.iter_mut().zip(&block) {
            channel.try_reserve(new.len()).map_err(|_| too_long())?;
            channel.extend_from_slice(new);
        }
    }
    if channels.is_empty() {
        return Err(format_error("No audio in this file could be decoded."));
    }
    if is_mp3 {
        let lead = if starts_with_info_frame(bytes) {
            info_frame
        } else {
            0
        };
        for channel in &mut channels {
            channel.truncate(channel.len().saturating_sub(unread_by_praat));
            if lead > MP3_DELAY {
                channel.splice(..0, std::iter::repeat_n(0.0, lead - MP3_DELAY));
            } else {
                channel.drain(..(MP3_DELAY - lead).min(channel.len()));
            }
        }
    }
    let pieces = is_mp4.then(|| mp4::pieces(bytes, track_id, rate)).flatten();
    if let Some(pieces) = pieces {
        let limit = MAX_SAMPLES / channels.len();
        for channel in &mut channels {
            *channel = mp4::cut(channel, &pieces, limit).ok_or_else(too_long)?;
        }
    }
    sound(rate as f64, channels)
}
