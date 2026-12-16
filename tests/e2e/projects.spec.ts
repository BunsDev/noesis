import { readFileSync } from "node:fs";
import { expect, test } from "@playwright/test";
import { solver } from "../solver.ts";
import { studio } from "../studio.ts";

const profile = process.env.NOESIS_TEST_PROFILE || "release";
const example = () => JSON.parse(readFileSync("examples/decision-lab.noesis.json", "utf8"));

for (const [index, edit, replacement, invariant, width] of [
  [0, "passed == total", "passed >= total", "passed <= total", 1280],
  [1, "hasReply and not withdrawn", "hasReply or not withdrawn", "not withdrawn", 390],
] as const) {
  test(`Projects preserve and detect ${edit} mistakes`, async ({ page }, info) => {
    const { origin, close } = await studio(profile);
    const errors: string[] = [];
    page.on("pageerror", (e) => errors.push(e.message));
    const click = (name: string) =>
      page.getByRole("button", { name, exact: true }).click({ timeout: 8000 });
    const enter = async () => {
      if (width < 1010) await click("Toggle navigation");
      await click("Projects");
      await expect(page.locator("dialog.projects")).not.toHaveAttribute("aria-busy", "true");
    };
    const source = page.getByLabel("Program source");
    const status = page.locator(".pj-status");
    const library = page.locator(".pj-library");
    try {
      await page.setViewportSize({ width, height: 820 });
      await page.goto(origin);
      await expect(page.getByRole("button", { name: "Allow & run" })).toBeEnabled();
      if (index === 1) {
        await click("Toggle navigation");
        await click("Reply continuity");
      }
      await enter();
      await library.getByLabel("Project name").fill("Proof");
      await page.screenshot({ path: info.outputPath("library.png") });
      await click("Create project");
      await click("Pin baseline");
      await click("Add invariant");
      await page.getByLabel("invariant name").fill("No impossible pass");
      await page.getByLabel("invariant rule").fill(invariant);
      const original = await source.inputValue();
      expect(original).toContain(edit);
      await source.fill(original.replace(edit, replacement));
      if (!solver) {
        await expect(status).toContainText("unresolved");
        return;
      }
      const violation = page.locator(".pj-card").filter({ hasText: "Violation · No impossible pass" });
      await violation.getByRole("button", { name: "Save as regression" }).click({ timeout: 15000 });
      await page.getByLabel("Case name").fill("Counterexample");
      await click("Save case");
      await expect(page.locator(".pj-message")).toContainText("Choose an intended outcome");
      await page.getByLabel("Expected outcome").selectOption("failed");
      await click("Save case");
      await expect(page.getByText("Regression", { exact: true })).toBeVisible();
      await expect(status).toContainText("failed");
      await page.screenshot({ path: info.outputPath("mistake.png") });
      await source.fill(original);
      await expect(status).toContainText("checking");
      await expect(status).toContainText("passed");
      await expect(page.getByText("proved", { exact: true })).toBeVisible();
      await click("Save project");
      await page
        .locator("dialog.projects")
        .getByRole("button", { name: "Save file", exact: true })
        .click();
      await expect(page.locator(".pj-message")).toContainText("Saved Proof.noesis.json");
      const wait = page.waitForEvent("download");
      await click("Export JSON");
      const saved = JSON.parse(readFileSync(await (await wait).path(), "utf8"));
      expect(saved.programs[0].cases[0].origin).toMatchObject({
        source: original.replace(edit, replacement),
        kind: "violation",
        property: "No impossible pass",
      });
      expect(saved.programs[0].baseline).toBe(original);
      await page.reload();
      await enter();
      await click("Proof.noesis.json");
      await expect(status).toContainText("passed");
      await page.screenshot({ path: info.outputPath("fixed.png") });
      await source.fill(original.replace(edit, replacement));
      await expect(status).toContainText("failed");
      await expect(page.getByText("Regression", { exact: true })).toBeVisible();
      const waitReport = page.waitForEvent("download");
      await click("Export report");
      const report = JSON.parse(readFileSync(await (await waitReport).path(), "utf8"));
      expect(report.failed).toBe(1);
      await click("Library");
      await page.getByRole("button", { name: /Recover Proof/ }).waitFor();
      await page.reload();
      await enter();
      await page.getByRole("button", { name: /Recover Proof/ }).click();
      await expect(source).toHaveValue(original.replace(edit, replacement));
      await source.fill(original);
      await click("Discover");
      await click("Generate cases");
      await expect(page.getByText(/suggestions/)).toBeVisible();
      await click("Explain case");
      await expect(page.getByText("Proven minimum", { exact: true })).toBeVisible();
      expect(await page.locator("dialog.projects").evaluate((d) => d.scrollWidth <= d.clientWidth)).toBe(
        true,
      );
      expect(errors).toEqual([]);
    } finally {
      await close();
    }
  });
}

test("Project imports, stale reviews and large suites", async ({ page }, info) => {
  const { origin, close } = await studio(profile);
  try {
    await page.goto(origin);
    await page.getByRole("button", { name: "Projects" }).click();
    const upload = page.locator(".pj-library input[type=file]");
    await upload.setInputFiles({
      name: "invalid.json",
      mimeType: "application/json",
      buffer: Buffer.from('{"version":88}'),
    });
    await expect(page.locator(".pj-message")).toContainText(/version/);
    const big = example();
    big.programs.length = 1;
    const p = big.programs[0];
    p.cases = Array.from({ length: 10000 }, (_, i) => ({ ...p.cases[0], name: `Example ${i}` }));
    const t = Date.now();
    await upload.setInputFiles({
      name: "large.noesis.json",
      mimeType: "application/json",
      buffer: Buffer.from(JSON.stringify(big)),
    });
    await expect(page.getByText("10000 tested", { exact: true })).toBeVisible({ timeout: 45000 });
    const first = Date.now();
    const source = page.getByLabel("Program source");
    const ms = await source.evaluate((node: HTMLTextAreaElement) => {
      const start = performance.now();
      node.value += "\n";
      node.dispatchEvent(new Event("input", { bubbles: true }));
      return new Promise<number>((resolve) =>
        requestAnimationFrame(() => requestAnimationFrame(() => resolve(performance.now() - start))),
      );
    });
    console.log(
      "10k upload to first test results (ms)",
      first - t,
      "edit to second animation frame (ms)",
      ms,
    );
    await expect(page.locator(".pj-status")).toContainText("checking");
    await expect(page.locator(".pj-card")).toHaveCount(20, { timeout: 45000 });
    await page.screenshot({ path: info.outputPath("suite.png") });
    await source.fill("invalid");
    await expect(page.locator(".pj-status")).toContainText("invalid");
    await expect(page.locator(".pj-card")).toHaveCount(0);
    await expect(page.getByText("Export report", { exact: true })).toHaveCount(0);
  } finally {
    await close();
  }
});

test("Standalone witnesses start unsaved projects with explicit intent", async ({ page }) => {
  const { origin, close } = await studio(profile);
  try {
    await page.goto(origin);
    const click = (name: string) => page.getByRole("button", { name, exact: true }).click();
    await click("Analyze");
    await click("Pin baseline");
    await page.keyboard.press("Escape");
    const original = example().programs[0].source;
    await page
      .getByLabel("Program", { exact: true })
      .fill(original.replace("passed == total", "passed >= total"));
    await click("Analyze");
    await click("Run analysis");
    if (!solver) {
      await expect(page.getByRole("dialog").getByRole("status")).toContainText("Unresolved");
      return;
    }
    await click("Save as regression");
    const expected = page.getByLabel("Expected outcome");
    await expect(expected).toHaveValue("");
    await expected.selectOption("failed");
    await page.getByLabel("Case name").fill("Standalone proof");
    await click("Save case");
    await expect(page.getByText("Regression", { exact: true })).toBeVisible();
    await page.getByLabel("Program source").fill(original);
    await expect(page.locator(".pj-status")).toContainText("passed");
    await click("Back to drafts");
    await expect(page.getByLabel("Program", { exact: true })).toHaveValue(
      original.replace("passed == total", "passed >= total"),
    );
  } finally {
    await close();
  }
});

test("Example supports scoped tests, intentional changes and competing saves", async ({
  page,
  context,
}) => {
  const { origin, close } = await studio(profile);
  try {
    await page.goto(origin);
    const click = (name: string) =>
      page.locator("dialog.projects").getByRole("button", { name, exact: true }).click();
    await page.getByRole("button", { name: "Projects" }).click();
    await click("Open example");
    await click("Run suite");
    await expect(page.getByText("4 tested", { exact: true })).toBeVisible();
    await click("Run program");
    await expect(page.getByText("2 tested", { exact: true })).toBeVisible();
    await page.getByRole("button", { name: "Run case" }).first().click();
    await expect(page.getByText("1 tested", { exact: true })).toBeVisible();
    await click("Review");
    const src = page.getByLabel("Program source");
    await src.fill((await src.inputValue()).replace("flaky == 0", "flaky <= 1"));
    if (solver) {
      await click("Accept intentional change");
      await click("Confirm");
      await expect(page.getByText("Change acknowledged for this exact suite.")).toBeVisible();
      await expect(page.locator(".pj-status")).toContainText("passed");
    }
    await click("Save project");
    await click("Save file");
    await expect(page.locator(".pj-message")).toContainText("Saved Decision-lab.noesis.json");
    const other = await context.newPage();
    await other.goto(origin);
    await other.getByRole("button", { name: "Projects" }).click();
    await other.getByRole("button", { name: "Decision-lab.noesis.json", exact: true }).click();
    await other.locator(".pj-explorer").getByLabel("Project name").fill("External changes");
    await other.getByRole("button", { name: "Save project" }).click();
    await expect(other.locator(".pj-message")).toContainText("Saved Decision-lab.noesis.json");
    await page.getByLabel("Project name").fill("My copy");
    await click("Save project");
    await expect(page.locator(".pj-message")).toContainText("File changed");
    await click("Reload");
    await click("Confirm");
    await expect(page.getByLabel("Project name")).toHaveValue("External changes");
    await click("Library");
    await expect(page.getByRole("button", { name: /Recover Decision lab/ })).toBeVisible();
  } finally {
    await close();
  }
});

test("Two tabs recovering the same project keep independent drafts and the original", async ({
  page,
  context,
}) => {
  const { origin, close } = await studio(profile);
  try {
    await page.goto(origin);
    await page.getByRole("button", { name: "Projects" }).click();
    const project = page.locator("dialog.projects");
    const click = (name: string) => project.getByRole("button", { name, exact: true }).click();
    await click("Open example");
    await click("Library");
    const recover = project.getByRole("button", { name: /Recover Decision lab/ });
    await expect(recover).toHaveCount(1);
    const original = await recover.innerText();
    const second = await context.newPage();
    await second.goto(origin);
    await second.getByRole("button", { name: "Projects" }).click();
    await second.getByRole("button", { name: original, exact: true }).click();
    await second.locator(".pj-explorer").getByLabel("Project name").fill("Other tab");
    await recover.click();
    await project.locator(".pj-explorer").getByLabel("Project name").fill("Saved tab");
    await click("Save project");
    await click("Save file");
    await expect(page.locator(".pj-message")).toContainText("Saved Saved-tab.noesis.json");
    await second.getByRole("button", { name: "Library", exact: true }).click();
    const copies = second.getByRole("button", { name: /Recover Decision lab/ });
    await expect(copies).toHaveCount(2);
    const other = (await copies.allInnerTexts()).find((label) => label !== original);
    expect(other).toBeDefined();
    await second.getByRole("button", { name: other, exact: true }).click();
    await expect(second.locator(".pj-explorer").getByLabel("Project name")).toHaveValue("Other tab");
    await click("Library");
    await project.getByRole("button", { name: original, exact: true }).click();
    await expect(project.locator(".pj-explorer").getByLabel("Project name")).toHaveValue("Decision lab");
  } finally {
    await close();
  }
});

test("Renamed checks can be repaired one case at a time without saving an invalid suite", async ({
  page,
}) => {
  const { origin, close } = await studio(profile);
  try {
    await page.goto(origin);
    await page.getByRole("button", { name: "Projects" }).click();
    const root = page.locator("dialog.projects");
    const click = (name: string) => root.getByRole("button", { name, exact: true }).click();
    const upload = root.locator("input[type=file]");
    const project = example();
    project.programs.length = 1;
    const p = project.programs[0];
    for (const t of p.cases) t.expect.checks = { "Clean build": true };
    await upload.setInputFiles({
      name: "repair.json",
      mimeType: "application/json",
      buffer: Buffer.from(JSON.stringify(project)),
    });
    const source = root.getByLabel("Program source");
    await source.fill(p.source.replace("Clean build", "Clean environment"));
    await expect(root.locator(".pj-status")).toContainText("invalid");
    await expect(root.getByText(/same source/)).toHaveCount(0);
    for (const [i, t] of p.cases.entries()) {
      await root.locator(".pj-explorer").getByRole("button", { name: t.name, exact: true }).click();
      await root.getByLabel("Expected checks").fill('{"Clean environment":true}');
      await click("Save case");
      await expect(source).toBeVisible();
      if (i === 0) {
        await click("Save project");
        await click("Save file");
        await expect(root.locator(".pj-message")).toContainText("Clean build");
      }
    }
    await click("Save project");
    await click("Save file");
    await expect(root.locator(".pj-message")).toContainText("Saved Decision-lab.noesis.json");
    await expect(root.getByText("0 failed", { exact: true })).toBeVisible();
  } finally {
    await close();
  }
});

test("Open prompts cannot change a project while it is being saved", async ({ page }) => {
  const { origin, close } = await studio(profile);
  const root = page.locator("dialog.projects");
  const click = (name: string) =>
    root.getByRole("button", { name, exact: true }).click({ timeout: 8000 });
  const message = root.locator(".pj-message");
  const saved = root.locator(".pj-saved");
  // Hold validation, which every save waits for, until the test lets go.
  // One route stays for the whole test. A `times` limit would turn interception
  // off while the next request is on its way, which can lose that request.
  let gate = Promise.resolve();
  let release = () => {};
  const hold = () => {
    gate = new Promise<void>((resolve) => {
      release = resolve;
    });
  };
  await page.route("**/api/projectValidate", async (route) => {
    await gate;
    await route.continue();
  });
  try {
    await page.goto(origin);
    await page.getByRole("button", { name: "Projects" }).click();
    await click("Open example");
    await click("Save project");
    await click("Save file");
    await expect(saved).toHaveText("Decision-lab.noesis.json");

    // Looking at a case is not an edit.
    await click("Clean build");
    await click("Cancel case");
    await expect(saved).toHaveText("Decision-lab.noesis.json");

    const source = root.getByLabel("Program source");
    const original = await source.inputValue();
    await source.fill(original.replace("flaky == 0", "flaky <= 1"));
    await expect(saved).toHaveText("Unsaved");
    await click("Replace baseline");
    await expect(message.getByRole("button", { name: "Confirm" })).toBeVisible();
    hold();
    await click("Save project");
    await expect(root).toHaveAttribute("aria-busy", "true");
    await expect(message.getByRole("button")).toHaveCount(0);
    release();
    await expect(message).toContainText("Saved Decision-lab.noesis.json");
    await expect(root.locator("details").filter({ hasText: "Pinned baseline" })).not.toContainText(
      "flaky <= 1",
    );

    await click("Clean build");
    await click("Delete case");
    await expect(message.getByRole("button", { name: "Confirm" })).toBeVisible();
    hold();
    await click("Save case");
    await expect(root).toHaveAttribute("aria-busy", "true");
    await expect(message.getByRole("button")).toHaveCount(0);
    release();
    await expect(message).toContainText("Case saved in this draft");
    await expect(root.getByText("2 cases", { exact: true })).toBeVisible();
    await expect(root.getByRole("button", { name: "Impossible count", exact: true })).toBeVisible();

    // The click that ends a rename still reaches its button.
    await root.getByLabel("Program name").fill("Renamed review");
    await click("New case");
    await expect(root.getByLabel("Case name")).toBeVisible();
    await expect(root.getByRole("button", { name: "Renamed review", exact: true })).toBeVisible();
  } finally {
    release();
    await close();
  }
});

test("A save is announced only after its recovery copy is gone", async ({ page }) => {
  const { origin, close } = await studio(profile);
  const root = page.locator("dialog.projects");
  const click = (name: string) =>
    root.getByRole("button", { name, exact: true }).click({ timeout: 8000 });
  // Keep the transaction that deletes a recovery copy open until the test lets go.
  await page.addInitScript(() => {
    const remove = IDBObjectStore.prototype.delete;
    IDBObjectStore.prototype.delete = function (key) {
      const wait = () => {
        if (!("released" in window)) this.count().onsuccess = wait;
      };
      const request = remove.call(this, key);
      request.addEventListener("success", () => {
        document.documentElement.dataset.removing = "yes";
        wait();
      });
      return request;
    };
  });
  try {
    await page.goto(origin);
    await page.getByRole("button", { name: "Projects" }).click();
    await click("Open example");
    await click("Save project");
    await click("Save file");
    await expect(page.locator("html")).toHaveAttribute("data-removing", "yes");
    await expect(root).toHaveAttribute("aria-busy", "true");
    await expect(root.locator(".pj-message")).not.toContainText("Saved");
    await page.evaluate(() => Object.assign(window, { released: true }));
    await expect(root.locator(".pj-message")).toContainText("Saved Decision-lab.noesis.json");

    // Leaving as soon as the save is announced leaves nothing to recover.
    await page.reload();
    await page.getByRole("button", { name: "Projects" }).click();
    await expect(root.getByRole("button", { name: "Decision-lab.noesis.json" })).toBeVisible();
    await expect(root.getByRole("button", { name: /^Recover/ })).toHaveCount(0);
  } finally {
    await close();
  }
});
