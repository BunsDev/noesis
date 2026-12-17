import { readFileSync } from "node:fs";
import { expect, type Page, test } from "@playwright/test";
import { solver } from "../solver.ts";
import { studio } from "../studio.ts";

async function session(page: Page, run: (ui: ReturnType<typeof controls>) => Promise<void>) {
  const host = await studio(process.env.NOESIS_TEST_PROFILE || "release");
  try {
    await page.goto(host.origin);
    await page.getByRole("button", { name: "Projects", exact: true }).click();
    await run(controls(page));
  } finally {
    await host.close();
  }
}
function controls(page: Page) {
  const root = page.locator("dialog.projects");
  const button = (name: string) => root.getByRole("button", { name, exact: true });
  const click = (name: string) => button(name).click();
  const download = async (name: string) => {
    const waiting = page.waitForEvent("download");
    await click(name);
    return readFileSync(await (await waiting).path(), "utf8");
  };
  const upload = async (text: string, name = "review.noesis-bundle.json") => {
    await expect(root).not.toHaveAttribute("aria-busy", "true");
    await root.locator("input[type=file]").setInputFiles({
      name,
      mimeType: "application/json",
      buffer: Buffer.from(text),
    });
  };
  return {
    root,
    button,
    click,
    download,
    upload,
    verdict: root.locator(".pj-bundle-verdict"),
    status: root.locator(".pj-status"),
  };
}

for (const item of ["Impossible count", "Withdrawn reply"]) {
  test(`Offline bundle · ${item} reproduced then repaired`, async ({ page }, info) => {
    await session(page, async ({ click, root, status, button, download, upload, verdict }) => {
      await click(item);
      await expect(root.getByText("Not verified locally")).toBeVisible();
      await expect(root.locator("textarea")).toHaveCount(0);
      await expect(button("Export independent review")).toHaveCount(0);
      await click("Verify locally");
      await expect(verdict).toContainText(solver ? "Claims · reproduced" : "Claims · unresolved");
      if (!solver) {
        await expect(verdict).not.toContainText("Policy · passed");
        return;
      }
      await expect(verdict).toContainText("Policy · failed");
      await root.getByRole("button", { name: "Replay evidence", exact: true }).first().click();
      await expect(root.getByText("Earlier decision · failed")).toBeVisible();
      await expect(root.getByText("Current decision · passed")).toBeVisible();
      await root
        .getByRole("button", { name: "Find a passing alternative", exact: true })
        .first()
        .click();
      await expect(root.getByText("Counterfactual analysis")).toBeVisible();
      await page.screenshot({ path: info.outputPath("review.png") });
      const report = JSON.parse(await download("Export independent review"));
      expect(report.status).toBe("reproduced");
      expect(report.policy).toBe("failed");
      await click("Create editable copy");
      await expect(status).toHaveText("History · failed");
      await root
        .locator(".pj-witness")
        .first()
        .getByRole("button", { name: "Save as regression" })
        .click();
      await root.getByLabel("Case name").fill("Protect this case");
      await root.getByLabel("Expected outcome").selectOption("failed");
      await click("Save case");
      await expect(root.getByText("Current project alone · failed")).toBeVisible();
      await click("Restore program");
      await click("Confirm");
      await expect(status).toHaveText("History · passed");
      await click("Export bundle");
      await expect(root.locator(".pj-message")).toContainText("Check private data");
      const repaired = await download("Save bundle");
      await page.reload();
      await page.getByRole("button", { name: "Projects", exact: true }).click();
      await upload(repaired);
      await expect(root.getByText("Not verified locally")).toBeVisible();
      await click("Verify locally");
      await expect(verdict).toContainText("Policy · passed");
      await expect(verdict).toContainText("Claims · reproduced");
    });
  });
}
test("Review an intentional tightening and invalidate a prepared export on edit", async ({
  page,
}, info) => {
  test.skip(!solver, "formal comparison needs Z3");
  await session(page, async ({ click, root, status, button, download, verdict }) => {
    await click("Tightening");
    await click("Verify locally");
    await expect(verdict).toContainText("Policy · review");
    await page.setViewportSize({ width: 390, height: 820 });
    expect(await root.locator(".pj-bundle").evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(
      true,
    );
    await page.screenshot({ path: info.outputPath("narrow.png") });
    await click("Create editable copy");
    await expect(status).toHaveText("History · review");
    await click("Acknowledge changes");
    await click("Confirm");
    await expect(status).toHaveText("History · passed");
    await click("Export bundle");
    const acknowledged = JSON.parse(await download("Save bundle"));
    expect(acknowledged.claim.acknowledged).toBe(true);
    await click("Export bundle");
    await expect(button("Save bundle")).toBeVisible();
    await root.getByLabel("Description").fill("A different revision");
    await expect(button("Save bundle")).toHaveCount(0);
    await expect(status).toHaveText("History · review");
    await click("Export bundle");
    expect(JSON.parse(await download("Save bundle")).claim.acknowledged).toBe(false);
  });
});
test("Keep supplied claims separate and refuse repeated keys on import", async ({ page }) => {
  await session(page, async ({ click, root, upload, verdict }) => {
    await upload('{"version":1,"version":1}');
    await expect(root.locator(".pj-message")).toContainText(/duplicate/i);
    await click("Inconsistent report");
    await expect(verdict).toHaveCount(0);
    await click("Verify locally");
    await expect(verdict).toContainText("Claims · inconsistent");
  });
});
for (const size of [10, 100, 1000, 10000]) {
  test(`Single snapshot bundle · ${size} cases`, async ({ page }) => {
    await session(page, async ({ click, root, download, upload, verdict }) => {
      const project = JSON.parse(readFileSync("examples/decision-lab.noesis.json", "utf8"));
      project.programs.length = 1;
      const p = project.programs[0];
      p.cases = Array.from({ length: size }, (_, i) => ({ ...p.cases[0], name: `Case ${i}` }));
      await upload(JSON.stringify(project), "example.noesis.json");
      await click("Export bundle");
      const text = await download("Save bundle");
      await click("Library");
      const start = Date.now();
      await upload(text);
      await expect(root.getByText("Not verified locally")).toBeVisible();
      const inspect = Date.now() - start;
      const check = Date.now();
      await click("Verify locally");
      await expect(verdict).toContainText(solver ? "Claims · reproduced" : "Claims · unresolved", {
        timeout: 45000,
      });
      const elapsed = Date.now() - check;
      await click("Create editable copy");
      const edit = await root.getByLabel("Program source").evaluate((node: HTMLTextAreaElement) => {
        const t = performance.now();
        node.value += "\n";
        node.dispatchEvent(new Event("input", { bubbles: true }));
        return new Promise<number>((resolve) =>
          requestAnimationFrame(() => requestAnimationFrame(() => resolve(performance.now() - t))),
        );
      });
      console.log(
        "bundle cases, inspect, verify, edit to second frame (ms)",
        size,
        inspect,
        elapsed,
        edit,
      );
    });
  });
}

test("Late verification and preview responses cannot overwrite the editable copy", async ({ page }) => {
  await session(page, async ({ click, root, button, verdict }) => {
    await click("Impossible count");
    let resume = () => {};
    const hold = new Promise<void>((resolve) => {
      resume = resolve;
    });
    await page.route("**/api/bundleVerify", async (route) => {
      await hold;
      await route.continue().catch(() => {});
    });
    const request = page.waitForRequest("**/api/bundleVerify");
    await click("Verify locally");
    await request;
    await click("Create editable copy");
    resume();
    let create = () => {};
    const generating = new Promise<void>((resolve) => {
      create = resolve;
    });
    await page.route("**/api/bundleCreate", async (route) => {
      await generating;
      await route.continue().catch(() => {});
    });
    const preview = page.waitForRequest("**/api/bundleCreate");
    await click("Export bundle");
    await preview;
    const label = root.getByLabel("Description");
    await label.fill("An edited snapshot");
    create();
    await expect(root.locator(".pj-history-result")).toBeVisible();
    await expect(label).toHaveValue("An edited snapshot");
    await expect(verdict).toHaveCount(0);
    await expect(button("Save bundle")).toHaveCount(0);
  });
});
