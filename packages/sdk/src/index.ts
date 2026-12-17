import { createRequire } from "node:module";
import type {
  AnalysisRequest,
  AnalysisResult,
  Attempt,
  BundleExample,
  BundleInput,
  BundleInspection,
  BundleRequest,
  BundleVerification,
  CaptureRequest,
  ChangeRequest,
  Comparison,
  Decision,
  Evidence,
  Explanation,
  Generation,
  HistoricalCapture,
  HistoricalReport,
  HistoryRow,
  Plan,
  Program,
  Project,
  ProjectReport,
  ProjectSelection,
  Receipt,
  ReferenceAcceptance,
  ReferenceDecision,
  ReferenceReport,
  ReferenceRequest,
  Request,
  ReviewReport,
  SnapshotPair,
  Validation,
  VerificationBundle,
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

export const projectExample = () => invoke<Project>("projectExample", {});
export const projectValidate = (project: Project) =>
  invoke<{ projectHash: string }>("projectValidate", { project });
export const projectTest = (request: ProjectSelection & { filter?: string }) =>
  invoke<ProjectReport & { elapsedUs: number }>("projectTest", request);
export const projectReview = (request: ProjectSelection) =>
  invoke<ReviewReport>("projectReview", request);
export const projectCapture = (request: CaptureRequest) => invoke<Project>("projectCapture", request);
export const projectAccept = (request: ChangeRequest) => invoke<Project>("projectAccept", request);
export const generate = (request: Omit<AnalysisRequest, "baseline"> & { covered?: Evidence[] }) =>
  invoke<Generation>("generate", request);
export const explain = (request: Omit<AnalysisRequest, "baseline"> & { evidence: Evidence }) =>
  invoke<Explanation>("explain", request);

export const historyExample = () => invoke<SnapshotPair>("historyExample", {});
export const historicalReview = (request: SnapshotPair & { acknowledgement?: string }) =>
  invoke<HistoricalReport>("historicalReview", request);
export const historicalCapture = (request: HistoricalCapture) =>
  invoke<Project>("historicalCapture", request);

export const bundleCreate = (request: BundleRequest) =>
  invoke<VerificationBundle>("bundleCreate", request);
export const bundleExample = (request: BundleExample) =>
  invoke<VerificationBundle>("bundleExample", request);
export const bundleInspect = (request: BundleInput) =>
  invoke<BundleInspection>("bundleInspect", request);
export const bundleVerify = (request: BundleInput) =>
  invoke<BundleVerification>("bundleVerify", request);
/** Return separate snapshot values in memory. The caller chooses where to write them. */
export function bundleExtract(request: BundleInput) {
  const { bundle, integrity } = bundleInspect(request);
  if (!integrity)
    throw new Diagnostic("Extraction refused. Check bundle integrity.", undefined, "bundle");
  const { previous, project } = bundle;
  return previous ? { previous, project } : { project };
}

export const referenceList = () =>
  invoke<(ReferenceDecision & { created: string })[]>("referenceList", {});
export const referenceAccept = (request: ReferenceAcceptance) =>
  invoke<ReferenceDecision>("referenceAccept", request);
export const referenceExport = (request: { id: number; expected: string }) =>
  invoke<Project>("referenceExport", request);
export const referenceVerify = (request: ReferenceRequest) =>
  invoke<ReferenceReport>("referenceVerify", request);

export const referenceInspect = (text: string) =>
  invoke<{ projectHash: string; project: Project }>("referenceInspect", { text });
