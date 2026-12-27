// Draws the vowel plane: published vowels, ellipses, tokens as their labels, means, and the synthetic vowel.
import type { VowelGroup, VowelPlace } from "../engine/types";
import { type Plane, axisTicks } from "../vowels/plane";
import type { Context2D } from "./canvas";
import type { Theme } from "./theme";
import { setFont } from "./tracks";

export interface PlaneToken {
  label: string;
  f1: number;
  f2: number;
}

export interface Picture {
  tokens: PlaneToken[];
  /** Vowels with enough tokens for a mean and an ellipse. */
  groups: VowelGroup[];
  ellipses: boolean;
  published: { label: string; group: VowelGroup }[];
  /** This vowel is brought forward, and this token marked. */
  chosen: string | null;
  token: number;
  path: VowelPlace[];
  selection: { f1: number; f2: number } | null;
}

/** Text with a rim in the background colour, so that it stays readable on lines and other text. */
function mark(g: Context2D, text: string, x: number, y: number, size: number, colour: string, theme: Theme, weight = 400, rim = 3): void {
  setFont(g, size);
  g.font = `${weight} ${g.font}`;
  g.strokeStyle = theme.halo;
  g.lineWidth = rim;
  g.lineJoin = "round";
  g.strokeText(text, x, y);
  g.fillStyle = colour;
  g.fillText(text, x, y);
}

export function drawFrame(g: Context2D, plane: Plane, font: number, theme: Theme, scale: string): void {
  const { left, top, width, height } = plane.box;
  g.strokeStyle = theme.line;
  g.lineWidth = 1;
  g.strokeRect(left + 0.5, top + 0.5, width - 1, height - 1);
  g.fillStyle = theme.muted;
  setFont(g, font);
  const wide = g.measureText("3000").width;
  g.textAlign = "center";
  g.textBaseline = "alphabetic";
  const middle = (plane.limits.f1[0] + plane.limits.f1[1]) / 2;
  for (const hz of axisTicks(plane.limits.f2, (v) => plane.at(middle, v)[0], wide * 1.6)) {
    const x = Math.round(plane.at(middle, hz)[0]);
    g.fillRect(x, top + height, 1, 4);
    g.fillText(String(hz), Math.min(x, left + width - wide / 2), top + height + font * 1.35);
  }
  g.textAlign = "right";
  g.textBaseline = "middle";
  const centre = (plane.limits.f2[0] + plane.limits.f2[1]) / 2;
  for (const hz of axisTicks(plane.limits.f1, (v) => plane.at(v, centre)[1], font * 2.6)) {
    const y = Math.round(plane.at(hz, centre)[1]);
    g.fillRect(left - 4, y, 4, 1);
    g.fillText(String(hz), left - 7, y);
  }
  g.textAlign = "left";
  const note = scale === "hertz" ? "Hz" : "Hz, on this scale";
  mark(g, `F1 (${note})`, left + 6, top + font * 0.9, font, theme.muted, theme);
  g.textAlign = "right";
  mark(g, `F2 (${note})`, left + width - 6, top + height - font * 0.8, font, theme.muted, theme);
}

export function drawPlane(g: Context2D, plane: Plane, p: Picture, font: number, theme: Theme): void {
  const { left, top, width, height } = plane.box;
  g.save();
  g.beginPath();
  g.rect(left, top, width, height);
  g.clip();
  g.textAlign = "center";
  g.textBaseline = "middle";
  // On a phone with large text the labels would cover each other: then only the chosen vowel is written out.
  const small = width / font < 28;
  const back = (label: string) => p.chosen !== null && p.chosen !== label;

  g.globalAlpha = 0.75;
  for (const { label, group } of p.published) mark(g, `/${label}/`, plane.x(group.mean.x), plane.y(group.mean.y), font * (small ? 0.9 : 1.35), theme.muted, theme);
  g.globalAlpha = 1;

  if (p.ellipses) {
    for (const { label, ellipse } of p.groups) {
      if (!ellipse) continue;
      g.beginPath();
      for (let i = 0; i < ellipse.length; i += 2) g.lineTo(plane.x(ellipse[i]!), plane.y(ellipse[i + 1]!));
      g.closePath();
      g.strokeStyle = p.chosen === label ? theme.focus : theme.muted;
      g.lineWidth = p.chosen === label ? 2 : 1;
      g.globalAlpha = back(label) ? 0.35 : 0.8;
      g.stroke();
    }
  }
  p.tokens.forEach((t, i) => {
    if (i === p.token) return;
    const [x, y] = plane.at(t.f1, t.f2);
    const own = p.chosen === t.label;
    g.globalAlpha = own ? 1 : back(t.label) ? 0.4 : 0.8;
    if (small && !own) {
      g.fillStyle = theme.ink;
      g.beginPath();
      g.arc(x, y, font * 0.13, 0, 2 * Math.PI);
      g.fill();
      return;
    }
    mark(g, t.label, x, y, font, own ? theme.focus : theme.ink, theme, own ? 700 : 400, 2);
  });
  for (const { label, mean } of p.groups) {
    g.globalAlpha = back(label) ? 0.35 : 1;
    mark(g, label, plane.x(mean.x), plane.y(mean.y), font * (small ? 1.15 : 1.75), theme.ink, theme, 700, 4);
  }
  g.globalAlpha = 1;
  const token = p.tokens[p.token];
  if (token) {
    const [x, y] = plane.at(token.f1, token.f2);
    mark(g, token.label, x, y, font * 1.1, theme.focus, theme, 700);
    const half = g.measureText(token.label).width / 2 + 5;
    g.strokeStyle = theme.focus;
    g.lineWidth = 2;
    g.strokeRect(x - half, y - font * 0.85, 2 * half, font * 1.7);
  }
  if (p.selection) {
    const [x, y] = plane.at(p.selection.f1, p.selection.f2);
    cross(g, x, y, theme);
    g.textAlign = "left";
    mark(g, "selection", x + 10, y, font, theme.focus, theme, 700);
  }
  g.restore();
}

function cross(g: Context2D, x: number, y: number, theme: Theme): void {
  g.beginPath();
  for (const s of [1, -1]) {
    g.moveTo(x - 6, y - 6 * s);
    g.lineTo(x + 6, y + 6 * s);
  }
  for (const [width, colour] of [[6, theme.halo], [2.5, theme.focus]] as const) {
    g.lineWidth = width;
    g.strokeStyle = colour;
    g.stroke();
  }
}

/** The synthetic vowel: a ring, or an arrow along the glide. */
export function drawPath(g: Context2D, places: [number, number][], theme: Theme): void {
  const end = places.at(-1);
  if (!end) return;
  const line = new Path2D();
  if (places.length === 1) line.arc(end[0], end[1], 6, 0, 2 * Math.PI);
  else {
    places.forEach(([x, y]) => line.lineTo(x, y));
    // The head points where the glide went during its last pixels.
    const from = places.findLast(([x, y]) => Math.hypot(x - end[0], y - end[1]) > 8) ?? places[0]!;
    const angle = Math.atan2(end[1] - from[1], end[0] - from[0]);
    for (const side of [-1, 1]) {
      line.moveTo(end[0] - 11 * Math.cos(angle + side * 0.5), end[1] - 11 * Math.sin(angle + side * 0.5));
      line.lineTo(end[0], end[1]);
    }
  }
  g.lineCap = g.lineJoin = "round";
  for (const [width, colour] of [[6, theme.halo], [2.5, theme.formant]] as const) {
    g.lineWidth = width;
    g.strokeStyle = colour;
    g.stroke(line);
  }
}

/** Where the keyboard is. */
export function drawCrosshair(g: Context2D, x: number, y: number, theme: Theme): void {
  g.strokeStyle = theme.focus;
  g.lineWidth = 1.5;
  g.beginPath();
  g.moveTo(x - 12, y);
  g.lineTo(x + 12, y);
  g.moveTo(x, y - 12);
  g.lineTo(x, y + 12);
  g.stroke();
}
