// A sentence at the bottom of the window that goes away after a moment. One that offers something,
// such as a way back, has a button and a cross, and waits while somebody is on it.

import "./toast.css";
import { Named } from "../Named.tsx";
import { useEffect, useRef, useState } from "../react.ts";
import { theme } from "../theme.ts";
import { Button, Sign } from "./Button.tsx";

/** So long it stays, in milliseconds. */
const READ = 6000;
const OFFERED = 8000;

/** A name can be any text of a project, so it is never looked through for other names. */
export type Words = (string | { name: string })[];

/** What can be done about it. */
export type Offer = { words: string; act: () => void };

type Said = { text: string | Words; offer: Offer | null; close: () => void; hold: (isHeld: boolean) => void };

export type Say = (said: string | Words | null, offer?: Offer) => void;

export function useToast(): [Said | null, Say] {
  const [said, setSaid] = useState<Pick<Said, "text" | "offer"> | null>(null);
  const [isHeld, hold] = useState(false);
  useEffect(() => {
    if (said === null || isHeld) return;
    const timer = setTimeout(() => setSaid(null), said.offer ? OFFERED : READ);
    return () => clearTimeout(timer);
  }, [said, isHeld]);
  const say: Say = (text, offer) => {
    // Something that goes away under the pointer does not say that the pointer left it.
    hold(false);
    // The same sentence once more is a new one.
    setSaid(text === null ? null : { text, offer: offer ?? null });
  };
  return [said && { ...said, close: () => say(null), hold }, say];
}

const Text = ({ of }: { of: string | Words }) =>
  typeof of === "string" ? <Named text={of} /> : of.map((word, index) => (typeof word === "string" ? word : <b key={index}>{word.name}</b>));

export const Toast = ({ said }: { said: Said | null }) => (
  <div className="part-toast" role="status" data-empty={said === null || undefined}>
    {said?.offer ? <Offered text={said.text} offer={said.offer} close={said.close} hold={said.hold} /> : said && <Text of={said.text} />}
  </div>
);

function Offered({ text, offer, close, hold }: Said & { offer: Offer }) {
  /** Where the keyboard was before it came here. */
  const before = useRef<HTMLElement | null>(null);
  const isIn = useRef({ pointer: false, focus: false });
  const now = (change: Partial<typeof isIn.current>) => {
    Object.assign(isIn.current, change);
    hold(isIn.current.pointer || isIn.current.focus);
  };
  const leave = () => {
    before.current?.focus();
    close();
  };
  return (
    <div
      className="part-offered"
      onPointerEnter={() => now({ pointer: true })}
      onPointerLeave={() => now({ pointer: false })}
      onFocus={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget)) before.current = event.relatedTarget as HTMLElement | null;
        now({ focus: true });
      }}
      onBlur={(event) => now({ focus: event.currentTarget.contains(event.relatedTarget) })}
    >
      <span><Text of={text} /></span>
      <Button
        onClick={() => {
          leave();
          offer.act();
        }}
      >
        {offer.words}
      </Button>
      <Sign words="Close" sign={theme.signs.close} onClick={leave} />
    </div>
  );
}
