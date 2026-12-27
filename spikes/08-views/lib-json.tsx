import React from "react"; import { z } from "zod";
import { defineCatalog } from "@json-render/core"; import { schema } from "@json-render/react/schema";
import { defineRegistry, JSONUIProvider, Renderer } from "@json-render/react";
import * as P from "./parts";
const col = z.enum(["blue","orange"]).optional();
const catalog = defineCatalog(schema, { components: {
  Stack: { props: z.object({}), slots: ["default"], description: "" },
  Title: { props: z.object({ text: z.string() }), description: "" }, Words: { props: z.object({ text: z.string() }), description: "" },
  Value: { props: z.object({ from: z.string(), label: z.string() }), description: "" },
  Line: { props: z.object({ from: z.string(), x: z.string(), y: z.string(), colour: col }), description: "" },
  Table: { props: z.object({ from: z.string(), rows: z.number().optional() }), description: "" } }, actions: {} });
const { registry } = defineRegistry(catalog, { components: {
  Stack: ({ children }: any) => <div>{children}</div>, Title: ({ props }: any) => <P.Title {...props} />, Words: ({ props }: any) => <P.Words {...props} />,
  Value: ({ props }: any) => <P.Value {...props} />, Line: ({ props }: any) => <P.Line {...props} />, Table: ({ props }: any) => <P.Table {...props} /> } } as any);
export function View({ text, onErrors }: { text: string; onErrors: (e: unknown) => void }) {
  const [spec, errors] = React.useMemo(() => { try { const s = JSON.parse(text); const r = (catalog as any).validate(s); return [s, r.success ? [] : r.error?.issues ?? r.error ?? r]; } catch (e) { return [null, [String(e)]]; } }, [text]);
  React.useEffect(() => onErrors(errors), [errors]);
  return spec && <JSONUIProvider registry={registry} initialState={{}} handlers={{}}><Renderer spec={spec} registry={registry} /></JSONUIProvider>;
}
