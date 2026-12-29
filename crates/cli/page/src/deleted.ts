// What the message at the bottom says after a delete, and after it was taken back.

import type { Change } from "./change.ts";
import type { Words } from "./parts/Toast.tsx";

const wireOf = ({ step, from }: Extract<Change, { do: "disconnect" }>): Words => [{ name: from.step }, " to ", { name: step }];

/** Nothing for a change that takes nothing away. */
export function goneOf(change: Change, isData: boolean): Words | null {
  switch (change.do) {
    case "delete":
      return [isData ? "Deleted the data " : "Deleted the step ", { name: change.step }, "."];
    case "disconnect":
      return [`Removed the wire from `, ...wireOf(change), "."];
    default:
      return null;
  }
}

export const backOf = (change: Change): Words =>
  change.do === "disconnect" ? [`The wire from `, ...wireOf(change), " is back."] : [{ name: "step" in change ? change.step : change.name }, " is back."];
