// The only file that knows React. Everything else takes it from here, so that it can be
// replaced in one place (D34).

import { StrictMode, createElement, type ReactNode } from "react";
import { createRoot } from "react-dom/client";

export {
  Fragment, createContext, memo, useContext, useEffect, useId, useLayoutEffect, useMemo, useReducer, useRef, useState,
} from "react";
export type {
  CSSProperties,
  FocusEvent as Focused,
  KeyboardEvent as Pressed,
  MouseEvent as Clicked,
  PointerEvent as Pointed,
  ReactNode,
} from "react";

/** Shows something in a place of the page, and keeps it up to date. */
export function show(what: ReactNode, place: Element): void {
  createRoot(place).render(createElement(StrictMode, null, what));
}
