// The top of the page: which project it is, how heavy it is, and why (D14).

import type { ReactNode } from "./react.ts";
import { BANDS, marksOf, type Mark } from "./scale.ts";
import { HEAVIEST, large, openOf, placeOf, titleOf, type Overall, type State, type Step } from "./state.ts";
import { Named } from "./Named.tsx";
import { Tag } from "./Tag.tsx";


/** `children` stand at the right of the grade. */
export function Summary({ state, children }: { state: State; children?: ReactNode }) {
  const { overall, steps, warnings, trouble } = state;
  return (
    <section className="panel" aria-label="The whole project">
      <div className="top">
        <div>
          {/* The tab shows it. */}
          <h1 className="unseen">{titleOf(state)}</h1>
          {overall && steps && <Words overall={overall} steps={steps} />}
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

function Grade({ overall }: { overall: Overall }) {
  const { words, grade, growth } = overall;
  const least = "At least ";
  const isLeast = words.startsWith(least);
  return (
    <span className="overall">
      {isLeast && <span className="tone-note">{least}</span>}
      <span className={`tone-${grade ?? "note"}`}>{isLeast ? words.slice(least.length) : words}</span>{" "}
      <Tag>{growth ?? "growth unknown"}</Tag>
    </span>
  );
}

function Words({ overall, steps }: { overall: Overall; steps: Step[] }) {
  const { heaviest, fastest, unknown } = overall;
  const open = openOf(steps);
  const why = steps.find(({ name }) => name === unknown[0])?.unknown?.why;
  return (
    <p className="soft say">
      <Grade overall={overall} />{" "}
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
      {unknown.length === 0 && open === null && "Every step has a grade."}
      {unknown.length === 0 && open !== null && (
        <>
          <b className="code">{open.name}</b>: {open.why}
        </>
      )}
      {unknown.length > 0 && (
        <>
          <span className="tone-note">Unknown:</span>{" "}
          <b className="code">{unknown.join(", ")}</b>. {unknown.length === 1 && why}
        </>
      )}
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
