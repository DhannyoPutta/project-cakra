// What one can do with a card, behind three dots, so that it does not stand in the way of what
// is on it.

import { useState, type ReactNode } from "../react.ts";
import { Sign } from "../Sign.tsx";
import { theme } from "../theme.ts";

type Props = {
  /** Which card it is, as in "More about the card Next week". */
  name: string;
  /** What is on the card. If that is something else, a question about it goes away. */
  about: string;
  /** Without it, the card can only be deleted. */
  onChange?: (() => void) | undefined;
  onDelete: () => void;
  isSending?: boolean;
};

/** The dots, and what stands below the card after a click on them. */
export function useActs({ name, about, onChange, onDelete, isSending = false }: Props): { more: ReactNode; below: ReactNode } {
  const [asked, ask] = useState<{ is: "acts" | "delete"; about: string } | null>(null);
  const open = asked?.about === about ? asked.is : null;
  const setOpen = (is: "acts" | "delete" | null) => ask(is && { is, about });
  const more = (
    <Sign
      className="more"
      words={`More about ${name}`}
      shape={theme.signs.more}
      isOpen={open !== null}
      onClick={() => setOpen(open === null ? "acts" : null)}
    />
  );
  const below = open === "acts" ? (
    <div className="acts small">
      {onChange && <button type="button" className="link" autoFocus onClick={onChange}>Change</button>}
      <button type="button" className="link" onClick={() => setOpen("delete")}>Delete</button>
    </div>
  ) : open === "delete" ? (
    <div className="acts small">
      <span>Delete this card?</span>
      <button
        type="button"
        className="plain"
        autoFocus
        disabled={isSending}
        onClick={() => {
          setOpen(null);
          onDelete();
        }}
      >
        Delete
      </button>
      <button type="button" className="link" onClick={() => setOpen(null)}>Keep it</button>
    </div>
  ) : null;
  return { more, below };
}
