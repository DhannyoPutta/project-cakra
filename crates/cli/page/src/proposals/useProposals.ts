// What somebody does with the proposals of agents: which one shows, which of its steps are
// ticked, and the answer. It is here and not in the tab, so that nothing is lost when another
// tab is opened.

import { useServer } from "../at.ts";
import { useState } from "../react.ts";
import { Refusal } from "../server.ts";
import { toggled, type About, type Proposals, type Shown, type Taken, type Waiting } from "./proposals.ts";

export type Proposing = ReturnType<typeof useProposals>;

const whyOf = (error: unknown) =>
  error instanceof Refusal ? error.message : "`cakrawala board` does not answer.";

const pathOf = (name: string) => `/proposals/${encodeURIComponent(name)}`;

/** `flush` saves what was typed, and gives the steps where that is not possible. */
export function useProposals({ all }: Proposals, say: (said: string) => void, flush: () => Promise<string[]>) {
  const server = useServer();
  const [picked, pick] = useState<string | null>(null);
  /** Without it, all steps are taken. Another proposal under the same name begins anew. */
  const [ticks, setTicks] = useState<{ of: string; steps: string[] } | null>(null);
  const [done, setDone] = useState<(Taken & { name: string }) | null>(null);
  const [isSending, setSending] = useState(false);
  const shown: Waiting | null = all.find(({ name }) => name === picked) ?? all[0] ?? null;
  const wanted = ticks !== null && ticks.of === shown?.id ? ticks.steps : null;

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
  return {
    all,
    shown,
    pick,
    wanted,
    fetch: (signal: AbortSignal): Promise<Shown> =>
      server.get<Shown>(pathOf(shown!.name), wanted === null ? {} : { take: wanted.join(",") }, signal),
    tick: ({ proposal, steps }: About, name: string) => setTicks({ of: proposal, steps: toggled(steps, wanted, name) }),
    take: ({ name, id, steps }: About) => act(async () => {
      // What somebody just typed can be in the way of it, and has to be in the version from before.
      const open = await flush();
      if (open.length > 0) return say(`The code of ${open.join(", ")} is not saved yet. Its Code tab says why.`);
      const taken = steps.filter(({ is_picked }) => is_picked).map(({ name }) => name);
      setDone({ name, ...(await server.post<Taken>(`${pathOf(name)}/take`, { steps: taken, id })) });
      // What is left is another choice.
      setTicks(null);
    }),
    refuse: ({ name, proposal }: Shown, why: string) => act(async () => {
      await server.post(`${pathOf(name)}/refuse`, { id: proposal, why });
      const reads = why.trim() === "" ? "hears that" : "reads your reason";
      say(`\`${name}\` is refused. Your agent ${reads} when it looks again.`);
    }),
    /** What was taken last. */
    done,
    forget: () => setDone(null),
    isSending,
  };
}
