// The small picture of a part. What is on it stands in `pictures.ts`.

import "./picture.css";
import { PICTURES, type Small } from "./pictures.ts";

/** What lies on top comes last. */
const LAYERS = ["grey", "soft", "greyLine", "line", "otherLine", "other", "main"] as const satisfies readonly (keyof Small)[];

export const Picture = ({ of }: { of: string }) => (
  <svg className="part-picture" viewBox="0 0 90 40" aria-hidden="true">
    {LAYERS.map((layer) => {
      const path = PICTURES[of]?.[layer];
      return path && <path key={layer} className={`part-${layer}`} d={path} />;
    })}
  </svg>
);
