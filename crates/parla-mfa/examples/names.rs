use parla_espeak::{Synthesiser, TextFormat, Voice};
fn main() {
    let mut s = Synthesiser::new();
    for w in std::env::args().skip(1) {
        for ipa in [false, true] {
            let v = Voice {
                ipa,
                format: TextFormat::TextOnly,
                ..Voice::new("gmw/en-US")
            };
            let speech = s.speak(&v, &w, 175).unwrap();
            println!(
                "{w}: {:?}",
                speech
                    .events
                    .iter()
                    .map(|e| e.name.clone())
                    .collect::<Vec<_>>()
            );
        }
    }
}
