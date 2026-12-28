// How wide a part is now, in pixels, because charts are drawn for their width.

import { useLayoutEffect, useRef, useState } from "../../react.ts";

export function useWidth() {
  const place = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  useLayoutEffect(() => {
    const measure = () => setWidth(Math.floor(place.current!.clientWidth));
    measure();
    const watch = new ResizeObserver(measure);
    watch.observe(place.current!);
    return () => watch.disconnect();
  }, []);
  return [place, width] as const;
}
