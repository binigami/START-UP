const paths = {
  convert: "M4 7h14l-4-4m6 14H6l4 4M3 11V7m18 6v4",
  shelf: "M4 5h16v13H4zM4 13h4l2 2h4l2-2h4",
  copy: "M8 8h12v13H8zM16 8V3H3v13h5",

  bar: "M2 5h4q1 0 1 2v2q0 3 3 3h4q3 0 3-3V7q0-2 1-2h4M5 18h14",
  orbit: "M17 15a7 7 0 1 1-9-9m7 1a5 5 0 1 1-7 7M17 2v5m-2-2h5",
  wheel: "M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0Zm-6 0a3 3 0 1 1-6 0 3 3 0 0 1 6 0ZM12 3v6m8 7-5-3m-11 3 5-3",
  power: "M12 2v10M7 5a8 8 0 1 0 10 0",
  ping: "M3 12h4l2-6 5 12 2-6h5",
  close: "M6 6l12 12M18 6 6 18",
  move: "M12 2v20M2 12h20M9 5l3-3 3 3m-6 14 3 3 3-3M5 9l-3 3 3 3m14-6 3 3-3 3",
  clock: "M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0Zm-9-5v5l4 2",
  dot: "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8Z",
  pointer: "m5 3 15 9-7 1-3 7-5-17Z",
  layers: "m3 8 9-5 9 5-9 5-9-5Zm0 5 9 5 9-5m-18 5 9 5 9-5",
  lock: "M7 10h10a1 1 0 0 1 1 1v8H6v-8a1 1 0 0 1 1-1Zm1 0V7a4 4 0 0 1 8 0v3m-4 4v2",
  appearance:
    "M3 12C6 6 10 4 15 4s7 3 6 7c-.5 2-3 2-5 2-2 0-3 1-2 3 1 2 0 4-3 4-4 0-8-3-8-8Zm4-1h.01M11 8h.01M16 7h.01",
  shortcuts:
    "M3 5h18v14H3zM6 9h1m3 0h1m3 0h1m3 0h.01M6 12h1m3 0h1m3 0h1m3 0h.01M8 16h8",
  about: "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0Zm-9-1v5m0-9v.1",
  monitor: "M3 4h18v13H3zM8 21h8m-4-4v4",
  chevron: "m9 5 7 7-7 7",
  check: "m4 12 5 5L20 6",
  reset: "M4 5v6h6M4 11a8 8 0 1 1 2 7",
  globe:
    "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0ZM3 12h18m-9-9c-5 6-5 12 0 18 5-6 5-12 0-18Z",
  spark: "m12 3 2.1 6.9L21 12l-6.9 2.1L12 21l-2.1-6.9L3 12l6.9-2.1L12 3Z",
  alert: "m12 3 10 17H2L12 3Zm0 5v5m0 3v.1",
  shield: "m12 2 8 3v6c0 5-5 9-8 11-3-2-8-6-8-11V5l8-3Zm-4 10 3 3 5-6",
  arrow: "m5 12 14 0m-6-6 6 6-6 6",
  phone: "M7 3h10a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2Zm4 15h2",
  widgets: "M4 4h7v7H4zM13 4h7v5h-7zM13 11h7v9h-7zM4 13h7v7H4z",
  taskbar: "M3 5h18v14H3zM3 15h18M8 17h2m2 0h2m2 0h2",
};
export type IconName = keyof typeof paths;
export function Icon({ name, size = 17 }: { name: IconName; size?: number }) {
  return (
    <svg
      aria-hidden="true"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.6"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d={paths[name]} />
    </svg>
  );
}
