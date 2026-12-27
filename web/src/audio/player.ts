// Plays exactly the samples it is given.

let context: AudioContext | null = null;
let current: { node: AudioBufferSourceNode; started: number; duration: number } | null = null;

export async function play(channels: Float32Array[], sampleRate: number, onEnd: () => void): Promise<void> {
  stop();
  const length = channels[0]?.length ?? 0;
  if (length === 0) return onEnd();
  context ??= new AudioContext();
  await context.resume();
  const buffer = context.createBuffer(channels.length, length, sampleRate);
  channels.forEach((c, i) => buffer.copyToChannel(c as Float32Array<ArrayBuffer>, i));
  const node = new AudioBufferSourceNode(context, { buffer });
  node.connect(context.destination);
  node.onended = () => {
    if (current?.node !== node) return;
    current = null;
    onEnd();
  };
  node.start();
  current = { node, started: context.currentTime, duration: length / sampleRate };
}

export function stop(): void {
  const node = current?.node;
  current = null;
  node?.stop();
}

/** Seconds of the sound that have been heard, or null when nothing plays. */
export function position(): number | null {
  if (!current || !context) return null;
  const heard = context.currentTime - current.started - (context.outputLatency || context.baseLatency || 0);
  return Math.min(Math.max(heard, 0), current.duration);
}
