// Our own components. They know no library.
import React from "react";
export type Rows = Record<string, string | number>[];
export const DATA: Record<string, Rows | number | string> = {
  daily: [["2026-12-14",118],["2026-12-15",97],["2026-12-16",101],["2026-12-17",109],["2026-12-18",131],["2026-12-19",166],["2026-12-20",124]].map(([date,cups])=>({date,cups})) as Rows,
  "forecast.busiest": "Saturday",
  shopping: 15,
};
const rowsOf = (from: string) => { const rows = DATA[from]; if (!Array.isArray(rows)) throw new Error(`${from} is no table`); return rows; };
export const Title = ({ text }: { text: string }) => <h2 className="part">{text}</h2>;
export const Words = ({ text }: { text: string }) => <p className="part">{text}</p>;
export const Value = ({ from, label }: { from: string; label: string }) => <div className="part value"><b>{String(DATA[from])}</b> {label}</div>;
export const Line = ({ from, x, y, colour }: { from: string; x: string; y: string; colour?: string }) => {
  const rows = rowsOf(from), top = Math.max(...rows.map((row) => Number(row[y])));
  return <svg className="part" width="400" height="100" data-x={x}><polyline fill="none" stroke={colour === "orange" ? "#d95926" : "#3987e5"} points={rows.map((row, i) => `${i * 60},${100 - (Number(row[y]) / top) * 90}`).join(" ")} /></svg>;
};
export const Table = ({ from, rows }: { from: string; rows?: number }) => { const all = rowsOf(from).slice(0, rows ?? 5); return <table className="part"><tbody>{all.map((row, i) => <tr key={i}>{Object.values(row).map((v, j) => <td key={j}>{v}</td>)}</tr>)}</tbody></table>; };
