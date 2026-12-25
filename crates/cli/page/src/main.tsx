import "./page.css";
import { Board } from "./Board.tsx";
import { show } from "./react.ts";
import { dress } from "./theme.ts";

dress(document.documentElement);
show(<Board />, document.getElementById("page")!);
