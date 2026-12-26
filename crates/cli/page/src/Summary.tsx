// The top of the page: which project it is, how heavy it is, and why (D14).

import type { ReactNode } from "./react.ts";
import { large, titleOf, type Overall, type State, type Step } from "./state.ts";
import { Tag } from "./Tag.tsx";

/** The line of weights goes from 1 kB to 1 PB of work, and these are the limits of D20. */
const [LEAST, MOST] = [3, 15];
const LIMITS = [LEAST, 9, 11, 13, MOST];
const GRADES = ["Light", "Medium", "Heavy", "Extreme"];

const placeOf = (bytes: number) => {
  const power = Math.log10(Math.max(bytes, 1));
  return (100 * (Math.min(MOST, Math.max(LEAST, power)) - LEAST)) / (MOST - LEAST);
};

/** `children` stand at the right of the grade. */
export function Summary({ state, children }: { state: State; children?: ReactNode }) {
  const { overall, steps, folder, warnings, trouble } = state;
  return (
    <section className="panel" aria-label="The whole project">
      <div className="top">
        <div>
          <div className="title">
            <h1>{titleOf(state)}</h1>
            <span className="soft code small">{folder}</span>
          </div>
          {overall && steps && <Words overall={overall} steps={steps} />}
        </div>
        {children}
      </div>
      {trouble && <p className="tone-extreme">{trouble}</p>}
      {warnings.map(({ file, line, message }, index) => (
        <p key={index} className="small">
          <span className="tone-note">!</span>{" "}
          <span className="code">{line === null ? file : `${file}:${line}`}</span> {message}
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
      {unknown.length === 0 ? (
        "Every step is known."
      ) : (
        <>
          <span className="tone-note">Not known:</span>{" "}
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
  const widths = GRADES.map((_, i) => (100 * (LIMITS[i + 1]! - LIMITS[i]!)) / (MOST - LEAST));
  // What the marks say is on the cards too.
  return (
    <div className="scale" aria-hidden="true">
      <div className="bands">
        {widths.map((width, i) => (
          <span key={i} style={{ width: `${width}%` }} />
        ))}
        {steps.map(
          ({ name, weight }) =>
            weight && (
              <i
                key={name}
                title={`${name}: ${weight.work}`}
                data-heaviest={name === heaviest || undefined}
                style={{ left: `${placeOf(weight.bytes)}%` }}
              />
            ),
        )}
      </div>
      <div className="names">
        {widths.map((width, i) => (
          <span key={i} style={{ width: `${width}%` }}>
            {GRADES[i]}
          </span>
        ))}
      </div>
    </div>
  );
}
