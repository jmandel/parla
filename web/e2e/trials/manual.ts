// How many actions the procedure in the lab's public manual takes, to compare with a run of the page (docs/TRIALS.md).
// Sources: https://kb.wisc.edu/smng/89601 (general analysis guide) and https://kb.wisc.edu/smng/81114 (check_dataVals).
//
// Counting rules, the same for both: one key press, one click and one drag are one action each. A typed command counts as one action,
// however long it is. Looking, listening and waiting are not counted. Where the manual leaves a choice, the smaller number is taken: 10 of
// the "10-20" trials for choosing settings, one change per setting, one attempt per fix, nothing done twice.

export interface Session {
  trials: number;
  vowels: number;
  /** Trials marked as bad. */
  bad: number;
  /** Trials repaired with another pre-emphasis or threshold. */
  settings: number;
  /** Trials whose vowel edges were set by hand. */
  edges: number;
  /** Trials that check_dataVals lists after that, and in how many error types. */
  flagged: number;
  kinds: number;
}

export function manualActions(s: Session): { step: string; actions: number }[] {
  return [
    { step: "1 load: choose the folder, open expt.mat", actions: 2 },
    // Command, start; for ten trials each "play all" and "next page"; exit.
    { step: "2 check_audio", actions: 2 + 2 * Math.ceil(s.trials / 10) + s.bad + 1 },
    // Command, start, frame specification, LPC order, amplitude threshold, ten trials, END, Overwrite.
    { step: "3 audioGUI, settings for each vowel", actions: s.vowels * (2 + 3 + 10 + 2) },
    { step: "4 waverunner for each vowel", actions: s.vowels },
    // Command, start; every trial is opened; a setting is one more action. An edge: two bars, expand, move the cursor, add the event, widen.
    { step: "5 audioGUI, every trial", actions: 2 + s.trials + s.settings + 2 * 6 * s.edges + 2 },
    // Command, Overwrite; for each error type select it, launch_GUI, go through its trials, END, Cancel; reload_dataVals and Overwrite; good trials, exit.
    { step: "7 check_dataVals", actions: 2 + 4 * s.kinds + s.flagged + 2 + 2 },
  ];
}
