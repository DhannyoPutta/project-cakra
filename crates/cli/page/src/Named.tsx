// A sentence of the program. What it has in `these` is a name, and looks like one.

import { uncoded } from "./names.ts";

export const Named = ({ text }: { text: string }) =>
  text.split("`").map((part, index, all) =>
    // Without a second one, it is no name.
    index % 2 === 1 && index < all.length - 1
      ? <span key={index} className="code">{uncoded(part)}</span>
      : index % 2 === 1 ? `\`${part}` : part,
  );
