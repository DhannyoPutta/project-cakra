// The tab with the views: pages of cards that explain the results of the project. Everything on
// them comes from the files in `views/`, and what somebody does here is written there.

import "./views.css";
import { Named } from "../Named.tsx";
import { sentence } from "../panel/Panel.tsx";
import { useState } from "../react.ts";
import { Sign } from "../Sign.tsx";
import type { State } from "../state.ts";
import { theme } from "../theme.ts";
import { CardForm } from "./CardForm.tsx";
import type { Viewing } from "./useViews.ts";
import { ViewCard, Wrong } from "./ViewCard.tsx";
import { isSame, type Card, type View } from "./views.ts";

type Props = {
  viewing: Viewing;
  state: State;
  /** The step that is chosen on the board. A new chart begins with it. */
  chosen: string | null;
};

const titleOf = ({ title, name }: View) => title ?? name;

export function Views({ viewing, state, chosen }: Props) {
  const { views, shown, draft } = viewing;
  const [isNew, setNew] = useState(false);
  const newView = <NewView viewing={viewing} onDone={() => setNew(false)} />;
  if (!shown) {
    return (
      <div className="views">
        <p className="soft">A view is a page that explains your results, with charts, large values and a few words.</p>
        {isNew ? newView : <button type="button" className="link" onClick={() => setNew(true)}>+ New view</button>}
      </div>
    );
  }
  if (draft) return <CardForm viewing={viewing} view={shown} draft={draft} state={state} chosen={chosen} />;
  const { mistake, cards } = shown;
  return (
    <div className="views">
      <div className="bar">
        {views.length > 1 ? (
          <select className="field" aria-label="View" value={shown.name} onChange={(event) => viewing.pick(event.target.value)}>
            {views.map((view) => <option key={view.name} value={view.name}>{titleOf(view)}</option>)}
          </select>
        ) : <h2>{titleOf(shown)}</h2>}
        {isNew ? newView : (
          <>
            {!mistake && <button type="button" className="link" onClick={() => viewing.begin(shown, null)}>+ Card</button>}
            <button type="button" className="link" onClick={() => setNew(true)}>+ View</button>
            {!mistake && cards.length === 0 && (
              <button type="button" className="link" disabled={viewing.isSending} onClick={() => void viewing.deleteView(shown)}>Delete this view</button>
            )}
          </>
        )}
      </div>
      {mistake && (
        <div className="view-card wrong-card">
          <Wrong line={mistake.line} message={mistake.message} />
          <p className="soft"><Named text={`Correct it in \`views/${shown.name}.toml\`. It shows here as soon as the file is saved.`} /></p>
        </div>
      )}
      {!mistake && cards.length === 0 && <p className="soft">This view is empty. Press + Card to put something on it.</p>}
      <div className="cards">
        {cards.map((card, at) => <One key={`${shown.name} ${at}`} card={card} at={at} view={shown} viewing={viewing} state={state} />)}
      </div>
    </div>
  );
}

type OneProps = { card: Card; at: number; view: View; viewing: Viewing; state: State };

function One({ card, at, view, viewing, state }: OneProps) {
  const [asked, ask] = useState<{ is: "acts" | "delete"; about: Card } | null>(null);
  // If somebody else changes the file, another card can stand here. The question was not about it.
  const open = asked && isSame(asked.about, card) ? asked.is : null;
  const setOpen = (is: "acts" | "delete" | null) => ask(is && { is, about: card });
  const { mistake, title } = card;
  const more = (
    <Sign
      className="more"
      words={`More about ${title ? `the card ${title}` : `card ${at + 1}`}`}
      shape={theme.signs.more}
      isOpen={open !== null}
      onClick={() => setOpen(open === null ? "acts" : null)}
    />
  );
  return (
    <section className={mistake ? "view-card wrong-card" : "view-card"} aria-label={title ?? `Card ${at + 1}`}>
      {mistake ? (
        <>
          <div className="title-line"><h3>{title}</h3>{more}</div>
          <Wrong {...mistake} />
          <p className="soft">Nothing else is affected. The other cards stay.</p>
        </>
      ) : <ViewCard shows={card} state={state} acts={more} />}
      {open === "acts" && (
        <div className="acts small">
          {!mistake && (
            <button type="button" className="link" autoFocus onClick={() => viewing.begin(view, at)}>Change</button>
          )}
          <button type="button" className="link" onClick={() => setOpen("delete")}>Delete</button>
        </div>
      )}
      {open === "delete" && (
        <div className="acts small">
          <span>Delete this card?</span>
          <button
            type="button"
            className="plain"
            autoFocus
            disabled={viewing.isSending}
            onClick={() => {
              setOpen(null);
              void viewing.deleteCard(view, at);
            }}
          >
            Delete
          </button>
          <button type="button" className="link" onClick={() => setOpen(null)}>Keep it</button>
        </div>
      )}
    </section>
  );
}

function NewView({ viewing, onDone }: { viewing: Viewing; onDone: () => void }) {
  const [title, setTitle] = useState("");
  const [why, setWhy] = useState<string | null>(null);
  const isEmpty = title.trim() === "";
  return (
    <form
      className="new-view"
      onKeyDown={(event) => event.key === "Escape" && onDone()}
      onSubmit={(event) => {
        event.preventDefault();
        if (isEmpty || viewing.isSending) return;
        void viewing.addView(title).then((why) => (why === null ? onDone() : setWhy(why)));
      }}
    >
      <label>
        <span>Title</span>
        <input className="field" value={title} autoFocus autoComplete="off" onChange={(event) => setTitle(event.target.value)} />
      </label>
      <button type="submit" className="go" aria-disabled={isEmpty || viewing.isSending || undefined}>Add view</button>
      <button type="button" className="link" onClick={onDone}>Cancel</button>
      {why && <p className="tone-note small" role="alert"><Named text={sentence(why)} /></p>}
    </form>
  );
}
