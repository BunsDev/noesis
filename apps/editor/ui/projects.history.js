// Present Rust's historical findings. Keep all comparison and replay semantics in the core.
const labels = {
  violation: "Earlier invariant violated",
  widened: "Newly accepted",
  narrowed: "No longer accepted",
  widenedOutside: "Newly accepted outside shared assumptions",
  narrowedOutside: "No longer accepted outside shared assumptions",
  excluded: "Excluded by current assumptions",
  admitted: "Newly admitted by assumptions",
  predicateLost: "Predicate now false",
  predicateGained: "Predicate now true",
};
const rank = { failed: 0, incompatible: 1, unresolved: 2, review: 3, empty: 4, passed: 5 };

export function historyView({
  el,
  btn,
  line,
  stack,
  title,
  note,
  strong,
  reveal,
  statusClass,
  showTrace,
}) {
  function witness(w, capture) {
    const card = stack(
      strong(labels[w.kind] + (w.name ? " · " + w.name : "")),
      el(
        "code",
        "",
        Object.entries(w.evidence.facts)
          .map(([k, v]) => k + " = " + v)
          .join("   "),
      ),
      note(
        "Decision · " +
          (w.baseline.accepted ? "passes" : "does not pass") +
          " → " +
          (w.candidate.accepted ? "passes" : "does not pass"),
      ),
      note(
        "Domain · " +
          (w.oldDomain ? "inside" : "outside") +
          " → " +
          (w.newDomain ? "inside" : "outside"),
      ),
      btn("Save as regression", () => capture(w), "pj-primary"),
      el(
        "details",
        "analysis",
        el("summary", "", "Inspect decision paths"),
        showTrace("Earlier", w.baseline, w.candidate),
        showTrace("Current", w.candidate, w.baseline),
      ),
    );
    card.classList.add("pj-card", "pj-witness");
    return card;
  }

  function replay(r, capture) {
    const card = stack(
      line(strong(r.name), el("span", statusClass(r.status), r.status)),
      note("Case · " + r.change + (r.evidenceChanged ? " · evidence changed" : "")),
      note("Decision · " + r.before + " → " + (r.actual ?? "unavailable")),
    );
    card.classList.add("pj-card", "pj-replay");
    for (const d of r.differences)
      card.append(
        el(
          "span",
          "pj-alert",
          "Line " + d.line + " · " + d.field + " expected " + d.expected + ", got " + d.actual,
        ),
      );
    if (r.missing.length) card.append(note("Unavailable · " + r.missing.join(", ")));
    card.append(reveal("Earlier case", { evidence: r.evidence, expect: r.expect }));
    if (r.currentExpect || r.currentEvidence)
      card.append(
        reveal("Current case", {
          evidence: r.currentEvidence ?? r.evidence,
          expect: r.currentExpect ?? r.expect,
        }),
      );
    if (r.actual !== null) card.append(btn("Save as regression", () => capture(r)));
    return card;
  }

  return function draw(panel, comparison, state, actions) {
    const { previous, project, index } = state;
    const program = project.programs[index];
    const rows = comparison.programs;
    const rowStatus = (row) =>
      row.status === "review" && comparison.acknowledged ? "reviewed" : row.status;
    const p = rows.find((row) => row.name === program.name);
    const earlier = previous.programs.find((row) => row.name === program.name);
    const a = p.analysis,
      r = p.replay;
    const status = el(
      "div",
      "pj-history-result",
      strong("History · " + comparison.status),
      note("Current project alone · " + comparison.currentStatus),
    );
    status.classList.add(statusClass(comparison.status));
    panel.append(status);
    const actionsRow = line(btn("Export history", actions.export));
    if (
      comparison.status === "review" &&
      comparison.currentStatus === "passed" &&
      !comparison.acknowledged
    )
      actionsRow.append(btn("Acknowledge changes", actions.acknowledge));
    if (comparison.acknowledged)
      panel.append(note("Acknowledged for this pair only. Export to retain this review."));
    if (comparison.currentStatus !== "passed") actionsRow.append(btn("Review current", actions.review));
    panel.append(actionsRow);
    if (comparison.currentStatus === "review")
      panel.append(note("Review the current program’s baseline changes in the Review tab first."));
    for (const other of rows.slice().sort((x, y) => rank[x.status] - rank[y.status])) {
      if (other === p || (other.status === "passed" && other.change === "matched")) continue;
      if (other.change === "removed")
        panel.append(
          reveal(
            "Program removed · " + other.name,
            previous.programs.find((o) => o.name === other.name),
          ),
        );
      else
        panel.append(
          btn(other.name + " · " + rowStatus(other), () => actions.select(other.name), "pj-entry"),
        );
    }
    panel.append(title(p.name + " · " + rowStatus(p)));
    if (!earlier) panel.append(note("New program. There is no earlier program with this exact name."));
    if (a?.reason) panel.append(el("p", "pj-alert", a.status + " · " + a.reason));
    if (r)
      panel.append(
        strong(
          r.total + " earlier cases · " + r.failed + " failed · " + r.inapplicable + " inapplicable",
        ),
      );
    const witnesses = a?.witnesses ?? [];
    const first = witnesses.find((w) => w.kind === "violation") ?? witnesses[0];
    if (first) panel.append(witness(first, actions.capture));
    if (earlier)
      panel.append(
        line(
          btn("Restore program", actions.restore),
          reveal(p.sourceChanged ? "Earlier source · changed" : "Earlier source", earlier.source),
        ),
        note("Pinned baseline · " + (p.baselineChanged ? "changed" : "unchanged")),
        note("Saved intent · " + (p.acceptedChanged ? "changed" : "unchanged")),
      );
    if (a) {
      if (a.domain)
        panel.append(
          note("Domain · " + a.domain + "   /   Acceptance on shared inputs · " + a.comparison),
          note("Acceptance on all inputs · " + a.unrestricted),
        );
      for (const rule of a.historicalInvariants ?? [])
        panel.append(line(rule.name, el("span", statusClass(rule.status), rule.status)));
      for (const pred of a.predicates ?? [])
        panel.append(
          stack(
            strong(pred.name + " · " + pred.change),
            note(pred.group),
            el("code", "", (pred.old ?? "absent") + " → " + (pred.new ?? "absent")),
          ),
        );
    }
    if (r) {
      const changes = r.cases
        .slice()
        .sort((x, y) => Number(x.status === "passed") - Number(y.status === "passed"));
      if (changes.length) {
        panel.append(
          title("Earlier cases · " + changes.length + (changes.length === 1 ? " change" : " changes")),
        );
        const list = stack();
        panel.append(list);
        const drawPage = (offset) => {
          list.replaceChildren(
            ...changes.slice(offset, offset + 10).map((row) => replay(row, actions.capture)),
          );
          if (offset > 0) list.append(btn("Previous changes", () => drawPage(offset - 10)));
          if (offset + 10 < changes.length)
            list.append(btn("Next changes", () => drawPage(offset + 10)));
          if (offset > 0) list.querySelector("summary")?.focus();
        };
        drawPage(0);
      }
      if (r.added.length) panel.append(reveal(r.added.length + " new cases", r.added));
    }
    if (witnesses.length > 1) {
      panel.append(title("More evidence"));
      for (const w of witnesses) if (w !== first) panel.append(witness(w, actions.capture));
    }
    panel.append(
      reveal("Snapshot identities", {
        earlier: comparison.previousHash,
        current: comparison.projectHash,
        pair: comparison.comparisonHash,
      }),
    );
  };
}
