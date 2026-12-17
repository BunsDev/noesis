// Drives the editor's interface in headless Chromium against the real engine.
//
// The interface normally reaches the host through Tauri's IPC. Here the same
// `noesis` command is answered by the `bridge` example, which calls the same
// Rust dispatcher, so every result on screen comes from the Noesis core. This
// does not exercise the native window or the system WebView.
//
// Run from the repository root: npm run editor:check
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { extname, join } from 'node:path';
import { createInterface } from 'node:readline';
import { chromium } from '@playwright/test';
import { solver } from '../../../tests/solver.ts';

const editor = new URL('../', import.meta.url).pathname;
const scratch = mkdtempSync(join(tmpdir(), 'noesis-editor-check-'));
const exportsDir = join(scratch, 'exports');
const shots = process.env.EDITOR_SHOTS;
if (shots) mkdirSync(shots, { recursive: true });
let checks = 0;
const ok = (condition, message) => { assert.ok(condition, message); checks++; };
const equal = (actual, expected, message) => { assert.equal(actual, expected, message); checks++; };

// The engine, behind one line of JSON per request.
// Finish a cold Tauri build before starting the browser's interface timeout.
const build = spawnSync('cargo', ['build', '--quiet', '--locked', '--example', 'bridge'], { cwd: join(editor, 'src-tauri'), stdio: 'inherit' });
if (build.status !== 0) throw new Error('The editor bridge did not build.');
const bridge = spawn(join(editor, 'src-tauri/target/debug/examples/bridge'), [ join(scratch, 'ledger.sqlite'), exportsDir], { cwd: join(editor, 'src-tauri'), stdio: ['pipe', 'pipe', 'inherit'] });
const waiting = new Map();
let nextId = 1;
createInterface({ input: bridge.stdout }).on('line', line => { const reply = JSON.parse(line); waiting.get(reply.id)?.(reply); waiting.delete(reply.id); });
const ask = (op, input) => new Promise(resolve => { const id = nextId++; waiting.set(id, resolve); bridge.stdin.write(`${JSON.stringify({ id, op, input })}\n`); });

// The window's own content security policy, so a change that breaks it fails here.
// Only the transport differs: the stand-in IPC posts to this server instead of Tauri's.
const csp = JSON.parse(readFileSync(join(editor, 'src-tauri', 'tauri.conf.json'), 'utf8')).app.security.csp.replace('connect-src ipc: http://ipc.localhost', "connect-src 'self'");
const types = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8', '.svg': 'image/svg+xml', '.woff2': 'font/woff2' };
const server = createServer(async (req, res) => {
  if (req.method === 'POST' && req.url === '/__invoke') {
    let body = '';
    for await (const chunk of req) body += chunk;
    const { op, input } = JSON.parse(body);
    res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(await ask(op, input)));
    return;
  }
  const name = req.url === '/' ? 'index.html' : req.url.slice(1).split('?')[0];
  const path = join(editor, 'ui', name);
  if (!/^[\w-]+(?:[./][\w-]+)*$/.test(name) || !existsSync(path)) { res.writeHead(404).end(); return; }
  res.writeHead(200, { 'content-type': types[extname(name)] || 'text/plain', 'content-security-policy': csp }).end(readFileSync(path));
});
await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
const origin = `http://127.0.0.1:${server.address().port}`;

const browser = await chromium.launch();
// Screenshots are taken at twice the density so they stay sharp in the documentation.
const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, deviceScaleFactor: shots ? 2 : 1 });
// Stand in for Tauri's global: the same command name and argument shape.
await context.addInitScript(() => {
  window.__TAURI__ = { core: { invoke: async (command, args) => {
    if (command !== 'noesis') throw new Error('Unknown command');
    const reply = await (await fetch('/__invoke', { method: 'POST', body: JSON.stringify(args) })).json();
    if ('error' in reply) throw reply.error;
    return reply.ok;
  } } };
});
const page = await context.newPage();
const problems = [];
page.on('pageerror', error => problems.push(`pageerror: ${error.message}`));
page.on('console', message => { if (message.type() === 'error') problems.push(`console: ${message.text()}`); });

const text = selector => page.locator(selector).innerText();
// A screenshot shows the state, not the passing notice about it.
const shot = async name => {
  if (!shots) return;
  await page.evaluate(() => { document.querySelector('#toast').hidden = true; });
  await page.screenshot({ path: join(shots, `${name}.png`) });
};
const settle = () => page.waitForTimeout(350);
const palette = async name => { await page.keyboard.press('Meta+k'); await page.fill('#command-search', name); await page.keyboard.press('Enter'); };
const openFile = async name => { await page.click(`#file-tree [data-file="${name}"]`); await settle(); };
const status = () => text('#run-status');

try {
  await page.goto(origin);
  await page.waitForFunction(() => document.querySelector('#draft-state').textContent.length > 0, null, { timeout: 15000 }).catch(error => { throw new Error(`The interface did not start. ${problems.join(' | ') || error.message}`); });

  // 1. A first start seeds the shipped examples and previews without recording.
  equal(await page.locator('#file-tree [data-file]').count(), 8, 'seven examples and a README');
  equal(await status(), 'Draft');
  equal(await text('#draft-state'), 'Eligible to assess');
  equal(await text('#checks-value'), '3');
  ok((await text('#output-content')).includes('Patch review'), 'overview shows the view title');
  await page.waitForFunction(() => document.querySelector('#status-indicator').dataset.state === 'connected');
  equal((await ask('history')).ok.length, 0, 'a preview records nothing');
  equal(await text('#history-count'), '0');
  equal(await text('#version-label'), 'v0.5.0');
  ok((await page.locator('#code-highlight .syntax-keyword').count()) > 10, 'program keywords are highlighted');
  await shot('01-draft');

  // 2. A program mistake is located and blocks recording.
  const source = await page.inputValue('#code-editor');
  await page.fill('#code-editor', source.replace('input passed: int', 'input passed: number'));
  await settle();
  equal(await status(), 'Needs a fix');
  ok((await text('#diagnostic-line')).startsWith('Program ·'), 'the status bar names the program');
  equal(await text('#line-numbers .error-line'), '4', 'the gutter marks the line');
  ok(await page.locator('#run-button').isDisabled(), 'a broken draft cannot be recorded');
  await shot('02-diagnostic');
  await page.fill('#code-editor', source);
  await settle();
  equal(await status(), 'Draft');

  // 3. A report mistake is attributed to the evidence file.
  await openFile('patch.json');
  const reportText = await page.inputValue('#code-editor');
  await page.fill('#code-editor', reportText.replace('"total": 12,', '"total": 12,,'));
  await settle();
  ok((await text('#diagnostic-line')).startsWith('Evidence ·'), 'JSON errors belong to the evidence');
  await page.fill('#code-editor', reportText.replace('"clean": true', '"clean": 1'));
  await settle();
  ok((await text('#output-content')).includes('Expected bool for clean'), 'a mistyped fact is reported by name');
  await page.fill('#code-editor', reportText);
  await settle();

  // 4. Allow one assessment.
  await page.click('#run-button');
  await page.waitForFunction(() => document.querySelector('#run-status').textContent.includes('Passed'));
  equal(await text('#checks-value'), '3 / 3');
  equal(await text('#summary-grant'), 'granted');
  equal(await text('#summary-wasm'), 'started');
  equal(await text('#history-count'), '1');
  ok((await text('#output-content')).includes('All declared checks passed.'), 'the receipt reason is shown');
  await shot('03-passed');

  // 5. The trace replays the saved decision.
  await page.click('[data-output="trace"]');
  const trace = await text('#output-content');
  ok(trace.includes('matched') && trace.includes('0 imports'), 'the record verifies and the module has no imports');
  equal(await page.locator('.hash-row').count(), 5, 'program, evidence, module, attempt and receipt digests');
  await shot('04-trace');

  // 6. Fork the evidence: the program is locked, the fork needs its own grant.
  await page.click('#fork-button');
  await settle();
  ok(await page.locator('#fork-chip').isVisible(), 'the fork is announced');
  ok(await page.locator('#program-select').isDisabled(), 'the program cannot be swapped while forking');
  equal(await page.locator('.editor-tab.active').getAttribute('data-file'), 'fork.json', 'the evidence copy is open');
  const forkReport = await page.inputValue('#code-editor');
  await page.fill('#code-editor', forkReport.replace('"passed": 12', '"passed": 11'));
  await settle();
  await openFile('fork.noe');
  ok(await page.locator('#code-editor').evaluate(element => element.readOnly), 'the parent program is read-only');
  await page.click('#run-button');
  await page.waitForFunction(() => document.querySelector('#run-status').textContent.includes('Failed'));
  equal(await text('#checks-value'), '2 / 3');
  equal(await text('#changes-count'), '3', 'one fact, one belief and one check moved');
  const changes = await text('#output-content');
  ok(/passed\s+12\s+11/.test(changes) && changes.includes('Every test passed'), 'the changed fact and check are listed');
  ok(await page.locator('#fork-chip').isHidden(), 'the fork ends once it is recorded');
  await shot('05-fork-changes');

  // 7. Withhold the grant.
  await openFile('patch.noe');
  equal(await status(), 'Draft', 'opening another draft leaves the saved decision');
  await page.click('#deny-button');
  await page.waitForFunction(() => document.querySelector('#run-status').textContent.includes('Denied'));
  equal(await text('#summary-wasm'), 'idle');
  ok((await text('#output-content')).includes('not run'), 'no check ran');

  // 8. A false condition is recorded as skipped.
  await openFile('patch.json');
  await page.fill('#code-editor', reportText.replace('"total": 12', '"total": 0').replace('"passed": 12', '"passed": 0'));
  await settle();
  ok((await text('#draft-state')).startsWith('Not eligible'), 'the preview says the draft is not eligible');
  await page.click('#run-button');
  await page.waitForFunction(() => document.querySelector('#run-status').textContent.includes('Skipped'));
  equal(await text('#summary-proposal'), 'abstain · rule');
  await page.fill('#code-editor', reportText);
  await settle();

  // 9. History lists the ledger, filters it, and reopens a record.
  await page.click('[data-view="history"]');
  await page.waitForSelector('.history-row');
  equal(await page.locator('.history-row').count(), 4);
  await page.selectOption('#history-filter', 'forks');
  equal(await page.locator('.history-row').count(), 1);
  await page.selectOption('#history-filter', 'all');
  await page.fill('#history-search', 'denied');
  equal(await page.locator('.history-row').count(), 1);
  await page.fill('#history-search', '');
  await shot('06-history');
  await page.locator('.history-row', { hasText: 'Passed' }).click();
  await page.waitForFunction(() => document.querySelector('#run-status').textContent.includes('Passed'));
  equal(await text('#inspector-title'), 'Saved decision');

  // 10. Compare the open record with any other record of the same program.
  await page.click('[data-output="changes"]');
  const failedId = await page.locator('#compare-select option', { hasText: 'failed' }).getAttribute('value');
  await page.selectOption('#compare-select', failedId);
  await page.waitForFunction(() => document.querySelector('#changes-count').textContent === '3');
  ok((await text('#output-content')).includes('Other'), 'the comparison names the other record');

  // 11. Export the record, then verify the file and a changed copy of it.
  await page.click('#export-run');
  await page.waitForFunction(() => document.querySelector('#toast').textContent.startsWith('Saved to'));
  const exported = join(exportsDir, readdirSync(exportsDir)[0]);
  const exportedRecord = JSON.parse(readFileSync(exported, 'utf8'));
  equal(exportedRecord.receipt.status, 'passed', 'the export is the complete record');
  await page.setInputFiles('#record-input', exported);
  await page.waitForSelector('#app-dialog[open]');
  ok((await text('#app-dialog')).includes('This record is consistent.'), 'the exported record verifies');
  await page.click('#app-dialog [data-close]');
  const altered = join(scratch, 'altered.json');
  exportedRecord.evidence.facts.passed = 13;
  writeFileSync(altered, JSON.stringify(exportedRecord));
  await page.setInputFiles('#record-input', altered);
  await page.waitForFunction(() => document.querySelector('#app-dialog').textContent.includes('did not verify'));
  checks++;
  await page.click('#app-dialog [data-close]');

  // 12. A new program arrives with a report that binds to it.
  await palette('Create a new file');
  await page.fill('#new-file-name', 'rule.noe');
  await page.click('#create-file');
  await settle();
  equal(await text('#draft-state'), 'Eligible to assess', 'the starter program and report are valid');
  equal(await page.locator('#program-select').inputValue(), 'rule.noe');
  equal(await page.locator('#evidence-select').inputValue(), 'rule.json');

  // 13. A report template is generated from a program's declared inputs.
  await openFile('research.noe');
  await palette('New report from this program');
  await settle();
  ok((await page.inputValue('#code-editor')).includes('"unattributed": 0'), 'every input has a value');
  equal(await status(), 'Draft', 'the generated report binds');

  // 14. The demo records a pass, a failed fork and a denial.
  await palette('Record the three demo decisions');
  await page.click('#confirm-demo');
  await page.waitForFunction(() => document.querySelector('#history-count').textContent === '7');
  equal(await text('#changes-count'), '6', 'two facts, two beliefs and two checks moved');
  await shot('07-demo-fork');

  // 15. The workspace and the ledger survive a restart.
  await page.reload();
  await page.waitForFunction(() => document.querySelector('#history-count').textContent === '7');
  equal(await page.locator('#file-tree [data-file]').count(), 13);
  equal(await status(), 'Draft');
  equal((await ask('history')).ok.length, 7, 'nothing is recorded on start');

  // 16. The shell: sidebar on the canvas, the workspace as one inset card.
  const box = selector => page.locator(selector).evaluate(element => { const r = element.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height, r: r.right, b: r.bottom }; });
  await openFile('patch.noe');
  equal(await text('#titlebar-context'), 'patch.noe', 'the header chip names the open file');
  const sidebar = await box('#sidebar');
  const detail = await box('#detail');
  const statusBar = await box('#status-bar');
  equal(sidebar.w, 276, 'the sidebar keeps the shell width');
  equal(detail.x, 277, 'the card starts one hairline past the sidebar');
  equal(detail.r, 1280 - 5, 'the card keeps its rim on the right');
  equal(statusBar.b, 800 - 5, 'the status bar closes the card above the rim');
  equal((await box('.titlebar-workspace')).b, 42, 'the header closes on the title bar line');
  equal((await box('.settings-row')).h, statusBar.h, 'settings and the status bar share one footer line');
  ok((await box('#sidebar-toggle')).x >= 74, 'the toggle clears the window controls');
  equal(await page.locator('#status-indicator').getAttribute('data-state'), 'connected');
  ok((await page.locator('body').evaluate(element => getComputedStyle(element).fontFamily)).startsWith('Inter'), 'the shell uses Inter');
  ok(await page.evaluate(() => document.fonts.check('13px "JetBrains Mono"')), 'the bundled mono face loaded');
  const sizes = await page.evaluate(() => ['#code-editor', '#code-highlight', '.line-gutter'].map(selector => { const style = getComputedStyle(document.querySelector(selector)); return `${style.fontSize} ${style.lineHeight} ${style.paddingTop}`; }));
  ok(sizes[0] === sizes[1] && sizes[1] === sizes[2], `the editor layers share their metrics: ${sizes.join(' | ')}`);
  equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth || document.documentElement.scrollHeight > innerHeight), false, 'the shell never scrolls');
  await shot('08-shell');

  // 17. Collapsing the sidebar gives the card the whole window and survives a restart.
  await page.keyboard.press('Meta+b');
  equal(await page.locator('#app').getAttribute('data-sidebar'), 'collapsed');
  equal((await box('#detail')).x, 5, 'the collapsed card keeps an even rim');
  ok(await page.locator('#sidebar').isHidden(), 'the sidebar takes no room');
  await shot('09-collapsed');
  await page.reload();
  await page.waitForFunction(() => document.querySelector('#draft-state').textContent.length > 0);
  equal(await page.locator('#app').getAttribute('data-sidebar'), 'collapsed', 'the collapsed state is remembered');
  await page.click('#sidebar-toggle');
  equal(await page.locator('#app').getAttribute('data-sidebar'), 'open');

  // 18. Dragging the sidebar edge resizes it within the shell's bounds.
  const handle = await box('#sidebar-resize');
  await page.mouse.move(handle.x + 5, 400);
  await page.mouse.down();
  await page.mouse.move(340, 400);
  await page.mouse.move(900, 400);
  await page.mouse.up();
  equal((await box('#sidebar')).w, 420, 'the sidebar stops at its widest');
  await page.mouse.move((await box('#sidebar-resize')).x + 5, 400);
  await page.mouse.down();
  await page.mouse.move(276, 400);
  await page.mouse.up();
  equal((await box('#sidebar')).w, 276);

  // 19. Settings, the status bar and the command palette.
  await page.keyboard.press('Meta+,');
  await page.waitForSelector('#app-dialog[open]');
  await page.locator('#font-size').fill('16');
  equal(await page.locator('#code-editor').evaluate(element => getComputedStyle(element).fontSize), '16px');
  await page.locator('#font-size').fill('13');
  await shot('10-settings');
  await page.click('#app-dialog [data-close]');
  await page.click('#status-decisions');
  equal(await page.locator('[data-view="history"]').getAttribute('aria-pressed'), 'true', 'the status bar opens run history');
  equal(await text('#titlebar-context'), 'run history');
  await page.click('[data-view="editor"]');
  await page.keyboard.press('Meta+k');
  ok(await page.locator('#command-dialog').evaluate(dialog => dialog.open), 'the palette opens');
  await shot('11-palette');
  await page.keyboard.press('Escape');

  // 20. The smallest window the shell allows still fits.
  await page.setViewportSize({ width: 980, height: 600 });
  equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth || document.documentElement.scrollHeight > innerHeight), false, 'nothing overflows at the minimum size');
  ok((await box('#run-button')).r <= 980 - 5, 'the primary action stays inside the card');
  await shot('12-minimum');
  const resize = await box('#sidebar-resize');
  await page.mouse.move(resize.x + 5, 400);
  await page.mouse.down();
  await page.mouse.move(420, 400);
  await page.mouse.up();
  ok((await box('#run-button')).r <= 980 - 5, 'grant still fits with a wide sidebar');
  await page.mouse.down();
  await page.mouse.move(276, 400);
  await page.mouse.up();
  await page.setViewportSize({ width: 1280, height: 800 });

  // 21. A pairing chosen in the toolbar survives moving between files.
  await openFile('patch.noe');
  await page.selectOption('#evidence-select', 'regression.json');
  await settle();
  await openFile('regression.json');
  await openFile('patch.noe');
  equal(await page.locator('#evidence-select').inputValue(), 'regression.json', 'returning to the program keeps the chosen report');
  await openFile('research.noe');
  equal(await page.locator('#evidence-select').inputValue(), 'research.json', 'a different program brings its own report');
  await page.selectOption('#evidence-select', 'patch.json');
  await settle();
  equal(await status(), 'Needs a fix', 'a report for another program does not bind');
  await page.click('#goto-diagnostic');
  await settle();
  equal(await page.locator('.editor-tab.active').getAttribute('data-file'), 'patch.json', 'the diagnostic opens the report');
  equal(await page.locator('#program-select').inputValue(), 'research.noe', 'following a diagnostic does not change the draft');
  await openFile('patch.noe');
  equal(await page.locator('#evidence-select').inputValue(), 'patch.json');

  // 22. One press records one decision, however it arrives.
  const idle = () => page.waitForFunction(() => document.querySelector('#footer-status').textContent.startsWith('Showing saved decision'));
  let recorded = (await ask('history')).ok.length;
  await page.evaluate(() => { const button = document.querySelector('#run-button'); button.click(); button.click(); });
  await idle();
  await settle();
  equal((await ask('history')).ok.length, recorded + 1, 'two presses in one moment record once');
  await page.locator('#code-editor').focus();
  await page.keyboard.down('Meta');
  await page.keyboard.down('Enter');
  await idle();
  await settle();
  await page.keyboard.down('Enter');
  await page.keyboard.down('Enter');
  await settle();
  await page.keyboard.up('Enter');
  await page.keyboard.up('Meta');
  equal((await ask('history')).ok.length, recorded + 2, 'a held shortcut records once');

  // 23. A ledger that cannot be read is not shown as an empty one.
  const invoked = '**/__invoke';
  await page.route(invoked, async route => {
    if (JSON.parse(route.request().postData()).op !== 'history') return route.continue();
    await route.fulfill({ json: { error: { phase: 'storage', message: 'Could not complete this request. Consult history before retrying.' } } });
  });
  await page.click('[data-view="history"]');
  await page.click('#refresh-history');
  await page.waitForFunction(() => document.querySelector('#history-count').textContent === 'unread');
  ok((await text('#history-table')).includes('Run history could not be read.'), 'the failure is named');
  equal(await page.locator('.history-row').count(), 0);
  await page.unroute(invoked);
  await page.click('#refresh-history');
  await page.waitForSelector('.history-row');
  equal(await text('#history-count'), String(recorded + 2), 'the count returns with the ledger');

  // 24. Text from a record is shown as text, even when the record is not what the core wrote.
  await page.route(invoked, async route => {
    if (JSON.parse(route.request().postData()).op !== 'open') return route.continue();
    const response = await route.fetch();
    const reply = await response.json();
    reply.ok.record.receipt.status = '<i id="injected">passed</i>';
    await route.fulfill({ response, json: reply });
  });
  await page.locator('.history-row').first().click();
  await page.waitForFunction(() => document.querySelector('#run-status').textContent.includes('injected'));
  ok((await page.locator('#run-status').textContent()).includes('<i id="injected">'), 'the altered status is shown as written');
  equal(await page.locator('#injected').count(), 0, 'a status is never treated as markup');
  await page.unroute(invoked);

  // 25. Files are never replaced without being asked.
  await page.click('[data-view="history"]');
  await page.locator('.history-row').first().click();
  await page.waitForFunction(() => document.querySelector('#run-status').textContent.includes('Passed'));
  const fileCount = () => page.locator('#file-tree [data-file]').count();
  let files = await fileCount();
  await page.click('#banner-open');
  await settle();
  equal(await fileCount(), files + 2, 'a record opens as its own pair of files');
  const opened = await page.locator('.editor-tab.active').getAttribute('data-file');
  await openFile(opened.replace('.noe', '.json'));
  await page.fill('#code-editor', (await page.inputValue('#code-editor')).replace('"passed": 12', '"passed": 10'));
  await settle();
  await page.click('[data-view="history"]');
  await page.locator('.history-row').first().click();
  await page.waitForFunction(() => document.querySelector('#run-status').textContent.includes('Passed'));
  await page.click('#banner-open');
  await settle();
  equal(await fileCount(), files + 4, 'opening it again keeps the edited copy');
  equal(await page.locator('.editor-tab.active').getAttribute('data-file'), opened.replace('.noe', '-2.noe'));
  files += 4;
  await palette('Create a new file');
  await page.fill('#new-file-name', 'fork.json');
  await page.click('#create-file');
  ok((await text('#toast')).includes('kept for forks'), 'the fork files cannot be created by hand');
  await page.click('#app-dialog [data-close]');
  await openFile('patch.json');
  await page.fill('#code-editor', reportText.replace('"passed": 12', '"passed": 9'));
  await settle();
  await page.keyboard.press('Meta+,');
  await page.click('#restore-examples');
  await page.waitForFunction(() => document.querySelector('#app-dialog').textContent.includes('Replace your edits?'));
  ok((await text('#app-dialog')).includes('patch.json'), 'the edited file is named before it is replaced');
  await page.click('#confirm-restore');
  await settle();
  await openFile('patch.json');
  equal(await page.inputValue('#code-editor'), reportText, 'the shipped report is back');
  equal(await fileCount(), files);

  // 26. Any one file can be exported.
  await openFile('patch.noe');
  await palette('Export the open file');
  await page.waitForFunction(() => document.querySelector('#toast').textContent.includes('patch.noe'));
  equal(readFileSync(join(exportsDir, 'patch.noe'), 'utf8'), source, 'the file is written as it is in the editor');

  // 27. Compare a pinned rule to an edit and replay a real solver witness.
  await openFile('continuity.noe');
  const continuity = await page.inputValue('#code-editor');
  const countBefore = (await ask('history')).ok.length;
  const dialog = page.getByRole('dialog', { name: 'Analyze program' });
  const action = name => dialog.getByRole('button', {name, exact: true}).click();
  await palette('Analyze draft');
  await action('Pin baseline');
  await page.keyboard.press('Escape');
  const changed = continuity.replace('hasReply and not withdrawn', 'hasReply or not withdrawn');
  await page.fill('#code-editor', changed);
  await page.click('#analyze-button');
  await action('Add invariant');
  await page.getByLabel('invariant name').fill('Withdrawn replies never pass');
  await page.getByLabel('invariant rule').fill('not withdrawn');
  await page.keyboard.press('Meta+Enter');
  await action('Run analysis');
  if (solver) {
    await dialog.getByText('Wider acceptance').waitFor();
    await dialog.getByText('violated').waitFor();
    const violation = dialog.locator('.analysis-case').filter({hasText:'Violation ·'});
    ok((await violation.innerText()).includes('withdrawn = true'), 'a withdrawn reply can pass');
    await shot('13-analysis');
    await violation.getByRole('button',{name:'Load candidate draft'}).click();
    await settle();
    equal((await ask('history')).ok.length, countBefore, 'analysis and modal keyboard actions do not record');
    equal(await text('#titlebar-context'), 'witness.json');
    equal(JSON.parse(await page.inputValue('#code-editor')).facts.withdrawn, true);
    await page.click('#run-button');
    await page.waitForFunction(() => document.querySelector('#run-status').textContent.includes('Passed'));
    equal((await ask('history')).ok.length, countBefore + 1, 'explicit grant records once');
    await openFile('continuity.noe');
    equal(await page.inputValue('#code-editor'), changed, 'candidate edits are preserved in the source file');
  } else {
    await dialog.getByText(/Unresolved/).waitFor();
    await action('Close');
    await dialog.waitFor({ state: 'hidden' });
    equal((await ask('history')).ok.length, countBefore);
  }

  // 28. Exercise real project files and a complete mistake, capture and repair cycle.
  await openFile('patch.noe');
  const project = page.getByRole('dialog', { name: 'Decision projects' });
  const click = name => project.getByRole('button', { name, exact: true }).click({ timeout: 10000 });
  const sourceBox = project.getByLabel('Program source');
  const projectCount = (await ask('history')).ok.length;
  await page.click('#projects-button');
  await click('Create project');
  const original = await sourceBox.inputValue();
  const mistake = original.replace('passed == total', 'passed >= total');
  await click('Pin baseline');
  await click('Add invariant');
  await project.getByLabel('invariant name').fill('Possible counts');
  await project.getByLabel('invariant rule').fill('passed <= total');
  await sourceBox.fill(mistake);
  if (solver) {
    const violation = project.locator('.pj-card').filter({hasText:'Violation · Possible counts'});
    await violation.getByRole('button',{name:'Save as regression'}).click({timeout:12000});
    await project.getByLabel('Case name').fill('Keep counts possible');
    await click('Save case');
    await project.getByText('Choose an intended outcome before saving.').waitFor();
    await project.getByLabel('Expected outcome').selectOption('failed');
    await click('Save case');
    await project.getByText('Regression',{exact:true}).waitFor();
    await project.getByText('Project · failed',{exact:true}).waitFor();
    await shot('14-project-regression');
    await sourceBox.fill(original);
    await project.getByText('Project · passed',{exact:true}).waitFor();
    await shot('15-project-fixed');
  } else {
    await project.getByText('Project · unresolved',{exact:true}).waitFor();
    await sourceBox.fill(original);
  }
  await click('Save project');
  await project.getByLabel('File name').fill('Cycle');
  await click('Save file');
  await project.getByText('Saved Cycle.noesis.json').waitFor();
  const path = join(exportsDir, 'Projects', 'Cycle.noesis.json');
  const stored = JSON.parse(readFileSync(path,'utf8'));
  equal(stored.programs[0].source, original);
  equal(stored.programs[0].baseline, original);
  equal(stored.programs[0].policy.invariants[0].rule, 'passed <= total');
  if (solver) equal(stored.programs[0].cases[0].expect.outcome,'failed');
  await page.reload();
  await page.click('#projects-button');
  await click('Cycle.noesis.json');
  equal(await sourceBox.inputValue(),original);
  await sourceBox.fill(mistake);
  if(solver) await project.getByText('Regression',{exact:true}).waitFor();
  await click('Export report');
  await project.getByText(/Saved to .*review\.json/).waitFor();
  const report = JSON.parse(readFileSync(join(exportsDir, readdirSync(exportsDir).find(name=>name.endsWith('.review.json'))),'utf8'));
  equal(report.status,solver?'failed':'unresolved');
  const external = JSON.stringify({...stored,name:'Changed externally'});
  writeFileSync(path,external);
  await click('Save project');
  await page.waitForFunction(()=>/changed|conflict/i.test(document.querySelector('.pj-message').textContent));
  equal(readFileSync(path,'utf8'),external,'conflict preserves external edit');
  await click('Save as');
  await project.getByLabel('File name').fill('Cycle-copy');
  await click('Save file');
  await project.getByText('Saved Cycle-copy.noesis.json').waitFor();
  await sourceBox.fill('incomplete draft');
  await click('Library');
  await project.getByRole('button',{name:/Recover My decisions/}).waitFor();
  await page.reload();
  await page.click('#projects-button');
  await project.getByRole('button',{name:/Recover My decisions/}).click();
  equal(await sourceBox.inputValue(),'incomplete draft','recover incomplete source after restart');
  equal((await ask('history')).ok.length,projectCount,'no project operation grants or records decisions');
  // 29. Show the difference between today's green review and earlier obligations.
  await click('Library');
  await click('Compare examples');
  const historical = project.locator('.pj-history-result');
  await historical.getByText(solver ? 'History · failed' : 'History · unresolved',{exact:true}).waitFor();
  if(solver) equal(await historical.locator('p').innerText(),'Current project alone · passed');
  ok((await project.locator('.pj-replay').first().innerText()).includes('Impossible count'),'replays the deleted case');
  await shot('16-history');
  await click('Export history');
  await project.getByText(/Saved to .*history\.json/).waitFor();
  const compared = JSON.parse(readFileSync(join(exportsDir,'Green-but-weaker.history.json'),'utf8'));
  equal(compared.status,solver?'failed':'unresolved');
  equal(compared.programs.length,2);
  await click('Change snapshot');
  await click('From library');
  await click('Cycle.noesis.json');
  await historical.waitFor();
  equal(await project.locator('.pj-review summary').filter({hasText:'Program removed'}).count(),1);
  equal((await ask('history')).ok.length,projectCount,'historical review never records decisions');
  await click('Back to drafts');

  // 30. Reopen only a portable export in the local file library.
  await page.reload();
  await page.click('#projects-button');
  await click('Compare examples');
  await click('Export bundle');
  await click('Save bundle');
  await project.getByText(/Saved to .*noesis-bundle\.json/).waitFor();
  const artifact = 'Green-but-weaker.noesis-bundle.json';
  const contents = readFileSync(join(exportsDir,artifact),'utf8');
  equal(JSON.parse(contents).claim.status,compared.status);
  writeFileSync(join(exportsDir,'Projects',artifact),contents);
  await click('Library');
  await click(artifact);
  await project.getByText('Not verified locally').waitFor();
  equal(await project.locator('textarea').count(),0);
  await click('Verify locally');
  const verdict = project.locator('.pj-bundle-verdict');
  await verdict.waitFor();
  ok((await verdict.innerText()).includes(solver ? 'Claims · reproduced' : 'Claims · unresolved'));
  await shot('17-bundle');
  await click('Export independent review');
  await project.getByText(/Saved to .*independent\.json/).waitFor();
  equal(JSON.parse(readFileSync(join(exportsDir,'Green-but-weaker.independent.json'),'utf8')).policy,compared.status);
  await click('Create editable copy');
  await historical.waitFor();
  equal(readFileSync(join(exportsDir,'Projects',artifact),'utf8'),contents);
  equal((await ask('history')).ok.length,projectCount,'review and extraction do not alter the ledger');
  await click('Back to drafts');

  equal(problems.length, 0, problems.join('\n'));
  console.log(`${checks} interface checks passed against the engine.`);
} finally {
  await browser.close();
  server.close();
  bridge.stdin.end();
  bridge.kill();
  rmSync(scratch, { recursive: true, force: true });
}
