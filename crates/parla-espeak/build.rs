//! Compiles third_party/espeak-ng and lists its data files, or those of the folder PARLA_ESPEAK_DATA (see its README.md).
use std::{env, fs, io, path::Path, path::PathBuf};

fn files(folder: &Path, found: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            files(&path, found)?;
        } else {
            found.push(path);
        }
    }
    found.sort();
    Ok(())
}

fn main() -> io::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third_party/espeak-ng");
    println!("cargo::rerun-if-changed={}", root.display());

    let mut sources = Vec::new();
    files(&root.join("src"), &mut sources)?;
    files(&root.join("glue"), &mut sources)?;
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .opt_level(3)
        // No multiplication and addition with a single rounding: Praat's own program has none.
        .flag_if_supported("-ffp-contract=off")
        // It must not read files; see glue/parla_espeak.cpp.
        .define("fopen", "parla_no_file")
        .warnings(false)
        .flag_if_supported("-w")
        .include(root.join("src"))
        .include(root.join("glue"))
        .files(
            sources
                .iter()
                .filter(|f| f.extension().is_some_and(|e| e == "cpp")),
        )
        .compile("espeak");

    let mut data = Vec::new();
    println!("cargo::rerun-if-env-changed=PARLA_ESPEAK_DATA");
    let folder = env::var_os("PARLA_ESPEAK_DATA").map_or(root.join("data"), PathBuf::from);
    let folder = folder.canonicalize()?;
    files(&folder, &mut data)?;
    let entries: String = data
        .iter()
        .map(|path| {
            let name = path.strip_prefix(&folder).unwrap().to_str().unwrap();
            let name = format!("./data/{}\0", name.replace('\\', "/"));
            format!("({name:?}, include_bytes!({path:?})),\n")
        })
        .collect();
    let list = format!("static DATA: &[(&str, &[u8])] = &[\n{entries}];\n");
    fs::write(
        Path::new(&env::var("OUT_DIR").unwrap()).join("data.rs"),
        list,
    )
}
