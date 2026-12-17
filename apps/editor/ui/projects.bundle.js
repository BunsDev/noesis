// Bundle files are inert. Only results returned by a fresh local run get a verdict.
export function bundleView({
  el,
  btn,
  line,
  stack,
  strong,
  title,
  note,
  reveal,
  showTrace,
  bar,
  body,
  home,
  close,
  start,
  notify,
  guarded,
  schedule,
  call,
  save,
  message,
}) {
  const cases = (n) => n + (n === 1 ? " case" : " cases");
  const count = (p) => p.programs.reduce((n, item) => n + item.cases.length, 0);
  const lookup = (snapshot, name) => snapshot?.programs.find((p) => p.name === name);
  function details(label, value) {
    const box = el("details", "", el("summary", "", label));
    box.ontoggle = () => {
      if (box.open && box.childElementCount === 1)
        box.append(el("pre", "", JSON.stringify(value, null, 2)));
    };
    return box;
  }
  function card(...children) {
    const item = stack(...children);
    item.classList.add("pj-card");
    return item;
  }
  function snapshot(label, program) {
    if (!program) return note(label + " · absent");
    const pane = stack(title(label), reveal("Decision source", program.source));
    if (program.baseline) pane.append(reveal("Pinned baseline", program.baseline));
    for (const [key, heading] of [
      ["assumptions", "Assumes"],
      ["invariants", "Requires"],
    ])
      for (const rule of program.policy?.[key] ?? [])
        pane.append(stack(note(heading + " · " + rule.name), el("code", "", rule.rule)));
    pane.append(details(cases(program.cases.length) + " and expectations", program.cases));
    if (program.accepted) pane.append(reveal("Saved intent", program.accepted));
    return pane;
  }
  function problems(list) {
    const area = stack();
    for (const item of list.slice(0, 5)) {
      const box = card(
        el("strong", "pj-alert", item.message),
        el("code", "", item.code + " · " + item.path),
        note(item.action),
      );
      for (const key of ["supplied", "computed"]) if (key in item) box.append(details(key, item[key]));
      area.append(box);
    }
    if (list.length > 5) area.append(details("All findings · " + list.length, list));
    return area;
  }
  function evidencePanel(earlier, current, witness) {
    const evidence = witness.evidence;
    const output = stack();
    async function run(target, task) {
      target.disabled = true;
      output.replaceChildren(note("Checking these facts…"));
      try {
        output.replaceChildren(...(await task()));
      } catch (e) {
        output.replaceChildren(el("p", "pj-alert", message(e)));
      } finally {
        target.disabled = false;
      }
    }
    const replay = btn("Replay evidence", () =>
      run(replay, async () => {
        const sides = [["Current", current]];
        if (earlier) sides.unshift(["Earlier", earlier]);
        else if (witness.baseline && current.baseline)
          sides.unshift(["Baseline", { source: current.baseline }]);
        // Use the same hypothetical case evaluator as authoring. Only actual values
        // matter here. No expectation, grant or receipt is saved.
        const programs = sides.map(([name, p]) => ({
          name,
          source: p.source,
          cases: [{ name: "Replay", evidence, expect: { outcome: "passed" } }],
        }));
        const result = await call("projectTest", {
          project: { name: "Evidence replay", version: 1, programs },
        });
        return result.programs.map((p) =>
          reveal(p.name + " decision · " + p.cases[0].actual.outcome, p.cases[0].actual),
        );
      }),
    );
    const target = earlier && witness.baseline && !witness.baseline.accepted ? earlier : current;
    const explain = btn("Find a passing alternative", () =>
      run(explain, async () => {
        const r = await call("explain", { source: target.source, policy: target.policy, evidence });
        return [
          strong((target === earlier ? "Earlier" : "Current") + " rule · " + r.status),
          note(r.reason || "Minimize the number of changed facts, then numeric distance."),
          ...(r.changes ?? []).map((c) => strong(c.name + " · " + c.from + " → " + c.to)),
          details("Counterfactual analysis", r),
        ];
      }),
    );
    const box = card(
      strong(witness.kind === "violation" ? "Violation · " + witness.name : "Example · " + witness.kind),
      el(
        "code",
        "",
        Object.entries(evidence.facts)
          .map(([k, v]) => k + " = " + v)
          .join("   "),
      ),
      note(
        (witness.baseline ? (witness.baseline.accepted ? "Pass" : "No pass") + " → " : "") +
          (witness.candidate.accepted ? "Pass" : "No pass"),
      ),
    );
    if (typeof witness.newDomain === "boolean")
      box.append(
        note(
          "Assumptions · " +
            (witness.oldDomain ? "inside" : "outside") +
            " → " +
            (witness.newDomain ? "inside" : "outside"),
        ),
      );
    box.append(
      line(replay, explain),
      output,
      el(
        "details",
        "analysis",
        el("summary", "", "Inspect decision paths"),
        witness.baseline
          ? showTrace(earlier ? "Earlier" : "Baseline", witness.baseline, witness.candidate)
          : null,
        showTrace("Current", witness.candidate, witness.baseline),
      ),
    );
    return box;
  }

  function changes(section, row) {
    if (row.baselineChanged) section.append(note("The pinned baseline changed."));
    if (row.acceptedChanged) section.append(note("The saved baseline decision changed."));
    for (const rule of row.analysis?.predicates ?? []) {
      if (rule.change === "equivalent") continue;
      const kind = rule.group === "assumptions" ? "Assumption" : "Invariant";
      section.append(note(kind + " " + rule.change + " · " + rule.name));
    }
    const replay = row.replay;
    if (!replay) return;
    section.append(strong(replay.failed + " failed of " + replay.total + " earlier cases"));
    const first = replay.cases.find((c) => c.status !== "passed") ?? replay.cases[0];
    if (first) {
      const label = first.change === "unchanged" ? first.name : first.name + " · " + first.change;
      section.append(strong(label));
      if (first.evidenceChanged)
        section.append(note("The evidence changed. Replay uses the earlier facts."));
      if (first.currentExpect?.outcome && first.expect.outcome !== first.currentExpect.outcome)
        section.append(
          note(
            "Expected outcome · " +
              (first.expect.outcome ?? "unspecified") +
              " → " +
              first.currentExpect.outcome,
          ),
        );
      for (const d of first.differences.slice(0, 3))
        section.append(
          el(
            "span",
            "pj-alert",
            "Line " + d.line + " · " + d.field + " expected " + d.expected + ", got " + d.actual,
          ),
        );
      section.append(details("Changed cases and expectations", replay));
    }
  }
  function referencePanel(bundle) {
    const pane = card(title("Your requirements"), note("Use a reference you accepted independently of this file."));
    const output = stack();
    output.setAttribute("aria-live", "polite");
    const choose = btn("Choose reference", () => guarded(async () => {
      output.replaceChildren();
      const rows = await call("referenceList", {});
      if (!rows.length) {
        output.append(note("Open your trusted project in the library and choose Pin reference first."));
        return;
      }
      const picker = el("select", "", new Option("Select a saved revision", ""));
      picker.setAttribute("aria-label", "Saved reference");
      for (const row of rows) picker.append(new Option(row.name + " · revision " + row.id, String(row.id)));
      const selection = stack();
      picker.onchange = () => {
        selection.replaceChildren();
        const row = rows.find((r) => String(r.id) === picker.value);
        if (!row) return;
        const result = stack();
        const verify = (acknowledgement) => guarded(async () => {
          result.replaceChildren(note("Checking the sender’s claims and replaying your earlier obligations…"));
          try {
            const reference = await call("referenceExport", {id:row.id,expected:row.hash});
            const report = await schedule("reference","referenceVerify",{reference,expected:row.hash,bundle,acknowledgement});
            const {sender, baseline, local} = report;
            const verdict = el("div","pj-reference-result",strong("Reference review · " + report.status));
            verdict.classList.add(report.status === "passed" ? "pj-ok" : "pj-alert");
            result.replaceChildren(
              verdict,
              strong("Sender · " + sender.status + " · policy " + sender.policy),
              problems(sender.discrepancies),
              note(baseline ? baseline.status === "identical" ? "The sender used your reference." : "Different starting point · earlier obligations " + baseline.status : "No earlier snapshot supplied."),
              strong("Candidate against your policy · " + local.status),
              details("How the starting point differs",baseline),
              line(btn("Export reference review",()=>guarded(async()=>notify(await save("reference-" + row.id,report)))),
                btn("Repair against reference",()=>start(structuredClone(bundle.project),{previous:structuredClone(reference)}),"pj-primary")),
            );
            if (local.acknowledged) result.append(note("Acknowledged for this exact comparison."));
            for (const item of local.programs) {
              const area = stack(title(item.name + " · " + item.status));
              if(item.reason || item.analysis?.reason) area.append(note(item.reason || item.analysis.reason));
              changes(area,item);
              const old = lookup(reference,item.name);
              const current = lookup(bundle.project,item.name);
              const witness = item.analysis?.witnesses?.find(w=>w.kind==="violation");
              if (witness && current && old) area.append(evidencePanel(old,current,witness));
              if(old) area.append(reveal("Reference source",old.source));
              if(current) area.append(reveal("Candidate source",current.source));
              area.append(details("All findings for " + item.name,item));
              result.append(area);
            }
            if(report.reviewHash && !local.acknowledged) result.append(
              note("Review the differences before acknowledging this exact candidate."),
              btn("Acknowledge reference changes",()=>verify(report.reviewHash)),
            );
          } catch(e) {
            result.replaceChildren(el("p","pj-alert",message(e)));
          }
        });
        selection.append(note(row.reason),el("code","",row.hash),btn("Verify against reference",()=>verify(),"pj-primary"),result);
      };
      output.append(picker,selection);
    }));
    pane.append(choose,output);
    return pane;
  }
  async function open(input) {
    const inspected = await call("bundleInspect", { bundle: input });
    const { bundle } = inspected;
    const { previous, project, claim } = bundle;
    const name = project.name;
    const left = stack(title("Supplied by author"), strong("Policy · " + claim.status));
    if (claim.currentStatus) left.append(note("Current project alone · " + claim.currentStatus));
    if (claim.acknowledged)
      left.append(note("The author recorded an acknowledgement for this comparison."));
    left.append(
      note("Engine " + bundle.engine + " · Solver " + (bundle.solver || "unavailable")),
      details("Supplied conclusions", claim),
    );
    const identities = card(
      strong(inspected.integrity ? "Content hashes match" : "Content mismatch"),
      note("A digest cannot establish authorship."),
      reveal("Content identity", bundle.contentHash),
      details("Analysis settings", bundle.configuration),
    );
    const intro = stack(
      el("h2", "", name),
      note(project.description),
      note(
        (previous ? previous.name + " · " + cases(count(previous)) + "  →  " : "") +
          name +
          " · " +
          cases(count(project)),
      ),
    );
    const output = stack();
    output.setAttribute("aria-live", "polite");
    const verify = btn(
      "Verify locally",
      async () => {
        verify.disabled = true;
        output.replaceChildren(note("Replaying tests and checking formal claims…"));
        try {
          const result = await schedule("bundle", "bundleVerify", { bundle });
          if (!output.isConnected) return;
          const verdict = el(
            "div",
            "pj-bundle-verdict",
            strong("Claims · " + result.status),
            strong("Policy · " + result.policy),
          );
          verdict.classList.add(
            result.status === "reproduced" && result.policy === "passed" ? "pj-ok" : "pj-alert",
          );
          output.replaceChildren(
            verdict,
            problems(result.discrepancies),
            note(
              "Current cases · " +
                result.concrete.total +
                " run, " +
                result.concrete.failed +
                " failed   /   Formal checks · " +
                result.formal,
            ),
            line(
              note("Checked witnesses · " + result.witnessesChecked),
              btn("Export independent review", () =>
                guarded(async () => notify(await save(name, result))),
              ),
            ),
          );
          if (result.status === "reproduced" && result.policy === "failed")
            output.append(
              note(
                "The report is accurate. The policy failed its checks. Create a copy to save evidence and repair the rule.",
              ),
            );
          if (result.pending.length)
            output.append(note("Review required · " + result.pending.join(", ")));
          if (result.local) {
            output.append(details("Local conclusions", result.local));
            for (const row of result.local.programs) {
              const a = row.analysis;
              const p = lookup(project, row.name);
              const old = lookup(previous, row.name);
              const reviewed = result.local.acknowledged && row.status === "review";
              const section = stack(title(row.name + " · " + (reviewed ? "acknowledged" : row.status)));
              if (row.reason || a?.reason) section.append(note(row.reason || a.reason));
              if (a?.domain)
                section.append(
                  note(
                    "Assumptions · " +
                      a.domain +
                      "   /   Acceptance on shared inputs · " +
                      a.comparison +
                      "   /   All inputs · " +
                      a.unrestricted,
                  ),
                );
              changes(section, row);
              for (const prop of a?.historicalInvariants ?? a?.invariants ?? [])
                section.append(note(prop.name + " · " + prop.status));
              const witnesses = a?.witnesses ?? [];
              const first = witnesses.find((w) => w.kind === "violation") ?? witnesses[0];
              if (first && p) {
                section.append(evidencePanel(old, p, first));
                if (witnesses.length > 1) {
                  const more = el(
                    "details",
                    "",
                    el("summary", "", "More examples · " + (witnesses.length - 1)),
                  );
                  more.ontoggle = () => {
                    if (more.open && more.childElementCount === 1)
                      for (const w of witnesses) if (w !== first) more.append(evidencePanel(old, p, w));
                  };
                  section.append(more);
                }
              }
              section.append(details("Full program findings", row));
              output.append(section);
            }
          } else output.append(details("Verification details", result));
        } catch (e) {
          output.replaceChildren(el("p", "pj-alert", message(e)));
        } finally {
          verify.disabled = false;
        }
      },
      "pj-primary",
    );
    output.append(
      strong("Not verified locally"),
      note(
        "Recompute the supplied conclusions against the enclosed projects. No decisions will be recorded.",
      ),
      problems(inspected.discrepancies),
    );
    const copy = btn("Create editable copy", () =>
      start(structuredClone(project), previous ? { previous: structuredClone(previous) } : {}),
    );
    const inputs = stack(title("Included programs"));
    const names = new Set([...project.programs, ...(previous?.programs ?? [])].map((p) => p.name));
    for (const n of names) {
      const pane = card(strong(n));
      if (previous) pane.append(snapshot("Earlier", lookup(previous, n)));
      pane.append(snapshot("Current", lookup(project, n)));
      inputs.append(pane);
    }
    bar.replaceChildren(home, strong("Verification bundle · read only"), copy, close);
    body.className = "pj-bundle";
    body.replaceChildren(stack(intro, referencePanel(bundle), line(verify), output), stack(card(left), identities, inputs));
    body.scrollTop = 0;
    notify("");
    requestAnimationFrame(() => verify.focus({ preventScroll: true }));
  }
  return { open, details };
}
