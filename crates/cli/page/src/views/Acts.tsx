// What one can do with a card, behind three dots, so that it does not stand in the way of what
// is on it.

import { Button, Sign } from "../parts/Button.tsx";
import { Menu, type Act } from "../parts/Menu.tsx";
import { save, WAYS } from "../parts/saving/save.ts";
import { useState, type ReactNode } from "../react.ts";
import { theme } from "../theme.ts";

type Props = {
  /** Which card it is, as in "More about the card Next week". */
  name: string;
  /** What is on the card. If that is something else, a question about it goes away. */
  about: string;
  /** Without it, the card can only be deleted. */
  onChange?: (() => void) | undefined;
  onDelete: () => void;
  /** What a file with its chart is called. Without it, there is no chart to save. */
  saves?: string | undefined;
  isSending?: boolean;
};

type Open = { is: "delete" | "problem" | HTMLElement; about: string; why?: string };

/** The dots with their menu, and what stands below the card after a choice. */
export function useActs({ name, about, onChange, onDelete, saves, isSending = false }: Props): { more: ReactNode; below: ReactNode } {
  const [asked, ask] = useState<Open | null>(null);
  const open = asked?.about === about ? asked : null;
  const close = () => ask(null);
  const menu = open?.is instanceof HTMLElement ? open.is : null;
  const items: Act[] = [
    ...(onChange ? [{ words: "Change", onPick: onChange }] : []),
    ...(saves === undefined || !menu ? [] : WAYS.map(({ way, words }) => ({
      words,
      onPick: () => void save(menu.closest<HTMLElement>(".view-card")!, saves, way).then((why) => why && ask({ is: "problem", about, why })),
    }))),
    { words: "Delete", onPick: () => ask({ is: "delete", about }) },
  ];
  const more = (
    <>
      <Sign
        className="more"
        words={`More about ${name}`}
        sign={theme.signs.more}
        isLow
        isOpen={menu !== null}
        onClick={({ currentTarget }) => ask(menu ? null : { is: currentTarget, about })}
      />
      {menu && <Menu words={`More about ${name}`} opener={menu} items={items} onClose={close} />}
    </>
  );
  const below = open?.is === "problem" ? (
    <p className="tone-note" role="alert">{open.why}</p>
  ) : open?.is === "delete" ? (
    <div className="acts">
      <span>Delete this card?</span>
      <Button
        kind="main"
        isLow
        isFirst
        isOff={isSending}
        onClick={() => {
          close();
          onDelete();
        }}
      >
        Delete
      </Button>
      <Button isLow onClick={close}>Keep it</Button>
    </div>
  ) : null;
  return { more, below };
}
