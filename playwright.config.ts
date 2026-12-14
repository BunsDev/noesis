import { defineConfig } from "@playwright/test";
export default defineConfig({
  testDir: "tests/e2e",
  timeout: 90000,
  expect: { timeout: 15000 },
  workers: 1,
  use: { browserName: "chromium", trace: "retain-on-failure" },
  reporter: "list",
});
