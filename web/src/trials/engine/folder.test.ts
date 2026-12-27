import { expect, test } from "bun:test";
import { findSessions, sessionFiles } from "./folder";
import { zip } from "./zip";

test("finds sessions at any depth, pretests last", () => {
  const paths = [
    "sp10/perturbed/expt.mat", "sp10/perturbed/data.mat", "sp10/perturbed/pre/expt.mat", "sp10/perturbed/pre/data.mat",
    "sp9/perturbed/expt.mat", "sp9/perturbed/temp_trials/1.mat", "sp9/perturbed/temp_trials/2.mat",
    "words/a_1.wav", "words/a_2.wav", "words/list.csv", "notes.txt",
  ];
  expect(findSessions(paths)).toEqual(["sp9/perturbed", "sp10/perturbed", "words", "sp10/perturbed/pre"]);
  expect(findSessions(["expt.mat", "data.mat", "trials/1.mat", "wav/x.wav"])).toEqual([""]);
  expect(findSessions(["expt.mat", "report.pdf"])).toEqual([]);
});

test("sorts a session's files by their use", () => {
  const session = sessionFiles(["s/expt.mat", "s/data.mat", "s/trials/2.mat", "s/trials/10.mat", "s/trials/x.mat", "s/wave_viewer_params.mat", "pre/data.mat"], "s");
  expect(session).toMatchObject({ source: "data.mat", experiment: "s/expt.mat", data: "s/data.mat", parameters: "s/wave_viewer_params.mat" });
  expect([...session.trials]).toEqual([[2, "s/trials/2.mat"], [10, "s/trials/10.mat"]]);

  const crashed = sessionFiles(["expt.mat", "temp_trials/3.mat"], "");
  expect(crashed.source).toBe("temp_trials");
  expect([...crashed.recordings]).toEqual([[3, "temp_trials/3.mat"]]);
});

test("numbers sound files by their names, or else by their order", () => {
  const named = sessionFiles(["r/bed_012.wav", "r/bed_002.wav", "r/bed_002.TextGrid", "words.csv"], "r");
  expect([...named.recordings]).toEqual([[2, "r/bed_002.wav"], [12, "r/bed_012.wav"]]);
  expect([...named.grids]).toEqual([[2, "r/bed_002.TextGrid"]]);
  expect(named.tables).toEqual(["words.csv"]);
  const alike = sessionFiles(["bed1.wav", "dad1.wav"], "");
  expect([...alike.recordings]).toEqual([[1, "bed1.wav"], [2, "dad1.wav"]]);
});

test("zips can be read by unzip", async () => {
  const files = [
    { path: "trials/1.mat", bytes: Uint8Array.from({ length: 5000 }, (_, i) => i) },
    { path: "ä.txt", bytes: new TextEncoder().encode("hello") },
    { path: "empty", bytes: new Uint8Array() },
  ];
  const process = Bun.spawn(["python3", "-c", "import sys,io,zipfile;z=zipfile.ZipFile(io.BytesIO(sys.stdin.buffer.read()));assert z.testzip() is None;print([(i.filename,i.file_size) for i in z.infolist()])"], {
    stdin: zip(files),
  });
  expect((await new Response(process.stdout).text()).trim()).toBe("[('trials/1.mat', 5000), ('ä.txt', 5), ('empty', 0)]");
});

test("takes one file per trial, whatever else is in its name", () => {
  const paths = ["1/rand1/trial-1-pert.mat", "1/rand1/trial-10-noper.mat", "1/rand1/trial-1-pert.wav", "1/rand2/trial-1-pert.mat"];
  expect(findSessions(paths)).toEqual(["1/rand1", "1/rand2"]);
  const files = sessionFiles(paths, "1/rand1");
  expect(files.source).toBe("temp_trials");
  expect([...files.recordings]).toEqual([[1, "1/rand1/trial-1-pert.mat"], [10, "1/rand1/trial-10-noper.mat"]]);
});
