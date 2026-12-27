/// A WAV file with 16 bits and one channel.
pub fn samples(path: &str) -> Vec<f32> {
    let b = std::fs::read(path).unwrap();
    let mut at = 12;
    while &b[at..at + 4] != b"data" {
        at += 8 + u32::from_le_bytes(b[at + 4..at + 8].try_into().unwrap()) as usize;
    }
    let (pairs, _) = b[at + 8..].as_chunks::<2>();
    pairs
        .iter()
        .map(|s| f32::from(i16::from_le_bytes(*s)) / 32768.0)
        .collect()
}
