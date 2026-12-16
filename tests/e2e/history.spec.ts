import { readFileSync } from "node:fs";
import { expect, type Page, test } from "@playwright/test";
import { solver } from "../solver.ts";
import { studio } from "../studio.ts";

const profile = process.env.NOESIS_TEST_PROFILE || "release";
const example = () => JSON.parse(readFileSync("examples/decision-lab.noesis.json", "utf8"));
async function launch(page: Page, width = 1280) {
  const host = await studio(profile);
  const root = page.locator("dialog.projects");
  const click = (name: string) =>
    root.getByRole("button", { name, exact: true }).click({ timeout: 12000 });
  const enter = async () => {
    if (width < 1010) await page.getByRole("button", { name: "Toggle navigation" }).click();
    await page.getByRole("button", { name: "Projects" }).click();
    await expect(root).not.toHaveAttribute("aria-busy", "true");
  };
  const upload = async (file: string, data: unknown) => {
    await root.locator("input[type=file]").setInputFiles({
      name: file,
      mimeType: "application/json",
      buffer: Buffer.from(JSON.stringify(data)),
    });
  };
  try {
    await page.setViewportSize({ width, height: 830 });
    await page.goto(host.origin);
    await enter();
    return { click, enter, root, upload, close: host.close, status: root.locator(".pj-status") };
  } catch (e) {
    await host.close();
    throw e;
  }
}

test("Historical review exposes both hidden regressions and retains captured cases across restart", async ({
  page,
}, info) => {
  const { click, enter, root, close, status } = await launch(page);
  try {
    await click("Compare examples");
    await expect(status).toHaveText(`History · ${solver ? "failed" : "unresolved"}`);
    await expect(root.locator(".pj-replay").first()).toContainText("Impossible count");
    if (!solver) {
      await expect(root.getByText("Acknowledge changes")).toHaveCount(0);
      return;
    }
    await expect(root.getByText("Current project alone · passed")).toBeVisible();
    await page.screenshot({ path: info.outputPath("history.png") });
    for (const [i, label] of ["Impossible count", "Withdrawn reply"].entries()) {
      if (i)
        await root
          .locator(".pj-explorer")
          .getByRole("button", { name: "Reply continuity", exact: true })
          .click();
      const panel = root.locator(".pj-review");
      await expect(panel.locator(".pj-replay").first()).toContainText(label);
      const card = panel.locator(".pj-witness").filter({ hasText: "Earlier invariant violated" });
      await expect(card).toContainText("does not pass → passes");
      await card.getByRole("button", { name: "Save as regression" }).click();
      // The capture is bound to this exact snapshot, so the snapshot holds still.
      await expect(root.getByLabel("Description")).toBeDisabled();
      await click("Cancel case");
      await expect(root.getByLabel("Description")).toBeEnabled();
      await card.getByRole("button", { name: "Save as regression" }).click();
      await root.getByLabel("Case name").fill(`Remember ${label}`);
      await click("Save case");
      await expect(root.locator(".pj-message")).toContainText("Choose an intended outcome");
      await root.getByLabel("Expected outcome").selectOption("failed");
      await click("Save case");
      await expect(root.getByText("Current project alone · failed")).toBeVisible();
      await expect(root.getByLabel("Description")).toBeEnabled();
      await click("Restore program");
      await click("Confirm");
      await expect(status).toHaveText(`History · ${i ? "passed" : "failed"}`);
      await expect(root.locator(".pj-explorer")).toContainText(`Remember ${label}`);
    }
    const downloaded = page.waitForEvent("download");
    await click("Export history");
    const report = JSON.parse(readFileSync(await (await downloaded).path(), "utf8"));
    expect(report.status).toBe("passed");
    expect(report.programs).toHaveLength(2);
    expect(report.projectHash).not.toBe(report.previousHash);
    await click("Save project");
    await click("Save file");
    await expect(root.locator(".pj-message")).toContainText("Saved Green-but-weaker.noesis.json");
    await page.reload();
    await enter();
    await click("Green-but-weaker.noesis.json");
    await click("History");
    await click("Use Decision lab");
    await expect(status).toHaveText("History · passed");
    await expect(root.locator(".pj-explorer")).toContainText("Remember Impossible count");
  } finally {
    await close();
  }
});

test("Acknowledge only exact revisions, including earlier file changes", async ({ page }, info) => {
  const { click, root, status, close, upload } = await launch(page, 390);
  try {
    const prior = example();
    const draft = example();
    draft.programs[0].cases.pop();
    await upload("current.noesis.json", draft);
    await click("History");
    await upload("earlier.noesis.json", prior);
    await expect(status).toHaveText(`History · ${solver ? "review" : "unresolved"}`);
    await root.locator(".pj-review").scrollIntoViewIfNeeded();
    await page.screenshot({ path: info.outputPath("narrow.png") });
    expect(await root.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
    if (!solver) return;
    await click("Acknowledge changes");
    await click("Confirm");
    await expect(status).toHaveText("History · passed");
    await expect(root.locator(".pj-review")).toContainText("Acknowledged for this pair only");
    await root.locator(".pj-explorer").getByLabel("Description").fill("Changed after approval");
    await expect(status).toHaveText("History · checking…");
    await expect(root.locator(".pj-review")).not.toContainText("Acknowledged");
    await expect(status).toHaveText("History · review");
    await click("Acknowledge changes");
    await click("Confirm");
    await expect(status).toHaveText("History · passed");
    await click("Change snapshot");
    await expect(root.locator(".pj-review")).not.toContainText("Acknowledged");
    await upload("older.noesis.json", { ...prior, name: "Another file" });
    await expect(status).toHaveText("History · review");
  } finally {
    await close();
  }
});

test("A rule weakened outside shared assumptions still needs review", async ({ page }) => {
  test.skip(!solver, "requires local Z3");
  const { click, root, status, close, upload } = await launch(page);
  try {
    const prior = example();
    prior.programs = prior.programs.slice(0, 1);
    prior.programs[0].policy.assumptions = [{ name: "Possible counts", rule: "passed <= total" }];
    prior.programs[0].cases = prior.programs[0].cases.filter(
      (c: { name: string }) => c.name !== "Impossible count",
    );
    const draft = structuredClone(prior);
    draft.programs[0].source = draft.programs[0].source.replace("passed == total", "passed >= total");
    await upload("current.noesis.json", draft);
    await click("History");
    await upload("earlier.noesis.json", prior);
    await expect(status).toHaveText("History · review");
    const panel = root.locator(".pj-review");
    await expect(panel).toContainText("Acceptance on shared inputs · equivalent");
    await expect(panel).toContainText("Acceptance on all inputs · widened");
    await expect(panel.locator(".pj-witness").first()).toContainText(
      "Newly accepted outside shared assumptions",
    );
  } finally {
    await close();
  }
});

for (const size of [10, 100, 1000, 10000]) {
  test(`Saved revisions keep history responsive with ${size} cases`, async ({ page }) => {
    const { click, upload, root, status, close } = await launch(page);
    try {
      const data = example();
      data.programs.length = 1;
      const p = data.programs[0];
      p.cases = Array.from({ length: size }, (_, i) => ({ ...p.cases[0], name: `Case ${i}` }));
      await upload("current.noesis.json", data);
      await click("Save project");
      await click("Save file");
      await expect(root.locator(".pj-message")).toContainText("Saved Decision-lab.noesis.json", {
        timeout: 45000,
      });
      await click("History");
      await click("From library");
      const t = Date.now();
      await click("Decision-lab.noesis.json");
      await expect(status).toHaveText(`History · ${solver ? "passed" : "unresolved"}`, {
        timeout: 45000,
      });
      const elapsed = Date.now() - t;
      const source = root.getByLabel("Program source");
      const ms = await source.evaluate((node: HTMLTextAreaElement) => {
        const start = performance.now();
        node.value += "\n";
        node.dispatchEvent(new Event("input", { bubbles: true }));
        return new Promise<number>((resolve) =>
          requestAnimationFrame(() => requestAnimationFrame(() => resolve(performance.now() - start))),
        );
      });
      console.log(
        `${size} historical comparison visible (ms)`,
        elapsed,
        "edit to second frame (ms)",
        ms,
      );
      await expect(status).toContainText("checking");
      await source.fill("broken");
      await expect(status).toHaveText("History · invalid", { timeout: 30000 });
      await expect(root.getByText("Export history")).toHaveCount(0);
    } finally {
      await close();
    }
  });
}

test("The historical tab defers current review and discards stale captures", async ({ page }) => {
  const { click, root, status, close } = await launch(page);
  const standalone: string[] = [];
  page.on("request", (request) => {
    if (request.url().endsWith("/api/projectReview")) standalone.push(request.url());
  });
  let release!: () => void;
  const gate = {
    promise: new Promise<void>((resolve) => {
      release = resolve;
    }),
    resolve: () => release(),
  };
  try {
    await click("Compare examples");
    await expect(status).toHaveText(`History · ${solver ? "failed" : "unresolved"}`);
    expect(standalone).toHaveLength(0);
    await click("Review");
    await expect(root.getByRole("button", { name: "Export report", exact: true })).toBeVisible();
    expect(standalone).toHaveLength(1);
    await click("History");
    await page.route("**/api/historicalCapture", async (route) => {
      await gate.promise;
      await route.continue().catch(() => {});
    });
    const name = root.getByLabel("Case name");
    await root.locator(".pj-replay").first().getByRole("button", { name: "Save as regression" }).click();
    await name.fill("Before");
    await root.getByLabel("Expected outcome").selectOption("failed");
    const pending = page.waitForRequest("**/api/historicalCapture");
    await click("Save case");
    await pending;
    await name.fill("After");
    gate.resolve();
    await expect(name).toHaveValue("After");
    await click("Cancel case");
    await click("Review");
    await expect(root.getByRole("button", { name: "Export report", exact: true })).toBeVisible();
    await root.getByLabel("Program source").fill("invalid");
    await click("History");
    await expect(status).toHaveText("History · invalid");
    await expect(root.getByText("Export history")).toHaveCount(0);
    await expect(root.locator(".pj-explorer")).not.toContainText("Before");
  } finally {
    gate.resolve();
    await close();
  }
});
