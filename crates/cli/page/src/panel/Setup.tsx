// What a step gets, gives and may do. The same as in the project file, without having to know
// how to write it. Each change is saved when one leaves its field.

import "./setup.css";
import { useServer } from "../at.ts";
import type { Change, Send } from "../change.ts";
import { widthOfKnob } from "../canvas/cards.ts";
import { hintOf, isChanged, type Knob, type Turn } from "../knobs/knobs.ts";
import { Value } from "../knobs/KnobLine.tsx";
import { useLoad } from "../load.ts";
import { Named } from "../Named.tsx";
import { useRef, useState, type ReactNode } from "../react.ts";
import { Sign } from "../Sign.tsx";
import { beforeDeleting, readersOf, type State } from "../state.ts";
import { theme } from "../theme.ts";
import { Note, sentence, type Open, type Seen } from "./Panel.tsx";
import { sourcesOf, typesFor, type Source } from "./setup.ts";

type Props = { step: Seen; state: State; send: Send; turn: Turn; open: Open };

/** Sends it, and shows below why nothing was changed. Gives whether it was. */
type Do = (change: Change) => Promise<boolean>;

export function Setup({ step, state, send, turn, open }: Props) {
  const [why, setWhy] = useState<string | null>(null);
  const act: Do = async (change) => {
    const why = await send(change);
    setWhy(why);
    return why === null;
  };
  const isData = step.kind === "data";
  const { settings, may, knobs } = step.setup;
  return (
    <div className="setup">
      {why && <p className="tone-note" role="alert">Not changed. {sentence(why)}</p>}
      {isData ? (
        <Row words="File">
          <Text
            words="Where the data is"
            value={step.file ?? ""}
            isLong
            send={(data) => act({ do: "locate", step: step.name, data })}
          />
        </Row>
      ) : (
        <>
          <Gets step={step} state={state} act={act} />
          <Gives step={step} act={act} />
          {settings && <Settings step={step.name} settings={settings} knobs={knobs} turn={turn} act={act} />}
          {may && <May step={step.name} may={may} act={act} />}
        </>
      )}
      <Whole step={step} state={state} isData={isData} act={act} show={open} />
    </div>
  );
}

const Row = ({ words, children }: { words: string; children: ReactNode }) => (
  <div className="row" role="group" aria-label={words || undefined}>
    <span className="soft">{words}</span>
    <div>{children}</div>
  </div>
);

const nameOf = ({ step, result }: Pick<Source, "step" | "result">) => JSON.stringify([step, result]);

function Gets({ step, state, act }: { step: Seen; state: State; act: Do }) {
  const sources = sourcesOf(state, step.name);
  const tables = sources.filter(({ isAnswer }) => !isAnswer);
  const waits = (state.wires ?? []).filter(({ to, input }) => to === step.name && input === null);
  const isTaken = ({ step: from, result }: Source) =>
    waits.some((wire) => wire.from === from && wire.answer === result);
  return (
    <Row words="Gets">
      {step.inputs.map(({ name, from, result }) => {
        const source = { step: from, result };
        const change = (name: string, from: typeof source, input: string) =>
          act({ do: "input", step: step.name, input, name, from });
        // One that comes from the first of several that ran is only changed in the file.
        const isOnly = step.inputs.filter((input) => input.name === name).length === 1;
        const words = tables.find((one) => nameOf(one) === nameOf(source))?.words ?? from;
        return (
          <span key={`${name} ${nameOf(source)}`} className="one">
            {isOnly
              ? <Text words="Name of the input" value={name} send={(next) => change(next, source, name)} />
              : <span className="code">{name}</span>}
            from
            {isOnly
              ? (
                <Choose
                  words={`Where ${name} comes from`}
                  value={nameOf(source)}
                  options={[
                    ...(tables.some((one) => nameOf(one) === nameOf(source)) ? [] : [[nameOf(source), words] as const]),
                    ...tables.map((one) => [nameOf(one), one.words] as const),
                  ]}
                  send={(next) => {
                    const [step, result] = JSON.parse(next) as [string, string];
                    return change(name, { step, result }, name);
                  }}
                />
              )
              : <span className="code">{words}</span>}
            <Remove
              words={`Remove ${name}`}
              onClick={() => act({ do: "disconnect", step: step.name, input: name, from: source })}
            />
          </span>
        );
      })}
      {waits.map(({ from, answer }) => (
        <span key={`after ${from} ${answer}`} className="one">
          {answer === null ? "after" : "when"} <span className="code">{from}</span>
          {answer !== null && <>says {answer}</>}
          <Remove
            words={`Do not wait for ${from}`}
            onClick={() => act({ do: "disconnect", step: step.name, input: null, from: { step: from, result: answer } })}
          />
        </span>
      ))}
      <select
        className="add"
        aria-label="Add an input"
        value=""
        onChange={(event) => {
          const [from, result] = JSON.parse(event.target.value) as [string, string];
          void act({ do: "connect", step: step.name, from: { step: from, result } });
        }}
      >
        <option value="" hidden>+ add</option>
        {sources.length === 0 && <option disabled>Nothing else can lead into it</option>}
        {sources.filter((source) => !isTaken(source)).map((source) => (
          <option key={nameOf(source)} value={nameOf(source)}>{source.words}</option>
        ))}
      </select>
    </Row>
  );
}

function Gives({ step, act }: { step: Seen; act: Do }) {
  const isSql = step.setup.settings === null;
  const [isAdding, setAdding] = useState(false);
  const give = (result: string | null, name: string, kind: string) =>
    act({ do: "give", step: step.name, result, name, kind });
  return (
    <Row words="Gives">
      {step.results.map(({ name, type }) => (
        <span key={name} className="one">
          {!isSql && <Text words="Name of the result" value={name} send={(next) => give(name, next, type)} />}
          <Choose
            words={`What ${name} is`}
            value={type}
            options={typesFor(isSql, type)}
            send={(next) => give(name, name, next)}
          />
          {step.results.length > 1 && (
            <Remove words={`Remove ${name}`} onClick={() => act({ do: "give_not", step: step.name, result: name })} />
          )}
        </span>
      ))}
      {!isSql && (
        <Adding
          isOpen={isAdding}
          setOpen={setAdding}
          words="Add a result"
          fields={(done) => <NewResult onDone={done} give={(name, kind) => give(null, name, kind)} />}
        />
      )}
    </Row>
  );
}

function NewResult({ give, onDone }: { give: (name: string, kind: string) => Promise<boolean>; onDone: () => void }) {
  const [kind, setKind] = useState("csv");
  return (
    <>
      <select
        className="field code"
        aria-label="What it is"
        value={kind}
        onChange={(event) => setKind(event.target.value)}
      >
        {typesFor(false, null).map(([type, words]) => <option key={type} value={type}>{words}</option>)}
      </select>
      <New words="Name of the new result" hint="name" send={async (name) => (await give(name, kind)) && (onDone(), true)} />
    </>
  );
}

type SettingsProps = {
  step: string;
  settings: { name: string; value: string }[];
  knobs: Knob[];
  turn: Turn;
  act: Do;
};

function Settings({ step, settings, knobs, turn, act }: SettingsProps) {
  const [isAdding, setAdding] = useState(false);
  const set = (setting: string | null, name: string, value: string | null) =>
    act({ do: "set", step, setting, name, value });
  // Those that the code names have the name that is there, and cannot be taken away.
  const named = knobs.filter(({ is_extra }) => !is_extra);
  const own = settings.filter(({ name }) => !named.some((knob) => knob.name === name));
  const back = named.filter((knob) => isChanged(knob) && knob.can_go_back);
  return (
    <Row words="Settings">
      {named.map((knob) => (
        <span key={`knob ${knob.name}`} className="one" title={hintOf(knob)}>
          <span className="code">{knob.name}</span>
          <span className="knob" data-changed={isChanged(knob) || undefined}>
            <Value knob={knob} width={widthOfKnob(knob)} turn={(value) => turn(step, knob.name, value)} />
          </span>
        </span>
      ))}
      {own.map(({ name, value }) => (
        <span key={name} className="one">
          <Text words="Name of the setting" value={name} send={(next) => set(name, next, null)} />
          =
          <Text words={`Value of ${name}`} value={value} canBeEmpty send={(next) => set(name, name, next)} />
          <Remove words={`Remove ${name}`} onClick={() => act({ do: "unset", step, setting: name })} />
        </span>
      ))}
      <Adding
        isOpen={isAdding}
        setOpen={setAdding}
        words="Add a setting"
        fields={(done) => (
          <New
            words="The new setting, such as days = 7"
            hint="days = 7"
            send={async (text) => {
              const [name, ...value] = text.split("=");
              return (await set(null, name!.trim(), value.join("=").trim())) && (done(), true);
            }}
          />
        )}
      />
      {back.length > 0 && (
        <button type="button" className="link" onClick={() => back.forEach(({ name }) => turn(step, name, null))}>
          Put all back to what the code says
        </button>
      )}
    </Row>
  );
}

type MayProps = { step: string; may: NonNullable<Seen["setup"]["may"]>; act: Do };

function May({ step, may, act }: MayProps) {
  const box = (what: "network" | "gpu", words: string) => (
    <label className="one">
      <Check isOn={may[what]} send={(isOn) => act({ do: "may", step, what, is_on: isOn })} />
      {words}
    </label>
  );
  return (
    <Row words="May">
      {box("network", "use the network")}
      {box("gpu", "use the graphics card")}
      {may.paths.length > 0 && (
        <span>read <span className="code">{may.paths.join(", ")}</span></span>
      )}
      {may.everything && <span className="tone-note">do everything on this computer</span>}
    </Row>
  );
}

type WholeProps = { step: Seen; state: State; isData: boolean; act: Do; show: Open };

function Whole({ step, state, isData, act, show }: WholeProps) {
  const readers = readersOf(state, step.name);
  const [open, setOpen] = useState<"rename" | "delete" | "file" | null>(null);
  const what = isData ? "data" : "step";
  const toggle = (one: typeof open, words: ReactNode) => (
    <button type="button" className="link" aria-expanded={open === one} onClick={() => setOpen(open === one ? null : one)}>
      {words}
    </button>
  );
  return (
    <>
      <Row words="">
        {toggle("rename", "Rename")}
        {toggle("delete", `Delete ${what}`)}
        {toggle("file", <>Show in <span className="code">cakrawala.toml</span></>)}
      </Row>
      {open === "rename" && (
        <Row words="New name">
          <New
            words="New name"
            first={step.name}
            send={async (name) => (await act({ do: "rename", step: step.name, name })) && (setOpen(null), true)}
          />
        </Row>
      )}
      {open === "delete" && readers.length > 0 && <Needed step={step.name} state={state} readers={readers} show={show} />}
      {open === "delete" && readers.length === 0 && (
        <Row words="">
          <span>
            Delete <span className="code">{step.name}</span> from the project?{" "}
            {step.file && <><span className="code">{step.file}</span> stays where it is.</>}
          </span>
          <button
            type="button"
            className="plain"
            autoFocus
            onClick={() => {
              setOpen(null);
              void act({ do: "delete", step: step.name });
            }}
          >
            Delete {what}
          </button>
          <button type="button" className="link" onClick={() => setOpen(null)}>Keep it</button>
        </Row>
      )}
      {open === "file" && <Lines step={step} />}
    </>
  );
}

type NeededProps = { step: string; state: State; readers: ReturnType<typeof readersOf>; show: Open };

/** Instead of a question that would be refused. */
function Needed({ step, state, readers, show }: NeededProps) {
  const first = readers.find(
    ({ name, isRead }) => isRead && state.steps!.some((one) => one.name === name && one.file !== null),
  );
  return (
    <Row words="">
      <span><Named text={beforeDeleting(step, readers)} /></span>
      {first && (
        <button type="button" className="plain" onClick={() => show(first.name, "Code")}>
          Open the code of {first.name}
        </button>
      )}
    </Row>
  );
}

/** The part of the project file about this step. */
function Lines({ step }: { step: Seen }) {
  type Section = { file: string; line: number; text: string };
  const { read } = useServer();
  const { value, problem } = useLoad(`section ${step.name} ${step.timesOfCode}`, (signal) =>
    read<Section>(step.name, "section", {}, signal),
  );
  if (problem) return <Note>{sentence(problem)}</Note>;
  if (!value) return null;
  return (
    <div className="lines">
      <p className="soft small code">{value.file}:{value.line}</p>
      <pre>{value.text}</pre>
    </div>
  );
}

/** What is typed stays until the project says something else. */
function useDraft<T>(value: T): [T, (draft: T) => void, () => void] {
  const [draft, setDraft] = useState<{ of: T; is: T } | null>(null);
  // For good. The project can say the same as before again, and then this is not what it says.
  if (draft && draft.of !== value) setDraft(null);
  return [draft && draft.of === value ? draft.is : value, (is) => setDraft({ of: value, is }), () => setDraft(null)];
}

type TextProps = {
  words: string;
  value: string;
  isLong?: boolean;
  canBeEmpty?: boolean;
  send: (text: string) => Promise<boolean>;
};

/** A text that is saved with Enter, or when one goes somewhere else. */
function Text({ words, value, isLong, canBeEmpty, send }: TextProps) {
  const [text, type, reset] = useDraft(value);
  const [isWrong, setWrong] = useState(false);
  /** The page hears of a change a moment after it was made. Until then, it is not sent again. */
  const sent = useRef<{ of: string; is: string } | null>(null);
  const commit = () => {
    const wanted = text.trim();
    if (sent.current?.of === value && sent.current.is === wanted) return;
    if (wanted === value || (wanted === "" && !canBeEmpty)) {
      reset();
      return setWrong(false);
    }
    sent.current = { of: value, is: wanted };
    void send(wanted).then((isDone) => setWrong(!isDone));
  };
  return (
    <input
      className="field code"
      aria-label={words}
      aria-invalid={isWrong || undefined}
      value={text}
      size={isLong ? 40 : Math.max(3, text.length)}
      spellCheck={false}
      autoComplete="off"
      onChange={(event) => {
        sent.current = null;
        type(event.target.value);
      }}
      onBlur={commit}
      onKeyDown={(event) => {
        if (event.key === "Enter") commit();
        if (event.key !== "Escape") return;
        sent.current = null;
        reset();
        setWrong(false);
      }}
    />
  );
}

type NewProps = {
  words: string;
  hint?: string;
  first?: string;
  send: (text: string) => Promise<boolean>;
};

/** For something that is not there yet. It is only sent with Enter. */
function New({ words, hint, first = "", send }: NewProps) {
  const [text, type] = useState(first);
  const [isWrong, setWrong] = useState(false);
  return (
    <input
      className="field code"
      aria-label={words}
      aria-invalid={isWrong || undefined}
      placeholder={hint}
      value={text}
      size={Math.max(12, text.length)}
      autoFocus
      onFocus={(event) => event.target.select()}
      spellCheck={false}
      autoComplete="off"
      onChange={(event) => type(event.target.value)}
      onKeyDown={(event) => {
        if (event.key === "Enter" && text.trim() !== "") void send(text.trim()).then((isDone) => setWrong(!isDone));
      }}
    />
  );
}

type AddingProps = {
  isOpen: boolean;
  setOpen: (isOpen: boolean) => void;
  words: string;
  fields: (done: () => void) => ReactNode;
};

const Adding = ({ isOpen, setOpen, words, fields }: AddingProps) =>
  isOpen ? (
    <span className="one" onKeyDown={(event) => event.key === "Escape" && setOpen(false)}>
      {fields(() => setOpen(false))}
      <span className="soft small">Enter adds it</span>
    </span>
  ) : (
    <button type="button" className="link" aria-label={words} onClick={() => setOpen(true)}>+ add</button>
  );

type ChooseProps = {
  words: string;
  value: string;
  options: readonly (readonly [string, string])[];
  send: (value: string) => Promise<boolean>;
};

function Choose({ words, value, options, send }: ChooseProps) {
  const [picked, pick, reset] = useDraft(value);
  return (
    <select
      className="field code"
      aria-label={words}
      value={picked}
      onChange={(event) => {
        pick(event.target.value);
        void send(event.target.value).then((isDone) => isDone || reset());
      }}
    >
      {options.map(([one, words]) => <option key={one} value={one}>{words}</option>)}
    </select>
  );
}

function Check({ isOn, send }: { isOn: boolean; send: (isOn: boolean) => Promise<boolean> }) {
  const [shown, show, reset] = useDraft(isOn);
  return (
    <input
      type="checkbox"
      checked={shown}
      onChange={(event) => {
        show(event.target.checked);
        void send(event.target.checked).then((isDone) => isDone || reset());
      }}
    />
  );
}

const Remove = ({ words, onClick }: { words: string; onClick: () => void }) => (
  <Sign words={words} shape={theme.signs.close} onClick={onClick} />
);
