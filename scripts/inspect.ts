import { chromium } from "playwright";

const browser = await chromium.launch();
try {
  const page = await browser.newPage();
  page.on("console", (m) => {
    if (m.type() === "error") console.error(m.text());
  });
  page.on("pageerror", console.error);
  await page.goto(process.argv[2]);
  await page.getByText("Type check passed").waitFor();
  for (const width of [1440, 390]) {
    await page.setViewportSize({ width, height: 960 });
    await page.screenshot({ path: `test-results/${width}.png`, fullPage: true });
  }
} finally {
  await browser.close();
}
