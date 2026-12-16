import { spawnSync } from "node:child_process";
import { expect, test } from "@playwright/test";
import { Ledger } from "noesis-local";
import { studio } from "../studio.ts";

const hasSolver = spawnSync("z3", ["-version"]).status === 0;
for (const width of [390, 1280]) {
  test(`Compare and replay drafts at ${width}px`, async ({ page }, info) => {
    const { origin, path, close } = await studio("release");
    const db = new Ledger(path);
    const click = (name: string) => page.getByRole("button", { name, exact: true }).click();
    const dialog = page.getByRole("dialog");
    const status = dialog.getByRole("status");
    try {
      await page.setViewportSize({ width, height: 780 });
      await page.goto(origin);
      await expect(page.getByRole("button", { name: "Allow & run" })).toBeEnabled();
      const program = page.getByLabel("Program", { exact: true });
      const original = await program.inputValue();
      await click("Analyze");
      await click("Pin baseline");
      await page.keyboard.press("Escape");
      await program.fill(original.replace("passed == total", "passed >= total"));
      await click("Evidence");
      const report = page.getByLabel("Evidence", { exact: true });
      await report.fill("{ unfinished draft");
      await click("Analyze");
      await click("Run analysis");
      if (!hasSolver) {
        await expect(status).toContainText("Unresolved");
        return;
      }
      await expect(status).toHaveText("Wider acceptance");
      await expect(dialog.getByText("Newly accepted")).toBeVisible();
      await expect(dialog.getByText("Fail", { exact: true })).toBeVisible();
      await expect(dialog.getByText("Pass", { exact: true })).toBeVisible();
      await page.screenshot({ path: info.outputPath("comparison.png") });
      await click("Add assumption");
      await expect(dialog.getByText("Newly accepted")).toHaveCount(0);
      await page.getByLabel("assumption name").fill("Limited".repeat(14));
      await page.getByLabel("assumption rule").fill("passed <= total");
      await click("Run analysis");
      await expect(status).toHaveText("Equivalent acceptance");
      await page.getByLabel("assumption rule").fill("false");
      await click("Run analysis");
      await expect(status).toContainText("No inputs satisfy");
      await click("Remove assumption");
      await click("Add invariant");
      await page.getByLabel("invariant name").fill("Limited".repeat(14));
      const rule = page.getByLabel("invariant rule");
      await rule.fill("passed");
      await click("Run analysis");
      await expect(status).toContainText("invariants[0]");
      await expect(status).toContainText(/bool/i);
      await rule.fill("passed <= total");
      await click("Run analysis");
      await expect(dialog.getByText("violated")).toBeVisible();
      await expect(dialog.getByText(/Violation ·/)).toBeVisible();
      expect(await dialog.evaluate((d) => d.scrollWidth <= d.clientWidth)).toBe(true);
      await click("Remove invariant");
      await click("Run analysis");
      await click("Load candidate draft");
      expect(db.list()).toHaveLength(0);
      await click("Evidence");
      const witness = await report.inputValue();
      await report.fill("{ witness edits");
      page.once("dialog", async (prompt) => {
        expect(prompt.message()).toContain("Discard");
        await prompt.dismiss();
      });
      await click("Restore draft (1)");
      await expect(report).toHaveValue("{ witness edits");
      await report.fill(witness);
      const { facts } = JSON.parse(witness);
      expect(facts.passed).toBeGreaterThan(facts.total);
      await click("Allow & run");
      await expect(page.getByText("Saved attempt")).toBeVisible();
      expect(db.list()[0].status).toBe("passed");
      await click("Restore draft (1)");
      await click("Evidence");
      await expect(report).toHaveValue("{ unfinished draft");
      await click("Program");
      await expect(program).toHaveValue(original.replace("passed == total", "passed >= total"));
      await click("Analyze");
      await expect(status).toBeEmpty();
      await click("Run analysis");
      await click("Load baseline draft");
      await click("Allow & run");
      await expect(page.getByText("Saved attempt")).toBeVisible();
      expect(db.list()[0].status).toBe("failed");
    } finally {
      db.close();
      await close();
    }
  });
}

test("Editing policy discards late responses and preserves keyboard access", async ({ page }) => {
  const { origin, close } = await studio("release");
  try {
    await page.goto(origin);
    const dialog = page.getByRole("dialog");
    await page.getByRole("button", { name: "Analyze" }).click();
    await dialog.getByRole("button", { name: "Add invariant" }).click();
    await expect(page.getByLabel("invariant name")).toBeFocused();
    const pending = page.waitForRequest("**/api/analyze");
    const routed = new Promise<void>((resolve) => {
      page.route("**/api/analyze", async (route) => {
        await page.getByLabel("invariant name").fill("Changed");
        await route.fulfill({ json: { status: "unresolved", reason: "stale" } });
        resolve();
      });
    });
    await dialog.getByRole("button", { name: "Run analysis" }).click();
    await pending;
    await routed;
    await page.keyboard.press("Tab");
    await expect(page.getByLabel("invariant rule")).toBeFocused();
    await expect(dialog.getByRole("status")).toBeEmpty();
    await page.keyboard.press("Escape");
    await expect(dialog).not.toBeVisible();
  } finally {
    await close();
  }
});
