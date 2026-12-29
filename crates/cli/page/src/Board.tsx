// The whole page: the tabs on top, and for each project its grade, its cards and what there is
// about the chosen card. Two projects can stand next to each other.

import "./board.css";
import { Asking } from "./Asking.tsx";
import { Here, useServer } from "./at.ts";
import type { Card, Wire } from "./canvas/cards.ts";
import { saveAll, useEdits, type Edits } from "./code/Code.tsx";
import { useOpened, type Opened } from "./knobs/opened.ts";
import { useTurns } from "./knobs/turns.ts";
import { useChanges, type Change, type From, type Send } from "./change.ts";
import { Canvas, type Editing } from "./canvas/Canvas.tsx";
import { ChartFace } from "./charts/ChartFace.tsx";
import { cardsOf as cardsOfCharts, drawable, heightFor, idOf, stepOfChart, titleOf as titleOfChart, wiresOf as wiresOfCharts } from "./charts/charts.ts";
import { NewChart } from "./charts/NewChart.tsx";
import { useCharts } from "./charts/useCharts.ts";
import type { Point } from "./canvas/grid.ts";
import { NewData, NewStep, When } from "./canvas/NewCard.tsx";
import { backOf, goneOf } from "./deleted.ts";
import { Named } from "./Named.tsx";
import { onBoard } from "./names.ts";
import { Button } from "./parts/Button.tsx";
import { OneOf } from "./parts/Choice.tsx";
import { Message } from "./parts/Message.tsx";
import { Toast, useToast, type Offer, type Words } from "./parts/Toast.tsx";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "./react.ts";
import { nextStep, OF_PROJECT, orderOf, picking, onlyOfStep, tabsWith, type OfProject, type OfStep, type Seen, type Tab } from "./panel/areas.ts";
import { Areas, useArrangement, type Arranging, type Bar } from "./panel/Areas.tsx";
import { Panel, sentence, shownIn, type Open } from "./panel/Panel.tsx";
import { isChoice } from "./panel/setup.ts";
import { placesOf, usePlaces } from "./places.ts";
import { isThen, type Then } from "./history/history.ts";
import { HistoryTab } from "./history/HistoryTab.tsx";
import { InThen, ViewsThen } from "./history/Then.tsx";
import { AskBack, Top } from "./history/Top.tsx";
import { useHistory, type History } from "./history/useHistory.ts";
import { marksOf } from "./proposals/proposals.ts";
import { Halves, ProposalsLine, ProposalsTab } from "./proposals/ProposalsTab.tsx";
import { useProposals, type Proposing } from "./proposals/useProposals.ts";
import { RunButton } from "./RunButton.tsx";
import { useRuns, type Runs } from "./runs.ts";
import { closeTab, follow, Refusal, serverAt, type Server } from "./server.ts";
import { cardOf, firstOf, large, leftOf, placeOf, runWords, titleOf, wiresOf, withElsewhere, withRun, type State, type Step } from "./state.ts";
import { beginningsOf, useTelling } from "./story/onBoard.ts";
import { Scratchpad } from "./scratch/Scratchpad.tsx";
import { useTries } from "./scratch/useTries.ts";
import { useViews } from "./views/useViews.ts";
import { Views } from "./views/Views.tsx";
import { CardForm } from "./views/CardForm.tsx";
import type { PartKind } from "./views/making.ts";
import { EMPTY, isThere as isResultThere, sourceOf, type View } from "./views/views.ts";
import { Summary } from "./Summary.tsx";
import { Closing, type Open as Undecided } from "./tabs/Closing.tsx";
import { endsOf, type Row, type Tab as ProjectTab } from "./tabs/row.ts";
import { put, read, settled, showing, type Sides } from "./tabs/sides.ts";
import { bodyId, tabId, TabRow } from "./tabs/TabRow.tsx";
import { useMoving } from "./tabs/moving.tsx";
import { useTerminal } from "./terminal/Terminal.tsx";

/** Where a new load of the page begins. Only this window of the browser knows it. */
const LAST = "sides";

type Shown = { row: Row | null; sides: Sides };

export function Board() {
  const [{ row, sides }, setShown] = useState<Shown>(() => ({
    row: null,
    sides: read(sessionStorage.getItem(LAST)),
  }));
  const [states, setStates] = useState<ReadonlyMap<number, State>>(new Map());
  const [lost, setLost] = useState<string | null>(null);
  // As a text, because only another project is a reason to listen anew.
  const shown = sides.all.map(({ on }) => on).join(" ");
  useEffect(() => {
    const stop = new AbortController();
    const change = (at: number, how: (state: State | undefined) => State | undefined) =>
      setStates((states) => {
        const next = how(states.get(at));
        return next ? new Map(states).set(at, next) : states;
      });
    void follow(shown === "" ? [] : shown.split(" ").map(Number), (news) => {
      if ("lost" in news) return setLost(news.lost);
      setLost(null);
      if ("row" in news) {
        const { row } = news;
        setShown((shown) => ({ row, sides: settled(shown.sides, shown.row, row) }));
        // One that opens again starts anew.
        const isOpen = ([at]: [number, State]) => row.tabs.some((tab) => tab.at === at);
        setStates((states) => ([...states].every(isOpen) ? states : new Map([...states].filter(isOpen))));
      } else if ("state" in news) change(news.at, () => news.state);
      else change(news.at, (state) => state && withRun(state, news.run));
    }, stop.signal);
    return () => stop.abort();
  }, [shown]);
  useEffect(() => {
    if (row) sessionStorage.setItem(LAST, JSON.stringify(sides));
  }, [row, sides]);

  const change = (how: (sides: Sides) => Sides) =>
    setShown((shown) => {
      const sides = how(shown.sides);
      return sides === shown.sides ? shown : { ...shown, sides };
    });
  return (
    <main className="board">
      {lost && (
        <Message is="note" role="alert">{lost}</Message>
      )}
      {row && (
        <Projects row={row} sides={sides} states={states} change={change} />
      )}
      {!row && !lost && <p className="soft">Looking at the project…</p>}
    </main>
  );
}

type ProjectsProps = {
  row: Row;
  sides: Sides;
  states: ReadonlyMap<number, State>;
  change: (how: (sides: Sides) => Sides) => void;
};

function Projects({ row, sides, states, change }: ProjectsProps) {
  const arranging = useArrangement(row.arrangement);
  const place = useRef<HTMLDivElement>(null);
  const moving = useMoving(place, sides, (at, to) => change((sides) => put(sides, at, to, row)));
  const [said, say] = useToast();
  // Without any project, the + is still there.
  const all = sides.all.length > 0 ? sides.all : [{ tabs: [], on: 0 }];
  const ends = endsOf(row.tabs);
  const use = (index: number) =>
    change((sides) => (sides.active === index || !sides.all[index] ? sides : { ...sides, active: index }));
  const latest = useRef(row);
  latest.current = row;
  /** What each project does before its tab closes. */
  const leaving = useRef(new Map<number, Leave>());
  const closing = useRef(new Set<number>());
  const close = async (tab: ProjectTab) => {
    // It asks already.
    if (closing.current.has(tab.at)) return change((sides) => showing(sides, tab.at));
    closing.current.add(tab.at);
    try {
      const leave = leaving.current.get(tab.at);
      if (leave && !(await leave(() => change((sides) => showing(sides, tab.at))))) return;
      // The answer can have taken a while.
      const isRunning = latest.current.tabs.some(({ at, is }) => at === tab.at && is === "running");
      await closeTab(tab.at);
      say(isRunning ? `${titleOf(tab)} is still running. Press + to open it again.` : null);
    } catch (error) {
      say((error as Error).message);
    } finally {
      closing.current.delete(tab.at);
    }
  };
  return (
    <div ref={place} className="sides" data-two={all.length > 1 || undefined}>
      {all.map(({ tabs, on }, index) => (
        <TabRow
          key={`row ${index}`}
          tabs={row.tabs.filter(({ at }) => tabs.includes(at))}
          ends={ends}
          at={on}
          column={index + 1}
          isLast={index === all.length - 1}
          onChoose={(at) => change((sides) => showing(sides, at))}
          onClose={(tab) => void close(tab)}
          onUse={() => use(index)}
          onSay={say}
          moving={moving}
        />
      ))}
      {/* All of them next to each other, so that none begins anew on the other side. */}
      {row.tabs.map((tab) => {
        const index = all.findIndex(({ tabs }) => tabs.includes(tab.at));
        const side = all[index];
        if (!side) return null;
        return (
          <div
            key={tab.at}
            className="project"
            role="tabpanel"
            id={bodyId(tab.at)}
            aria-labelledby={tabId(tab.at)}
            hidden={side.on !== tab.at}
            data-first={side.tabs[0] === tab.at || undefined}
            style={{ gridColumn: index + 1 }}
            onPointerDownCapture={() => use(index)}
            onFocusCapture={() => use(index)}
          >
            {states.has(tab.at)
              ? <Project at={tab.at} state={states.get(tab.at)!} arranging={arranging} hasTerminal={row.has_terminal} leaving={leaving.current} />
              : <p className="panel soft">Looking at the project…</p>}
          </div>
        );
      })}
      {row.tabs.length === 0 && (
        <p className="panel soft">No project is open. Press + to open one.</p>
      )}
      {moving.shown}
      <Toast said={said} />
    </div>
  );
}

/** Saves what was typed, and asks about what needs an answer after `show`. Gives whether the tab
 * can close. */
type Leave = (show: () => void) => Promise<boolean>;

type ProjectProps = {
  at: number;
  state: State;
  arranging: Arranging;
  hasTerminal: boolean;
  leaving: Map<number, Leave>;
};

function Project({ at, leaving, ...rest }: ProjectProps) {
  const server = useMemo(() => serverAt(at), [at]);
  const leave = useRef<Leave>(async () => true);
  useEffect(() => {
    leaving.set(at, (show) => leave.current(show));
    return () => void leaving.delete(at);
  }, [at, leaving]);
  return (
    <Here value={server}>
      <Whole {...rest} leave={leave} />
    </Here>
  );
}

type WholeProps = Omit<ProjectProps, "at" | "leaving"> & { leave: { current: Leave } };

function Whole({ state, arranging, hasTerminal, leave }: WholeProps) {
  const server = useServer();
  const edits = useEdits(server, "code");
  const telling = useEdits(server, "story");
  const opened = useOpened(state.open_cards, server);
  // Whoever saves half a sentence in an editor should not lose the board for that moment.
  const good = useRef<State | null>(null);
  if (state.steps) good.current = withElsewhere(state);
  const shown = good.current;
  // Code of a step that is gone holds up nothing. It is still there if the step comes back.
  const isHere = (name: string) => good.current?.steps?.some((step) => step.name === name) ?? false;
  /** What was changed on the cards a moment ago. */
  const settling = useRef<() => Promise<string | null>>(async () => null);
  const flush = async () => {
    const why = await settling.current();
    if (why !== null) throw new Refusal("trouble", `A change was refused, so nothing ran. ${large(why)}.`);
    return (await edits.flush()).filter(isHere);
  };
  const runs = useRuns(state, flush);
  const [said, say] = useToast();
  const save = () => saveAll([edits, telling], isHere);
  const history = useHistory(say, save);
  const { then } = history;
  const proposing = useProposals(state.proposals, say, save);
  const toTab = useRef((_: OfProject) => {});
  const toStep = useRef<Open>(() => {});
  const [undecided, setUndecided] = useState<(Undecided & { answer: (isKept: boolean) => void }) | null>(null);
  const savingTries = useRef<() => Promise<string | null>>(async () => null);
  /** What the user knows that is lost with the tab. */
  const warned = useRef<string | null>(null);
  leave.current = async (show) => {
    for (;;) {
      if ((await settling.current()) !== null) {
        // Its reason is on the page of the project.
        show();
        return false;
      }
      await Promise.all([edits.flush(), telling.flush()]);
      const open = [edits, telling].flatMap(({ what, undecided }) =>
        undecided().map(([step, edit]): Undecided => ({ step, tab: what === "code" ? "Code" : "Story", edit })),
      ).find(({ step }) => isHere(step));
      if (!open) break;
      show();
      const isKept = await new Promise<boolean>((answer) => setUndecided({ ...open, answer }));
      setUndecided(null);
      if (!isKept) return false;
    }
    const lost = (await saveAll([edits, telling], isHere)) ?? (await savingTries.current());
    const isKnown = lost === null || lost === warned.current;
    warned.current = isKnown ? null : lost;
    if (isKnown) return true;
    show();
    say(`${lost} To close the tab without it, click × again.`);
    return false;
  };
  // Another window can close the tab too, and then nobody answers any more.
  const waiting = useRef(undecided);
  waiting.current = undecided;
  useEffect(() => () => waiting.current?.answer(false), []);
  // With a mistake there is no grade to show.
  const hasTop = state.steps || state.run || state.trouble || !state.mistakes;
  const name = state.name ?? shown?.name ?? null;
  return (
    <>
      {undecided && (
        <Closing
          key={`${undecided.tab} ${undecided.step}`}
          open={undecided}
          onKept={() => undecided.answer(true)}
          onStay={() => undecided.answer(false)}
          onCompare={() => {
            undecided.answer(false);
            // Both versions are in a tab of the step as it is now.
            if (then) history.leave();
            if (runs.open) runs.close();
            toStep.current(undecided.step, undecided.tab);
          }}
        />
      )}
      {then ? (
        <Top
          then={then}
          history={history}
          onCompare={() => {
            history.compare({ one: then.past.id, other: null });
            toTab.current("History");
          }}
        />
      ) : (
        <>
          {hasTop && (
            <Summary state={{ ...state, name }}>
              {(state.steps || state.run) && <RunButton state={state} runs={runs} />}
            </Summary>
          )}
          {state.mistakes && (
            <Mistakes mistakes={state.mistakes} title={hasTop ? null : titleOf({ ...state, name })} hasCards={shown !== null} hasTerminal={hasTerminal} />
          )}
          <Halves halves={state.proposals.halves} />
          <ProposalsLine all={state.proposals.all} onLook={() => toTab.current("Proposals")} />
        </>
      )}
      {(shown || state.mistakes) && (
        <Flow
          state={shown ?? state}
          runs={runs}
          edits={edits}
          telling={telling}
          looks={state.looks}
          tries={state.tries}
          views={state.views}
          charts={state.charts}
          stories={state.stories}
          isOld={state.steps === null}
          arranging={arranging}
          hasTerminal={hasTerminal}
          history={history}
          proposals={state.proposals}
          proposing={proposing}
          toTab={toTab}
          toStep={toStep}
          savingTries={savingTries}
          settling={settling}
          opened={opened}
        />
      )}
      <Toast said={said} />
    </>
  );
}

type MistakesProps = {
  mistakes: NonNullable<State["mistakes"]>;
  /** Of the project, if nothing else on the page has it. The tab shows it. */
  title: string | null;
  hasCards: boolean;
  hasTerminal: boolean;
};

function Mistakes({ mistakes, title, hasCards, hasTerminal }: MistakesProps) {
  const isOne = new Set(mistakes.map(({ file }) => file)).size === 1;
  return (
    <section className="panel mistakes">
      {title !== null && <h1 className="unseen">{title}</h1>}
      <h2 className="tone-extreme">The project has {mistakes.length === 1 ? "a mistake" : "mistakes"}</h2>
      <ul>
        {mistakes.map((mistake, index) => (
          <li key={index}>
            <span className="code">{placeOf(mistake)}</span> <Named text={sentence(onBoard(mistake.message))} />
          </li>
        ))}
      </ul>
      <p className="soft">
        {hasCards ? "The cards show the project as it was before." : (
          <>
            Repair the {isOne ? "file" : "files"} in your editor{hasTerminal && " or in the Terminal below"}.{" "}
            The cards appear as soon as {isOne ? "it is" : "they are"} right.
          </>
        )}
      </p>
    </section>
  );
}

type FlowProps = {
  state: State;
  runs: Runs;
  edits: Edits;
  /** The same for the stories. */
  telling: Edits;
  /** How often somebody looked, also at the mistakes since then. */
  looks: number;
  tries: State["tries"];
  views: State["views"];
  charts: State["charts"];
  stories: State["stories"];
  /** Whether the project has mistakes since then. */
  isOld: boolean;
  arranging: Arranging;
  hasTerminal: boolean;
  history: History;
  proposals: State["proposals"];
  proposing: Proposing;
  /** Opens a tab from above the cards. */
  toTab: { current: (tab: OfProject) => void };
  /** The same for a tab of a step. */
  toStep: { current: Open };
  /** Saves what stands in the scratchpad. Gives why that is not possible, or nothing. */
  savingTries: { current: () => Promise<string | null> };
  /** Waits until the project file has all changes. Gives why one was refused, or nothing. */
  settling: { current: () => Promise<string | null> };
  opened: Opened;
};

/** What is open on the board. `from` is the card where a wire was pulled. */
type Menu =
  | { is: "step" | "chart"; from: { step: string; result: string } | null; at: Point | null }
  | { is: "data" }
  | { is: "when"; from: { step: string; result: string }; to: string; at: Point };

function Flow({ state: seenState, looks, runs, edits, telling, tries, views, charts, stories, isOld, arranging, hasTerminal, history, proposals, proposing, toTab, toStep, savingTries, settling, opened }: FlowProps) {
  const { then } = history;
  const [said, say] = useToast();
  const changes = useChanges(useMemo(() => [edits, telling], [edits, telling]), (change, id) => {
    const isData = change.do === "delete" && seenState.steps?.find(({ name }) => name === change.step)?.kind === "data";
    say(goneOf(change, isData), offerBack(id, backOf(change), change.do === "delete" ? change.step : null));
  });
  /** The way back after a delete. `card` is what is chosen when it is there again. */
  const offerBack = (id: number, words: Words, card: string | null): Offer => ({
    words: "Undo",
    act: async () => {
      const no = await changes.undo(id);
      if (no !== null) return say(sentence(no.why), no.isOver ? undefined : offerBack(id, words, card));
      if (card !== null) setNext({ name: card, tab: null });
      say(words);
    },
  });
  const turns = useTurns(seenState.steps ?? NO_STEPS, looks, changes.send, say);
  settling.current = async () => {
    const refused = await turns.settled();
    return (await changes.settled()) ?? refused;
  };
  const stepsNow = turns.apply(seenState.steps ?? NO_STEPS);
  const state = stepsNow === seenState.steps ? seenState : { ...seenState, steps: stepsNow };
  const marks = useMemo(() => marksOf(proposals.all), [proposals]);
  const charting = useCharts(charts, say, (chart, id) => {
    const title = titleOfChart(chart, charting.parts);
    say(["Deleted the chart ", { name: title }, "."], offerBack(id, [{ name: title }, " is back."], idOf(chart.name)));
  });
  const [heights, setHeights] = useState<ReadonlyMap<string, number>>(new Map());
  const setHeight = useMemo(() => (id: string, pixels: number) => {
    const height = heightFor(pixels);
    // Nothing on a board that does not show has a size.
    if (height > 0) setHeights((heights) => (heights.get(id) === height ? heights : new Map(heights).set(id, height)));
  }, []);
  const now = useCards(state, useServer(), opened.names, { charts, parts: charting.parts, heights }, marks);
  const old = useCards(then, history.server, opened.names, { charts: then?.charts ?? NO_CHARTS, parts: charting.parts, heights });
  /** What the cards and the tabs of a step show. */
  const { byName, cards, wires } = then ? old : now;
  const placing = usePlaces(state, now.cards, now.wires);
  const [isTelling, setTelling] = useTelling();
  const steps = (then ?? state).steps ?? NO_STEPS;
  const told = useMemo(() => beginningsOf(then?.stories ?? stories, steps), [then, stories, steps]);
  const placesThen = useMemo(
    () => then && placesOf(then, old.cards, old.wires),
    [then, old.cards, old.wires],
  );
  const [clicked, choose] = useState<string | null>(null);
  /** A step that is on its way: a new one, or one that gets another name. */
  const [next, setNext] = useState<{ name: string; tab: OfStep | null } | null>(null);
  const chartNamed = (id: string | null) => (then?.charts ?? charts).find(({ name }) => idOf(name) === id);
  const isThere = next !== null && (byName.has(next.name) || chartNamed(next.name) !== undefined);
  const chosen = isThere ? next.name : clicked;
  /** The panel is about the step that feeds it. */
  const chart = chartNamed(chosen);
  const fed = useRef<string | null>(null);
  // After a chart is gone, the panel stays with the step that fed it.
  const own = chosen !== null && byName.has(chosen) ? chosen : null;
  fed.current = (chart ? stepOfChart(chart, steps) : own) ?? fed.current;
  const [menu, setMenu] = useState<Menu | null>(null);
  const step = byName.get(fed.current ?? "") ?? byName.get(firstOf(state) ?? "") ?? byName.get(firstOf(then ?? state) ?? "");
  const isFree = !then && !isOld && !state.is_running_elsewhere && (state.run === null || state.run.is_light);
  const words = step && isFree ? runWords(state, step.name) : null;
  const runThis = words === null
    ? null
    : { words, isOff: runs.isSending, start: () => runs.start({ step: step!.name }) };
  const trying = useTries({ tries }, say);
  savingTries.current = trying.flush;
  const viewing = useViews(views, say);
  // Here and not in its area, which can become another one.
  const terminal = useTerminal(hasTerminal);
  const name = step?.name ?? null;
  const [seen, setSeen] = useState<Seen & { of: string | null }>({ of: name, picked: [], before: [] });
  if (seen.of !== name) {
    setSeen({ of: name, ...nextStep(seen, isThere ? next.tab : null) });
  }
  const pick = (tab: Tab, tabs: Tab[]) => {
    terminal.takesFocus.current = tab === "Terminal";
    setSeen((seen) => ({ ...seen, ...picking(seen, tab, tabs) }));
  };
  toTab.current = (tab) => {
    arranging.change((now) => (now.is_hidden ? { ...now, is_hidden: false } : now));
    pick(tab, tabsWith(arranging.arrangement.areas, tab));
  };
  const send = async (change: Change, at?: { from: string; at: Point } | null) => {
    const before = state;
    const why = await changes.send(change, at && placing.beside(at.from, at.at));
    if (why === null && change.do === "rename") {
      opened.rename(change.step, change.name);
      setNext({ name: change.name, tab: "Setup" });
      say(leftOf(before, change.step));
    }
    return why;
  };
  // What an area shows is not drawn again just because this is a new one.
  const sender = useRef(send);
  sender.current = send;
  const sendFromPanel = useMemo<Send>(() => (change) => sender.current(change), []);
  const show = useRef<Open>(() => {});
  show.current = (other, tab) => {
    if (other === name) return pick(tab, [tab]);
    terminal.takesFocus.current = false;
    setNext({ name: other, tab });
  };
  const open = useMemo<Open>(() => (name, tab) => show.current(name, tab), []);
  /** Also if the panel is hidden. */
  const showTab: Open = (name, tab) => {
    arranging.change((now) => (now.is_hidden ? { ...now, is_hidden: false } : now));
    open(name, tab);
  };
  toStep.current = (name, tab) => {
    // Its question can stand where the tab is.
    trying.answering.close();
    showTab(name, tab);
  };
  const tell = async (change: Change) => say(await send(change));
  /** From a menu, which goes away when it is done. */
  const add = (tab: OfStep, at?: { from: string; at: Point } | null) => async (change: Change & { name: string }) => {
    const why = await send(change, at);
    if (why !== null) return why;
    terminal.takesFocus.current = false;
    setNext({ name: change.name, tab });
    setMenu(null);
    return null;
  };
  const connect = (step: string, from: From): Change => ({ do: "connect", step, from });
  const content = () => {
    switch (menu?.is) {
      case undefined:
        return null;
      case "step": {
        const { from, at } = menu;
        const isAnswer = from !== null && isChoice(byName.get(from.step) ?? { results: [] });
        const place = from && at && { from: from.step, at };
        return (
          <>
            {from && sourceAt(from) && orChart(menu)}
            <NewStep from={from} isAnswer={isAnswer} folder={state.folder} add={add("Code", place)} />
          </>
        );
      }
      case "chart": {
        const { from, at } = menu;
        const place = from && at && placing.beside(from.step, at, true);
        return (
          <>
            {from && orChart(menu)}
            <NewChart
              from={from && (sourceAt(from)?.name ?? null)}
              chosen={step?.name ?? null}
              parts={charting.parts}
              state={state}
              add={async (shows) => {
                const done = await charting.add({ ...EMPTY, ...shows }, place);
                if ("why" in done) return done.why;
                setNext({ name: done.id, tab: null });
                setMenu(null);
                return null;
              }}
              ask={(show) => {
                charting.begin({ show }, place);
                setMenu(null);
              }}
            />
          </>
        );
      }
      case "data":
        return <NewData add={add("Result")} />;
      case "when": {
        const { from, to } = menu;
        const pick = async (answer: string) => {
          const why = await send(connect(to, { step: from.step, result: answer }));
          if (why === null) setMenu(null);
          return why;
        };
        return <When from={from.step} to={to} pick={pick} />;
      }
    }
  };
  /** What a chart can draw of the result where a wire was pulled. */
  const sourceAt = ({ step, result }: { step: string; result: string }) => {
    const { results } = byName.get(step) ?? { results: [] };
    const name = results.length === 1 ? step : `${step}.${result}`;
    return drawable(steps).find((source) => source.name === name);
  };
  /** A pulled wire can lead to either. */
  const orChart = (menu: Menu & { from: unknown; is: "step" | "chart" }) => (
    <OneOf words="What it leads to" isLow all={WHAT} value={menu.is} onPick={(is) => setMenu({ ...menu, is } as Menu)} />
  );
  const editing: Editing = {
    onConnect: (from, to, at) => {
      if (isChoice(byName.get(from.step)!)) setMenu({ is: "when", from, to, at });
      else void tell(connect(to, from));
    },
    // What is there can be looked at. Of a step that did not run, nobody knows the columns.
    onPull: (from, at) => {
      const source = sourceAt(from);
      const own = source && sourceOf(source.name, steps);
      setMenu({ is: own && isResultThere(own) ? "chart" : "step", from, at });
    },
    onCut: async ({ from, to, result, input, label }) => {
      const why = await send({ do: "disconnect", step: to, input, from: { step: from, result: input === null ? label : result } });
      if (why !== null) say(why);
    },
    buttons: (
      <>
        <Button isLow isOpen={menu?.is === "step" && menu.from === null} onClick={() => setMenu({ is: "step", from: null, at: null })}>+ Step</Button>
        <Button isLow isOpen={menu?.is === "data"} onClick={() => setMenu({ is: "data" })}>+ Data</Button>
        <Button isLow isOpen={menu?.is === "chart" && menu.from === null} onClick={() => setMenu({ is: "chart", from: null, at: null })}>+ Chart</Button>
      </>
    ),
    menu: menu && {
      at: "at" in menu ? menu.at : null,
      from: "from" in menu ? menu.from : null,
      isWide: menu.is === "chart",
      content: content(),
    },
    onCloseMenu: () => setMenu(null),
  };
  // Nobody knows its cards, only that there is a mistake.
  const isBare = isOld && !then && seenState.steps === null;
  const order = orderOf(seen, step?.standing.is === "failed");
  // Going back to an earlier run is what helps most then.
  if (isBare) order.push("History");
  const shown = step ? { ...step, times: then ? `run ${then.past.id}` : state.looks, timesOfCode: looks } : null;
  const { draft } = charting;
  const isDrafting = draft !== null && !then && (draft.chart === null || chosen === idOf(draft.chart));
  const form = isDrafting && (
    <section className="panel" aria-label={draft.chart === null ? "New chart" : "Change the chart"}>
      <CardForm
        form={{
          shows: draft.shows,
          isNew: draft.chart === null,
          isSending: charting.isSending,
          write: charting.write,
          save: async () => {
            const done = await charting.save();
            if ("why" in done) return done.why;
            setNext({ name: done.id, tab: null });
            return null;
          },
          drop: charting.drop,
        }}
        state={state}
        chosen={step?.name ?? null}
      />
    </section>
  );
  const question = history.asked ? <AskBack back={history.asked} history={history} />
    : runs.open ? <Asking open={runs.open} runs={runs} />
    : trying.open ? <Asking open={trying.open} runs={trying.answering} />
    : form ? form
    : null;
  const area = (bar: Bar) => (
    <Panel
      step={shown}
      state={then ?? state}
      runThis={runThis}
      bar={bar}
      order={order}
      pick={pick}
      terminal={terminal}
      scratchpad={then ? <p className="soft">The scratchpad works with the project as it is now. Click Back to now to use it.</p> :
        <Scratchpad
          state={{ ...state, tries }}
          tries={trying}
          onStep={(name) => setNext({ name, tab: "Result" })}
        />
      }
      views={then
        ? <ViewsThen key={then.past.id} state={then} />
        : <Views viewing={viewing} state={state} chosen={step?.name ?? null} />}
      history={<HistoryTab history={history} state={state} />}
      proposals={then
        ? <p className="soft">A proposal is about the project as it is now. Click Back to now to see it.</p>
        : <ProposalsTab proposing={proposing} trouble={proposals.trouble} version={String(looks)} state={state} />}
      edits={edits}
      telling={telling}
      stories={then?.stories ?? stories}
      changes={{ send: sendFromPanel, turn: turns.turn, is: changes.is }}
      open={open}
    />
  );
  const acts = useRef(charting);
  acts.current = charting;
  const change = useRef((_: View) => {});
  change.current = (chart) => {
    charting.change(chart);
    setNext({ name: idOf(chart.name), tab: null });
  };
  const { isSending } = charting;
  const faces = useMemo(() => {
    const own = then ? undefined : { onChange: (chart: View) => change.current(chart), onDelete: (chart: View) => void acts.current.delete(chart), isSending };
    return new Map((then?.charts ?? charts).map((chart) => {
      const face = <ChartFace chart={chart} title={titleOfChart(chart, charting.parts)} state={then ?? state} onHeight={setHeight} acts={own} />;
      return [idOf(chart.name), then ? <InThen state={then}>{face}</InThen> : face];
    }));
  }, [then, charts, state, charting.parts, isSending]);
  const wasThen = useRef(false);
  if (then) wasThen.current = true;
  if (isBare) {
    return (
      <>
        <Bare wasThen={wasThen}>{question ?? area(ONLY_PROJECT)}</Bare>
        <Toast said={said} />
      </>
    );
  }
  return (
    <>
      {placing.trouble && (
        <Message is="note" role="alert">The places of the cards could not be saved: {placing.trouble}</Message>
      )}
      <Areas
        arranging={arranging}
        openOf={(tabs) => (step ? shownIn(step, tabs, order).tab : tabs[0]!)}
        onMoved={(tab) => pick(tab, [tab])}
        question={question}
        cards={
          <div className="middle" data-old={(isOld && !then) || undefined}>
            <Canvas
              cards={cards}
              wires={wires}
              places={placesThen ?? placing.places}
              onPlace={then ? undefined : placing.put}
              isSnapping={placing.isSnapping}
              onSnap={placing.snap}
              tidyWords={placing.isTidied ? "Put back" : "Tidy up"}
              onTidy={placing.tidy}
              telling={{
                stories: told,
                isOn: isTelling,
                onTurn: setTelling,
                onOpen: (name) => showTab(name, "Story"),
              }}
              faces={faces}
              chosen={chart ? chosen : step?.name ?? null}
              onChoose={(name) => {
                if (draft?.chart === null) charting.drop();
                // Going somewhere else is no answer, so nothing runs.
                if (runs.open) runs.close();
                terminal.takesFocus.current = false;
                setSeen((seen) => ({ ...seen, ...onlyOfStep(seen) }));
                setNext(null);
                choose(name);
              }}
              editing={then ? undefined : editing}
              onFold={opened.turn}
              turning={then ? undefined : { onTurn: turns.turn, onMore: (name) => showTab(name, "Setup") }}
            />
          </div>
        }
        area={(bar) => shown && area(bar)}
      />
      <Toast said={said} />
    </>
  );
}

/** The row of a project without cards. There is nothing beside it, so it cannot be moved. */
const ONLY_PROJECT: Bar = {
  tabs: [...OF_PROJECT],
  isAlone: true,
  isHidden: false,
  onPointerDown: () => {},
  onClick: () => {},
  onTakeTab: () => {},
  onMenu: () => {},
  buttons: () => null,
};

/** The tabs of a project without cards. */
function Bare({ wasThen, children }: { wasThen: { current: boolean }; children: ReactNode }) {
  const place = useRef<HTMLDivElement>(null);
  // The button that leaves an earlier run is gone, and so is what had the focus after it.
  useLayoutEffect(() => {
    if (wasThen.current && document.activeElement === document.body) {
      place.current!.querySelector<HTMLElement>(`[aria-selected="true"]`)?.focus();
    }
    wasThen.current = false;
  }, []);
  return <div ref={place} className="bare">{children}</div>;
}

/** The cards and wires of a state, which is nothing while no earlier run shows. `server` has
 * its pictures. */
function useCards(state: State | Then | null, server: Server, open: ReadonlySet<string>, { charts, parts, heights }: OfCharts, marks: ReadonlyMap<string, string> = NO_MARKS) {
  const steps = state?.steps ?? NO_STEPS;
  const byName = useMemo(() => new Map(steps.map((step) => [step.name, step])), [steps]);
  const pictures = usePictures(steps, server);
  const same = useSame();
  const heaviest = state?.overall?.heaviest?.step ?? null;
  const cards = steps.map((step) => {
    const drawn = cardOf(step, byName, heaviest, (name, result) => pictures.get(keyOf(name, result)) ?? null);
    const card = open.has(step.name) && drawn.knobs.length > 0 ? { ...drawn, isOpen: true } : drawn;
    // Nobody weighs what does not run any more.
    if (state && isThen(state)) return { ...card, grade: null };
    const mark = marks.get(step.name);
    return mark === undefined ? card : { ...card, mark };
  });
  return {
    byName,
    cards: same.cards([...cards, ...cardsOfCharts(charts, parts, heights)]),
    wires: same.wires(state ? [...wiresOf(state), ...wiresOfCharts(charts, steps)] : []),
  };
}

type OfCharts = { charts: View[]; parts: PartKind[]; heights: ReadonlyMap<string, number> };

const NO_STEPS: Step[] = [];
const NO_CHARTS: View[] = [];
const WHAT: ["chart" | "step", string][] = [["chart", "Chart"], ["step", "Step"]];
const NO_MARKS: ReadonlyMap<string, string> = new Map();

/** Keeps every card and wire that did not change, so that only the others are drawn again. */
function useSame() {
  const cards = useRef<Card[]>([]);
  const wires = useRef<Wire[]>([]);
  return {
    cards: (next: Card[]) => (cards.current = sameOf(cards.current, next)),
    wires: (next: Wire[]) => (wires.current = sameOf(wires.current, next)),
  };
}

function sameOf<T>(before: T[], next: T[]): T[] {
  const known = new Map(before.map((one) => [JSON.stringify(one), one]));
  const all = next.map((one) => known.get(JSON.stringify(one)) ?? one);
  return all.length === before.length && all.every((one, i) => one === before[i]) ? before : all;
}

const keyOf = (step: string, result: string) => JSON.stringify([step, result]);

/** The pictures that cards show, as addresses. Each is fetched again after a new run. */
function usePictures(steps: Step[], server: Server): ReadonlyMap<string, string> {
  const [addresses, setAddresses] = useState<ReadonlyMap<string, string>>(new Map());
  const known = useRef(new Map<string, { version: string; server: Server; stop: AbortController }>());
  useEffect(() => {
    const wanted = new Map<string, { step: string; result: string; version: string }>();
    for (const { name, looks, old, standing } of steps) {
      for (const { result, picture } of looks) {
        if (picture === undefined) continue;
        wanted.set(keyOf(name, result), { step: name, result, version: `${standing.ran_at} ${old}` });
      }
    }
    const set = (key: string, address: string | null) =>
      setAddresses((before) => {
        const old = before.get(key);
        if (old === undefined && address === null) return before;
        if (old !== undefined) URL.revokeObjectURL(old);
        const now = new Map(before);
        if (address === null) now.delete(key);
        else now.set(key, address);
        return now;
      });
    for (const [key, { stop }] of known.current) {
      if (wanted.has(key)) continue;
      stop.abort();
      known.current.delete(key);
      set(key, null);
    }
    for (const [key, { step, result, version }] of wanted) {
      const before = known.current.get(key);
      if (before?.version === version && before.server === server) continue;
      before?.stop.abort();
      const stop = new AbortController();
      known.current.set(key, { version, server, stop });
      server.fetchFile(step, result, stop.signal).then(
        (file) => stop.signal.aborted || set(key, URL.createObjectURL(file)),
        () => {
          if (stop.signal.aborted) return;
          // The panel says what is wrong with it. The next state is a reason to try again.
          known.current.delete(key);
          set(key, null);
        },
      );
    }
  }, [steps, server]);
  return addresses;
}
