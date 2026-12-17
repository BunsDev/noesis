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

export type Outcome = "passed" | "failed" | "skipped";
export interface CaseValues {
  outcome: Outcome;
  eligible: boolean;
  beliefs: Record<string, boolean>;
  checks: Record<string, boolean>;
}
export interface Regression {
  name: string;
  evidence: Evidence;
  expect: Partial<CaseValues>;
  origin?: AnalysisRequest & {
    kind: string;
    property?: string;
    contextHash: string;
    evidenceHash: string;
  };
}
export interface ProjectProgram extends AnalysisRequest {
  name: string;
  cases: Regression[];
  accepted?: string;
}
export interface Project {
  version: 1;
  name: string;
  description?: string;
  programs: ProjectProgram[];
}
export interface ProjectSelection {
  project: Project;
  program?: string;
}
export interface ChangeRequest extends ProjectSelection {
  program: string;
  changeHash: string;
}
export interface CaptureRequest extends ChangeRequest {
  name: string;
  evidence: Evidence;
  kind: string;
  property?: string;
  expect: Partial<CaseValues> & { outcome: Outcome };
}
export type SuiteStatus = "passed" | "failed" | "empty" | "review" | "unresolved";
export interface ProgramReport {
  name: string;
  sourceHash: string;
  policyHash: string;
  suiteHash: string;
  changeHash: string;
  baselineHash: string | null;
  accepted: boolean;
  status: SuiteStatus;
  cases: {
    name: string;
    passed: boolean;
    actual: CaseValues;
    before?: Outcome;
    differences: {
      field: string;
      line: number;
      expected: boolean | Outcome;
      actual: boolean | Outcome;
    }[];
  }[];
}
export interface ProjectReport<T = ProgramReport> {
  version: 1;
  projectHash: string;
  status: SuiteStatus;
  total: number;
  failed: number;
  programs: T[];
}
export type ReviewReport = ProjectReport<
  ProgramReport & { analysis: AnalysisResult; newlyRedundant?: string[] }
>;
export interface Generation {
  status: "complete" | "contradictory" | "unresolved";
  reason?: string;
  cases: { evidence: Evidence; goals: string[]; outcome: Outcome }[];
}
export interface Explanation {
  status: "minimum" | "alternative" | "unreachable" | "contradictory" | "unresolved";
  failed: string[];
  checks: { label: string; independent: boolean }[];
  requiredChanges?: string[];
  reason?: string;
  evidence?: Evidence;
  changes?: { name: string; from: Scalar; to: Scalar }[];
  distance?: number;
}

export interface SnapshotPair {
  previous: Project;
  project: Project;
}
export interface HistoricalCapture extends SnapshotPair {
  comparisonHash: string;
  program: string;
  name: string;
  evidence: Evidence;
  expect: Partial<CaseValues> & { outcome: Outcome };
}
export interface HistoricalWitness {
  kind:
    | "admitted"
    | "excluded"
    | "widened"
    | "narrowed"
    | "widenedOutside"
    | "narrowedOutside"
    | "violation"
    | "predicateLost"
    | "predicateGained";
  name?: string;
  group?: "assumptions" | "invariants";
  evidence: Evidence;
  baseline: AnalysisTrace;
  candidate: AnalysisTrace;
  oldDomain: boolean;
  newDomain: boolean;
}
export interface HistoricalAnalysis {
  status: "complete" | "incompatible" | "contradictory" | "unresolved";
  reason?: string;
  domain?: AnalysisResult["comparison"];
  comparison?: AnalysisResult["comparison"] | "disjoint";
  /** Acceptance over every declared input, regardless of either policy. */
  unrestricted?: AnalysisResult["comparison"];
  historicalInvariants: AnalysisResult["invariants"];
  predicates: {
    group: "assumptions" | "invariants";
    name: string;
    old?: string;
    new?: string;
    change: "added" | "removed" | "weakened" | "strengthened" | "changed" | "equivalent";
  }[];
  witnesses: HistoricalWitness[];
}
export interface HistoricalReplay {
  total: number;
  failed: number;
  inapplicable: number;
  changed: number;
  added: string[];
  cases: {
    name: string;
    change: "removed" | "weakened" | "changed" | "strengthened" | "unchanged";
    evidenceChanged: boolean;
    before: Outcome;
    actual: Outcome | null;
    status: "passed" | "failed" | "inapplicable";
    differences: ProgramReport["cases"][number]["differences"];
    missing: string[];
    evidence: Evidence;
    expect: Partial<CaseValues>;
    currentEvidence?: Evidence;
    currentExpect?: Partial<CaseValues>;
  }[];
}
export type HistoricalStatus = SuiteStatus | "incompatible";
export interface HistoricalReport {
  currentIssues: ReviewReport["programs"];
  version: 1;
  previousHash: string;
  projectHash: string;
  comparisonHash: string;
  status: HistoricalStatus;
  currentStatus: SuiteStatus;
  acknowledged: boolean;
  programs: ({ name: string; status: HistoricalStatus } & (
    | { change: "removed"; reason: string; lostCases: number; lostPolicy: AnalysisPolicy | null }
    | { change: "added"; currentStatus: SuiteStatus }
    | {
        change: "matched";
        sourceChanged: boolean;
        baselineChanged: boolean;
        acceptedChanged: boolean;
        currentStatus: SuiteStatus;
        changeHash: string;
        analysis: HistoricalAnalysis;
        replay: HistoricalReplay;
      }
  ))[];
}

export interface BundleRequest {
  project: Project;
  previous?: Project;
  acknowledgement?: string;
}
export interface BundleProgramIdentity {
  name: string;
  source: string;
  baseline: string;
  accepted: string;
  assumptions: string;
  invariants: string;
  cases: { name: string; evidence: string; expect: string; origin: string }[];
}
export interface VerificationBundle extends BundleRequest {
  version: 1;
  engine: string;
  solver: string;
  configuration: {
    semantics: string;
    queriesMs: number;
    sessionMs: number;
    solverMiB: number;
    projectSeconds: number;
    historySeconds: number;
  };
  identities: { previous?: BundleProgramIdentity[]; project: BundleProgramIdentity[] };
  claim: HistoricalReport | ReviewReport;
  contentHash: string;
}
export interface BundleIssue {
  code: string;
  path: string;
  message: string;
  action: string;
  supplied?: unknown;
  computed?: unknown;
}
export interface BundleInput {
  /** Use the original file text to preserve duplicate-key diagnostics. */
  bundle: VerificationBundle | string;
}
export interface BundleInspection {
  bundle: VerificationBundle;
  integrity: boolean;
  discrepancies: BundleIssue[];
}
export interface BundleVerification {
  status: "reproduced" | "inconsistent" | "unresolved" | "incompatible";
  structure: boolean;
  integrity: boolean;
  policy: HistoricalStatus | "invalid";
  engine: string;
  solver: string;
  contentHash: string;
  concrete: { total: number; failed: number };
  formal: "complete" | "unresolved" | "incompatible";
  witnessesChecked: number;
  pending: string[];
  local: HistoricalReport | ReviewReport | null;
  discrepancies: BundleIssue[];
}
export interface BundleExample {
  name: "patch" | "reply" | "tightening" | "inconsistent";
}

export interface ReferenceDecision {
  id: number;
  name: string;
  hash: string;
  prior: number;
  reason: string;
}
export interface ReferenceAcceptance {
  project: Project;
  expected: string;
  name: string;
  prior: number;
  reason: string;
}
export interface ReferenceRequest extends BundleInput {
  reference: Project;
  expected: string;
  acknowledgement?: string;
}
export interface ReferenceReport {
  version: 1;
  status: HistoricalStatus | "inconsistent";
  referenceHash: string;
  candidateHash: string;
  configuration: VerificationBundle["configuration"];
  reviewHash?: string;
  sender: BundleVerification;
  baseline: HistoricalReport | { status: "identical"; projectHash: string } | null;
  local: HistoricalReport;
}
