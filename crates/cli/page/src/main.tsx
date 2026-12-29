import "./page.css";
import { Board } from "./Board.tsx";
import { show } from "./react.ts";
import { begin, readLooks } from "./wear.ts";

begin(readLooks(document.documentElement.dataset));
show(<Board />, document.getElementById("page")!);
