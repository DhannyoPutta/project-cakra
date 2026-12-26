// Where the panel is and how large it can be. Knows nothing of the page.

export type Side = "bottom" | "right";
export type Place = { side: Side; is_hidden: boolean; height: number; width: number };

/** As it is at first, and again after a double click. In pixels. */
export const USUAL = { height: 280, width: 420 };

/** Less would show nothing, and the cards need some room too. */
const LEAST = { height: 110, width: 320 };
const FOR_CARDS = { height: 172, width: 260 };

export const sizeName = (side: Side) => (side === "right" ? "width" : "height");

/** The smallest and the largest panel in so much room. */
export function limits(side: Side, room: { height: number; width: number }): [number, number] {
  const name = sizeName(side);
  return [LEAST[name], Math.max(LEAST[name], Math.round(room[name] - FOR_CARDS[name]))];
}

/** The place with another size, as far as there is room. */
export function sized(place: Place, size: number, room: { height: number; width: number }): Place {
  const [least, most] = limits(place.side, room);
  return { ...place, [sizeName(place.side)]: Math.round(Math.min(most, Math.max(least, size))) };
}

/** The side that a point of the room is closer to. */
export function sideAt(at: { x: number; y: number }, room: { height: number; width: number }): Side {
  return (room.width - at.x) / room.width < (room.height - at.y) / room.height ? "right" : "bottom";
}
