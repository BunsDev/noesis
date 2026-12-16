export type Scalar = boolean | number;
export type Type = "bool" | "int";
export interface Evidence {
  revision: string;
  facts: Record<string, Scalar>;
}
export type Expression =
  | { kind: "const"; value: Scalar; type: Type }
  | { kind: "ref"; name: string; index: number; type: Type }
  | { kind: "not"; arg: Expression; type: "bool" }
  | {
      kind: "binary";
      op: "and" | "or" | "==" | "!=" | "<" | ">" | "<=" | ">=";
      left: Expression;
      right: Expression;
      type: "bool";
    };
export interface Rule {
  rule: string;
  depends: string[];
  line: number;
}
export interface Predicate extends Rule {
  node: Expression;
}
export interface Field {
  name: string;
  label: string;
}
export interface Program {
  familiar: string;
  intent: string;
  inputs: { name: string; type: Type }[];
  beliefs: (Predicate & { name: string })[];
  when: Predicate;
  checks: (Predicate & { label: string })[];
  view: { title: string; fields: Field[] };
}
export interface Snapshot {
  engine: "noesis/0.1";
  familiar: string;
  intent: string;
  sourceHash: string;
  evidenceHash: string;
  evidence: Evidence;
  beliefs: (Rule & { name: string; value: boolean })[];
  view: { title: string; fields: (Field & { value: Scalar })[] };
  guard: Omit<Rule, "line"> & { value: boolean };
  rules: (Rule & { label: string })[];
}
export interface Plan {
  program: Program;
  values: Scalar[];
  snapshot: Snapshot;
}
export interface Proposal {
  by: "rule" | `ollama:${string}`;
  action: "assess" | "abstain";
}
export interface Suggestion extends Proposal {
  by: `ollama:${string}`;
  sourceHash: string;
  evidenceHash: string;
}
export interface Request {
  source: string;
  evidence: Evidence;
  id?: string;
  parent?: string | null;
  granted?: boolean;
  suggestion?: Suggestion | null;
}
export type Status = "passed" | "failed" | "denied" | "skipped" | "blocked" | "unknown";
export interface Receipt {
  status: Status;
  reason: string;
  started: boolean | null;
  checks: (Rule & { label: string; passed: boolean })[];
  finishedAt: string | null;
}
export interface Attempt extends Snapshot {
  id: string;
  key: string;
  parent: string | null;
  createdAt: string;
  source: string;
  proposal: Proposal;
  granted: boolean;
  sandbox: { backend: "wasm"; moduleHash: string | null; imports: 0 | null };
}
export interface Decision extends Attempt {
  attemptHash: string;
  receiptHash: string | null;
  receipt: Receipt;
}
export interface Validation {
  id: string;
  status: Status;
  verified: boolean;
}
export interface HistoryRow {
  id: string;
  parent: string | null;
  title: string;
  familiar: string;
  revision: string;
  status: Status;
  createdAt: string;
}
export interface Change<T> {
  name: string;
  from: T;
  to: T;
}
export interface Comparison {
  facts: Change<Scalar>[];
  beliefs: Change<boolean>[];
  checks: Change<boolean | null>[];
  revision: [string, string];
  status: [Status, Status];
  grant: [boolean, boolean];
  planner: [string, string];
  proposal: [string, string];
}
export interface Detail {
  record: Decision;
  diff: Comparison | null;
  validation: Validation;
}
export interface Example {
  name: string;
  source: string;
  evidence: Evidence;
}

export interface Preview extends Snapshot {
  proposal: Proposal;
}

export interface AnalysisRule {
  name: string;
  rule: string;
}
export interface AnalysisPolicy {
  version: 1;
  assumptions?: AnalysisRule[];
  invariants?: AnalysisRule[];
}
export interface AnalysisRequest {
  source: string;
  baseline?: string;
  policy?: AnalysisPolicy;
}
export interface AnalysisTrace {
  guard: boolean;
  guardRule: string;
  accepted: boolean;
  beliefs: (AnalysisRule & { value: boolean })[];
  checks: { label: string; rule: string; value: boolean }[];
}
export interface AnalysisWitness {
  kind: "widened" | "narrowed" | "violation";
  name?: string;
  evidence: Evidence;
  baseline?: AnalysisTrace;
  candidate: AnalysisTrace;
}
export interface AnalysisResult {
  status: "complete" | "contradictory" | "unresolved";
  policy: Required<AnalysisPolicy>;
  reason?: string;
  comparison?: "equivalent" | "widened" | "narrowed" | "both";
  reachable?: boolean;
  redundant?: string[];
  invariants: { name: string; status: "proved" | "violated" | "vacuous" }[];
  witnesses: AnalysisWitness[];
}
