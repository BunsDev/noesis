import type { Comparison, Detail, Preview, Status } from "@noesis/sdk";
import {
  Activity,
  ArrowRight,
  Check,
  ChevronRight,
  CircleDashed,
  CircleHelp,
  Eye,
  GitCompareArrows,
  LayoutGrid,
  Minus,
  X,
} from "lucide-react";
import type { ReactNode } from "react";
export type Panel = "Overview" | "Trace" | "Changes";
const icons = {
  passed: Check,
  failed: X,
  unknown: CircleHelp,
  denied: Minus,
  skipped: Minus,
  blocked: X,
  preview: Eye,
};
function Outcome({ status, reason }: { status: Status | "preview"; reason: string }) {
  const Icon = icons[status];
  return (
    <div className={`banner ${status}`}>
      <div>
        <Icon />
      </div>
      <div>
        <h2>{status}</h2>
        <p>{reason}</p>
      </div>
    </div>
  );
}
function Row({
  name,
  hint,
  value,
  tone = "",
}: {
  name: string;
  hint?: string;
  value: ReactNode;
  tone?: string;
}) {
  return (
    <div className="row">
      <div>
        {name}
        {hint && <code>{hint}</code>}
      </div>
      <span className={`tag ${tone}`}>{value}</span>
    </div>
  );
}
function Changes({
  diff,
  parent,
  open,
}: {
  diff: Comparison;
  parent: string;
  open: (id: string) => void;
}) {
  const rows = [
    ...diff.facts,
    ...diff.beliefs,
    ...(["revision", "planner", "proposal", "grant", "status"] as const).map((name) => ({
      name,
      from: diff[name][0],
      to: diff[name][1],
    })),
    ...diff.checks.map((c) => ({
      name: c.name,
      from: c.from === null ? "no result" : c.from ? "pass" : "fail",
      to: c.to === null ? "no result" : c.to ? "pass" : "fail",
    })),
  ];
  return (
    <>
      <h2>Fork comparison</h2>
      <button type="button" className="parent" onClick={() => open(parent)}>
        Open parent · {parent.slice(0, 8)} <ChevronRight />
      </button>
      <table>
        <thead>
          <tr>
            <th>Decision</th>
            <th>Parent</th>
            <th>Fork</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((row, i) => (
            <tr key={row.name + String(i)} className={row.from === row.to ? "" : "changed"}>
              <th>{row.name}</th>
              <td>{String(row.from)}</td>
              <td>
                {row.from !== row.to && <ArrowRight />}
                {String(row.to)}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <p>
        {diff.facts.length} input changes · {diff.beliefs.length} belief changes · {diff.checks.length}{" "}
        changed checks
      </p>
    </>
  );
}
function Trace({ s, detail }: { s: Preview; detail?: Detail }) {
  const r = detail?.record;
  return (
    <>
      <h3>Decision path</h3>
      <Row name="1 · Eligibility" hint={s.guard.rule} value={String(s.guard.value)} />
      <Row name="2 · Proposal" hint={s.proposal.by} value={s.proposal.action} />
      <Row
        name="3 · Host grant"
        hint="assess · one attempt"
        value={r ? (r.granted ? "granted" : "withheld") : "pending"}
      />
      <Row
        name="4 · Wasm compilation"
        value={
          r?.sandbox.moduleHash ? "compiled" : r?.receipt.status === "blocked" ? "unconfirmed" : "none"
        }
      />
      <Row name="5 · Module validation" value={r?.sandbox.imports === 0 ? "0 imports" : "unconfirmed"} />
      <Row
        name="6 · Execution"
        value={
          !r
            ? "pending"
            : r.receipt.started === null
              ? "unknown"
              : r.receipt.started
                ? "started"
                : "idle"
        }
      />
      <Row name="7 · Receipt" value={r?.receipt.status ?? "none"} />
      {r && (
        <>
          <Row name="Consistency check" value={detail?.validation.verified ? "matched" : "unresolved"} />
          <h3>Provenance · SHA-256</h3>
          {Object.entries({
            Program: r.sourceHash,
            Evidence: r.evidenceHash,
            Module: r.sandbox.moduleHash,
            Attempt: r.attemptHash,
            Receipt: r.receiptHash,
          }).map(
            ([name, hash]) =>
              hash && (
                <div className="hash" key={name}>
                  {name}
                  <code>{hash}</code>
                </div>
              ),
          )}
          <details>
            <summary>Receipt JSON</summary>
            <pre>{JSON.stringify(r.receipt, null, 2)}</pre>
          </details>
        </>
      )}
    </>
  );
}
interface Props {
  panel: Panel;
  select: (p: Panel) => void;
  preview?: Preview;
  detail?: Detail;
  open: (id: string) => void;
  invalid: boolean;
}
export function Inspector({ panel, select, preview, detail, open, invalid }: Props) {
  const r = detail?.record;
  const s = r ?? preview;
  const tabs = { Overview: LayoutGrid, Trace: Activity, Changes: GitCompareArrows };
  return (
    <section className="card inspector" aria-label="Inspector">
      <div className="tabs">
        {(Object.keys(tabs) as Panel[]).map((name) => {
          const Icon = tabs[name];
          return (
            <button
              type="button"
              key={name}
              disabled={name === "Changes" && !detail?.diff}
              aria-pressed={panel === name}
              onClick={() => select(name)}
            >
              <Icon />
              {name}
            </button>
          );
        })}
      </div>
      <div className="output" aria-live="polite">
        {!s ? (
          <div className="empty">
            <CircleDashed />
            {invalid ? "Correct the program or evidence to preview the decision." : "Checking inputs…"}
          </div>
        ) : panel === "Changes" && detail?.diff && r?.parent ? (
          <Changes diff={detail.diff} parent={r.parent} open={open} />
        ) : (
          <>
            <Outcome
              status={r?.receipt.status ?? "preview"}
              reason={
                r?.receipt.reason ??
                (s.proposal.action === "assess"
                  ? "Assessment proposed. No worker has run."
                  : "The rule abstains for these inputs.")
              }
            />
            {panel === "Trace" ? (
              <Trace s={s} detail={detail} />
            ) : (
              <>
                <div className="fields">
                  {s.view.fields.map((f) => (
                    <div key={f.name}>
                      <small>{f.label}</small>
                      <b>{String(f.value)}</b>
                    </div>
                  ))}
                </div>
                {s.beliefs.length > 0 && (
                  <h3>
                    Derived beliefs <span>{s.beliefs.length}</span>
                  </h3>
                )}
                {s.beliefs.map((b) => (
                  <Row
                    key={b.name}
                    name={b.name}
                    value={String(b.value)}
                    hint={b.rule}
                    tone={b.value ? "passed" : "neutral"}
                  />
                ))}
                <h3>
                  Declared checks <span>{s.rules.length}</span>
                </h3>
                {s.rules.map((rule, i) => {
                  const check = r?.receipt.checks[i];
                  const status = check
                    ? check.passed
                      ? "passed"
                      : "failed"
                    : r?.receipt.status === "unknown"
                      ? "unknown"
                      : r
                        ? "not run"
                        : "pending";
                  return (
                    <Row
                      key={rule.label}
                      name={rule.label}
                      hint={rule.rule}
                      value={status}
                      tone={status}
                    />
                  );
                })}
              </>
            )}
          </>
        )}
      </div>
    </section>
  );
}
