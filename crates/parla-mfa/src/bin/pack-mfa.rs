//! Packs a published model and its dictionary for the web app.   usage: pack-mfa MODELDIR DICT OUTDIR [step of means] [of variances]
//! Writes model.data and dictionary.data; web/scripts/pack-mfa.ts compresses them.
use parla_mfa::{kaldi, lexicon::Lexicon, pack};
use std::{fs, path::Path};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, dictionary, out, steps @ ..] = &args[..] else {
        return Err("usage: pack-mfa MODELDIR DICT OUTDIR".into());
    };
    let read = |path: &Path| fs::read(path).map_err(|e| format!("{}: {e}", path.display()));
    let text = |path: &Path| String::from_utf8(read(path)?).map_err(|e| e.to_string());
    let file = |name: &str| Path::new(folder).join(name);
    let mut wanted = pack::Steps::STANDARD;
    for (step, given) in [&mut wanted.mean, &mut wanted.variance]
        .into_iter()
        .zip(steps)
    {
        *step = given.parse().map_err(|_| "a step is a number")?;
    }
    // The model for one pass, without adaptation to the speaker.
    let model = kaldi::read(
        &read(&file("final.alimdl"))?,
        &read(&file("tree"))?,
        &read(&file("lda.mat"))?,
        &text(&file("phones.txt"))?,
    )?;
    let lexicon = Lexicon::parse(&text(Path::new(dictionary))?, |p| model.phone(p))?;
    let write = |name: &str, bytes: Vec<u8>| {
        fs::write(Path::new(out).join(name), bytes).map_err(|e| e.to_string())
    };
    write("model.data", pack::pack(&model, wanted))?;
    let packed = pack::pack_lexicon(&lexicon);
    if pack::unpack_lexicon(&packed)? != lexicon {
        return Err("the packed dictionary differs".into());
    }
    write("dictionary.data", packed)?;
    println!(
        "{} mixtures, {} words",
        model.mixtures.number(),
        lexicon.len()
    );
    Ok(())
}
