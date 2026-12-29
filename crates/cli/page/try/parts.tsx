// Every part of the library with its states, in the order of the drawing that was agreed on.
// It is for tests, and for looking at them all at once. It is not part of Cakrawala.

import "../src/page.css";
import "./parts.css";
import { Button, Sign } from "../src/parts/Button.tsx";
import { LongField, NumberField, TextField } from "../src/parts/Field.tsx";
import { List } from "../src/parts/List.tsx";
import { Menu } from "../src/parts/Menu.tsx";
import { show, useState, type ReactNode } from "../src/react.ts";
import { dress, theme } from "../src/theme.ts";

const { signs, colours } = theme;
/** What was pressed, for the tests. */
const pressed: string[] = [];
const press = (name: string) => () => void pressed.push(name);
Object.assign(window, { pressed });

const Part = ({ title, children }: { title: string; children: ReactNode }) => (
  <section aria-label={title}>
    <h2>{title}</h2>
    {children}
  </section>
);

function Buttons() {
  return (
    <Part title="Buttons">
      <div>
        <Button kind="main" onClick={press("main")}>Run all</Button>
        <Button kind="main" isOff onClick={press("off")}>Run all</Button>
      </div>
      <div>
        <Button onClick={press("plain")}>Cancel</Button>
        <Button isOff onClick={press("off")}>Cancel</Button>
        <Button isWorking onClick={press("off")}>Running</Button>
        <Button sign={signs.add}>Step</Button>
      </div>
      <div>
        <Button kind="text" onClick={press("text")}>Show all</Button>
        <Button kind="text" isOff onClick={press("off")}>Show all</Button>
      </div>
      <div>
        <Sign words="Filter" sign={signs.filter} onClick={press("sign")} />
        <Sign words="Filter, off" sign={signs.filter} isOff onClick={press("off")} />
        <Button isLow>Run it</Button>
        <Sign words="Keep" sign={signs.star} isLow isOn onClick={press("low")} />
      </div>
    </Part>
  );
}

function Fields() {
  const [text, setText] = useState("");
  const [days, setDays] = useState(14);
  return (
    <Part title="Fields">
      <div>
        <TextField words="Name" hint="Name of the step" value={text} onType={setText} />
        <TextField words="Off" value="visits" isOff onType={press("off")} />
        <TextField words="Limit" isNamed value="ten" unit="minutes" wrong="This must be a number." onType={press("limit")} />
        <NumberField words="Days" isNamed value={days} from={1} to={20} onType={setDays} />
        <TextField words="Search" hint="Search" isSearch value="" onType={press("search")} />
        <LongField words="Why" value="Rain keeps people away, but not on Saturdays." onType={press("why")} />
      </div>
      <output id="typed">{JSON.stringify({ text, days })}</output>
    </Part>
  );
}

const CITIES = ["Milan", "Oslo", "Osaka", "Rome"].map((value) => ({ value }));
const HUES = (["Blue", "Orange", "Teal"] as const).map((name) => ({
  value: name.toLowerCase(), words: name, colour: colours[`series${name}`],
}));

function Choosing() {
  const [city, setCity] = useState("Milan");
  const [hue, setHue] = useState("orange");
  return (
    <Part title="Choosing">
      <div onKeyDown={({ key }) => key === "Escape" && press("escape")()}>
        <List words="City" value={city} all={CITIES} onPick={setCity} />
        <List words="Colour" value={hue} all={HUES} onPick={setHue} />
        <List words="Off list" value="Milan" all={CITIES} isOff onPick={press("off")} />
        <List words="Many" isCode isLow value="column_7" all={Array.from({ length: 60 }, (_, i) => ({ value: `column_${i + 1}` }))} onPick={press("many")} />
      </div>
      <output id="chosen">{JSON.stringify({ city, hue })}</output>
    </Part>
  );
}

const ACTS = [
  { words: "Change", onPick: press("change") },
  { words: "Copy", onPick: press("copy") },
  { words: "Paste", onPick: press("off"), isOff: true },
  { words: "Delete", onPick: press("delete"), isApart: true },
];

/** In an area that cuts off what is larger, as a card at the right edge of a panel. */
function Menus() {
  const [opener, setOpener] = useState<HTMLElement | null>(null);
  return (
    <Part title="Menu">
      <div className="area" onKeyDown={({ key }) => key === "Escape" && press("escape")()}>
        <Sign words="More" sign={signs.more} isLow isOpen={opener !== null} onClick={({ currentTarget }) => setOpener(opener ? null : currentTarget)} />
        {opener && <Menu words="More about it" opener={opener} items={ACTS} onClose={() => setOpener(null)} />}
      </div>
    </Part>
  );
}

dress(document.documentElement);
show(<main><Buttons /><Fields /><Choosing /><Menus /></main>, document.getElementById("parts")!);
