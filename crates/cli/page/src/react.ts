// The only file that knows React. Everything else takes it from here, so that it can be
// replaced in one place (D34).

import { StrictMode, createElement, type ComponentProps, type MouseEvent as OfMouse, type ReactNode } from "react";
import { createPortal, flushSync } from "react-dom";
import { createRoot } from "react-dom/client";

/** Shows the change at once, before the browser draws. */
export const atOnce = flushSync;

/** Shows something in another place of the page, as if it stood here. */
export const showIn = (place: Element, what: ReactNode, key: string) => createPortal(what, place, key);

export {
  Component, Fragment, createContext, memo, useContext, useEffect, useId, useLayoutEffect, useMemo, useReducer, useRef, useState, useSyncExternalStore,
} from "react";
export type {
  CSSProperties,
  FocusEvent as Focused,
  KeyboardEvent as Pressed,
  MouseEvent as Clicked,
  PointerEvent as Pointed,
  ReactNode,
} from "react";

export type ClickedButton = OfMouse<HTMLButtonElement>;
export type OfButton = ComponentProps<"button">;

/** Shows something in a place of the page, and keeps it up to date. */
export function show(what: ReactNode, place: Element): void {
  createRoot(place).render(createElement(StrictMode, null, what));
}
