import { createRequire } from "node:module";
import type {
  AnalysisRequest,
  AnalysisResult,
  Attempt,
  Comparison,
  Decision,
  Evidence,
  HistoryRow,
  Plan,
  Program,
  Receipt,
  Request,
  Validation,
} from "./contracts.js";

export type * from "./contracts.js";

interface Database {
  call(operation: string, payload: string): string;
  close(): void;
}
const native: {
  parse(source: string): string;
  compile(program: string): Uint8Array<ArrayBuffer>;
  invoke: (operation: string, payload: string) => string;
  Database: new (path?: string) => Database;
} = createRequire(import.meta.url)("../noesis.node");

export class Diagnostic extends Error {
  readonly line?: number;
  readonly column?: number;
  readonly phase?: string;
  constructor(message: string, token?: { line: number; column: number }, phase?: string) {
    super(token ? `${token.line}:${token.column}  ${message}` : message);
    this.name = "Diagnostic";
    this.line = token?.line;
    this.column = token?.column;
    this.phase = phase;
  }
}
function transport<T>(send: () => T): T {
  try {
    return send();
  } catch (e) {
    if (!(e instanceof Error) || !e.message.startsWith("{")) throw e;
    const d = JSON.parse(e.message);
    throw new Diagnostic(d.message.replace(/^\d+:\d+ {2}/, ""), d.line ? d : undefined, d.phase);
  }
}
function invoke<T>(op: string, value: unknown, db?: Database): T {
  const body = JSON.stringify(value) ?? "null";
  return JSON.parse(transport(() => (db ? db.call(op, body) : native.invoke(op, body))));
}
export const parse = (source: string) => transport<Program>(() => JSON.parse(native.parse(source)));
export const bind = (program: Program, evidence: Evidence) =>
  invoke<Evidence>("bind", { program, evidence });
export const plan = (source: string, evidence: Evidence) => invoke<Plan>("plan", { source, evidence });
export const analyze = (request: AnalysisRequest) => invoke<AnalysisResult>("analyze", request);
export const compare = (a: Decision, b: Decision) => invoke<Comparison>("compare", [a, b]);
export const verify = (record: unknown) => invoke<Validation>("verify", record);
export const compileWasm = (program: Program) =>
  transport(() => native.compile(JSON.stringify(program)));
export class Ledger {
  readonly #db: Database;
  constructor(path?: string) {
    this.#db = transport(() => new native.Database(path));
  }
  close() {
    this.#db.close();
  }
  get(id: string) {
    return invoke<Decision | null>("get", id, this.#db);
  }
  list(limit = 50) {
    return invoke<HistoryRow[]>("list", limit, this.#db);
  }
  begin(attempt: Attempt) {
    return invoke<boolean>("begin", attempt, this.#db);
  }
  finish(attempt: Attempt, receipt: Receipt) {
    invoke<null>("finish", [attempt, receipt], this.#db);
  }
  run(request: Request) {
    return invoke<Decision>("run", request, this.#db);
  }
}
export const run = (db: Ledger, request: Request) => db.run(request);
