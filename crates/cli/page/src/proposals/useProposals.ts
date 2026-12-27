// What somebody does with the proposals of agents: which one shows, which of its steps are
// ticked, and the answer. It is here and not in the tab, so that nothing is lost when another
// tab is opened.

import { useServer } from "../at.ts";
import { useState } from "../react.ts";
import { Refusal } from "../server.ts";
import { toggled, type About, type Earlier, type Proposals, type Shown, type Taken, type Waiting } from "./proposals.ts";

export type Proposing = ReturnType<typeof useProposals>;

const whyOf = (error: unknown) =>
  error instanceof Refusal ? error.message : "`cakrawala board` does not answer.";

const pathOf = (name: string) => `/proposals/${encodeURIComponent(name)}`;

/** What was answered last, and what there is to say about it. */
export type Done =
  | (Taken & { is: "taken"; name: string })
  | { is: "refused"; name: string; earlier: Earlier[] };

/** `flush` saves what was typed, and gives the steps where that is not possible. */
export function useProposals({ all }: Proposals, say: (said: string) => void, flush: () => Promise<string[]>) {
  const server = useServer();
  // The one that somebody reads. A newer one never takes its place, and if the agent changes it,
  // it is read once more before anybody answers it.
  const [read, setRead] = useState<{ name: string; id: string } | null>(null);
  // Those that were left out stay out, also if the agent changes the rest.
  const [out, setOut] = useState<{ of: string; steps: string[] }>({ of: "", steps: [] });
  const [refusal, setRefusal] = useState<{ of: string; why: string } | null>(null);
  const [done, setDone] = useState<Done | null>(null);
  const [isSending, setSending] = useState(false);
  const shown: Waiting | null = all.find(({ name }) => name === read?.name) ?? all[0] ?? null;
  const off = out.of === shown?.name ? out.steps : [];
  const wanted = shown !== null && off.length > 0 ? shown.steps.filter((name) => !off.includes(name)) : null;

  /** Does one thing at a time, and says what went wrong. */
  const act = async (work: () => Promise<void>) => {
    if (isSending) return;
    setSending(true);
    try {
      await work();
    } catch (error) {
      say(whyOf(error));
    } finally {
      setSending(false);
    }
  };
  /** From now on, this is the one that somebody reads. */
  const look = (one: Waiting) => setRead({ name: one.name, id: one.id });
  const forgetChoice = () => {
    setOut({ of: "", steps: [] });
    setRefusal(null);
  };
  return {
    all,
    shown,
    pick: (name: string) => {
      const one = all.find((other) => other.name === name);
      if (one) look(one);
    },
    look,
    /** Whether the agent changed it since somebody began to read it. */
    isOther: shown !== null && read?.name === shown.name && read.id !== shown.id,
    wanted,
    fetch: (signal: AbortSignal): Promise<Shown> =>
      server.get<Shown>(pathOf(shown!.name), wanted === null ? {} : { take: wanted.join(",") }, signal),
    tick: (of: string, step: string) => setOut({ of, steps: toggled(off, step) }),
    /** The reason that somebody types. Nothing if nobody is about to refuse it. */
    why: refusal !== null && refusal.of === shown?.name ? refusal.why : null,
    setWhy: (of: string, why: string | null) => setRefusal(why === null ? null : { of, why }),
    take: ({ name, id, steps }: About) => act(async () => {
      // What somebody just typed can be in the way of it, and has to be in the version from before.
      const open = await flush();
      if (open.length > 0) return say(`The code of ${open.join(", ")} is not saved yet. Its Code tab says why.`);
      const taken = steps.filter(({ is_picked }) => is_picked).map(({ name }) => name);
      setDone({ is: "taken", name, ...(await server.post<Taken>(`${pathOf(name)}/take`, { steps: taken, id })) });
      // What is left is another choice.
      forgetChoice();
    }),
    refuse: ({ name, proposal }: Shown, why: string) => act(async () => {
      const { earlier } = await server.post<{ earlier: Earlier[] }>(`${pathOf(name)}/refuse`, { id: proposal, why });
      forgetChoice();
      setDone(earlier.length > 0 ? { is: "refused", name, earlier } : null);
      const reads = why.trim() === "" ? "hears that" : "reads your reason";
      say(`\`${name}\` is refused. Your agent ${reads} when it looks again.`);
    }),
    done,
    forget: () => setDone(null),
    isSending,
  };
}
