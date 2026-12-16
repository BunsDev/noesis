import { readFileSync } from "node:fs";
import { expect, test } from "@playwright/test";
import { Ledger, verify } from "noesis-local";
import { studio } from "../studio.ts";

for (const width of [1440, 390]) {
  test(`39 complete workbench at ${width}px`, async ({ page }, info) => {
    const { origin, path, close } = await studio("release");
    const errors: string[] = [];
    page.on("pageerror", (err) => errors.push(err.message));
    page.on("console", (m) => {
      if (m.type() === "error" && !m.text().includes("400 (Bad Request)")) errors.push(m.text());
    });
    const btn = (name: string | RegExp) =>
      page.getByRole("button", { name, exact: typeof name === "string" });
    const tab = (name: string) => btn(name).click();
    const nav = async () => {
      if (width < 1010) await tab("Toggle navigation");
    };
    const screenshot = async (name: string) => {
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(width);
      await page.screenshot({ path: info.outputPath(`${name}.png`), fullPage: true });
    };
    const db = new Ledger(path);
    try {
      await page.setViewportSize({ width, height: 960 });
      await page.goto(origin);
      await expect(btn("Allow & run")).toBeEnabled();
      expect(db.list()).toHaveLength(0);
      await screenshot("draft");
      await tab("Quick guide");
      await expect(page.getByRole("dialog")).toBeVisible();
      await page.keyboard.press("Escape");
      const editor = page.getByRole("textbox", { name: "Program" });
      const source = await editor.inputValue();
      await editor.fill(source.replace("sandbox wasm", "sandbox host"));
      await expect(page.getByRole("alert")).toContainText("Expected wasm");
      await expect(btn("Allow & run")).toBeDisabled();
      await page.getByRole("alert").getByRole("button").click();
      await expect(editor).toBeFocused();
      const choose = page.waitForEvent("filechooser");
      await tab("Open file");
      await (await choose).setFiles("examples/patch.noe");
      await expect(btn("Allow & run")).toBeEnabled();
      const save = page.waitForEvent("download");
      await tab("Save file");
      expect(readFileSync(await (await save).path(), "utf8")).toBe(source);
      await tab("Evidence");
      const evidence = page.getByRole("textbox", { name: "Evidence" });
      await evidence.fill("{");
      await expect(page.getByRole("alert")).toContainText("valid JSON");
      await evidence.fill('{"revision":"test","facts":{}}');
      await expect(page.getByRole("alert")).toContainText("Missing input total");
      await page.locator("input[type=file]").setInputFiles("examples/patch.json");
      await expect(btn("Allow & run")).toBeEnabled();
      await btn("Allow & run").press("Enter");
      await expect(btn("Fork evidence")).toBeVisible();
      await expect(editor).not.toBeEditable();
      expect(db.list()[0].status).toBe("passed");
      await tab("Trace");
      await expect(page.getByText("0 imports")).toBeVisible();
      await expect(page.getByText("matched")).toBeVisible();
      await page.getByText("Receipt JSON").click();
      await screenshot("trace");
      const exp = page.waitForEvent("download");
      await tab("Export JSON");
      expect(verify(JSON.parse(readFileSync(await (await exp).path(), "utf8"))).verified).toBe(true);
      await tab("Fork evidence");
      await expect(evidence).toBeEditable();
      await tab("Program");
      await expect(editor).not.toBeEditable();
      await tab("Evidence");
      await evidence.fill(readFileSync("examples/regression.json", "utf8"));
      await tab("Allow & run");
      await expect(page.getByRole("table")).toBeVisible();
      await expect(page.getByRole("row").filter({ hasText: "status" })).toContainText(/passed.*failed/);
      await expect(page.getByRole("row").filter({ hasText: "complete" })).toContainText(/true.*false/);
      await screenshot("comparison");
      await page.reload();
      await expect(page.getByRole("table")).toBeVisible();
      await btn(/Open parent/).click();
      await expect(page.getByRole("heading", { name: /passed/i })).toBeVisible();
      await tab("Fork evidence");
      await tab("Record denial");
      await expect(page.getByRole("table")).toContainText("denied");
      expect(db.list()[0].status).toBe("denied");
      await nav();
      const search = page.getByRole("searchbox");
      await search.fill("missing-title");
      await expect(page.getByText("No matching runs.")).toBeVisible();
      await search.fill("r09");
      await expect(page.locator("nav button")).toHaveCount(1);
      await page.locator("nav button").click();
      await expect(page.getByRole("table")).toContainText("failed");
      await nav();
      await tab("Research brief");
      await tab("Record denial");
      await expect(page.getByRole("heading", { name: /denied/i })).toBeVisible();
      await nav();
      await tab("Reply continuity");
      await tab("Evidence");
      const empty = JSON.parse(await evidence.inputValue());
      empty.facts.expectedSession = 0;
      await evidence.fill(JSON.stringify(empty));
      await tab("Record abstention");
      await expect(page.getByRole("heading", { name: /skipped/i })).toBeVisible();
      expect(db.list().map((row) => row.status)).toEqual([
        "skipped",
        "denied",
        "denied",
        "failed",
        "passed",
      ]);
      expect(errors).toEqual([]);
    } finally {
      db.close();
      await close();
    }
  });
}

test("recover a lost HTTP response without dispatching twice", async ({ page }) => {
  const { origin, path, close } = await studio("release");
  const db = new Ledger(path);
  try {
    await page.goto(origin);
    // Keep the route for the whole test. Playwright turns interception off when a
    // `times` limit is reached, which can lose the history request that follows.
    let sent = 0;
    await page.route("**/api/run", async (route) => {
      sent++;
      const result = await route.fetch();
      expect(result.status()).toBe(200);
      await route.abort("failed");
    });
    await page.getByRole("button", { name: "Allow & run" }).click();
    await expect(page.getByRole("alert")).toContainText("Check history for");
    await page.locator("nav button").click();
    await expect(page.getByRole("heading", { name: /passed/i })).toBeVisible();
    expect(sent).toBe(1);
    expect(db.list()).toHaveLength(1);
    expect(verify(db.get(db.list()[0].id)).verified).toBe(true);
  } finally {
    db.close();
    await close();
  }
});

test("pending history stays unresolved and historical model forks use rules", async ({ page }) => {
  const { origin, path, close } = await studio("release");
  const db = new Ledger(path);
  try {
    const fixtures = JSON.parse(readFileSync("fixtures/legacy.json", "utf8"));
    const { attemptHash, receiptHash, receipt, ...attempt } = fixtures.records[0];
    db.begin(attempt);
    const model = fixtures.records[6];
    db.run({
      source: model.source,
      evidence: model.evidence,
      id: "history-model",
      suggestion: { ...model.proposal, sourceHash: model.sourceHash, evidenceHash: model.evidenceHash },
    });
    await page.goto(origin);
    const click = (name: string) => page.getByRole("button", { name, exact: true }).click();
    await page.locator("nav button[title=patch]").click();
    await expect(page.getByRole("heading", { name: /unknown/i })).toBeVisible();
    await expect(page.getByRole("button", { name: "Fork evidence" })).toHaveCount(0);
    await click("Trace");
    await expect(page.getByText("unresolved", { exact: true })).toBeVisible();
    await page.locator("nav button[title=history-model]").click();
    await expect(page.getByRole("heading", { name: /skipped/i })).toBeVisible();
    await click("Trace");
    await expect(page.getByText("ollama:test")).toBeVisible();
    await click("Fork evidence");
    await click("Record denial");
    await expect(page.getByRole("table")).toContainText("denied");
    const fork = db.get(db.list()[0].id);
    expect(fork?.proposal.by).toBe("rule");
    expect(fork?.granted).toBe(false);
  } finally {
    db.close();
    await close();
  }
});
