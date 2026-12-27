// Reading a file with the browser's own decoder, where the engine has none.

/** That of Opus and of most phones. The browser converts other rates, because it does not tell what the rate of a file is. */
const RATE = 48000;

/** null if the browser cannot read it either, or if this is not a browser. */
export async function readByBrowser(bytes: ArrayBuffer): Promise<{ channels: Float32Array[]; sampleRate: number } | null> {
  if (!("OfflineAudioContext" in globalThis)) return null;
  try {
    const audio = await new OfflineAudioContext(1, 1, RATE).decodeAudioData(bytes);
    if (!audio.length) return null;
    return { channels: Array.from({ length: audio.numberOfChannels }, (_, c) => audio.getChannelData(c).slice()), sampleRate: audio.sampleRate };
  } catch {
    return null;
  }
}
