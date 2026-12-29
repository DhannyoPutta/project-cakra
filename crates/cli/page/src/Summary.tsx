// The top of the page: which project it is, how heavy it is, and why (D14).

import { Tag } from "./parts/Tag.tsx";
import { Fragment, type ReactNode } from "./react.ts";
import { BANDS, marksOf, type Mark } from "./scale.ts";
import { HEAVIEST, large, notesOnTop, placeOf, titleOf, type Overall, type Said, type State, type Step } from "./state.ts";
import { Named } from "./Named.tsx";

/** `children` stand at the right of the grade. */
export function Summary({ state, children }: { state: State; children?: ReactNode }) {
  const { overall, steps, warnings, trouble } = state;
  return (
    <section className="panel" aria-label="The whole project">
      <div className="top">
        <div>
          {/* The tab shows it. */}
          <h1 className="unseen">{titleOf(state)}</h1>
          {overall && steps && <Words overall={overall} said={notesOnTop(state)} />}
        </div>
        {children}
      </div>
      {trouble && <p className="tone-extreme">{trouble}</p>}
      {warnings.map((warning, index) => (
        <p key={index} className="small">
          <span className="tone-note">!</span>{" "}
          {placeOf(warning) && <><span className="code">{placeOf(warning)}</span> </>}
          <Named text={warning.message.replace(/^warning: /, "")} />
        </p>
      ))}
      {overall && steps && <Scale steps={steps} heaviest={overall.heaviest?.step ?? null} />}
    </section>
  );
}

/** `isOdd` is whether something is unknown that no run would tell. */
function Grade({ overall, isOdd }: { overall: Overall; isOdd: boolean }) {
  const { words, grade, growth } = overall;
  const least = "At least ";
  const isLeast = words.startsWith(least);
  return (
    <span className="overall">
      {isLeast && <span className={isOdd ? "tone-note" : ""}>{least}</span>}
      <span className={`tone-${grade ?? "note"}`}>{isLeast ? words.slice(least.length) : words}</span>{" "}
      <Tag>{growth ?? "growth unknown"}</Tag>
    </span>
  );
}

function Words({ overall, said }: { overall: Overall; said: Said[] }) {
  const { heaviest, fastest } = overall;
  return (
    <p className="soft say">
      <Grade overall={overall} isOdd={said.some(({ is }) => is === "unknown" || is === "open")} />{" "}
      {heaviest && (
        <>
          Heaviest: <b className="code">{heaviest.step}</b>, {workOf(heaviest)}.{" "}
        </>
      )}
      {fastest && fastest.step !== heaviest?.step && (
        <>
          Grows fastest: <b className="code">{fastest.step}</b>.{" "}
        </>
      )}
      {fastest?.more && <>{large(fastest.more)} </>}
      {said.length === 0 && "Every step has a grade."}
      {said.map(({ is, text }) => (
        <Fragment key={is + text}>
          {is === "unknown" && <span className="tone-note">Unknown: </span>}
          <span className={{ wrong: "tone-extreme", unknown: "", open: "", aged: "aged", later: "" }[is]}><Named text={text} /></span>{" "}
        </Fragment>
      ))}
    </p>
  );
}

function workOf({ work, mostly }: { work: string; mostly: string | null }): string {
  if (mostly === "learned") return `${work} of work, learned from its last run`;
  return mostly === null ? `${work} of work` : `${work} of work, mostly ${mostly}`;
}

function Scale({ steps, heaviest }: { steps: Step[]; heaviest: string | null }) {
  const marks = marksOf(steps, heaviest);
  const top = marks.find(({ isHeaviest }) => isHeaviest);
  // What it says is in the words above and on the cards too.
  return (
    <div className="scale" aria-hidden="true">
      <div className="names">
        {BANDS.map(({ grade, width }) => (
          <span key={grade} className={`tone-${grade}`} style={{ width: `${width}%` }}>
            {large(grade)}
          </span>
        ))}
      </div>
      <div className="bands">
        {BANDS.map(({ grade, width }) => (
          <span key={grade} className={`tone-${grade}`} style={{ width: `${width}%` }} />
        ))}
        {marks.map(({ name, work, grade, at, isGuess }) => (
          <i
            key={name}
            className={`tone-${grade}`}
            title={`${name}: ${work}`}
            data-guess={isGuess || undefined}
            style={{ left: `${at}%` }}
          />
        ))}
      </div>
      {top && <Heaviest mark={top} />}
    </div>
  );
}

/** The name goes to the side that has more room. */
function Heaviest({ mark: { name, grade, at } }: { mark: Mark }) {
  const isLeft = at > 50;
  return (
    <div className="heaviest">
      <span
        className={`tone-${grade}`}
        style={isLeft ? { right: `${100 - at}%` } : { left: `${at}%` }}
        data-left={isLeft || undefined}
      >
        {isLeft ? `${name} ${HEAVIEST}` : `${HEAVIEST} ${name}`}
      </span>
    </div>
  );
}
