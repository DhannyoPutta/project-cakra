// The small menus on the board: for a new step, for new data, and for which answer of a choice
// lets a step run.

import "./newcard.css";
import { useServer } from "../at.ts";
import type { Change, From, NewKind, Send } from "../change.ts";
import { useLoad } from "../load.ts";
import { codeFor, nameFor } from "../panel/setup.ts";
import { Button } from "../parts/Button.tsx";
import { OneOf } from "../parts/Choice.tsx";
import { TextField } from "../parts/Field.tsx";
import { Message } from "../parts/Message.tsx";
import { Row } from "../parts/Section.tsx";
import { useState, type ReactNode } from "../react.ts";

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
      <Row words="Name"><Name value={name} onType={setName} isFirst /></Row>
      <OneOf words="What it is written in" all={KINDS} value={kind} onPick={setKind} />
      {from && isAnswer && (
        <Group words={<>Runs when <span className="code">{from.step}</span> says</>}>
          <OneOf words="The answer" all={ANSWERS} value={answer} onPick={setAnswer} />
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
  return (
    <Ask words="Add data" isReady={name !== "" && data.trim() !== ""} send={() => add({ do: "add_data", name, data })}>
      <Row words="File"><TextField words="File" isCode isFirst offers={files ?? []} value={data} onType={setData} /></Row>
      <Row words="Name"><Name value={name} onType={setTyped} /></Row>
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
        <OneOf words="The answer" all={ANSWERS} value={answer} onPick={setAnswer} isFirst />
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
      {why && <Message is="note" role="alert">{/[.!?]$/.test(why) ? why : `${why}.`}</Message>}
      <Button kind="main" isSend isOff={!isReady || isSending}>{words}</Button>
    </form>
  );
}

/** A question with its answers beside it. */
const Group = ({ words, children }: { words: ReactNode; children: ReactNode }) => (
  <div className="line">
    <span>{words}</span>
    {children}
  </div>
);

type NameProps = { value: string; onType: (name: string) => void; isFirst?: boolean };

/** What cannot be in a name is changed while it is typed, so that nobody has to read a rule. */
export const Name = ({ value, onType, isFirst }: NameProps) => (
  <TextField
    words="Name"
    isCode
    isFirst={isFirst}
    value={value}
    onType={(name) => onType(name.toLowerCase().replace(/[^a-z0-9_]/g, "_").replace(/^[^a-z]+/, ""))}
  />
);
