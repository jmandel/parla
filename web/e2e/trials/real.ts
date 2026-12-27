// Opens a session from folders on this computer with the real engine and prints what it makes of them, as numbers only.
//   bun e2e/trials/real.ts FOLDER [session inside it]
import { enginePage } from "./engine-harness";

const [folder, session] = process.argv.slice(2);
if (!folder) throw new Error("Which folder?");
const site = await enginePage({ real: folder });
const result = await site.page.evaluate(async (session) => {
  const engine = createTrialsEngine(4);
  try {
    const info = await engine.open(await serverFolder("/real"), { session });
    await new Promise<void>((done) => engine.onProgress((p) => p.analysed === p.total && done()));
    const steps: [string, typeof info.settings][] = [["as in the files", info.settings]];
    const { settings } = await engine.recommended(info.settings);
    steps.push(["all recommended", settings]);
    const reviews = [];
    for (const [name, s] of steps) {
      const r = await engine.review(s);
      const kinds: Record<string, number> = {};
      for (const q of r.queue) for (const d of q.doubts) if (d.confidence >= 0.1) kinds[d.kind] = (kinds[d.kind] ?? 0) + 1;
      reviews.push({ name, queue: r.queue.length, kinds, checks: r.checks });
    }
    const files = await engine.export(settings, []);
    return {
      name: info.name, source: info.source, voice: info.voice, rate: info.sampleRate, trials: info.trials.length, warnings: info.warnings,
      problems: info.trials.filter((t) => t.problem).length, vowels: info.vowels.map((v) => [v.vowel, v.words.join("/"), v.trials.length, settings.vowels[v.vowel]]),
      reviews, files: files.length,
    };
  } catch (e) {
    return { error: String(e), sessions: (e as { sessions?: string[] }).sessions };
  } finally {
    engine.close();
  }
}, session);
console.log(JSON.stringify(result, null, 1), site.problems);
await site.close();
