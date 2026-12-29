// The question before a tab closes: a file that somebody typed in was also changed outside of
// the board, so only one of the two versions can stay.

import { Named } from "../Named.tsx";
import { coded } from "../names.ts";
import { Trouble } from "../code/Code.tsx";
import type { Edit } from "../code/edits.ts";
import { Button } from "../parts/Button.tsx";
import { Question } from "../parts/Question.tsx";
import { useEffect, useRef, useState } from "../react.ts";

/** What waits for an answer. */
export type Open = { step: string; tab: "Code" | "Story"; edit: Edit };

type Props = {
  open: Open;
  /** After one of the versions was kept. */
  onKept: () => void;
  onCompare: () => void;
  onStay: () => void;
};

export function Closing({ open: { step, edit }, onKept, onCompare, onStay }: Props) {
  const [isSending, setSending] = useState(false);
  const isAnswering = useRef(false);
  const stay = useRef(onStay);
  stay.current = onStay;
  // Whoever answers below, where both versions are, does not mean that the tab should close.
  useEffect(() => edit.listen(() => {
    if (!isAnswering.current && edit.standing.is !== "changed") stay.current();
  }), [edit]);
  const keep = async (which: "mine" | "theirs") => {
    isAnswering.current = true;
    setSending(true);
    await edit.keep(which);
    isAnswering.current = false;
    setSending(false);
    if (edit.standing.is !== "changed") onKept();
  };
  return (
    <Question
      className="closing"
      about="A question before this tab closes"
      title={<Named text={`Before this tab closes: which version of ${coded(edit.last?.file ?? step)} should stay?`} />}
      acts={(
        <>
          <Button kind="main" isOff={isSending} onClick={() => void keep("mine")}>Keep mine and close</Button>
          <Button isOff={isSending} onClick={() => void keep("theirs")}>Keep the one in the file and close</Button>
          <Button onClick={onCompare}>Compare them</Button>
          <Button onClick={onStay}>Do not close</Button>
        </>
      )}
      onLeave={onStay}
    >
      <p className="soft">
        You typed in it here, and it was also changed outside of the board. The other version goes into the history.
      </p>
      <Trouble standing={edit.standing} />
    </Question>
  );
}
