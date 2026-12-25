// Gets something from the server for a part of the page, and drops it if the part goes away
// or needs something newer in the meantime.

import { useEffect, useState } from "./react.ts";

export type Loaded<T> = { value: T | null; problem: string | null };

const NOTHING = { value: null, problem: null };

/** `what` says what is loaded. If it changes, it is loaded again, and the old stays until then. */
export function useLoad<T>(what: string, load: (signal: AbortSignal) => Promise<T>): Loaded<T> {
  const [loaded, setLoaded] = useState<Loaded<T>>(NOTHING);
  useEffect(() => {
    const stop = new AbortController();
    load(stop.signal).then(
      (value) => stop.signal.aborted || setLoaded({ value, problem: null }),
      (error) => stop.signal.aborted || setLoaded({ value: null, problem: error.message }),
    );
    return () => stop.abort();
  }, [what]);
  return loaded;
}

/** The address of a file from the server, as long as the part is there. */
export function useFile(what: string, load: (signal: AbortSignal) => Promise<Blob>) {
  const { value, problem } = useLoad(what, load);
  const [address, setAddress] = useState<string | null>(null);
  useEffect(() => {
    if (value === null) return;
    const made = URL.createObjectURL(value);
    setAddress(made);
    return () => {
      setAddress(null);
      URL.revokeObjectURL(made);
    };
  }, [value]);
  return { address, problem };
}
