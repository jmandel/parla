//! Which part of the decoded audio in an MP4 file is the recording. AAC encoders put 1024 or more samples of silence
//! first and fill up the last block; players know from the edit list, or in files from iTunes from a tag, what to
//! leave out. Symphonia reads neither.
//!
//! The file format is ISO/IEC 14496-12: nested boxes, each with its size and a name of four bytes.

/// A piece of the recording, in samples.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Piece {
    Silence(usize),
    /// Of the decoded audio; `None` = until its end.
    Audio {
        start: usize,
        length: Option<usize>,
    },
}

/// The pieces of track `id` at the sample rate `rate`. `None` if the file does not say, or not understandably.
pub(super) fn pieces(file: &[u8], id: u32, rate: u32) -> Option<Vec<Piece>> {
    let movie = child(file, b"moov")?;
    let track = boxes(movie)
        .filter(|(name, _)| name == b"trak")
        .map(|(_, track)| track)
        .find(|track| track_id(track) == Some(id))?;
    let (media_scale, media_duration) = scale_and_duration(find(track, &[b"mdia", b"mdhd"])?)?;
    let (movie_scale, _) = scale_and_duration(child(movie, b"mvhd")?)?;
    // Positions in the audio are in units of the media's time scale, durations of edits in units of the movie's.
    let samples = |time: u64, scale: u32| (time as f64 * rate as f64 / scale as f64).round();
    let total = samples(media_duration, media_scale);
    // A movie's unit is often 1 ms. If an edit ends as near to the end of the media as that can tell, it ends there.
    let unit = samples(1, movie_scale).max(1.0);

    let edits = find(track, &[b"edts", b"elst"]).and_then(edits);
    let edits = edits.unwrap_or_default();
    let cuts_nothing_off = edits.iter().all(|edit| edit.start.unwrap_or(0) == 0);
    if let (true, Some((delay, count))) = (cuts_nothing_off, itunes_gapless(movie, track)) {
        return Some(vec![Piece::Audio {
            start: samples(delay, media_scale) as usize,
            length: (count > 0).then(|| samples(count, media_scale) as usize),
        }]);
    }
    if edits.is_empty() {
        return None;
    }
    let piece = |edit: &Edit| {
        let duration = samples(edit.duration, movie_scale);
        let Some(start) = edit.start else {
            return Piece::Silence(duration as usize);
        };
        let start = samples(start, media_scale);
        let to_the_end = edit.duration == 0 || (start + duration - total).abs() <= unit;
        let length = if !to_the_end {
            Some(duration as usize)
        } else if total > start {
            Some((total - start) as usize)
        } else {
            None // a file in fragments, whose header gives no duration
        };
        Piece::Audio {
            start: start as usize,
            length,
        }
    };
    Some(edits.iter().map(piece).collect())
}

/// Puts the pieces together. Pieces that lie partly or wholly after the end of the audio give what there is.
/// `None` if the result has more than `limit` samples.
pub(super) fn cut(audio: &[f64], pieces: &[Piece], limit: usize) -> Option<Vec<f64>> {
    let mut result = Vec::new();
    for piece in pieces {
        let (silence, part) = match *piece {
            Piece::Silence(n) => (n, &[][..]),
            Piece::Audio { start, length } => {
                let rest = audio.get(start..).unwrap_or(&[]);
                (0, &rest[..length.unwrap_or(rest.len()).min(rest.len())])
            }
        };
        let size = result.len().checked_add(silence.max(part.len()))?;
        if size > limit {
            return None;
        }
        result.resize(result.len() + silence, 0.0);
        result.extend_from_slice(part);
    }
    Some(result)
}

struct Edit {
    /// In units of the movie's time scale.
    duration: u64,
    /// In units of the media's time scale; `None` = nothing is played.
    start: Option<u64>,
}

fn edits(mut list: &[u8]) -> Option<Vec<Edit>> {
    let long = version(&mut list)? == 1;
    let count = number(&mut list, 4)? as usize;
    let mut edits = Vec::new();
    for _ in 0..count {
        let size = if long { 8 } else { 4 };
        let (duration, start) = (number(&mut list, size)?, number(&mut list, size)?);
        let _speed = number(&mut list, 4)?;
        let nothing = if long { u64::MAX } else { u32::MAX.into() };
        edits.push(Edit {
            duration,
            start: (start != nothing).then_some(start),
        });
    }
    Some(edits)
}

/// The numbers of samples to leave out at the start, and in the recording, from the tag iTunSMPB: hexadecimal numbers,
/// of which the second is the first of these, and the fourth the other.
fn itunes_gapless(movie: &[u8], track: &[u8]) -> Option<(u64, u64)> {
    [movie, track].into_iter().find_map(|owner| {
        let tags = find(find(owner, &[b"udta", b"meta"])?.get(4..)?, &[b"ilst"])?;
        boxes(tags).find_map(|(name, tag)| {
            let is_it = name == b"----" && child(tag, b"name")?.get(4..)? == b"iTunSMPB";
            let text = std::str::from_utf8(child(tag, b"data")?.get(8..)?).ok();
            let mut fields = text.filter(|_| is_it)?.split_whitespace();
            let delay = u64::from_str_radix(fields.nth(1)?, 16).ok()?;
            let count = u64::from_str_radix(fields.nth(1)?, 16).ok()?;
            // More than any encoder needs means that something else is wrong.
            (delay < 1 << 14 && count < 1 << 48).then_some((delay, count))
        })
    })
}

fn track_id(track: &[u8]) -> Option<u32> {
    let mut header = child(track, b"tkhd")?;
    let size = if version(&mut header)? == 1 { 16 } else { 8 };
    let mut rest = header.get(size..)?;
    Some(number(&mut rest, 4)? as u32)
}

/// From the header of the movie or of its media.
fn scale_and_duration(mut header: &[u8]) -> Option<(u32, u64)> {
    let size = if version(&mut header)? == 1 { 8 } else { 4 };
    let mut rest = header.get(2 * size..)?;
    let scale = number(&mut rest, 4)? as u32;
    let duration = number(&mut rest, size)?;
    let unknown = duration == u64::MAX >> (64 - 8 * size);
    (scale > 0).then_some((scale, if unknown { 0 } else { duration }))
}

/// Takes the version and the flags that some boxes begin with.
fn version(content: &mut &[u8]) -> Option<u8> {
    Some((number(content, 4)? >> 24) as u8)
}

fn number(bytes: &mut &[u8], size: usize) -> Option<u64> {
    let (taken, rest) = bytes.split_at_checked(size)?;
    *bytes = rest;
    Some(taken.iter().fold(0, |n, &b| n << 8 | u64::from(b)))
}

/// Names and contents of the boxes that follow each other here, up to the first damaged one.
fn boxes(mut rest: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    std::iter::from_fn(move || {
        let whole = rest;
        let short = number(&mut rest, 4)?;
        let (name, after) = rest.split_at_checked(4)?;
        rest = after;
        let size = match short {
            0 => whole.len() as u64, // the last one
            1 => number(&mut rest, 8)?,
            size => size,
        };
        let header = whole.len() - rest.len();
        let content = whole.get(header..usize::try_from(size).ok()?)?;
        rest = &whole[header + content.len()..];
        Some((name, content))
    })
}

fn child<'a>(content: &'a [u8], name: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(content).find(|b| b.0 == name).map(|b| b.1)
}

fn find<'a>(content: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    path.iter()
        .try_fold(content, |content, name| child(content, name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn atom(name: &[u8; 4], content: &[&[u8]]) -> Vec<u8> {
        let content = content.concat();
        let size = (content.len() as u32 + 8).to_be_bytes();
        [&size[..], name, &content].concat()
    }

    fn words(words: &[u32]) -> Vec<u8> {
        words.iter().flat_map(|w| w.to_be_bytes()).collect()
    }

    /// Track 7 with these edits (duration, start), and perhaps an iTunes tag.
    fn movie(
        movie_scale: u32,
        media: [u32; 2],
        edits: Option<&[[u32; 2]]>,
        tag: Option<&str>,
    ) -> Vec<u8> {
        let list = edits.map_or(Vec::new(), |edits| {
            let mut list = vec![0, edits.len() as u32];
            list.extend(edits.iter().flat_map(|e| [e[0], e[1], 0x10000]));
            atom(b"edts", &[&atom(b"elst", &[&words(&list)])])
        });
        let track = atom(
            b"trak",
            &[
                &atom(b"tkhd", &[&words(&[0, 0, 0, 7, 0])]),
                &list,
                &atom(
                    b"mdia",
                    &[&atom(b"mdhd", &[&words(&[0, 0, 0, media[0], media[1]])])],
                ),
            ],
        );
        let tags = tag.map_or(Vec::new(), |text| {
            let tag = atom(
                b"----",
                &[
                    &atom(b"mean", &[&[0; 4], b"com.apple.iTunes"]),
                    &atom(b"name", &[&[0; 4], b"iTunSMPB"]),
                    &atom(b"data", &[&[0, 0, 0, 1, 0, 0, 0, 0], text.as_bytes()]),
                ],
            );
            let meta = atom(b"meta", &[&[0; 4], &atom(b"ilst", &[&tag])]);
            atom(b"udta", &[&meta])
        });
        let header = atom(b"mvhd", &[&words(&[0, 0, 0, movie_scale, 0])]);
        let other = atom(b"trak", &[&atom(b"tkhd", &[&words(&[0, 0, 0, 6, 0])])]);
        let movie = atom(b"moov", &[&header, &other, &track, &tags]);
        [atom(b"ftyp", &[b"M4A "]), movie].concat()
    }

    const NOTHING: u32 = u32::MAX;
    const TAG: &str = " 00000000 00000840 000001CA 0000000000001000 00000000";

    fn audio(start: usize, length: usize) -> Piece {
        Piece::Audio {
            start,
            length: Some(length),
        }
    }

    #[test]
    fn edits_are_converted_from_their_time_scales() {
        // The same unit everywhere.
        let file = movie(44100, [44100, 58795], Some(&[[57771, 1024]]), None);
        assert_eq!(pieces(&file, 7, 44100), Some(vec![audio(1024, 57771)]));
        assert_eq!(pieces(&file, 6, 44100), None);
        // Milliseconds cannot give the number of samples, but the end of the media can.
        let file = movie(1000, [22050, 14391], Some(&[[606, 1024]]), None);
        assert_eq!(pieces(&file, 7, 22050), Some(vec![audio(1024, 13367)]));
        // An edit that really ends earlier.
        let file = movie(1000, [22050, 14391], Some(&[[500, 1024]]), None);
        assert_eq!(pieces(&file, 7, 22050), Some(vec![audio(1024, 11025)]));
        // Media in other units than samples; fragments without durations.
        let file = movie(600, [90000, 0], Some(&[[0, 5760]]), None);
        let open = Piece::Audio {
            start: 1024,
            length: None,
        };
        assert_eq!(pieces(&file, 7, 16000), Some(vec![open]));
        // Audio that starts later than the movie, and two pieces.
        let edits = [[441, NOTHING], [1000, 1024], [500, 5000]];
        let file = movie(44100, [44100, 99999], Some(&edits), None);
        let expected = vec![Piece::Silence(441), audio(1024, 1000), audio(5000, 500)];
        assert_eq!(pieces(&file, 7, 44100), Some(expected));
    }

    #[test]
    fn the_tag_counts_if_the_edits_do_not_say() {
        let media = [44100, 7168];
        let from_tag = Some(vec![audio(0x840, 0x1000)]);
        for edits in [None, Some(&[[7168, 0]][..])] {
            let file = movie(44100, media, edits, Some(TAG));
            assert_eq!(pieces(&file, 7, 44100), from_tag);
        }
        let file = movie(44100, media, Some(&[[6144, 1024]]), Some(TAG));
        assert_eq!(pieces(&file, 7, 44100), Some(vec![audio(1024, 6144)]));
        let nonsense = movie(44100, media, None, Some(" 0 FFFFFF 0 1000"));
        assert_eq!(pieces(&nonsense, 7, 44100), None);
        assert_eq!(pieces(&movie(44100, media, None, None), 7, 44100), None);
    }

    #[test]
    fn pieces_never_go_beyond_the_audio_or_the_limit() {
        let x = [1.0, 2.0, 3.0, 4.0];
        let all = [Piece::Silence(2), audio(1, 2), audio(3, 9), audio(9, 1)];
        assert_eq!(cut(&x, &all, 5), Some(vec![0.0, 0.0, 2.0, 3.0, 4.0]));
        assert_eq!(cut(&x, &all, 4), None);
        assert_eq!(cut(&x, &[Piece::Silence(usize::MAX)], 1000), None);
    }

    #[test]
    fn damaged_boxes_do_not_panic() {
        let file = movie(1000, [22050, 14391], Some(&[[606, 1024]]), Some(TAG));
        for i in 0..file.len() {
            pieces(&file[..i], 7, 22050);
            for value in [0, 1, 7, 255] {
                let mut file = file.clone();
                file[i] = value;
                if let Some(pieces) = pieces(&file, 7, 22050) {
                    cut(&[0.0; 100], &pieces, 1000);
                }
            }
        }
    }
}
