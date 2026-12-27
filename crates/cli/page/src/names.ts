// Names in the sentences of the page. What a sentence has in `these` is a name, and `Named`
// shows it as one.

/** Stands for a backtick in a name, which would end the name too early. The server uses the
 * same one (`crates/cli/src/board/compared.rs`). */
const TICK = "\uE000";

export const coded = (name: string) => `\`${name.replaceAll("`", TICK)}\``;
export const uncoded = (part: string) => part.replaceAll(TICK, "`");

/** Such as `a`, `b` and `c`. */
export function listed(names: string[]): string {
  const all = names.map(coded);
  return all.length < 2 ? all.join() : `${all.slice(0, -1).join(", ")} and ${all.at(-1)}`;
}
