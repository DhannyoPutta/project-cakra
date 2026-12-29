// Choosing a ready-made part by its small picture, and then its settings.

import "./making.css";
import { useState } from "../react.ts";
import { Named } from "../Named.tsx";
import { Button, Press } from "../parts/Button.tsx";
import { Tick } from "../parts/Choice.tsx";
import { NumberField, TextField } from "../parts/Field.tsx";
import { List } from "../parts/List.tsx";
import { Picture } from "../parts/Picture.tsx";
import type { State } from "../state.ts";
import { ColumnOf, Row, Select, useFill } from "./fields.tsx";
import { fillSettings, search, withSetting, wordsFor, type PartKind, type Setting } from "./making.ts";
import type { Column, Show } from "./views.ts";

type PickProps = { parts: PartKind[]; chosen: string | null; onPick: (part: PartKind) => void; onBack: () => void };

export function PickPart({ parts, chosen, onPick, onBack }: PickProps) {
  const [words, setWords] = useState("");
  const groups = search(parts, words);
  return (
    <section
      className="pick-one"
      aria-label="What should it show?"
      onKeyDown={(event) => {
        if (event.key === "Escape") onBack();
      }}
    >
      <div>
        <h3>First: what should it show?</h3>
        <p className="soft">Search, or look through the groups. A press on one takes it.</p>
      </div>
      <TextField
        className="search"
        words="Search all parts"
        isSearch
        isFirst
        value={words}
        onType={setWords}
        onKey={(event) => {
          const first = groups[0]?.[1][0];
          if (event.key === "Enter" && words.trim() !== "" && first) onPick(first);
        }}
      />
      {groups.map(([group, parts]) => (
        <div key={group} role="group" aria-label={group}>
          <p className="soft">{group}</p>
          <div className="tiles">
            {parts.map((part) => (
              <Press key={part.name} className="tile" title={part.about} aria-pressed={part.name === chosen} onClick={() => onPick(part)}>
                <Picture of={part.name} />
                {part.title}
              </Press>
            ))}
          </div>
        </div>
      ))}
      {groups.length === 0 && <p className="soft">No part has these words.</p>}
      <div><Button onClick={onBack}>Back</Button></div>
    </section>
  );
}

type SettingsProps = {
  show: Show;
  part: PartKind;
  tables: string[];
  images: string[];
  state: State;
  /** `how` gets what is there then, because the columns of a table can come later. */
  write: (how: (show: Show) => Show) => void;
  onAnother: () => void;
  onDelete: () => void;
};

const NOBODY = "by itself";

/** The list of parts has them without a capital letter and a dot. */
const whole = (text: string) => `${text[0]!.toUpperCase()}${text.slice(1)}.`;

export function PartSettings({ show, part, tables, images, state, write, onAnother, onDelete }: SettingsProps) {
  const table = part.settings.find(({ takes }) => takes.is === "table");
  const from = String((table && show.settings[table.name]) ?? "");
  const { known, isOtherNow } = useFill(from, state, part.name, (columns, isOther) =>
    write((show) => (show.part === part.name ? fillSettings(show, part, columns, isOther) : show)));
  return (
    <>
      <Row words={part.title}>
        <Button kind="text" onClick={onAnother}>Another part</Button>
        <Button kind="text" onClick={onDelete}>Without it</Button>
      </Row>
      {part.settings.map((setting) => (
        <Row key={setting.name} words={wordsFor(setting)}>
          <One
            setting={setting}
            value={show.settings[setting.name]}
            results={setting.takes.is === "images" ? images : tables}
            known={known}
            onPick={(value) => {
              if (setting === table) isOtherNow();
              write((show) => withSetting(show, setting, value));
            }}
          />
          {!setting.is_needed && setting.takes.is !== "yes" && <p className="does soft"><Named text={whole(setting.about)} /></p>}
        </Row>
      ))}
    </>
  );
}

type OneProps = {
  setting: Setting;
  value: string | number | boolean | undefined;
  results: string[];
  known: Column[] | null;
  onPick: (value: string | number | boolean | null) => void;
};

function One({ setting, value, results, known, onPick }: OneProps) {
  const { takes, is_needed, about } = setting;
  const words = wordsFor(setting);
  const said = value === undefined ? "" : String(value);
  const isChosen = ["table", "images", "numbers", "column"].includes(takes.is);
  const none = !is_needed ? (isChosen ? "none" : NOBODY) : said === "" ? "choose one" : undefined;
  switch (takes.is) {
    case "table":
    case "images":
      return <Select words={words} value={said} all={results} none={none} onPick={onPick} />;
    case "numbers":
    case "column":
      return <ColumnOf words={words} value={said} known={known} none={none} isNumber={takes.is === "numbers"} onPick={onPick} />;
    case "one_of": {
      const choices = takes.words.map((word) => ({ value: word, words: word.replaceAll("_", " ") }));
      return <List words={words} value={said} all={none ? [{ value: "", words: none }, ...choices] : choices} onPick={onPick} />;
    }
    case "yes":
      return <Tick isOn={value === true} onTurn={(isOn) => onPick(isOn || null)}><Named text={whole(about)} /></Tick>;
    case "whole":
      return <NumberField className="setting" words={words} hint={none} value={typeof value === "number" ? value : null} from={takes.from} to={takes.to} onType={(value) => onPick(Math.round(value))} onEmpty={() => onPick(null)} />;
    case "number":
      return <NumberField className="setting" words={words} hint={none} value={typeof value === "number" ? value : null} onType={onPick} onEmpty={() => onPick(null)} />;
    case "text":
      return <TextField className="text" words={words} hint={none} value={said} onType={onPick} />;
  }
}
