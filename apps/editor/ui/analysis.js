// Shared by the desktop editor and browser workbench. The host owns all semantics.
function node(tag, text, className) {
  const el = document.createElement(tag);
  if (text != null) el.textContent = text;
  if (className) el.className = className;
  return el;
}
function button(label, action, style) {
  const el = node("button", label, style);
  el.type = "button";
  el.onclick = action;
  return el;
}
function disclosure(title, content) {
  const details = node("details");
  details.append(node("summary", title), content);
  return details;
}
function row(...children) {
  const el = node("div", null, "analysis-row");
  el.append(...children);
  return el;
}
export function showTrace(label, trace, peer) {
  const box = node("div", null, "analysis-trace");
  box.append(
    node("b", label),
    node(
      "span",
      trace.accepted ? "Pass" : trace.guard ? "Fail" : "Skip",
      trace.accepted ? "accept" : "reject",
    ),
  );
  const rule = (name, value, predicate, other) => {
    const changed = peer && value !== other;
    box.append(
      node("div", name, changed ? "changed-value" : ""),
      node("code", String(value), changed ? "changed-value" : ""),
      node("code", predicate, "predicate"),
    );
  };
  rule("Guard", trace.guard, trace.guardRule, peer?.guard);
  for (const belief of trace.beliefs)
    rule(
      belief.name,
      belief.value,
      belief.rule,
      peer?.beliefs.find((b) => b.name === belief.name)?.value,
    );
  for (const check of trace.checks)
    rule(check.label, check.value, check.rule, peer?.checks.find((c) => c.label === check.label)?.value);
  return box;
}
const changes = {
  widened: "Wider acceptance",
  narrowed: "Narrower acceptance",
  both: "Acceptance changed in both directions",
  equivalent: "Equivalent acceptance",
};

export function createAnalysis(analyze, capture) {
  const dialog = node("dialog", null, "analysis");
  dialog.setAttribute("aria-label", "Analyze program");
  document.body.append(dialog);
  let baseline, candidate, loadDraft;
  let generation = 0;
  const sources = node("div", null, "analysis-sources");
  const results = node("div");
  const status = node("p");
  status.setAttribute("role", "status");
  const run = button("Run analysis", submit, "analysis-primary");
  function invalidate() {
    generation++;
    run.disabled = false;
    results.replaceChildren();
    status.textContent = "";
  }
  function updateSources() {
    invalidate();
    const pin = button("Pin baseline", () => {
      baseline = candidate;
      updateSources();
      status.textContent = "Baseline pinned. Close this window, edit the program and return to compare.";
      run.focus();
    });
    const clear = button("Unpin baseline", () => {
      baseline = undefined;
      updateSources();
      run.focus();
    });
    const files = row(disclosure("Candidate", node("pre", candidate)));
    if (baseline !== undefined) files.prepend(disclosure("Baseline", node("pre", baseline)));
    sources.replaceChildren(
      row(files, baseline === undefined ? pin : clear),
      node(
        "p",
        baseline === undefined
          ? "Pin this version before editing to compare acceptance later."
          : candidate === baseline
            ? "Same source pinned. Edit the program in your draft to compare versions."
            : "Comparing the pinned version with your current program.",
      ),
    );
  }
  function section(kind, hint, example) {
    const list = node("div");
    const add = button("Add " + kind, () => {
      invalidate();
      const name = node("input");
      name.maxLength = 120;
      name.placeholder = "Name";
      name.setAttribute("aria-label", kind + " name");
      const rule = node("input");
      rule.autocapitalize = "off";
      rule.placeholder = example;
      rule.spellcheck = false;
      rule.setAttribute("aria-label", kind + " rule");
      const remove = button("Remove", () => {
        item.remove();
        invalidate();
        add.focus();
      });
      remove.setAttribute("aria-label", "Remove " + kind);
      const item = row(name, rule, remove);
      list.append(item);
      name.focus();
    });
    dialog.append(row(node("b", hint), add), list);
    return () =>
      Array.from(list.children, (item) => ({
        name: item.children[0].value.trim(),
        rule: item.children[1].value.trim(),
      }));
  }
  const heading = row(
    node("h2", "Analyze program"),
    button("Close", () => dialog.close()),
  );
  heading.classList.add("analysis-heading");
  dialog.append(
    heading,
    node(
      "p",
      "Explore what would pass with a grant. No decision is recorded. Pins and rules last until reload.",
    ),
    sources,
  );
  const assumptions = section("assumption", "Limit admissible inputs", "passed <= total");
  const invariants = section("invariant", "Require on every candidate pass", "not withdrawn");
  dialog.append(
    node(
      "p",
      "Use Boolean expressions over input names. Assumptions apply to both programs during analysis only.",
    ),
    row(run, status),
    results,
  );
  dialog.oninput = invalidate;
  dialog.onclose = () => {
    if (!dialog.open) invalidate();
  };

  function witness(w) {
    const box = node("div", null, "analysis-case");
    const label =
      w.kind === "violation"
        ? "Violation · " + w.name
        : w.kind === "widened"
          ? "Newly accepted"
          : "No longer accepted";
    const actions = row();
    const traces = node("div", null, "analysis-traces");
    function side(name, trace, source) {
      traces.append(showTrace(name, trace, trace === w.baseline ? w.candidate : w.baseline));
      actions.append(
        button("Load " + name.toLowerCase() + " draft", () => {
          try {
            loadDraft(source, w.evidence);
            dialog.close();
          } catch (error) {
            status.textContent = error.message;
            status.scrollIntoView({ block: "nearest" });
          }
        }),
      );
    }
    if (w.baseline && baseline !== undefined) side("Baseline", w.baseline, baseline);
    side("Candidate", w.candidate, candidate);
    const facts = node("div", null, "analysis-facts");
    for (const [name, value] of Object.entries(w.evidence.facts))
      facts.append(node("code", name + " = " + value));
    box.append(node("b", label), facts);
    if (w.baseline) {
      const rejected = w.candidate.accepted ? w.baseline : w.candidate;
      const sideName = w.candidate.accepted ? "Baseline" : "Candidate";
      const reason = rejected.guard
        ? " fails " +
          rejected.checks
            .filter((c) => !c.value)
            .map((c) => "“" + c.label + "”")
            .join(", ")
        : " skips because the guard is false";
      box.append(node("p", sideName + reason + "."));
    }
    actions.append(
      button("Save as regression", () => {
        dialog.close();
        capture(
          {
            source: candidate,
            baseline,
            policy: { version: 1, assumptions: assumptions(), invariants: invariants() },
          },
          w,
        );
      }),
    );
    box.append(traces, actions);
    return box;
  }
  async function submit() {
    invalidate();
    const id = generation;
    run.disabled = true;
    status.textContent = "Checking the input domain…";
    const policy = { version: 1, assumptions: assumptions(), invariants: invariants() };
    try {
      const result = await analyze({ source: candidate, baseline, policy });
      if (id !== generation || !dialog.open) return;
      if (result.status !== "complete") {
        status.textContent =
          (result.status === "contradictory"
            ? "No inputs satisfy these assumptions. "
            : "Unresolved. ") + (result.reason || "");
        return;
      }
      status.textContent = result.comparison ? changes[result.comparison] : "Analysis complete";
      results.append(
        node(
          "p",
          (result.reachable
            ? "The candidate can pass."
            : "The candidate cannot pass. Any invariant holds only vacuously.") +
            (policy.assumptions.length
              ? " Results apply under the assumptions above."
              : " All well-typed inputs considered."),
        ),
      );
      for (const item of result.invariants)
        results.append(
          row(
            node("b", item.name),
            node("span", item.status, item.status === "proved" ? "accept" : "reject"),
          ),
        );
      if (result.redundant?.length)
        results.append(node("p", "Individually redundant checks · " + result.redundant.join(", ")));
      if (result.witnesses.length)
        results.append(
          node(
            "p",
            "Synthetic evidence · Load a draft to replay. Check values are hypothetical even when the guard skips.",
          ),
        );
      for (const w of result.witnesses) results.append(witness(w));
      status.scrollIntoView({ block: "start" });
    } catch (error) {
      if (id === generation)
        status.textContent =
          error.message + (error.line ? " (line " + error.line + ", column " + error.column + ")" : "");
    } finally {
      if (id === generation) run.disabled = false;
    }
  }
  return (source, load) => {
    candidate = source;
    loadDraft = load;
    updateSources();
    dialog.showModal();
    dialog.scrollTop = 0;
  };
}
