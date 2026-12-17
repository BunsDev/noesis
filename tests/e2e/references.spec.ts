import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import { solver } from "../solver.ts";
import { studio } from "../studio.ts";

test("Reference survives a Studio restart and exposes both losses in a reproduced pass", async ({
  page,
}, info) => {
  const home = mkdtempSync(join(tmpdir(), "noesis-reference-browser-"));
  const prev = process.env.NOESIS_REFERENCE_HOME;
  process.env.NOESIS_REFERENCE_HOME = home;
  const open = () => studio(process.env.NOESIS_TEST_PROFILE || "release");
  let host = await open();
  const root = page.locator("dialog.projects");
  const click = (name: string) => root.getByRole("button", { name, exact: true }).click();
  async function enter() {
    await page.goto(host.origin);
    await page.getByRole("button", { name: "Projects", exact: true }).click();
  }
  async function download(name: string) {
    const wait = page.waitForEvent("download");
    await click(name);
    return readFileSync(await (await wait).path());
  }
  async function review(buffer: Buffer) {
    await root
      .locator("input[type=file]")
      .setInputFiles({ name: "candidate.noesis-bundle.json", mimeType: "application/json", buffer });
    await click("Choose reference");
    await root.getByLabel("Saved reference").selectOption("1");
    await click("Verify against reference");
    await expect(root.locator(".pj-reference-result")).toBeVisible();
  }
  try {
    await enter();
    await click("Open example");
    await click("Pin reference");
    await root.getByLabel("Reference name").fill("Release policy");
    await root.getByLabel("Reason for accepting").fill("Original obligations");
    await click("Accept reference");
    await expect(root.locator(".pj-message")).toContainText("Reference saved");
    await click("Library");
    await click("My references");
    const original = JSON.parse((await download("Export reference")).toString());
    expect(original.programs).toHaveLength(2);
    await click("Library");
    await review(readFileSync("examples/references/sender.noesis-bundle.json"));
    await expect(root.locator(".pj-reference-result")).toContainText(solver ? "failed" : "unresolved");
    await expect(root.getByText("Impossible count · removed")).toBeVisible();
    await expect(root.getByText("Withdrawn reply · removed")).toBeVisible();
    if (!solver) return;
    await expect(root.getByText("Sender · reproduced · policy passed")).toBeVisible();
    await page.screenshot({ path: info.outputPath("failures.png") });
    const report = JSON.parse((await download("Export reference review")).toString());
    expect(report.status).toBe("failed");
    await click("Repair against reference");
    for (const [i, name] of ["Impossible count", "Withdrawn reply"].entries()) {
      if (i)
        await root
          .locator(".pj-explorer")
          .getByRole("button", { name: "Reply continuity", exact: true })
          .click();
      const witness = root.locator(".pj-witness").filter({ hasText: "Earlier invariant violated" });
      await witness.getByRole("button", { name: "Save as regression" }).click();
      await root.getByLabel("Case name").fill(`Protect ${name}`);
      await root.getByLabel("Expected outcome").selectOption("failed");
      await click("Save case");
      await expect(root.getByText("Current project alone · failed")).toBeVisible();
      await click("Restore program");
      await click("Confirm");
      await expect(root.locator(".pj-status")).toHaveText(i ? "History · passed" : "History · failed");
    }
    await click("Export bundle");
    const repaired = await download("Save bundle");
    await host.close();
    host = await open();
    await enter();
    await review(repaired);
    await expect(root.locator(".pj-reference-result")).toContainText("passed");
    const final = JSON.parse((await download("Export reference review")).toString());
    expect(final.referenceHash).toBe(report.referenceHash);
    expect(final.local.status).toBe("passed");
    await page.setViewportSize({ width: 390, height: 820 });
    expect(await root.locator(".pj-bundle").evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(
      true,
    );
    await page.screenshot({ path: info.outputPath("repaired.png") });
  } finally {
    await host.close();
    if (prev === undefined) delete process.env.NOESIS_REFERENCE_HOME;
    else process.env.NOESIS_REFERENCE_HOME = prev;
    rmSync(home, { recursive: true, force: true });
  }
});
