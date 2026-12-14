import type { Decision, Snapshot } from "@noesis/sdk";
import {
  Braces,
  Check,
  Code2,
  Download,
  FolderOpen,
  LockKeyhole,
  Play,
  ShieldCheck,
} from "lucide-react";
import { type ReactNode, useRef, useState } from "react";
export type Tab = "source" | "facts";
export interface Draft {
  source: string;
  facts: string;
  parent: string | null;
  name?: string;
}
export interface Issue {
  message: string;
  line?: number;
  column?: number;
  phase?: string;
}

export function download(content: string, name: string) {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(
    new Blob([content], { type: name.endsWith("json") ? "application/json" : "text/plain" }),
  );
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
}

function tokens(code: string) {
  const pattern =
    /"(?:[^"\\\r\n]|\\.)*"|#[^\n]*|\b(?:input|int|bool|true|false|and|or|not|familiar|intent|belief|propose|assess|when|sandbox|check|view|show|wasm)\b|\b\d+\b/g;
  const parts: ReactNode[] = [];
  let start = 0;
  for (const m of code.matchAll(pattern)) {
    const t = m[0];
    const cls = t.startsWith('"')
      ? "string"
      : t.startsWith("#")
        ? "comment"
        : /^\d/.test(t)
          ? "number"
          : "keyword";
    parts.push(
      code.slice(start, m.index),
      <span className={cls} key={m.index}>
        {t}
      </span>,
    );
    start = m.index + t.length;
  }
  return [...parts, `${code.slice(start)}\n`];
}

interface Props {
  draft: Draft;
  record?: Decision;
  preview?: Snapshot;
  busy: boolean;
  issue?: Issue;
  edit: (draft: Draft) => void;
  execute: (grant: boolean) => void;
}
export function Editor({ draft, record, preview, busy, issue, edit, execute }: Props) {
  const [tab, setTab] = useState<Tab>(draft.parent && !record ? "facts" : "source");
  const [position, setPosition] = useState(1);
  const [fileError, setFileError] = useState("");
  const input = useRef<HTMLInputElement>(null);
  const editor = useRef<HTMLTextAreaElement>(null);
  const mirror = useRef<HTMLPreElement>(null);
  const gutter = useRef<HTMLPreElement>(null);
  const value = draft[tab];
  const locked = busy || !!record || !!(draft.parent && tab === "source");
  const eligible = preview?.guard.value;
  const errorLine =
    issue?.line && (issue.phase === "source") === (tab === "source") ? issue.line : undefined;
  function sync() {
    const el = editor.current;
    if (!el || !mirror.current || !gutter.current) return;
    mirror.current.scrollTop = gutter.current.scrollTop = el.scrollTop;
    mirror.current.scrollLeft = el.scrollLeft;
    setPosition(el.value.slice(0, el.selectionStart).split("\n").length);
  }
  function select(next: Tab) {
    setTab(next);
    setPosition(1);
    setFileError("");
  }
  function jump() {
    const next = issue?.phase === "source" ? "source" : "facts";
    select(next);
    requestAnimationFrame(() => {
      const el = editor.current;
      if (!el) return;
      const n = issue?.line ?? 1;
      const start =
        draft[next]
          .split("\n")
          .slice(0, n - 1)
          .reduce((sum, s) => sum + s.length + 1, 0) +
        (issue?.column ?? 1) -
        1;
      el.focus();
      el.setSelectionRange(start, start + 1);
      el.scrollTop = Math.max(0, (n - 4) * 22);
    });
  }
  async function open() {
    const el = input.current;
    const file = el?.files?.[0];
    if (!file || !el || locked) return;
    el.value = "";
    if (file.size > 32768) {
      setFileError("Choose a file up to 32 KiB.");
      return;
    }
    const target = editor.current;
    try {
      const text = await file.text();
      if (target && editor.current === target && !target.readOnly && target.value === value) {
        edit({ ...draft, [tab]: text });
        setFileError("");
      }
    } catch {
      setFileError("Cannot read this file.");
    }
  }
  return (
    <section className="card editor" aria-label="Decision inputs">
      <div className="tabs">
        <button type="button" aria-pressed={tab === "source"} onClick={() => select("source")}>
          <Code2 />
          Program
        </button>
        <button type="button" aria-pressed={tab === "facts"} onClick={() => select("facts")}>
          <Braces />
          Evidence
        </button>
        <div className="tools">
          <button
            type="button"
            title="Open file"
            aria-label="Open file"
            disabled={locked}
            onClick={() => input.current?.click()}
          >
            <FolderOpen />
          </button>
          <button
            type="button"
            title="Save file"
            aria-label="Save file"
            onClick={() => download(value, tab === "source" ? "program.noe" : "evidence.json")}
          >
            <Download />
          </button>
          <input
            type="file"
            hidden
            ref={input}
            accept={tab === "source" ? ".noe,.txt" : ".json"}
            onChange={open}
          />
        </div>
      </div>
      <div className="pad" key={tab}>
        <pre ref={gutter} className="gutter" aria-hidden>
          {value.split("\n").map((_, i) => (
            <span key={String(i + 1)} className={errorLine === i + 1 ? "errorline" : ""}>
              {i + 1}
            </span>
          ))}
        </pre>
        <div className="code">
          <pre aria-hidden ref={mirror}>
            {tokens(value)}
          </pre>
          <textarea
            ref={editor}
            value={value}
            readOnly={locked}
            wrap="off"
            aria-label={tab === "source" ? "Program" : "Evidence"}
            spellCheck={false}
            autoCapitalize="off"
            autoCorrect="off"
            onSelect={sync}
            onScroll={sync}
            onChange={(e) => {
              setFileError("");
              edit({ ...draft, [tab]: e.target.value });
            }}
          />
        </div>
      </div>
      {(issue || fileError) && (
        <div role="alert">
          <button type="button" className="message" onClick={fileError ? () => setFileError("") : jump}>
            {fileError || issue?.message}
          </button>
        </div>
      )}
      <div className="statusbar">
        <span>
          {locked ? (
            <>
              <LockKeyhole /> Read only
            </>
          ) : preview ? (
            <>
              <Check /> Type check passed
            </>
          ) : issue ? (
            "Check inputs"
          ) : (
            "Checking…"
          )}
        </span>
        <span>
          Ln {position} &nbsp; · &nbsp; {tab === "source" ? ".noe" : "JSON"}
        </span>
      </div>
      {record ? (
        <div className="grant">
          <strong>
            <LockKeyhole /> Saved attempt
          </strong>
          <code>{record.id}</code>
          <small>{new Date(record.createdAt).toLocaleString()}</small>
        </div>
      ) : (
        <div className="grant">
          <strong>
            <ShieldCheck />
            Assessment permission
          </strong>
          <p>
            {eligible === false
              ? "No assessment proposed. Recording will save this abstention."
              : "Authorize one attempt. Only the declared checks receive these values."}
          </p>
          <div className="actions">
            {eligible !== false && (
              <button
                type="button"
                className="outlined"
                disabled={busy || !preview}
                onClick={() => execute(false)}
              >
                Record denial
              </button>
            )}
            <button
              type="button"
              className="primary"
              disabled={busy || !preview}
              onClick={() => execute(eligible === true)}
            >
              <Play />
              {busy ? "Recording…" : eligible === false ? "Record abstention" : "Allow & run"}
            </button>
          </div>
        </div>
      )}
    </section>
  );
}
