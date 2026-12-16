import type { Detail, Example, HistoryRow, Preview } from "@noesis/sdk";
import {
  Atom,
  BookOpen,
  Download,
  FileCode2,
  FlaskConical,
  GitFork,
  GitPullRequest,
  HardDrive,
  History,
  Menu,
  MessagesSquare,
  RefreshCw,
  Search,
  X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { createAnalysis } from "../../editor/ui/analysis.js";
import { createProjects } from "../../editor/ui/projects.js";
import { type Draft, download, Editor, type Issue } from "./editor.js";
import { Inspector, type Panel } from "./inspector.js";
import "./style.css";
import "../../editor/ui/analysis.css";
import "../../editor/ui/projects.css";

const session = document.querySelector<HTMLMetaElement>("meta[name=noesis-session]")?.content ?? "";
const titles: Record<string, string> = {
  patch: "Patch review",
  research: "Research brief",
  continuity: "Reply continuity",
};
const symbols: Record<string, typeof FileCode2> = {
  patch: GitPullRequest,
  research: FlaskConical,
  continuity: MessagesSquare,
};
const json = (v: unknown) => JSON.stringify(v, null, 2);
async function api<T>(path: string, body?: unknown, signal?: AbortSignal): Promise<T> {
  const response = await fetch(`/api/${path}`, {
    method: body ? "POST" : "GET",
    headers: { "x-noesis": session, "Content-Type": "application/json" },
    body: JSON.stringify(body),
    signal,
  });
  const result = await response.json();
  if (!response.ok) throw Object.assign(new Error(result.error), result);
  return result;
}
const projects = createProjects(api, download);
const analyze = createAnalysis((request) => api("analyze", request), projects.capture);
function payload(draft: Draft) {
  try {
    return { source: draft.source, evidence: JSON.parse(draft.facts), parent: draft.parent };
  } catch {
    throw Object.assign(new Error("Evidence must be valid JSON."), { phase: "binding" });
  }
}
function App() {
  const [examples, setExamples] = useState<Example[]>([]);
  const [rows, setRows] = useState<HistoryRow[]>([]);
  const [search, setSearch] = useState("");
  const [draft, setDraft] = useState<Draft>();
  const [dirty, setDirty] = useState(false);
  const [previous, setPrevious] = useState<Draft[]>([]);
  const [preview, setPreview] = useState<Preview>();
  const [detail, setDetail] = useState<Detail>();
  const [issue, setIssue] = useState<Issue>();
  const [error, setError] = useState("");
  const [panel, setPanel] = useState<Panel>("Overview");
  const [busy, setBusy] = useState(false);
  const [drawer, setDrawer] = useState(false);
  const [version, setVersion] = useState(0);
  const guide = useRef<HTMLDialogElement>(null);
  const record = detail?.record;
  const snapshot = record ?? preview;
  const filtered = rows.filter((row) =>
    [row.title, row.id, row.familiar, row.revision, row.status]
      .join(" ")
      .toLowerCase()
      .includes(search.trim().toLowerCase()),
  );
  function load(
    sample: Pick<Example, "source" | "evidence"> & { name?: string },
    parent: string | null = null,
    saved?: Detail,
  ) {
    setIssue(undefined);
    setPreview(undefined);
    setError("");
    setDrawer(false);
    setDirty(false);
    setDraft({ name: sample.name, source: sample.source, facts: json(sample.evidence), parent });
    setDetail(saved);
    setPanel(saved?.diff ? "Changes" : "Overview");
    setVersion((n) => n + 1);
    if (saved) sessionStorage.setItem("selected", saved.record.id);
    else sessionStorage.removeItem("selected");
  }
  async function refresh() {
    try {
      setRows(await api<HistoryRow[]>("history"));
    } catch (e) {
      setError((e as Error).message);
    }
  }
  async function open(id: string) {
    if (busy) return;
    setBusy(true);
    try {
      const data = await api<Detail>(`runs/${id}`);
      load(data.record, data.record.parent, data);
    } catch (e) {
      setError((e as Error).message);
      setDrawer(false);
    } finally {
      setBusy(false);
    }
  }
  async function start() {
    try {
      const samples = await api<Example[]>("examples");
      const selected = sessionStorage.getItem("selected");
      setExamples(samples);
      load(samples[0]);
      if (selected) await open(selected);
      await refresh();
    } catch (e) {
      setError((e as Error).message);
    }
  }
  // Bootstrap once. Later draft transitions are explicit user actions.
  const bootstrap = useRef(start);
  useEffect(() => {
    void bootstrap.current();
  }, []);
  useEffect(() => {
    if (!draft || detail) return;
    const controller = new AbortController();
    const timer = setTimeout(async () => {
      try {
        const data = await api<Preview>(
          "preview",
          { ...payload(draft), includeProposal: true },
          controller.signal,
        );
        if (!controller.signal.aborted) setPreview(data);
      } catch (e) {
        if (!controller.signal.aborted) setIssue(e as Issue);
      }
    }, 200);
    return () => {
      clearTimeout(timer);
      controller.abort();
    };
  }, [draft, detail]);
  function edit(next: Draft) {
    setPreview(undefined);
    setIssue(undefined);
    setDraft(next);
    setDirty(true);
  }
  async function execute(granted: boolean) {
    if (busy || !preview || detail || !draft) return;
    const id = crypto.randomUUID();
    setBusy(true);
    try {
      const data = await api<Detail>("run", { ...payload(draft), id, granted });
      load(data.record, data.record.parent, data);
      setSearch("");
    } catch (e) {
      setError(`${(e as Error).message} Check history for ${id} before starting another run.`);
    } finally {
      setBusy(false);
      await refresh();
    }
  }
  return (
    <>
      <header>
        <button
          type="button"
          className="menu"
          aria-label="Toggle navigation"
          aria-expanded={drawer}
          onClick={() => setDrawer(!drawer)}
        >
          {drawer ? <X /> : <Menu />}
        </button>
        <div className="brand">
          <span>
            <Atom />
          </span>
          Noesis
        </div>
        <div className="subtitle">Decision workbench</div>
        <div className="local">
          <i />
          Local
        </div>
        <button type="button" className="guide" onClick={() => guide.current?.showModal()}>
          <BookOpen />
          Quick guide
        </button>
      </header>
      <div className="layout">
        <aside className={drawer ? "expanded" : ""}>
          <button
            className="example"
            type="button"
            disabled={busy}
            onClick={() => {
              setDrawer(false);
              projects.open(draft?.source);
            }}
          >
            <BookOpen />
            Projects
          </button>
          <h3>New draft</h3>
          {examples.map((ex) => {
            const Icon = symbols[ex.name] ?? FileCode2;
            return (
              <button
                type="button"
                className="example"
                key={ex.name}
                aria-current={!record && !draft?.parent && draft?.name === ex.name}
                disabled={busy}
                onClick={() => load(ex)}
              >
                <Icon />
                {titles[ex.name] ?? ex.name}
              </button>
            );
          })}
          <h3 className="recent">
            <History />
            Run history
            <button
              type="button"
              aria-label="Refresh history"
              onClick={() => {
                setError("");
                void refresh();
              }}
            >
              <RefreshCw />
            </button>
          </h3>
          <label className="search">
            <Search />
            <input
              type="search"
              aria-label="Search history"
              placeholder="Search runs…"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
            />
          </label>
          <nav aria-label="Run history">
            {!filtered.length && <p>{search ? "No matching runs." : "Saved decisions appear here."}</p>}
            {filtered.map((row) => (
              <button
                type="button"
                key={row.id}
                title={row.id}
                disabled={busy}
                aria-current={record?.id === row.id}
                onClick={() => open(row.id)}
              >
                <i className={row.status} />
                <span>
                  {row.title}
                  <small>
                    {row.revision} · {row.status} ·{" "}
                    {new Date(row.createdAt).toLocaleTimeString([], {
                      hour: "2-digit",
                      minute: "2-digit",
                    })}
                  </small>
                </span>
              </button>
            ))}
          </nav>
          <div className="storage">
            <HardDrive />
            Local SQLite ledger
          </div>
        </aside>
        <main>
          {error && (
            <div className="message" role="alert">
              {error}{" "}
              <button type="button" onClick={() => location.reload()}>
                Reload
              </button>
            </div>
          )}
          <div className="heading">
            <div>
              <div className="meta">
                <span>
                  {record
                    ? "Saved run"
                    : draft?.parent
                      ? `Fork · ${draft.parent.slice(0, 8)}`
                      : "New draft"}
                </span>
                {snapshot && (
                  <>
                    {" "}
                    {snapshot.familiar} <b>/</b> {snapshot.evidence.revision}
                  </>
                )}
              </div>
              <h1>{snapshot?.view.title ?? (draft ? "Edit draft" : "Connecting…")}</h1>
              <p>{snapshot?.intent ?? "Provide a program and evidence to preview a decision."}</p>
            </div>
            <div className="actions">
              {previous.length > 0 && (
                <button
                  type="button"
                  disabled={busy}
                  className="outlined"
                  onClick={() => {
                    const restored = previous.at(-1);
                    if (!restored) return;
                    if (
                      dirty &&
                      !window.confirm("Discard your current edits and restore the previous draft?")
                    )
                      return;
                    setPrevious(previous.slice(0, -1));
                    setDetail(undefined);
                    setPanel("Overview");
                    setError("");
                    sessionStorage.removeItem("selected");
                    edit(restored);
                    setVersion((n) => n + 1);
                  }}
                >
                  Restore draft ({previous.length})
                </button>
              )}
              {draft && !record && (
                <button
                  type="button"
                  aria-haspopup="dialog"
                  disabled={busy}
                  className="outlined"
                  onClick={() => {
                    analyze(draft.source, (source, evidence) => {
                      setPrevious((items) => [...items, draft]);
                      load({ source, evidence });
                    });
                  }}
                >
                  <GitPullRequest />
                  Analyze
                </button>
              )}
              {record && (
                <>
                  <button
                    type="button"
                    className="outlined"
                    onClick={() => download(json(record), `noesis-${record.id}.json`)}
                  >
                    <Download />
                    Export JSON
                  </button>
                  {record.receipt.status !== "unknown" && (
                    <button
                      type="button"
                      disabled={busy}
                      className="primary"
                      onClick={() => load(record, record.id)}
                    >
                      <GitFork />
                      Fork evidence
                    </button>
                  )}
                </>
              )}
            </div>
          </div>
          {draft && (
            <div className="columns">
              <Editor
                key={version}
                draft={draft}
                preview={preview}
                busy={busy}
                record={record}
                issue={issue}
                edit={edit}
                execute={execute}
              />
              <Inspector
                panel={panel}
                select={setPanel}
                preview={preview}
                detail={detail}
                open={open}
                invalid={!!issue}
              />
            </div>
          )}
          <footer>
            Results reflect supplied evidence. A passing assessment does not verify the underlying build.
          </footer>
        </main>
      </div>
      <dialog ref={guide} aria-label="Quick guide">
        <button type="button" aria-label="Close guide" onClick={() => guide.current?.close()}>
          <X />
        </button>
        <h2>Follow a decision</h2>
        <ol>
          <li>
            Choose a draft and review its program and evidence. Save edits before switching drafts or
            reloading.
          </li>
          <li>
            Preview computes beliefs and eligibility without running checks. Allow &amp; run grants one
            assessment. Record denial saves the withheld decision.
          </li>
          <li>
            Inspect Trace for the proposal, permission, Wasm identity and receipt. History stores
            plaintext on this machine.
          </li>
          <li>
            Fork a saved patch. Change passed from 12 to 11 in Evidence, grant once and compare Changes
            with the parent.
          </li>
        </ol>
        <p>The browser uses rule proposals only. Use the CLI for optional local model proposals.</p>
      </dialog>
    </>
  );
}
const root = document.getElementById("root");
if (root) createRoot(root).render(<App />);
