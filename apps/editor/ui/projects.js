import { bundleView } from "./projects.bundle.js";
import { historyView } from "./projects.history.js";
import { projectFiles } from "./project-files.js";
import { showTrace } from "./analysis.js";

const json = (value) => JSON.stringify(value, null, 2);
function el(tag, cls, ...contents) {
  const item = document.createElement(tag);
  if (cls) item.className = cls;
  item.append(...contents.filter((x) => x !== null && x !== undefined));
  return item;
}
const line = (...parts) => el("div", "pj-line", ...parts);
const stack = (...parts) => el("div", "pj-stack", ...parts);
const note = (text) => el("p", "", text);
const title = (text) => el("h3", "", text);
const strong = (text) => el("strong", "", text);
function reveal(label, data) {
  return el(
    "details",
    "",
    el("summary", "", label),
    el("pre", "", typeof data === "string" ? data : json(data)),
  );
}
function btn(text, action, cls) {
  const item = el("button", cls, text);
  item.type = "button";
  item.onclick = action;
  return item;
}
function input(label, value, update, cls = "") {
  const item = el(cls.includes("code") ? "textarea" : "input", cls);
  item.value = value ?? "";
  item.spellcheck = false;
  item.autocapitalize = "off";
  item.setAttribute("aria-label", label);
  item.placeholder = label;
  item.oninput = () => update(item.value);
  return item;
}
function select(label, choices, value, update) {
  const item = el("select", "", ...choices.map(([v, name]) => new Option(name, v)));
  item.setAttribute("aria-label", label);
  item.value = value;
  item.onchange = () => update(item.value);
  return item;
}
function message(error) {
  return (
    (error.message ?? String(error)) +
    (error.line ? " · Line " + error.line + ", column " + error.column : "")
  );
}
function parse(text, label) {
  try {
    return JSON.parse(text);
  } catch {
    throw Error("Enter valid JSON for " + label + ".");
  }
}
function id(name) {
  return name + " · " + new Date().toLocaleString() + " · " + crypto.randomUUID();
}
const stem = (name) => name.replace(/[^a-zA-Z0-9_-]/g, "-").slice(0, 48) || "decision";
const statusClass = (state) => (["passed", "proved"].includes(state) ? "pj-ok" : "pj-alert");
const outcomes = ["passed", "failed", "skipped"];
const directions = {
  widened: "Wider acceptance",
  narrowed: "Narrower acceptance",
  both: "Changed in both directions",
  equivalent: "Equivalent acceptance",
};

const drawHistory = historyView({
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
});

export function createProjects(call, download) {
  const files = projectFiles(call, download);
  const root = el("dialog", "projects");
  if (!download) root.classList.add("pj-native");
  root.setAttribute("aria-label", "Decision projects");
  document.body.append(root);
  const bar = el("div", "pj-bar"),
    body = el("div", "pj-body"),
    alert = el("div", "pj-message");
  const explorer = el("div", "pj-explorer"),
    center = el("div", "pj-editor"),
    panel = el("div", "pj-review");
  const badge = el("span", "pj-status"),
    saved = el("span", "pj-saved");
  alert.setAttribute("role", "status");
  badge.setAttribute("role", "status");
  root.append(bar, alert, body);
  let state,
    program,
    seed,
    page = "Review",
    report,
    tests,
    sample,
    explanation,
    selected;
  let revision = 0,
    operation = 0,
    edits = 0,
    timer,
    later,
    backupTimer,
    historyTimer,
    comparison,
    historyError,
    historySeq = 0,
    pending = false,
    backupFailed = false;
  let reviewError = "",
    testError = "",
    busyText = "";
  const notify = (text) => {
    alert.textContent = text;
  };
  const error = (e) => notify(message(e));
  const active = () => root.open && !!state;
  const rowFor = (suite) => suite?.programs.find((p) => p.name === program.name);
  const close = btn("Back to drafts", () => root.close());
  const home = btn("Library", () => library());
  const bundles = bundleView({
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
    message,
    save: (name, data) => files.export(stem(name) + ".independent.json", data),
  });
  function backup() {
    clearTimeout(backupTimer);
    if (!state?.dirty) return;
    const current = state;
    return files
      .backup(current)
      .then(() => {
        if (current === state) backupFailed = false;
      })
      .catch(() => {
        backupFailed = true;
        notify("Recovery storage unavailable. Keep this window open and save a separate copy.");
      });
  }
  function changed(project = true) {
    edits++;
    state.dirty = true;
    saved.textContent = "Unsaved";
    clearTimeout(backupTimer);
    backupTimer = setTimeout(backup, 180);
    if (project) {
      if (state.edit) state.edit.clean = false;
      notify("");
      refresh();
    }
  }
  async function guarded(task) {
    if (pending) return;
    pending = true;
    // The message area stays live for announcements, so withdraw any open
    // prompt. Confirming one mid-task would edit the project being written.
    if (alert.childElementCount) notify("");
    root.setAttribute("aria-busy", "true");
    bar.inert = body.inert = true;
    try {
      await task();
    } catch (e) {
      error(e);
    } finally {
      bar.inert = body.inert = false;
      root.removeAttribute("aria-busy");
      pending = false;
    }
  }
  root.oncancel = (event) => {
    if (pending) event.preventDefault();
  };
  root.onclose = () => {
    backup();
    invalidate();
  };
  root.onkeydown = (event) => {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
      event.preventDefault();
      if (active() && !pending) save();
    }
  };
  window.addEventListener("pagehide", backup);
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) backup();
  });
  async function leave() {
    if (state?.dirty) await backup();
    if (backupFailed && state?.dirty) throw Error("Can't recover this unsaved draft. Save first.");
    state = undefined;
    invalidate();
  }
  // A lane has one running request. Keep only the newest pending edit, even
  // when the native host cannot abort the running task.
  const jobs = new Map();
  const lanes = new Map();
  function schedule(lane, op, args) {
    jobs.get(lane)?.abort();
    const controller = new AbortController();
    jobs.set(lane, controller);
    const task = (lanes.get(lane) ?? Promise.resolve()).then(() => {
      controller.signal.throwIfAborted();
      return call(op, args, controller.signal);
    });
    lanes.set(
      lane,
      task.then(
        () => {},
        () => {},
      ),
    );
    return task;
  }
  function invalidate() {
    for (const controller of jobs.values()) controller.abort();
    revision++;
    historySeq++;
    clearTimeout(historyTimer);
    comparison = historyError = undefined;
    operation++;
    clearTimeout(timer);
    clearTimeout(later);
  }
  async function library() {
    return guarded(async () => {
      await leave();
      notify("");
      body.className = "pj-library";
      bar.replaceChildren(strong("Noesis  /  Projects"), close);
      const name = input("Project name", "My decisions", () => {});
      const create = btn(
        "Create project",
        () =>
          guarded(async () => {
            const source = seed || (await call("projectExample")).programs[0].source;
            if (!name.value.trim()) throw Error("Name the project to start.");
            start({
              name: name.value.trim(),
              version: 1,
              programs: [{ name: "Decision", source, cases: [] }],
            });
          }),
        "pj-primary",
      );
      const importer = el("input");
      importer.type = "file";
      importer.accept = ".json";
      importer.hidden = true;
      let asBundle = false;
      function pick(bundle) {
        asBundle = bundle;
        importer.click();
      }
      importer.onchange = () =>
        guarded(async () => {
          const picked = importer.files[0];
          importer.value = "";
          if (!picked) return;
          if (asBundle || picked.name.endsWith(".noesis-bundle.json")) {
            if (picked.size > 96 * 1024 * 1024) throw Error("Choose a bundle up to 96 MiB.");
            const text = new TextDecoder("utf-8", { fatal: true }).decode(await picked.arrayBuffer());
            return bundles.open(text);
          }
          if (picked.size > 33554432) throw Error("Choose a project up to 32 MiB.");
          const text = new TextDecoder("utf-8", { fatal: true }).decode(await picked.arrayBuffer());
          const { project } = await call("referenceInspect", { text });
          start(project);
        });
      const list = stack(title("Saved projects")),
        drafts = stack();
      const intro = stack(
        el("h2", "", "Decision projects"),
        note(
          "Keep rules, invariants and regression tests together. Project tests are hypothetical and never record decisions.",
        ),
        line(name, create),
        note(
          seed
            ? "Start with the program in your current draft."
            : "Start from the patch review program.",
        ),
        line(
          btn("Open example", () => guarded(async () => start(await call("projectExample")))),
          btn("Import JSON", () => pick(false)),
          importer,
        ),
        note(
          "Try Decision lab. Change passed == total to passed >= total and inspect the first regression.",
        ),
        title("Review earlier protections"),
        note("Both programs pass today. Find the deleted test and the weakened reply policy."),
        btn(
          "Compare examples",
          () =>
            guarded(async () => {
              const { previous, project } = await call("historyExample", {});
              start(project, { previous });
            }),
          "pj-primary",
        ),
      );
      body.replaceChildren(note("Opening project library…"));
      const examples = [
        ["Impossible count", "patch"],
        ["Withdrawn reply", "reply"],
        ["Tightening", "tightening"],
        ["Inconsistent report", "inconsistent"],
      ];
      const review = stack(
        title("Independent review"),
        strong("Check someone else’s conclusions"),
        note("Open a portable bundle to inspect the rules and replay the evidence locally."),
        btn("Open bundle", () => pick(true), "pj-primary"),
        btn("My references", browseReferences),
        title("Try a bundle"),
        line(
          ...examples.map(([label, name]) =>
            btn(label, () => guarded(async () => bundles.open(await call("bundleExample", { name })))),
          ),
        ),
      );
      review.classList.add("pj-card");
      const content = stack(review, drafts, list);
      try {
        const ids = await files.drafts();
        if (ids.length) drafts.append(title("Unsaved drafts"));
        for (const key of ids)
          drafts.append(
            line(
              btn("Recover " + key.slice(0, -30), () =>
                guarded(async () => {
                  const savedState = await files.recover(key);
                  start(savedState.project, savedState);
                  notify(
                    "Recovered into a new draft. The original recovery copy stays in the library until discarded.",
                  );
                }),
              ),
              btn("Discard", () =>
                confirmAction("Discard this recovery copy?", async () => {
                  await files.forget(key);
                  library();
                }),
              ),
            ),
          );
      } catch {
        notify("Local recovery storage unavailable. Save a file before leaving.");
      }
      body.replaceChildren(intro, content);
      const { directory, files: names, bundles: received } = await files.list();
      if (received?.length) {
        review.append(title("Received bundles"));
        for (const file of received)
          review.append(
            btn(
              file,
              () => guarded(async () => bundles.open(await call("projectBundleOpen", { file }))),
              "pj-entry",
            ),
          );
      }
      list.append(note(directory));
      if (!names.length) list.append(note("Save a project to see it here."));
      for (const file of names) list.append(btn(file, () => openFile(file), "pj-entry"));
    });
  }
  function confirmAction(prompt, yes) {
    const target = program,
      epoch = revision;
    const area = line(
      strong(prompt),
      btn(
        "Confirm",
        () => {
          area.remove();
          if (target !== program || epoch !== revision) return;
          Promise.resolve(yes()).catch(error);
        },
        "pj-primary",
      ),
      btn("Cancel", () => area.remove()),
    );
    alert.replaceChildren(area);
    area.querySelector("button").focus();
  }
  function openFile(file) {
    return guarded(async () => {
      const loaded = await files.open(file);
      await call("projectValidate", { project: loaded.project });
      await leave();
      start(loaded.project, { ...loaded, dirty: false });
    });
  }
  function start(project, prior = {}) {
    invalidate();
    // A recovery copy can be opened by several windows. Each must write and clear
    // only its own backup, leaving the original until explicitly discarded.
    state = { index: 0, dirty: true, ...prior, project, id: id(project.name) };
    program = project.programs[state.index];
    page = state.previous ? "History" : "Review";
    selected = 0;
    body.className = "pj-body";
    body.replaceChildren(explorer, center, panel);
    notify("");
    if (state.dirty) backup();
    render();
    refresh();
  }
  function save(as = false) {
    if (state.edit) {
      notify("Save or cancel the open case first. Its draft is kept in recovery.");
      return;
    }
    const write = (file) =>
      guarded(async () => {
        if (!/^[a-zA-Z0-9_-][a-zA-Z0-9_. -]{0,79}\.noesis\.json$/.test(file))
          throw Error("Use a file name of 1–80 letters, numbers, spaces, dots, _ or -.");
        const request = { project: state.project, file };
        if (!as && state.file) request.revision = state.revision;
        const written = edits;
        const result = await files.save(request);
        state.file = result.file;
        state.revision = result.revision;
        if (edits !== written) {
          renderBar();
          notify("Saved " + result.file + ". Later edits are still unsaved.");
          return;
        }
        state.dirty = false;
        clearTimeout(backupTimer);
        // Clear the recovery copy first. Closing the window once the save is
        // announced must not leave a copy of saved work behind.
        let outcome = "Saved " + result.file;
        try {
          await files.forget(state.id);
        } catch {
          outcome = "Project saved. Recovery copy may still exist.";
        }
        renderBar();
        notify(outcome);
      });
    if (!as && state.file) return write(state.file);
    const name = input("File name", stem(state.project.name) + (as ? "-copy" : ""), () => {});
    const submit = () => write(name.value.trim().replace(/\.noesis\.json$/, "") + ".noesis.json");
    name.onkeydown = (e) => {
      if (e.key === "Enter") submit();
    };
    alert.replaceChildren(
      line(
        name,
        strong(".noesis.json"),
        btn("Save file", submit, "pj-primary"),
        btn("Cancel", () => notify("")),
      ),
    );
    name.select();
  }
  function exportData(review) {
    if (state.edit) {
      notify("Finish the case before exporting.");
      return;
    }
    return guarded(async () => {
      if (!review) await call("projectValidate", { project: state.project });
      notify(
        await files.export(
          stem(state.project.name) + (review ? ".review.json" : ".noesis.json"),
          review ?? state.project,
        ),
      );
    });
  }
  async function previewBundle() {
    if (state.edit) return notify("Finish the case before exporting.");
    const token = revision;
    const pair = comparison;
    const creating = note("Preparing a portable snapshot…");
    alert.replaceChildren(creating);
    const current = () => creating.isConnected && token === revision && active() && !state.edit;
    try {
      const data = await schedule("export", "bundleCreate", {
        project: structuredClone(state.project),
        previous: state.previous,
        acknowledgement: pair?.acknowledged ? pair.comparisonHash : undefined,
      });
      if (!current()) return;
      const save = btn(
        "Save bundle",
        () => {
          if (token !== revision || state.edit || !!pair?.acknowledged !== !!comparison?.acknowledged)
            return notify("Review changed. Export the current bundle again.");
          guarded(async () =>
            notify(await files.export(stem(data.project.name) + ".noesis-bundle.json", data)),
          );
        },
        "pj-primary",
      );
      alert.replaceChildren(
        line(
          strong("Bundle preview · " + data.claim.status),
          note(data.previous ? data.previous.name + " → " + data.project.name : data.project.name),
          save,
          btn("Cancel", () => notify("")),
        ),
        note(
          "Includes full sources, descriptions, policies, baselines, cases, evidence, review decisions and tool versions. Check private data before sharing.",
        ),
        bundles.details("Inspect exact contents", data),
      );
      save.focus();
    } catch (e) {
      if (current()) error(e);
    }
  }
  function pinReference() {
    if (state.edit) return notify("Finish the open case first.");
    guarded(async () => {
      const epoch = revision;
      const project = structuredClone(state.project);
      const { projectHash: expected } = await call("projectValidate", { project });
      const decisions = await call("referenceList", {});
      const name = input("Reference name", project.name, update);
      const reason = input("Reason for accepting", "", update);
      const previous = note("");
      const accept = btn("Accept reference", () => {
        if (revision !== epoch || state.edit) return notify("The draft changed. Inspect it again.");
        const request = { project, expected, prior: prior()?.id ?? 0, name: name.value, reason: reason.value };
        guarded(async () => {
          const result = await call("referenceAccept", request);
          notify("Reference saved · " + result.name + " · revision " + result.id + " · " + result.hash);
        });
      }, "pj-primary");
      function prior() {
        return decisions.find((row) => row.name === name.value);
      }
      function update() {
        const old = prior();
        previous.textContent = old
          ? "Replaces revision " + old.id + " · " + old.hash + ". Earlier decisions remain available."
          : "New local reference. Confirm that you independently trust these requirements.";
        accept.textContent = old ? "Replace reference" : "Accept reference";
        accept.disabled = !name.value.trim() || !reason.value.trim();
      }
      update();
      alert.replaceChildren(stack(
        line(strong("Pin a complete snapshot"), name, reason, accept, btn("Cancel", () => notify(""))),
        previous, el("code", "", expected),
        bundles.details("Inspect rules, evidence and expectations", project),
      ));
      name.focus();
    });
  }
  function browseReferences() {
    guarded(async () => {
      const decisions = await call("referenceList", {});
      const panel = stack(title("My references"), note("Local decisions, newest first. Open a project and choose Pin reference to accept a snapshot."));
      for (const row of decisions) {
        const read = () => call("referenceExport", {id: row.id, expected: row.hash});
        panel.append(stack(
          strong(row.name + " · revision " + row.id + (row.prior ? " replaces " + row.prior : "")),
          note(row.reason + " · " + row.created + " UTC"),
          el("code", "", row.hash),
          line(
            btn("Open copy", () => guarded(async () => start(await read()))),
            btn("Export reference", () => guarded(async () => notify(await files.export("reference-" + row.id + ".noesis.json", await read())))),
          ),
        ));
      }
      body.className = "pj-library";
      bar.replaceChildren(home, close);
      body.replaceChildren(panel);
    });
  }
  function renderBar() {
    saved.textContent = state.dirty ? "Unsaved" : state.file;
    bar.replaceChildren(
      home,
      saved,
      badge,
      btn("Save project", () => save(), "pj-primary"),
      btn("Save as", () => save(true)),
      state.file
        ? btn("Reload", () =>
            confirmAction("Reopen saved file? Unsaved edits stay in recovery.", () =>
              openFile(state.file),
            ),
          )
        : nullNode(),
      btn("Export JSON", () => exportData()),
      btn("Export bundle", previewBundle),
      btn("Pin reference", pinReference),
      close,
    );
  }
  function nullNode() {
    return document.createTextNode("");
  }
  function render() {
    renderBar();
    renderExplorer();
    if (state.edit) editCase();
    else renderProgram();
    renderPanel();
  }
  function renderExplorer() {
    const project = state.project;
    const details = [
      input("Project name", project.name, (v) => {
        project.name = v;
        changed();
      }),
      input("Description", project.description, (v) => {
        project.description = v;
        changed();
      }),
    ];
    // A historical capture is bound to the whole snapshot, so renaming the
    // project while its case form is open would make that case unsavable.
    for (const field of details) field.disabled = Boolean(state.edit);
    explorer.replaceChildren(title("Project"), ...details, title("Programs"));
    project.programs.forEach((p, i) => {
      const choice = btn(
        p.name || "Untitled",
        () => {
          if (state.edit) {
            notify("Finish editing the case first.");
            return;
          }
          notify("");
          state.index = i;
          program = p;
          selected = 0;
          if (page !== "History" && !state.previous) page = "Review";
          sample = explanation = undefined;
          operation++;
          busyText = "";
          render();
          panel.scrollTop = 0;
        },
        "pj-entry pj-program",
      );
      choice.setAttribute("aria-current", String(p === program));
      explorer.append(choice);
    });
    explorer.append(
      btn("+ Program", () => {
        if (state.edit) {
          notify("Finish editing the case first.");
          return;
        }
        if (project.programs.length >= 32) {
          notify("Up to 32 programs per project.");
          return;
        }
        program = {
          name: "Decision " + (project.programs.length + 1),
          source: seed || program.source,
          cases: [],
        };
        state.index = project.programs.push(program) - 1;
        page = "Review";
        selected = 0;
        changed();
        render();
      }),
      title("Regression tests"),
      strong(program.cases.length + (program.cases.length === 1 ? " case" : " cases")),
      btn("New case", () => beginCase({}, "manual")),
      btn("Run program", () => runTests(program.name)),
      btn("Run suite", () => {
        page = "Tests";
        runTests();
      }),
      note("Hypothetical only. No grants or receipts."),
    );
    if (program.cases.length) {
      const matches = stack();
      function find(value) {
        const query = value.toLowerCase();
        matches.replaceChildren();
        for (const [i, c] of program.cases.entries()) {
          if (c.name.toLowerCase().includes(query))
            matches.append(btn(c.name, () => beginCase(c, "manual", i), "pj-entry"));
          if (matches.childElementCount === 8) break;
        }
      }
      explorer.append(input("Find a case", "", find), matches);
      find("");
    }
  }
  function renderProgram() {
    const rename = input("Program name", program.name, (v) => {
      program.name = v;
      // Rebuilding the explorer on blur would swallow the click that caused it.
      const entry = explorer.querySelectorAll(".pj-program")[state.index];
      if (entry) entry.textContent = v || "Untitled";
      changed();
    });
    const source = input(
      "Program source",
      program.source,
      (v) => {
        program.source = v;
        changed();
      },
      "pj-code",
    );
    const pin = () => {
      program.baseline = program.source;
      changed();
      renderProgram();
    };
    const header = line(
      rename,
      btn(program.baseline !== undefined ? "Replace baseline" : "Pin baseline", () =>
        program.baseline === undefined
          ? pin()
          : confirmAction("Replace the pinned baseline with this source?", pin),
      ),
    );
    center.replaceChildren(header, source);
    if (program.baseline !== undefined) {
      center.append(
        reveal("Pinned baseline", program.baseline),
        btn("Remove baseline", () =>
          confirmAction("Remove the pinned source?", () => {
            delete program.baseline;
            changed();
            renderProgram();
          }),
        ),
      );
    }
    center.append(
      title("Analysis policy"),
      note("Assumptions limit the domain. Invariants must hold for every passing report."),
    );
    for (const [key, kind, example] of [
      ["assumptions", "assumption", "passed <= total"],
      ["invariants", "invariant", "not withdrawn"],
    ]) {
      const list = program.policy?.[key] || [];
      const add = btn("Add " + kind, () => {
        program.policy ??= { version: 1 };
        program.policy[key] = list;
        list.push({ name: "", rule: "" });
        changed();
        renderProgram();
        Array.from(center.querySelectorAll('[aria-label="' + kind + ' name"]'))
          .at(-1)
          .focus();
      });
      center.append(add);
      list.forEach((r, i) => {
        const rule = input(kind + " rule", r.rule, (v) => {
          r.rule = v;
          changed();
        });
        rule.placeholder = example;
        center.append(
          line(
            input(kind + " name", r.name, (v) => {
              r.name = v;
              changed();
            }),
            rule,
            btn("Remove", () => {
              list.splice(i, 1);
              changed();
              renderProgram();
            }),
          ),
        );
      });
    }
    if (state.project.programs.length > 1)
      center.append(
        btn("Delete program", () =>
          confirmAction("Remove this program and all its cases?", () => {
            state.project.programs.splice(state.index, 1);
            state.index = 0;
            program = state.project.programs[0];
            changed();
            render();
          }),
        ),
      );
  }
  function refresh() {
    invalidate();
    tests = report = sample = explanation = undefined;
    testError = reviewError = busyText = "";
    renderPanel();
    timer = setTimeout(() => runTests(), 250);
    later = setTimeout(() => {
      if (!state.previous || page === "Review") review();
    }, 850);
    if (state.previous) historyTimer = setTimeout(() => compare(), 950);
  }
  let testSeq = 0,
    reviewSeq = 0,
    reviewing;
  async function runTests(name, filter) {
    clearTimeout(timer);
    const request = ++testSeq,
      epoch = revision;
    if (name !== undefined) page = "Tests";
    tests = undefined;
    testError = "";
    if (page !== "History" || name !== undefined) renderPanel();
    try {
      const data = await schedule("tests", "projectTest", {
        project: state.project,
        program: name,
        filter,
      });
      if (request === testSeq && epoch === revision) tests = data;
    } catch (e) {
      if (request === testSeq && epoch === revision) testError = message(e);
    }
    if (request === testSeq && epoch === revision && page !== "History") renderPanel();
  }
  async function review() {
    clearTimeout(later);
    const request = ++reviewSeq,
      epoch = revision;
    reviewing = epoch;
    report = undefined;
    reviewError = "";
    if (page !== "History") renderPanel();
    try {
      const data = await schedule("review", "projectReview", { project: state.project });
      if (request === reviewSeq && epoch === revision) report = data;
    } catch (e) {
      if (request === reviewSeq && epoch === revision) reviewError = message(e);
    }
    if (request === reviewSeq && epoch === revision) {
      reviewing = undefined;
      if (page !== "History") renderPanel();
    }
  }
  async function compare(acknowledgement) {
    clearTimeout(historyTimer);
    const token = ++historySeq;
    comparison = historyError = undefined;
    renderPanel();
    try {
      const data = await schedule("history", "historicalReview", {
        previous: state.previous,
        project: state.project,
        acknowledgement,
      });
      if (token === historySeq) comparison = data;
    } catch (e) {
      if (token === historySeq) historyError = message(e);
    }
    if (token === historySeq) renderPanel();
  }
  function pickEarlier(load) {
    return guarded(async () => {
      const previous = await load();
      await call("projectValidate", { project: previous });
      state.previous = previous;
      if (state.dirty) backup();
      notify("");
      compare();
    });
  }
  function showHistory() {
    const previous = state.previous;
    if (!previous) {
      panel.append(
        title("Compare project revisions"),
        note(
          "Choose a trusted earlier project. Replay its cases and properties against your current draft, even if its tests pass.",
        ),
      );
      const picker = el("input");
      picker.type = "file";
      picker.hidden = true;
      picker.accept = ".json";
      picker.setAttribute("aria-label", "Earlier project");
      picker.onchange = () => {
        const file = picker.files[0];
        if (file)
          pickEarlier(async () => {
            if (file.size > 33554432) throw Error("Choose a project up to 32 MiB.");
            return parse(await file.text(), "the earlier project");
          });
      };
      const savedList = stack();
      const loadSaved = () =>
        guarded(async () => {
          const names = (await files.list()).files;
          savedList.replaceChildren(
            note(names.length ? "Choose an earlier file" : "No saved projects yet."),
          );
          for (const file of names)
            savedList.append(
              btn(file, () => pickEarlier(async () => (await files.open(file)).project), "pj-entry"),
            );
        });
      panel.append(
        btn("Import earlier", () => picker.click(), "pj-primary"),
        picker,
        btn("From library", loadSaved),
        btn("Use Decision lab", () => pickEarlier(() => call("projectExample"))),
        savedList,
      );
      return;
    }
    panel.append(
      line(
        strong("Earlier · " + previous.name),
        btn("Change snapshot", () => {
          delete state.previous;
          if (state.dirty) backup();
          refresh();
        }),
      ),
    );
    if (!comparison) {
      panel.append(note(historyError || "Comparing earlier protections…"));
      if (historyError) panel.append(btn("Retry comparison", () => compare()));
      return;
    }
    const earlier = previous.programs.find((p) => p.name === program.name);
    const pair = comparison;
    drawHistory(panel, pair, state, {
      review: () => switchTab("Review"),
      capture: (t) => beginCase({ evidence: t.evidence }, "historical"),
      select: (name) => {
        state.index = state.project.programs.findIndex((p) => p.name === name);
        program = state.project.programs[state.index];
        selected = 0;
        sample = explanation = undefined;
        busyText = "";
        operation++;
        render();
        panel.scrollTop = 0;
      },
      export: () =>
        guarded(async () =>
          notify(await files.export(stem(state.project.name) + ".history.json", pair)),
        ),
      acknowledge: () =>
        confirmAction("Acknowledge all reviewed changes for these exact snapshots?", () => {
          if (pair === comparison && !state.edit) compare(pair.comparisonHash);
        }),
      restore: () =>
        confirmAction(
          "Replace this program, its policy, baseline and earlier cases from the snapshot? New cases stay in the draft.",
          () => {
            if (pair !== comparison || state.edit) return;
            const names = new Set(earlier.cases.map((c) => c.name));
            const restored = structuredClone(earlier);
            restored.cases.push(...program.cases.filter((c) => !names.has(c.name)));
            state.project.programs[state.index] = restored;
            selected = 0;
            replaceProject(state.project);
            panel.scrollTop = 0;
            notify("Restored " + restored.name + " in this draft. Review before saving.");
          },
        ),
    });
  }
  function switchTab(tab) {
    page = tab;
    if (page === "Review" && !report && !reviewError && reviewing !== revision) review();
    else renderPanel();
    panel.scrollTop = 0;
    panel.querySelector('[aria-pressed="true"]')?.focus({ preventScroll: true });
  }
  function renderPanel() {
    if (!active()) return;
    if (state.edit) {
      badge.className = "pj-status";
      badge.textContent = "Case draft · untested";
      panel.replaceChildren(
        title("Case in progress"),
        note("Save the case to refresh verification. Project files stay unchanged until Save project."),
        reveal("Program", program.source),
      );
      return;
    }
    const entry = rowFor(report);
    const stateText = report?.status ?? (reviewError ? "invalid" : "checking…");
    badge.className = "pj-status " + statusClass(stateText);
    badge.textContent = "Project · " + stateText;
    if (state.previous) {
      const historyStatus = comparison?.status ?? (historyError ? "invalid" : "checking…");
      badge.className = "pj-status " + statusClass(historyStatus);
      badge.textContent = "History · " + historyStatus;
    }
    const controls = line();
    controls.classList.add("pj-history-tabs");
    for (const tab of ["Review", "Tests", "Discover", "History"]) {
      const b = btn(tab, () => switchTab(tab));
      b.setAttribute("aria-pressed", String(tab === page));
      controls.append(b);
    }
    panel.replaceChildren(controls);
    if (page === "History") {
      showHistory();
      return;
    }
    if (page === "Discover") {
      discover();
      return;
    }
    const data = page === "Tests" ? tests : report;
    const summary = page === "Tests" ? tests : (report ?? tests);
    if (summary)
      panel.append(
        line(
          strong(summary.total + " tested"),
          el("span", summary.failed ? "pj-alert" : "pj-ok", summary.failed + " failed"),
          summary.elapsedUs !== undefined ? note(summary.elapsedUs + " µs") : null,
        ),
      );
    if (page === "Tests") {
      panel.append(line(btn("Test all programs", () => runTests())));
      if (testError) panel.append(note(testError));
      else if (!data) panel.append(note("Running tests…"));
      else for (const p of data.programs) showCases(p);
      return;
    }
    panel.append(
      line(
        btn("Verify changes", review),
        report ? btn("Export report", () => exportData(report)) : null,
      ),
    );
    if (!entry) {
      panel.append(note(reviewError || "Previous results cleared. Checking this project…"));
      if (rowFor(tests)) showCases(rowFor(tests));
      return;
    }
    panel.append(title(entry.name + " · " + entry.status));
    const a = entry.analysis;
    if (a.status !== "complete")
      panel.append(el("p", "pj-alert", a.status + " · " + (a.reason || "No conclusion")));
    else {
      panel.append(
        strong(directions[a.comparison] || "No pinned baseline"),
        note(a.reachable ? "Passing is reachable." : "No admissible report can pass."),
      );
      for (const rule of a.invariants)
        panel.append(line(rule.name, el("span", statusClass(rule.status), rule.status)));
      if (entry.newlyRedundant?.length)
        panel.append(note("Newly redundant · " + entry.newlyRedundant.join(", ")));
      if (a.redundant?.length) panel.append(note("Redundant checks · " + a.redundant.join(", ")));
      for (const w of a.witnesses) showWitness(w);
      if (entry.accepted) panel.append(note("Change acknowledged for this exact suite."));
      else if (entry.status === "review")
        panel.append(
          btn("Accept intentional change", () =>
            confirmAction("Acknowledge this exact change? Test expectations stay unchanged.", () =>
              guarded(async () => {
                replaceProject(
                  await call("projectAccept", {
                    project: state.project,
                    program: program.name,
                    changeHash: entry.changeHash,
                  }),
                );
              }),
            ),
          ),
        );
    }
    showCases(entry);
    panel.append(
      reveal("Verification identities", {
        project: report.projectHash,
        source: entry.sourceHash,
        baseline: entry.baselineHash,
        policy: entry.policyHash,
        suite: entry.suiteHash,
        change: entry.changeHash,
      }),
    );
    for (const other of report.programs)
      if (other !== entry) panel.append(note(other.name + " · " + other.status));
  }
  function showCases(p) {
    panel.append(title("Cases · " + p.name));
    if (!p.cases.length) {
      panel.append(note("No cases yet. Use Discover to find coverage gaps."));
      return;
    }
    const list = el("div", "pj-stack");
    const changed = p.cases.filter((c) => !c.passed || (c.before && c.before !== c.actual.outcome));
    const rows = changed.concat(
      p.cases.filter((c) => c.passed && (!c.before || c.before === c.actual.outcome)),
    );
    let offset = 0;
    function draw() {
      list.replaceChildren();
      for (const c of rows.slice(offset, offset + 20)) {
        const item = stack(
          line(
            strong(c.name),
            el("span", c.passed ? "pj-ok" : "pj-alert", c.passed ? "Passed" : "Regression"),
          ),
          note((c.before ? "Baseline " + c.before + " → " : "") + "Actual " + c.actual.outcome),
        );
        for (const d of c.differences)
          item.append(
            el(
              "p",
              "pj-alert",
              "Line " + d.line + " · " + d.field + " expected " + d.expected + ", got " + d.actual,
            ),
          );
        item.append(reveal("Actual values", c.actual));
        if (p.name === program.name) {
          const i = program.cases.findIndex((t) => t.name === c.name);
          if (i >= 0) {
            const t = program.cases[i];
            item.append(
              reveal("Evidence and expectations", t),
              line(
                btn("Edit case", () => beginCase(t, "manual", i)),
                btn("Run case", () => runTests(p.name, c.name)),
                btn("Explain", () => explain(i)),
              ),
            );
          }
        }
        item.classList.add("pj-card");
        list.append(item);
      }
      if (offset > 0)
        list.append(
          btn("Previous cases", () => {
            offset -= 20;
            draw();
          }),
        );
      if (offset + 20 < rows.length)
        list.append(
          btn("Next cases", () => {
            offset += 20;
            draw();
            list.scrollIntoView();
          }),
        );
    }
    draw();
    panel.append(list);
  }
  function showWitness(w) {
    const kind =
      w.kind === "violation"
        ? "Violation · " + w.name
        : w.kind === "widened"
          ? "Newly accepted"
          : "No longer accepted";
    const card = stack(
      strong(kind),
      el(
        "code",
        "",
        Object.entries(w.evidence.facts)
          .map(([k, v]) => k + " = " + v)
          .join("   "),
      ),
      btn("Save as regression", () => beginCase(w, w.kind), "pj-primary"),
    );
    card.classList.add("pj-card");
    const details = el("details", "analysis", el("summary", "", "Inspect decision paths"));
    if (w.baseline) details.append(showTrace("Baseline", w.baseline, w.candidate));
    details.append(showTrace("Candidate", w.candidate, w.baseline));
    card.append(details);
    panel.append(card);
  }
  function replaceProject(project) {
    state.project = project;
    program = project.programs[state.index];
    state.edit = undefined;
    changed();
    render();
  }
  function beginCase(t, kind, index) {
    if (state.edit) {
      notify("Finish the current case first.");
      return;
    }
    const expect = t.expect ?? {};
    state.edit = {
      index,
      kind,
      comparisonHash: kind === "historical" ? comparison.comparisonHash : undefined,
      clean: !state.dirty,
      property: kind === "violation" ? t.name : undefined,
      name: t.expect ? t.name : "",
      outcome: expect.outcome ?? "",
      eligible: expect.eligible?.toString() ?? "",
      evidence: json(t.evidence ?? { revision: "manual", facts: {} }),
      beliefs: json(expect.beliefs ?? {}),
      checks: json(expect.checks ?? {}),
    };
    notify("");
    changed(false);
    renderExplorer();
    renderPanel();
    editCase();
    center.querySelector("input").focus();
  }
  function editCase() {
    const draft = state.edit;
    const old = program.cases[draft.index];
    const update = (key) => (v) => {
      draft[key] = v;
      if (draft.kind === "historical") {
        operation++;
        jobs.get("capture")?.abort();
        notify("");
      }
      changed(false);
    };
    const evidence = input("Case evidence", draft.evidence, update("evidence"), "pj-code pj-short");
    evidence.readOnly = draft.kind !== "manual";
    // Capturing a large pair can take time. Keep the draft editable and
    // discard answers if another edit, file switch or cancellation intervenes.
    const capture = async (task) => {
      const epoch = revision;
      const token = ++operation;
      const before = json(draft);
      const current = () =>
        epoch === revision && token === operation && state?.edit === draft && before === json(draft);
      try {
        await task(current);
      } catch (e) {
        if (current()) error(e);
      }
    };
    const saveCase = () =>
      (draft.kind === "historical" ? capture : guarded)(async (currentCapture) => {
        const project = state.project;
        const name = draft.name.trim();
        const evidence = parse(draft.evidence, "the report");
        const expect = {};
        if (draft.outcome) expect.outcome = draft.outcome;
        if (draft.eligible) expect.eligible = draft.eligible === "true";
        for (const key of ["beliefs", "checks"])
          if (draft[key].trim() !== "{}") expect[key] = parse(draft[key], key);
        if (old || draft.kind === "manual") {
          if (program.cases.some((c, i) => c.name === name && i !== draft.index))
            throw Error("Choose a unique case name.");
          if (!old && project.programs.reduce((count, p) => count + p.cases.length, 0) >= 10000)
            throw Error("Projects support at most 10,000 cases.");
          const item = { name, evidence, expect };
          if (old?.origin && json(old.evidence) === json(evidence)) item.origin = old.origin;
          // A renamed input or check may break multiple cases simultaneously.
          // Validate one repair against the candidate. Tests and file saves
          // always validate the full project, including the rest of the suite.
          await call("projectValidate", {
            project: {
              version: 1,
              name: "Case draft",
              programs: [{ name: program.name, source: program.source, cases: [item] }],
            },
          });
          if (old && program.cases[draft.index] !== old)
            throw Error("This case changed while it was being checked. Open it again.");
          if (old) program.cases[draft.index] = item;
          else program.cases.push(item);
          replaceProject(project);
        } else if (draft.kind === "historical") {
          if (!draft.outcome) throw Error("Choose an intended outcome before saving.");
          notify("Checking capture…");
          const captured = await schedule("capture", "historicalCapture", {
            previous: state.previous,
            project,
            comparisonHash: draft.comparisonHash,
            program: program.name,
            name,
            evidence,
            expect,
          });
          if (!currentCapture()) return;
          replaceProject(captured);
        } else {
          if (!draft.outcome) throw Error("Choose an intended outcome before saving.");
          const current =
            rowFor(report) ?? rowFor(await call("projectTest", { project, program: program.name }));
          replaceProject(
            await call("projectCapture", {
              project,
              program: program.name,
              name,
              evidence,
              expect,
              kind: draft.kind,
              property: draft.property,
              changeHash: current.changeHash,
            }),
          );
        }
        notify("Case saved in this draft. Save project to check the full suite and update the file.");
      });
    center.replaceChildren(
      title(old ? "Edit regression" : "New regression"),
      input("Case name", draft.name, update("name")),
      note("Choose the behavior you intend. A solver example can demonstrate a mistake."),
      line(
        select(
          "Expected outcome",
          [["", "Choose intended outcome"], ...outcomes.map((v) => [v, "Expect " + v])],
          draft.outcome,
          update("outcome"),
        ),
        select(
          "Expected eligibility",
          [
            ["", "Any eligibility"],
            ["true", "Eligible"],
            ["false", "Ineligible"],
          ],
          draft.eligible,
          update("eligible"),
        ),
      ),
      strong("Evidence"),
      evidence,
      line(
        btn("Save case", saveCase, "pj-primary"),
        btn("Cancel case", () => {
          delete state.edit;
          if (draft.clean) {
            // Only the abandoned case form was unsaved.
            state.dirty = false;
            clearTimeout(backupTimer);
            renderBar();
            files.forget(state.id).catch(() => {});
          } else changed(false);
          renderExplorer();
          renderPanel();
          renderProgram();
          notify("");
        }),
      ),
      note("Optional Boolean maps keyed by belief name and check label."),
      strong("Beliefs"),
      input("Expected beliefs", draft.beliefs, update("beliefs"), "pj-code pj-mini"),
      strong("Checks"),
      input("Expected checks", draft.checks, update("checks"), "pj-code pj-mini"),
    );
    if (old?.origin)
      center.append(
        note("Changing evidence removes capture history from this case."),
        reveal("Captured from", old.origin),
      );
    if (old)
      center.append(
        btn("Delete case", () =>
          confirmAction("Delete " + old.name + "?", () => {
            program.cases.splice(draft.index, 1);
            delete state.edit;
            changed();
            render();
          }),
        ),
      );
    center.scrollTop = 0;
  }
  function explain(index) {
    selected = index;
    page = "Discover";
    solve("explain");
  }
  async function solve(op) {
    const token = ++operation;
    busyText = op === "generate" ? "Exploring uncovered behavior…" : "Finding a passing report…";
    sample = explanation = undefined;
    renderPanel();
    try {
      const args = { source: program.source, policy: program.policy };
      if (op === "generate") args.covered = program.cases.map((c) => c.evidence);
      else args.evidence = program.cases[selected].evidence;
      const result = await schedule("discover", op, args);
      if (token !== operation) return;
      busyText = "";
      if (op === "generate") sample = result;
      else explanation = result;
    } catch (e) {
      if (token !== operation) return;
      busyText = message(e);
    }
    renderPanel();
  }
  function discover() {
    panel.append(
      title("Explore gaps"),
      note("Search for new evidence at boundaries, guard transitions and individual check failures."),
      btn("Generate cases", () => solve("generate")),
    );
    if (program.cases.length) {
      const pick = input("Case number", String(selected + 1), (value) => {
        selected = Number(value) - 1;
        lookup.textContent = program.cases[selected]?.name || "Choose a valid case number.";
        operation++;
        explanation = undefined;
        busyText = "";
        output.replaceChildren();
      });
      pick.type = "number";
      pick.min = 1;
      pick.max = program.cases.length;
      const lookup = note(program.cases[selected]?.name);
      panel.append(
        title("What would make it pass?"),
        note("Minimize changed facts first, then numerical distance under the assumptions."),
        line(
          pick,
          btn("Explain case", () => {
            if (program.cases[selected]) explain(selected);
          }),
        ),
        lookup,
      );
    }
    const output = stack(note(busyText));
    panel.append(output);
    if (sample) {
      output.append(note(sample.reason || sample.status + " · " + sample.cases.length + " suggestions"));
      for (const t of sample.cases)
        output.append(
          stack(
            strong(t.goals.join(" · ")),
            note("Observed " + t.outcome),
            el("pre", "", json(t.evidence)),
            btn("Save as regression", () => beginCase(t, "generated")),
          ),
        );
    }
    if (explanation) {
      const e = explanation;
      output.append(
        strong(
          e.status === "minimum"
            ? "Proven minimum"
            : e.status === "alternative"
              ? "Valid alternative · minimality unresolved"
              : e.status,
        ),
        note(e.reason || ""),
        reveal("Original evidence", program.cases[selected].evidence),
      );
      if (e.failed?.length) output.append(note("Failed · " + e.failed.join(", ")));
      if (e.requiredChanges?.length)
        output.append(note("Every passing report must change " + e.requiredChanges.join(", ")));
      for (const c of e.changes ?? []) output.append(strong(c.name + " · " + c.from + " → " + c.to));
      if (e.evidence)
        output.append(
          reveal("Alternative evidence", e.evidence),
          btn("Save as regression", () => beginCase(e, "counterfactual")),
        );
      for (const check of e.checks ?? [])
        output.append(
          note(
            check.label +
              " · " +
              (check.independent ? "can decide independently" : "no independent effect"),
          ),
        );
    }
  }
  return {
    open(source) {
      seed = source;
      root.showModal();
      if (state) {
        render();
        refresh();
      } else library();
    },
    capture(request, witness) {
      root.showModal();
      guarded(async () => {
        await leave();
        const p = { name: "Decision", ...request, cases: [] };
        if (!p.baseline) delete p.baseline;
        start({ version: 1, name: "Captured case", programs: [p] });
        beginCase(witness, witness.kind);
      });
    },
  };
}
