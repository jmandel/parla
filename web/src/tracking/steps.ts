// The example on formant-tracking.html: the search for the cheapest line, step by step.

/** What each candidate costs by itself, [upper, lower], in five snapshots. */
const OWN = [
  [1, 4, 1, 1, 1],
  [4, 1, 2, 3, 3],
];
const CHANGE = 2;
const LAST = OWN[0].length - 1;

const SAY = [
  "Each circle is a candidate. The small gray number above or below it is its own cost, from distance and width. In the first snapshot, the total is just this cost: 1 for the upper candidate and 4 for the lower one.",
  "Second snapshot. The lower candidate itself costs only 1. The cheapest way to it comes from the upper candidate: 1 so far, plus 2 for the change, plus 1, makes 4. The upper candidate costs 4 itself, so staying there makes 5. At this moment, the lower candidate is ahead.",
  "Third snapshot. Both candidates can now be reached for a total of 6. A program that had to decide now could not tell which one is right. The algorithm simply keeps both ways.",
  "Fourth snapshot. The upper candidate is cheap again and reaches a total of 7. The lower one is at 9.",
  "Fifth and last snapshot. The upper candidate has a total of 8, and the lower one has 12. Now the algorithm can choose the cheapest end, which is the upper one.",
  "From this end, the algorithm follows the remembered steps back to the start. The best line stays with the upper candidate all the time. In the second snapshot the lower candidate looked better, but what came later showed that the detour was not worth its cost.",
];

const total: number[][] = [[OWN[0][0]], [OWN[1][0]]];
const from: number[][] = [[-1], [-1]];
for (let i = 1; i <= LAST; i++) {
  for (const k of [0, 1]) {
    const stay = total[k][i - 1];
    const change = total[1 - k][i - 1] + CHANGE;
    from[k][i] = stay <= change ? k : 1 - k;
    total[k][i] = Math.min(stay, change) + OWN[k][i];
  }
}
const path: number[] = [];
for (let i = LAST, k = total[0][LAST] <= total[1][LAST] ? 0 : 1; i >= 0; k = from[k][i], i--) path[i] = k;

const x = (i: number) => 40 + i * 70;
const y = (k: number) => (k ? 136 : 50);

function picture(step: number): string {
  const now = Math.min(step, LAST);
  const done = step > LAST;
  let svg = "";
  for (let i = 1; i <= now; i++) {
    for (const k of [0, 1]) {
      for (const j of [0, 1]) {
        const best = from[k][i] === j;
        if (!best && (done || i !== now)) continue;
        const kind = done && path[i] === k && path[i - 1] === j ? "path" : best ? "best" : "";
        svg += `<line x1="${x(i - 1)}" y1="${y(j)}" x2="${x(i)}" y2="${y(k)}" class="arc ${kind}"/>`;
      }
    }
  }
  for (let i = 0; i <= LAST; i++) {
    for (const k of [0, 1]) {
      const chosen = done && path[i] === k;
      svg += `<circle cx="${x(i)}" cy="${y(k)}" r="17" class="node ${chosen ? "path" : i === now && !done ? "now" : ""}"/>`;
      if (i <= now) svg += `<text x="${x(i)}" y="${y(k) + 5}" text-anchor="middle" class="b ${chosen ? "in" : ""}" style="font-size:15px">${total[k][i]}</text>`;
      svg += `<text x="${x(i)}" y="${k ? y(k) + 33 : y(k) - 24}" text-anchor="middle" class="mid">${OWN[k][i]}</text>`;
    }
  }
  return `${svg}<text x="180" y="187" text-anchor="middle" class="mid s">Large numbers: cheapest total to arrive at this candidate</text>`;
}

const next = document.querySelector<HTMLButtonElement>("#next")!;
const back = document.querySelector<HTMLButtonElement>("#prev")!;
let step = 0;
function show(): void {
  document.querySelector("#tr")!.innerHTML = picture(step);
  document.querySelector("#say")!.textContent = SAY[step];
  next.disabled = step === SAY.length - 1;
  back.disabled = step === 0;
}
next.onclick = () => { step++; show(); };
back.onclick = () => { step--; show(); };
show();
