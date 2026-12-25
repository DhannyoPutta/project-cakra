// A small rectangle around a growth, such as O(n).

import type { ReactNode } from "./react.ts";

export const Tag = ({ children }: { children: ReactNode }) => (
  <span className="tag">{children}</span>
);
