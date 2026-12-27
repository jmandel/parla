#!/bin/bash
# Fetch the recognisers and runtimes that browser/run.ts compares, about 400 MB.   usage: get_models.sh WORKDIR
# The addresses follow the newest version; fix revisions and checksums before anything is shipped.
set -euo pipefail
mkdir -p "$1/models" "$1/npm" "$1/src"; cd "$1"
g() { mkdir -p "models/$1"; curl -sL --fail -o "models/$1/$(basename "$3")" "https://huggingface.co/$2/resolve/main/$3"; }
for f in en-ru-uk.tzf en-es-it-pt.tzf silero_vad.onnx; do g tinyasr TelegramMessenger/TinyASR models/$f.gz; gunzip -f "models/tinyasr/$f.gz"; done
g whistle Cactus-Compute/whistle whistle.cact
for f in cactus.js cactus.wasm cactus.h; do g whistle Cactus-Compute/cactus releases/4.2.2/wasm/$f; done
for m in moonshine-tiny-ONNX moonshine-base-ONNX whisper-tiny.en whisper-base.en; do
  for f in config.json tokenizer.json tokenizer_config.json preprocessor_config.json generation_config.json; do g hf/$m onnx-community/$m $f; done
  for f in encoder_model decoder_model_merged; do g hf/$m/onnx onnx-community/$m onnx/${f}_quantized.onnx; done
done
for f in model.int8.onnx tokens.txt; do g conformer-ctc-small csukuangfj/sherpa-onnx-nemo-ctc-en-conformer-small $f; done
for f in encoder decoder joiner; do g zipformer-small csukuangfj/sherpa-onnx-zipformer-small-en-2023-06-26 $f-epoch-99-avg-1.int8.onnx; done
g zipformer-small csukuangfj/sherpa-onnx-zipformer-small-en-2023-06-26 tokens.txt
g sanoasr ampixa/sanoasr sanoasr-5m/sanoasr-5m.i8.rtw
npm install --silent --ignore-scripts --prefix npm @huggingface/transformers@4.3.2 onnxruntime-web@1.31.1
# tinyasr's WebAssembly, one thread, from its source
[ -d src/tinyasr ] || { git clone -q --filter=blob:limit=2m --no-checkout https://github.com/dkaraush/tinyasr.git src/tinyasr
  git -C src/tinyasr sparse-checkout set --no-cone '/*' '!/models/' '!/checkpoints/'; git -C src/tinyasr checkout -q 39021c5372df3d311c9968583c60331e03ab097b; }
(cd src/tinyasr/web/wasm && CARGO_TARGET_DIR="$OLDPWD/target" RUSTFLAGS="-C target-feature=+simd128" cargo build --release --target wasm32-unknown-unknown)
