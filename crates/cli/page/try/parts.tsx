// Every part of the library with its states, in the order of the drawing that was agreed on.
// It is for tests, and for looking at them all at once. It is not part of Cakrawala.

import "../src/page.css";
import "./parts.css";
import { Button, Press, Sign } from "../src/parts/Button.tsx";
import { OneOf, Switch, Tick } from "../src/parts/Choice.tsx";
import { Days } from "../src/parts/Days.tsx";
import type { Span } from "../src/parts/days.ts";
import { LongField, NumberField, TextField } from "../src/parts/Field.tsx";
import { List } from "../src/parts/List.tsx";
import { Menu } from "../src/parts/Menu.tsx";
import { Empty, Message } from "../src/parts/Message.tsx";
import { Question } from "../src/parts/Question.tsx";
import { Box, Row } from "../src/parts/Section.tsx";
import { Range, Slider } from "../src/parts/Slider.tsx";
import { Bar, Name, Tab, Tabs } from "../src/parts/Tabs.tsx";
import { Chip, Tag } from "../src/parts/Tag.tsx";
import { show, useRef, useState, type ReactNode } from "../src/react.ts";
import { theme } from "../src/theme.ts";
import { begin, readLooks } from "../src/wear.ts";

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
        <Button isLow isOn>Snap: on</Button>
        <Press className="any">Anything</Press>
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
        <TextField words="As wide as it is long" isCode letters={9} value="days = 14" onType={press("fitted")} />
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

const PERIODS = [["day", "Day"], ["week", "Week"], ["month", "Month"]] as const;

function Choosing() {
  const [period, setPeriod] = useState<"day" | "week" | "month">("week");
  const [isTicked, setTicked] = useState(false);
  const [isOn, setOn] = useState(true);
  const [span, setSpan] = useState<Span>({ from: "2027-01-12", to: "2027-01-16" });
  const [city, setCity] = useState("Milan");
  const [hue, setHue] = useState("orange");
  return (
    <Part title="Choosing">
      <div>
        <OneOf words="Period" all={PERIODS} value={period} onPick={setPeriod} />
        <OneOf words="Low period" isLow all={PERIODS} value={period} onPick={setPeriod} />
        <Tick isOn={isTicked} onTurn={setTicked}>Show the range</Tick>
        <Tick isOn={false} isSome onTurn={press("some")}>All</Tick>
        <Tick isOn isOff onTurn={press("off")}>Off</Tick>
        <Switch isOn={isOn} onTurn={setOn}>Ask before heavy steps</Switch>
      </div>
      <div onKeyDown={({ key }) => key === "Escape" && press("escape")()}>
        <List words="City" value={city} all={CITIES} onPick={setCity} />
        <List words="Colour" value={hue} all={HUES} onPick={setHue} />
        <List words="Off list" value="Milan" all={CITIES} isOff onPick={press("off")} />
        <List words="Many" isCode isLow value="column_7" all={Array.from({ length: 60 }, (_, i) => ({ value: `column_${i + 1}` }))} onPick={press("many")} />
      </div>
      <div>
        <List words="Add an input" kind="text" value="" hint="+ add" all={[...CITIES, { value: "", words: "Nothing else", isOff: true }]} onPick={press("added")} />
        <Days {...span} near="2027-01-01" onPick={setSpan} />
      </div>
      <output id="chosen">{JSON.stringify({ city, hue, period, isTicked, isOn, ...span })}</output>
    </Part>
  );
}

function Sliding() {
  const [share, setShare] = useState(62);
  const [age, setAge] = useState({ from: 20, to: 60 });
  return (
    <Part title="Sliders">
      <div>
        <Slider words="Share" value={share} from={0} to={100} say={(value) => `${value}%`} onSlide={setShare} />
        <Range words="Age" value={age} from={0} to={100} onSlide={setAge} />
        <Slider words="Off slider" value={30} from={0} to={100} isOff onSlide={press("off")} />
      </div>
      <output id="slid">{JSON.stringify({ share, ...age })}</output>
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

function Labels() {
  const list = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState(0);
  return (
    <Part title="Names, tabs and labels">
      <div><Tag>O(n)</Tag><Chip remove="Remove the filter of city" onRemove={press("chip")}>city is Milan</Chip></div>
      <Bar>
        <Name>visits</Name>
        <Tabs ref={list} at={at} count={3} onGo={setAt}>
          {["Result", "Setup", "Views"].map((name, i) => (
            <Tab key={name} id={name} shows="names" isOn={i === at} isApart={i === 2} onClick={() => setAt(i)} onPointerDown={() => {}} onContextMenu={() => {}}>{name}</Tab>
          ))}
        </Tabs>
        <Name isQuiet>visits</Name>
      </Bar>
    </Part>
  );
}

const Messages = () => (
  <Part title="Messages">
    <div>
      <Message is="news" acts={<Button isLow onClick={press("run it")}>Run it</Button>}>The result of <b>visits</b> is out of date.</Message>
      <Message is="note" role="status" acts={<Button isLow>Compare</Button>}>Another program changed this file.</Message>
      <Message is="wrong" role="alert">Line 4: there is no column called <b>citty</b>.</Message>
    </div>
    <div>
      <Empty act={<Button>Run it</Button>}><p>This step has not run yet.</p></Empty>
      <Empty part={0.62}><p>Reading 84 million rows</p></Empty>
      <Empty isFailed act={<Button>Show why</Button>}><p>The step failed.</p></Empty>
    </div>
    <Box title="Setup"><Row words="Days"><Button>14</Button></Row></Box>
  </Part>
);

function Questions() {
  const [isOpen, setOpen] = useState(false);
  return (
    <Part title="Question">
      <div className="project">
        <Button onClick={() => setOpen(true)}>Read all</Button>
        {isOpen && (
          <Question
            about="Before it is read"
            title="Read the whole table?"
            onLeave={() => setOpen(false)}
            acts={<><Button kind="main" onClick={press("yes")}>Read it</Button><Button onClick={() => setOpen(false)}>Cancel</Button></>}
          >
            <p>It has 84 million rows. That is heavy work.</p>
          </Question>
        )}
      </div>
    </Part>
  );
}

begin(readLooks(Object.fromEntries(new URLSearchParams(location.search))));
show(<main><Buttons /><Fields /><Choosing />
    <Sliding /><Menus /><Labels /><Messages /><Questions /></main>, document.getElementById("parts")!);
