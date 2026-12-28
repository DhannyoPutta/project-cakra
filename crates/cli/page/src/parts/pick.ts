// Which line of an open list is next. It only calculates.

/** Letters that come within this time, in milliseconds, belong together. */
export const TOGETHER = 700;

/** Where a key goes from line `at`, or nothing if it is no key of a list. */
export function nextLine(key: string, at: number, count: number): number | null {
  const last = count - 1;
  switch (key) {
    case "ArrowDown": return Math.min(last, at + 1);
    case "ArrowUp": return Math.max(0, at - 1);
    case "PageDown": return Math.min(last, at + 8);
    case "PageUp": return Math.max(0, at - 8);
    case "Home": return 0;
    case "End": return last;
    default: return null;
  }
}

/** The line that begins with what somebody typed. The same letter again goes to the next one. */
export function lineWith(typed: string, words: readonly string[], at: number): number | null {
  const isRepeated = [...typed].every((letter) => letter === typed[0]);
  const start = isRepeated ? typed[0]! : typed;
  // A longer word can still be the line that is chosen.
  const from = isRepeated ? at + 1 : at;
  for (let i = 0; i < words.length; i += 1) {
    const line = (from + i) % words.length;
    if (words[line]!.toLowerCase().startsWith(start.toLowerCase())) return line;
  }
  return null;
}

type Box = { left: number; top: number; bottom: number; width: number };

/** Below what opened it, or above if there is more room. Never over the edge of the window. */
export function putBeside(opener: Box, own: { width: number; height: number }, room: { width: number; height: number }) {
  const GAP = 4;
  const EDGE = 8;
  const below = room.height - opener.bottom - GAP - EDGE;
  const above = opener.top - GAP - EDGE;
  const isBelow = own.height <= below || below >= above;
  const most = Math.max(0, isBelow ? below : above);
  const height = Math.min(own.height, most);
  return {
    left: Math.max(EDGE, Math.min(opener.left, room.width - own.width - EDGE)),
    top: isBelow ? opener.bottom + GAP : opener.top - GAP - height,
    most,
  };
}
