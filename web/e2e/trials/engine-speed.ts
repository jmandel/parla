// Times of the engine on a session, in the browser. Build the wasm first.
//   bun e2e/trials/engine-speed.ts FOLDER [workers ...]
import { enginePage } from "./engine-harness";

const [folder, ...sizes] = process.argv.slice(2);
if (!folder) throw new Error("Which folder?");
const site = await enginePage({ session: folder });
for (const workers of sizes.length ? sizes.map(Number) : [1, 4]) {
  const result = await site.page.evaluate(async (workers) => {
    const engine = createTrialsEngine(workers);
    const start = performance.now();
    const times: Record<string, number> = {};
    const mark = (name: string, from = start) => (times[name] = Math.round(performance.now() - from));
    const info = await engine.open(await serverFolder("/session"));
    mark("opened");
    const usable = info.trials.filter((t) => !t.problem).map((t) => t.trial);
    const first = engine.preview(usable[0]!, info.settings).then(() => mark("first trial"));
    await new Promise<void>((done) => {
      const stop = engine.onProgress((p) => {
        if (p.analysed === p.total && p.total > 0) {
          done();
          setTimeout(() => stop());
        }
      });
    });
    await first;
    mark("all analysed");
    const settings = { ...info.settings, vowels: { ...info.settings.vowels } };
    let t = performance.now();
    for (const { vowel } of info.vowels) {
      const s = await engine.suggestOrder(vowel, settings);
      settings.vowels[vowel] = { ...settings.vowels[vowel]!, nlpc: s.nlpc, threshold: s.threshold };
    }
    mark("orders suggested", t);
    t = performance.now();
    const review = await engine.review(settings);
    mark("review after new orders", t);
    t = performance.now();
    await engine.review({ ...settings, trials: { [usable[3]!]: { bad: true } } });
    mark("review after one decision", t);
    t = performance.now();
    const worst = review.queue[0]!.trial;
    await engine.view(worst, settings);
    mark("view with fixes, not prepared", t);
    t = performance.now();
    await engine.preview(worst, { ...settings, trials: { [worst]: { onset: 0.6, offset: 0.7 } } });
    mark("preview of new edges", t);
    t = performance.now();
    await engine.preview(worst, { ...settings, trials: { [worst]: { preemph: 0.45 } } });
    mark("preview of new pre-emphasis", t);
    t = performance.now();
    await engine.exportZip(settings, []);
    mark("zip of all files", t);
    engine.close();
    return times;
  }, workers);
  console.log(`${workers} worker${workers > 1 ? "s" : ""}, ms:`, result);
}
if (site.problems.length) console.log(site.problems);
await site.close();
