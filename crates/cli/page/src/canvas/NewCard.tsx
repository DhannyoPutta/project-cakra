// The small menus on the board: for a new step, for new data, and for which answer of a choice
// lets a step run.

import "./newcard.css";
import { useServer } from "../at.ts";
import type { Change, From, NewKind, Send } from "../change.ts";
import { useLoad } from "../load.ts";
import { codeFor, nameFor } from "../panel/setup.ts";
import { useId, useState, type ReactNode } from "../react.ts";

const KINDS: [NewKind, string][] = [["sql", "SQL"], ["python", "Python"], ["program", "Program"]];

type Answer = "yes" | "no";
const ANSWERS: [Answer, string][] = [["yes", "yes"], ["no", "no"]];

type StepProps = {
  /** What feeds it. */
  from: From | null;
  /** Whether that is a choice. Then its answer decides whether the new step runs. */
  isAnswer: boolean;
  folder: string;
  add: (change: Change & { name: string }) => ReturnType<Send>;
};

export function NewStep({ from, isAnswer, folder, add }: StepProps) {
  const [name, setName] = useState("");
  const [kind, setKind] = useState<NewKind>("sql");
  const [answer, setAnswer] = useState<Answer>("yes");
  const source = from && { step: from.step, result: isAnswer ? answer : from.result };
  return (
    <Ask words="Add step" isReady={name !== ""} send={() => add({ do: "add_step", name, kind, from: source })}>
      <Line words="Name">
        <Name value={name} onType={setName} isFirst />
      </Line>
      <Pick words="What it is written in" all={KINDS} picked={kind} onPick={setKind} />
      {from && isAnswer && (
        <Group words={<>Runs when <span className="code">{from.step}</span> says</>}>
          <Pick words="The answer" all={ANSWERS} picked={answer} onPick={setAnswer} />
        </Group>
      )}
      <p className="soft small">
        {from && !isAnswer && <>Gets <span className="code">{from.step}</span>. </>}
        Its code goes into <span className="code">{codeFor(name, kind, folder)}</span>.
      </p>
    </Ask>
  );
}

export function NewData({ add }: Pick<StepProps, "add">) {
  const { dataFiles } = useServer();
  const { value: files } = useLoad("files", dataFiles);
  const [data, setData] = useState("");
  const [typed, setTyped] = useState<string | null>(null);
  const name = typed ?? nameFor(data);
  const list = useId();
  return (
    <Ask words="Add data" isReady={name !== "" && data.trim() !== ""} send={() => add({ do: "add_data", name, data })}>
      <Line words="File">
        <input
          className="field code"
          value={data}
          onChange={(event) => setData(event.target.value)}
          list={list}
          autoFocus
          spellCheck={false}
          autoComplete="off"
        />
        <datalist id={list}>{files?.map((file) => <option key={file} value={file} />)}</datalist>
      </Line>
      <Line words="Name">
        <Name value={name} onType={setTyped} />
      </Line>
      <p className="soft small">A file in the project folder, or a web address of a csv or parquet file.</p>
    </Ask>
  );
}

type WhenProps = { from: string; to: string; pick: (answer: Answer) => ReturnType<Send> };

export function When({ from, to, pick }: WhenProps) {
  const [answer, setAnswer] = useState<Answer>("yes");
  return (
    <Ask words="Connect" isReady send={() => pick(answer)}>
      <Group words={<><span className="code">{to}</span> runs when <span className="code">{from}</span> says</>}>
        <Pick words="The answer" all={ANSWERS} picked={answer} onPick={setAnswer} isFirst />
      </Group>
    </Ask>
  );
}

type AskProps = { words: string; isReady: boolean; send: () => ReturnType<Send>; children: ReactNode };

function Ask({ words, isReady, send, children }: AskProps) {
  const [why, setWhy] = useState<string | null>(null);
  const [isSending, setSending] = useState(false);
  return (
    <form
      className="new-card"
      onSubmit={(event) => {
        event.preventDefault();
        if (!isReady || isSending) return;
        setSending(true);
        void send().then((why) => {
          setWhy(why);
          setSending(false);
        });
      }}
    >
      {children}
      {why && <p className="tone-note small" role="alert">{/[.!?]$/.test(why) ? why : `${why}.`}</p>}
      <button type="submit" className="go" aria-disabled={!isReady || isSending || undefined}>{words}</button>
    </form>
  );
}

const Line = ({ words, children }: { words: ReactNode; children: ReactNode }) => (
  <label className="line">
    <span>{words}</span>
    {children}
  </label>
);

/** The same around several fields, which have names of their own. */
const Group = ({ words, children }: { words: ReactNode; children: ReactNode }) => (
  <div className="line">
    <span>{words}</span>
    {children}
  </div>
);

type NameProps = { value: string; onType: (name: string) => void; isFirst?: boolean };

/** What cannot be in a name is changed while it is typed, so that nobody has to read a rule. */
export const Name = ({ value, onType, isFirst }: NameProps) => (
  <input
    className="field code"
    value={value}
    onChange={(event) => onType(event.target.value.toLowerCase().replace(/[^a-z0-9_]/g, "_").replace(/^[^a-z]+/, ""))}
    autoFocus={isFirst}
    spellCheck={false}
    autoComplete="off"
  />
);

type PickProps<T extends string> = {
  words: string;
  all: [T, string][];
  picked: T;
  onPick: (one: T) => void;
  isFirst?: boolean;
};

export function Pick<T extends string>({ words, all, picked, onPick, isFirst }: PickProps<T>) {
  const group = useId();
  return (
    <span className="pick" role="radiogroup" aria-label={words}>
      {all.map(([one, words]) => (
        <label key={one} data-on={one === picked || undefined}>
          <input
            className="unseen"
            type="radio"
            name={group}
            checked={one === picked}
            onChange={() => onPick(one)}
            autoFocus={isFirst && one === picked}
          />
          {words}
        </label>
      ))}
    </span>
  );
}
