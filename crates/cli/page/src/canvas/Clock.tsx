// Counts how long a step runs. Only this small text is drawn again, and not the card.

import { useEffect, useState } from "../react.ts";
import { clockOf } from "./cards.ts";

const WHEEL = "⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏";
const TURN = 100;

export function Clock({ seconds, text }: { seconds: number; text: string }) {
  const [passed, setPassed] = useState(0);
  // The server says the time again with every bit of progress, and then this starts there.
  useEffect(() => {
    const start = performance.now();
    setPassed(0);
    // Some people get ill from things that move.
    const isCalm = matchMedia("(prefers-reduced-motion: reduce)").matches;
    const tick = () => setPassed((performance.now() - start) / 1000);
    const timer = setInterval(tick, isCalm ? 1000 : TURN);
    return () => clearInterval(timer);
  }, [seconds]);
  const now = seconds + passed;
  return (
    <>
      <span aria-hidden="true">{WHEEL[Math.floor((now * 1000) / TURN) % WHEEL.length]}</span>{" "}
      {text} <span className="time">{clockOf(now)}</span>
    </>
  );
}
