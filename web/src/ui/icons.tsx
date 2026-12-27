// Line icons as tall as the text beside them.
const PATHS = {
  play: "M4 2.5v11l9-5.5z",
  stop: "M3.5 3.5h9v9h-9z",
  record: "M8 3.2a4.8 4.8 0 1 0 0 9.6a4.8 4.8 0 0 0 0-9.6z",
  undo: "M6.5 3 3 6.5 6.5 10M3 6.5h6a4 4 0 0 1 0 8H7",
  redo: "M9.5 3 13 6.5 9.5 10M13 6.5H7a4 4 0 0 0 0 8h2",
  zoomIn: "M7 2.5a4.5 4.5 0 1 0 0 9 4.5 4.5 0 0 0 0-9zM10.3 10.3l3.7 3.7M7 5v4M5 7h4",
  zoomOut: "M7 2.5a4.5 4.5 0 1 0 0 9 4.5 4.5 0 0 0 0-9zM10.3 10.3l3.7 3.7M5 7h4",
  all: "M1.5 3v10M14.5 3v10M4 8h8M6 5.5 3.5 8 6 10.5M10 5.5 12.5 8 10 10.5",
  selection: "M4.5 2.5v11M11.5 2.5v11M1 8h2.5M15 8h-2.5M6 6h4v4H6z",
  boundary: "M8 2v12M2 8h3.5M10.5 8H14M12.2 6.2v3.6",
  remove: "M8 2v2.5M8 11.5V14M5 5l6 6M11 5l-6 6",
  label: "M2.5 13.5h11M10.5 2.5l2 2L6 11H4V9z",
  more: "M3 8h.01M8 8h.01M13 8h.01",
  down: "M4 6.5 8 10l4-3.5",
  up: "M4 9.5 8 6l4 3.5",
  close: "M4 4l8 8M12 4l-8 8",
  tier: "M1.5 3h13v5h-13zM6 3v5M11 10.5v5M8.5 13h5",
} as const;

export type IconName = keyof typeof PATHS;

export function Icon({ name }: { name: IconName }) {
  const solid = name === "play" || name === "stop" || name === "record";
  return (
    <svg className={`icon${solid ? " solid" : ""}${name === "more" ? " heavy" : ""}`} viewBox="0 0 16 16" aria-hidden="true">
      <path d={PATHS[name]} />
    </svg>
  );
}
