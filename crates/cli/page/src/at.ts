// Which project a part of the page belongs to. Several are open at the same time, so each
// part asks the server through this and never names one itself.

import { createContext, useContext } from "./react.ts";
import type { Server } from "./server.ts";

export const Here = createContext<Server | null>(null);

export function useServer(): Server {
  const server = useContext(Here);
  if (!server) throw new Error("this part is in no project");
  return server;
}
