/* Noesis Editor — dependency-free interface.
   Every decision is made by the Rust core behind one host command. This file
   edits text, asks the host, and renders what came back. */
import { createProjects } from './projects.js';
import { createAnalysis } from './analysis.js';

const $ = (selector, context = document) => context.querySelector(selector);
const $$ = (selector, context = document) => [...context.querySelectorAll(selector)];
const escapeHTML = value => String(value ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const icon = (name, extra = '') => `<svg class="icon ${extra}" aria-hidden="true"><use href="#i-${name}"/></svg>`;
const short = id => { const text = String(id ?? ''); return text.length > 12 ? `${text.slice(0, 8)}…` : text; };
const pretty = value => JSON.stringify(value, null, 2);
const STORAGE_KEY = 'noesis.editor.workspace.v1';
const FORK_PROGRAM = 'fork.noe';
const FORK_EVIDENCE = 'fork.json';
const invoke = window.__TAURI__?.core?.invoke ?? null;

/* One way to the host. A failure is always a diagnostic: { message, phase, line?, column? }. */
async function call(op, input = null) {
  if (!invoke) throw { phase: 'shell', message: 'The host is not connected. Open this interface with the Noesis Editor desktop shell.' };
  try { return await invoke('noesis', { op, input }); }
  catch (error) { throw error && typeof error === 'object' && 'message' in error ? error : { phase: 'shell', message: String(error) }; }
}

const DEFAULT_README = `# Decisions

A workspace for Noesis programs and the reports they assess.

## Draft
A draft pairs one program (.noe) with one report (.json).
Pick both above the editor. The preview updates as you type
and records nothing.

## Decide
Allow & run grants one assessment and records the decision.
Record denial saves the same request with the grant withheld.
Either way you get an attempt and a receipt in the local ledger.

## Fork
Open a saved decision and choose Fork evidence. The program is
locked to the parent's. Change a fact, grant a new assessment,
and read Changes to see which beliefs and checks moved.

## Verify
A saved decision is replayed when you open it. Trace shows the
result as a consistency check. Use Run history to verify an
exported record file.

## The language
familiar NAME { intent, input, belief, propose assess when,
sandbox wasm, check, view }. Types are int and bool.
Operators: and, or, not, ==, !=, <, <=, >, >=.
Comments start with #.

## Limits
A pass describes the report you supplied. It cannot establish
that the facts are true or where they came from.
`;

const NEW_PROGRAM = `# Describe one decision.
familiar Draft {
  intent "Describe what this decision assesses"
  input count: int
  input ready: bool

  belief enough = count > 0

  propose assess when count > 0
  sandbox wasm
  check "Has at least one" = enough
  check "Marked ready" = ready

  view "Draft" {
    show count "Count"
    show ready "Ready"
  }
}
`;
const NEW_REPORT = `${pretty({ revision: 'r01', facts: { count: 1, ready: true } })}\n`;

const defaults = {
  projectName: 'Decisions',
  files: {}, activeFile: 'patch.noe', openTabs: ['patch.noe', 'patch.json'],
  program: 'patch.noe', evidence: 'patch.json',
  settings: { fontSize: 13, sidebarWidth: 276, sidebar: 'open' },
  fork: null, lastRecord: null
};
let saved = null;
try { saved = JSON.parse(localStorage.getItem(STORAGE_KEY)); } catch (_) { /* Fresh workspace. */ }
const state = { ...defaults, ...(saved && typeof saved === 'object' ? saved : {}) };
state.files = saved?.files && Object.entries(saved.files).every(([name, value]) => typeof name === 'string' && typeof value === 'string') ? saved.files : {};
state.settings = { ...defaults.settings, ...state.settings };
// Settings saved before the Coven shell carried a theme and its larger default type size.
if ('theme' in state.settings) { delete state.settings.theme; if (state.settings.fontSize === 14) state.settings.fontSize = 13; }
state.openTabs = (Array.isArray(state.openTabs) ? state.openTabs : defaults.openTabs).filter(name => typeof name === 'string');
if (state.fork && !(typeof state.fork.parent === 'string' && typeof state.fork.source === 'string')) state.fork = null;

let view = 'editor';
let outputTab = 'overview';
let mode = 'draft';          // 'draft' shows the live preview, 'record' shows a saved decision
let about = null;
let preview = null;          // the host's plan for the current draft
let diagnostic = null;       // why the current draft has no plan
let previewSeq = 0;
let openSeq = 0;
let previewTimer;
let bundle = null;           // { record, diff, validation } for the open saved decision
let comparison = null;       // { with, diff } when Changes compares against another record
let ledgerRows = [];
let ledgerError = null;      // why the ledger could not be listed
let busy = false;
let toastTimer;
let saveTimer;
let commandIndex = 0;
let matchingCommands = [];
let storageAvailable = true;

function toast(message) {
  $('#toast').textContent = message;
  $('#toast').hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { $('#toast').hidden = true; }, 4200);
}
const report = error => toast(error?.message || 'Something went wrong.');

function saveNow() {
  clearTimeout(saveTimer);
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
    storageAvailable = true;
    $('#save-status').innerHTML = `${icon('check')}Saved locally`;
  } catch (_) {
    if (storageAvailable) toast('Local storage is unavailable or full. Export your workspace from Settings, or one file from quick actions, to keep a copy.');
    storageAvailable = false;
    $('#save-status').textContent = 'Not saved · export a copy';
  }
}
function saveSoon() {
  $('#save-status').textContent = 'Saving…';
  clearTimeout(saveTimer);
  saveTimer = setTimeout(saveNow, 350);
}

/* Files leave the editor through the host, which writes only to the downloads folder. */
async function exportFile(name, contents) {
  try {
    const result = await call('export', { name, contents: typeof contents === 'string' ? contents : pretty(contents) });
    toast(`Saved to ${result.path}`);
  } catch (error) { report(error); }
}

const projectSlug = () => String(state.projectName).toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '') || 'workspace';
const filesOf = extension => Object.keys(state.files).filter(name => name.endsWith(extension));
const isProgram = name => name.endsWith('.noe');
const isReport = name => name.endsWith('.json');
const forkLocked = name => Boolean(state.fork) && name === FORK_PROGRAM;
const forkFile = name => name === FORK_PROGRAM || name === FORK_EVIDENCE;
const RESERVED = `${FORK_PROGRAM} and ${FORK_EVIDENCE} are kept for forks. Choose another name.`;

const clamp = (value, low, high, fallback) => Math.max(low, Math.min(high, Number(value) || fallback));

function applySettings() {
  const root = document.documentElement;
  const size = clamp(state.settings.fontSize, 12, 16, 13);
  // Only macOS draws its window controls over the content.
  root.dataset.platform = /Mac/i.test(navigator.userAgent) ? 'macos' : 'other';
  root.style.setProperty('--editor-size', `${size}px`);
  root.style.setProperty('--editor-leading', `${Math.round(size * 1.7)}px`);
  root.style.setProperty('--sidebar-w', `${clamp(state.settings.sidebarWidth, 220, 420, 276)}px`);
  setSidebar(state.settings.sidebar !== 'collapsed');
}

function setSidebar(open) {
  state.settings.sidebar = open ? 'open' : 'collapsed';
  $('#app').dataset.sidebar = state.settings.sidebar;
  const toggle = $('#sidebar-toggle');
  toggle.setAttribute('aria-pressed', String(!open));
  toggle.setAttribute('aria-label', open ? 'Collapse sidebar' : 'Expand sidebar');
  toggle.title = `${open ? 'Collapse' : 'Expand'} sidebar (⌘B)`;
}

/* The chip beside the workspace name says what the card is showing. */
function updateContext() {
  $('#titlebar-context').textContent = view === 'history' ? 'run history' : state.activeFile || 'no file';
}

/* The draft is the selected program, the selected report, and the parent when forking. */
function draft() {
  return {
    programFile: state.program, evidenceFile: state.evidence,
    source: state.fork ? state.fork.source : state.files[state.program] ?? '',
    evidence: state.files[state.evidence] ?? '',
    parent: state.fork ? state.fork.parent : null
  };
}

/* A source diagnostic carries a position in the program. A JSON diagnostic carries
   one in the report. A binding or validation diagnostic is about the report as a whole. */
function diagnosticFile() {
  if (!diagnostic) return null;
  if (diagnostic.phase === 'json') return state.evidence;
  if (diagnostic.phase === 'source') return state.program;
  if (diagnostic.phase === 'binding' || diagnostic.phase === 'validation') return state.evidence;
  return null;
}
const phaseLabel = phase => ({ source: 'Program', json: 'Evidence', binding: 'Evidence', validation: 'Evidence', storage: 'Ledger', shell: 'Host', editor: 'Draft' }[phase] || 'Draft');

function schedulePreview() {
  clearTimeout(previewTimer);
  previewTimer = setTimeout(refreshPreview, 180);
}

async function refreshPreview() {
  clearTimeout(previewTimer);
  const seq = ++previewSeq;
  const d = draft();
  let next = null, problem = null;
  if (!state.fork && !Object.hasOwn(state.files, d.programFile)) problem = { phase: 'editor', message: 'Choose a .noe program to draft a decision.' };
  else if (!Object.hasOwn(state.files, d.evidenceFile)) problem = { phase: 'editor', message: 'Choose a .json report to use as evidence.' };
  else {
    try { next = await call('preview', { source: d.source, evidence: d.evidence }); }
    catch (error) { problem = error; }
  }
  if (seq !== previewSeq) return;
  preview = next; diagnostic = problem;
  updateHighlight(); renderDecision();
}

function renderProject() {
  $('#project-name').textContent = state.projectName;
  $('#project-slug').textContent = projectSlug();
  $('#file-total').textContent = Object.keys(state.files).length;
  $('#file-tree').innerHTML = Object.keys(state.files).map(name => `<button class="file-item ${name === state.activeFile ? 'active' : ''}" data-file="${escapeHTML(name)}">${fileIcon(name)}<span>${escapeHTML(name)}</span></button>`).join('');
  $$('#file-tree [data-file]').forEach(button => button.onclick = () => openFile(button.dataset.file));
}

function fileIcon(name) {
  if (isProgram(name)) return '<span class="file-icon">N</span>';
  if (isReport(name)) return '<span class="file-icon json">{ }</span>';
  return `<span class="file-icon md">${icon('file')}</span>`;
}

function renderTabs() {
  $('#editor-tabs').innerHTML = state.openTabs.map(name => `<button class="editor-tab ${name === state.activeFile ? 'active' : ''}" role="tab" aria-selected="${name === state.activeFile}" data-file="${escapeHTML(name)}">${fileIcon(name)}${escapeHTML(name)}${name === state.activeFile ? '<span class="tab-dot"></span>' : ''}</button>`).join('') + `<button class="icon-button small" id="new-tab" aria-label="New file" title="New file">${icon('plus')}</button>`;
  $$('#editor-tabs [data-file]').forEach(button => button.onclick = () => openFile(button.dataset.file));
  $('#new-tab').onclick = newFileDialog;
  $('#editor-tabs .editor-tab.active')?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
}

function renderDraftBar() {
  const option = (name, chosen) => `<option value="${escapeHTML(name)}" ${name === chosen ? 'selected' : ''}>${escapeHTML(name)}</option>`;
  const programs = filesOf('.noe'), reports = filesOf('.json');
  $('#program-select').innerHTML = programs.length ? programs.map(name => option(name, state.program)).join('') : '<option value="">No program</option>';
  $('#evidence-select').innerHTML = reports.length ? reports.map(name => option(name, state.evidence)).join('') : '<option value="">No report</option>';
  $('#program-select').disabled = Boolean(state.fork);
  $('#fork-chip').hidden = !state.fork;
  if (state.fork) $('#fork-label').textContent = `Fork of ${short(state.fork.parent)} · program locked`;
}

/* Colour a program or a report. Anything else is shown as plain text. */
const PROGRAM_TOKENS = /(#[^\n]*)|("(?:\\.|[^"\\\n])*")|\b(familiar|intent|input|belief|propose|assess|when|sandbox|wasm|check|view|show)\b|\b(and|or|not)\b|\b(int|bool|true|false)\b|\b(\d+)\b/g;
const PROGRAM_KINDS = ['comment', 'string', 'keyword', 'operator', 'function', 'number'];
const REPORT_TOKENS = /("(?:\\.|[^"\\\n])*")(\s*:)?|\b(true|false|null)\b|(-?\b\d+(?:\.\d+)?(?:[eE][+-]?\d+)?\b)/g;

function highlight(code) {
  const program = isProgram(state.activeFile);
  if (!program && !isReport(state.activeFile)) return escapeHTML(code) + '\n';
  let result = '', index = 0;
  for (const match of code.matchAll(program ? PROGRAM_TOKENS : REPORT_TOKENS)) {
    result += escapeHTML(code.slice(index, match.index));
    let kind, text = match[0], tail = '';
    if (program) kind = PROGRAM_KINDS[match.slice(1).findIndex(group => group !== undefined)];
    else if (match[1]) { kind = match[2] ? 'keyword' : 'string'; text = match[1]; tail = match[2]; }
    else kind = match[3] ? 'function' : 'number';
    result += `<span class="syntax-${kind}">${escapeHTML(text)}</span>${escapeHTML(tail)}`;
    index = match.index + match[0].length;
  }
  return result + escapeHTML(code.slice(index)) + '\n';
}

function renderEditor() {
  const code = state.files[state.activeFile] || '';
  const editor = $('#code-editor');
  editor.value = code;
  editor.readOnly = forkLocked(state.activeFile);
  $('#editor-path').textContent = `${projectSlug()} / ${state.activeFile}${editor.readOnly ? ' · locked to the parent' : ''}`;
  $('#language-label').textContent = isProgram(state.activeFile) ? 'Noesis' : isReport(state.activeFile) ? 'JSON' : 'Text';
  editor.setAttribute('aria-label', `Code editor — ${state.activeFile}`);
  updateHighlight();
  editor.scrollTop = 0; editor.scrollLeft = 0;
  syncScroll(); cursorPosition();
}

function updateHighlight() {
  const code = $('#code-editor').value;
  $('#code-highlight').innerHTML = highlight(code);
  const lines = code.split('\n').length;
  const marked = diagnostic && diagnosticFile() === state.activeFile ? diagnostic.line : null;
  $('#line-numbers').innerHTML = Array.from({ length: lines }, (_, i) => `<div${i + 1 === marked ? ' class="error-line"' : ''}>${i + 1}</div>`).join('');
  $('#editor-lines').textContent = `${lines} lines`;
}

function syncScroll() {
  const editor = $('#code-editor');
  $('#code-highlight').style.transform = `translate(${-editor.scrollLeft}px, ${-editor.scrollTop}px)`;
  $('#line-numbers').style.transform = `translateY(${-editor.scrollTop}px)`;
}

function cursorPosition() {
  const editor = $('#code-editor');
  const before = editor.value.slice(0, editor.selectionStart).split('\n');
  $('#cursor-position').textContent = `Ln ${before.length}, Col ${before.at(-1).length + 1}`;
}

/* Opening a file changes the draft only when it changes that half of it. A program
   that is not yet the draft's program brings its same-named report, and a report that
   is not yet the evidence brings its same-named program. Returning to a file already
   in the draft never re-pairs it, so a pairing chosen in the toolbar survives moving
   between tabs. */
function selectForDraft(name) {
  const sibling = extension => name.replace(/\.[^.]+$/, extension);
  if (isProgram(name) && !state.fork && name !== state.program) {
    state.program = name;
    if (Object.hasOwn(state.files, sibling('.json'))) state.evidence = sibling('.json');
  } else if (isReport(name) && name !== state.evidence) {
    state.evidence = name;
    if (!state.fork && Object.hasOwn(state.files, sibling('.noe'))) state.program = sibling('.noe');
  }
}

function openFile(name, { keepDecision = false, pair = true } = {}) {
  if (!Object.hasOwn(state.files, name)) return;
  const before = `${state.program}\n${state.evidence}`;
  state.activeFile = name;
  if (!state.openTabs.includes(name)) state.openTabs.push(name);
  if (state.openTabs.length > 6) state.openTabs.shift();
  if (pair) selectForDraft(name);
  if (!keepDecision && before !== `${state.program}\n${state.evidence}`) mode = 'draft';
  switchView('editor');
  renderProject(); renderTabs(); renderDraftBar(); renderEditor(); saveSoon();
  refreshPreview();
}

function switchView(next) {
  view = next === 'history' ? 'history' : 'editor';
  $$('.view').forEach(element => { element.hidden = element.id !== `view-${view}`; });
  $$('[data-view]').forEach(button => button.setAttribute('aria-pressed', String(button.dataset.view === view)));
  updateContext();
  history.replaceState(null, '', `#${view}`);
  if (view === 'history') loadHistory();
}

function setOutput(next) {
  outputTab = next;
  $$('[data-output]').forEach(button => { button.classList.toggle('active', button.dataset.output === next); button.setAttribute('aria-selected', button.dataset.output === next); });
  renderOutput();
}

/* What the panels describe: the open saved decision, or the live plan for the draft. */
function subject() {
  if (mode === 'record' && bundle) {
    const r = bundle.record, receipt = r.receipt;
    const ran = receipt.started === true && receipt.checks.length > 0;
    return {
      saved: true, r, status: receipt.status, reason: receipt.reason, ran,
      checks: r.rules.map((rule, i) => ({ label: rule.label, rule: rule.rule, result: receipt.status === 'unknown' ? 'unknown' : ran ? (receipt.checks[i]?.passed ? 'passed' : 'failed') : 'not run' }))
    };
  }
  if (preview) return { saved: false, r: preview, status: 'draft', reason: '', ran: false, checks: preview.rules.map(rule => ({ label: rule.label, rule: rule.rule, result: 'pending' })) };
  return null;
}
const statusTone = status => status === 'passed' ? '' : status === 'failed' || status === 'unknown' ? 'error' : status === 'draft' ? 'neutral' : 'warn';
const title = value => { const text = String(value ?? ''); return text.charAt(0).toUpperCase() + text.slice(1); };

/* The seven steps of a decision, for the inspector and the Trace tab. */
function decisionPath(s) {
  const r = s.r, saved = s.saved, status = s.status;
  const started = saved ? r.receipt.started === true : null;
  return [
    { name: 'Eligibility', value: String(r.guard.value), detail: r.guard.rule, tone: r.guard.value ? 'ok' : 'off' },
    { name: 'Proposal', value: r.proposal.action, detail: `by ${r.proposal.by}`, tone: r.proposal.action === 'assess' ? 'ok' : 'off' },
    { name: 'Host grant', value: !saved ? 'pending' : r.granted ? 'granted' : 'withheld', detail: !saved ? 'decided when you record' : 'for this attempt only', tone: !saved ? 'off' : r.granted ? 'ok' : 'off' },
    { name: 'Wasm compilation', value: !saved ? 'pending' : r.sandbox.moduleHash ? 'compiled' : status === 'blocked' ? 'unconfirmed' : 'none', detail: saved && r.sandbox.moduleHash ? 'one function per check' : '', tone: saved && r.sandbox.moduleHash ? 'ok' : status === 'blocked' ? 'bad' : 'off' },
    { name: 'Module validation', value: saved && r.sandbox.imports === 0 ? '0 imports' : saved ? 'unconfirmed' : 'pending', detail: '', tone: saved && r.sandbox.imports === 0 ? 'ok' : 'off' },
    { name: 'Execution', value: !saved ? 'pending' : started ? 'started' : status === 'unknown' ? 'unknown' : 'idle', detail: '', tone: started ? 'ok' : status === 'unknown' ? 'bad' : 'off' },
    { name: 'Receipt', value: saved ? status : 'none', detail: saved ? s.reason : 'a draft has no receipt', tone: !saved ? 'off' : status === 'passed' ? 'ok' : status === 'failed' || status === 'unknown' ? 'bad' : 'off' }
  ];
}
const toneIcon = tone => tone === 'ok' ? 'check' : tone === 'bad' ? 'x' : 'minus';

function renderDecision() {
  const s = subject();
  const draftReady = Boolean(preview) && !busy;
  $('#run-button').disabled = !draftReady;
  $('#deny-button').disabled = !draftReady;
  $('#export-run').disabled = !(mode === 'record' && bundle);
  $('#clear-output').disabled = mode !== 'record';
  $('#fork-button').disabled = !(mode === 'record' && bundle && bundle.record.receipt.status !== 'unknown') || busy;
  $('#cancel-fork').disabled = busy;
  $('#inspector-title').textContent = mode === 'record' && bundle ? 'Saved decision' : 'Draft preview';

  const pill = $('#run-status');
  if (!s) {
    pill.className = `status-pill ${diagnostic ? 'error' : 'neutral'}`;
    pill.textContent = diagnostic ? 'Needs a fix' : 'Draft';
    $('#checks-value').textContent = '—';
    $('#checks-caption').textContent = 'Checks declared';
    ['#summary-proposal', '#summary-grant', '#summary-wasm'].forEach(id => { $(id).textContent = '—'; });
    $('#execution-flow').innerHTML = `<p class="muted-small">${diagnostic ? 'Fix the draft to follow its path.' : 'Write a program to follow its path.'}</p>`;
  } else {
    const passed = s.checks.filter(check => check.result === 'passed').length;
    pill.className = `status-pill ${statusTone(s.status)}`;
    pill.innerHTML = s.status === 'passed' ? `${icon('check')}Passed` : escapeHTML(title(s.status));
    $('#checks-value').textContent = s.ran ? `${passed} / ${s.checks.length}` : String(s.checks.length);
    $('#checks-caption').textContent = s.ran ? 'Checks passed' : s.saved ? 'Checks not run' : 'Checks declared';
    const path = decisionPath(s);
    $('#summary-proposal').textContent = `${s.r.proposal.action} · ${s.r.proposal.by}`;
    $('#summary-grant').textContent = path[2].value;
    $('#summary-wasm').textContent = path[5].value;
    $('#execution-flow').innerHTML = [path[0], path[1], path[2], path[5], path[6]].map(step => `<div class="flow-row ${step.tone}">${icon(toneIcon(step.tone))}<span>${escapeHTML(step.name)}</span><small>${escapeHTML(step.value)}</small></div>`).join('');
  }

  const checksCount = $('#checks-count');
  checksCount.textContent = s ? s.checks.length : 0;
  checksCount.className = `tab-count ${s?.ran ? (s.status === 'failed' ? 'bad' : 'good') : ''}`;
  const diff = activeDiff();
  $('#changes-count').textContent = diff ? diff.facts.length + diff.beliefs.length + diff.checks.length : 0;
  $('#result-time').textContent = mode === 'record' && bundle ? `${short(bundle.record.id)} · ${new Date(bundle.record.createdAt).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' })}` : '';

  const state$ = $('#draft-state');
  state$.className = `draft-state ${diagnostic ? 'bad' : ''}`;
  state$.textContent = diagnostic ? 'Draft needs a fix' : preview ? (preview.guard.value ? 'Eligible to assess' : 'Not eligible · would be recorded as skipped') : '';
  const line = $('#diagnostic-line');
  line.hidden = !diagnostic;
  if (diagnostic) line.textContent = `${phaseLabel(diagnostic.phase)} · ${diagnostic.message}`;
  $('#footer-status').textContent = busy ? 'Recording…' : mode === 'record' && bundle ? `Showing saved decision ${short(bundle.record.id)}. Edit a file to return to the draft.` : 'Nothing is recorded until you decide the grant.';
  renderOutput();
}

function activeDiff() {
  if (!(mode === 'record' && bundle)) return null;
  return comparison ? comparison.diff : bundle.diff;
}

const sectionLabel = text => `<div class="section-label output-label">${escapeHTML(text)}</div>`;
const resultIcon = result => result === 'passed' ? 'check' : result === 'failed' || result === 'unknown' ? 'x' : 'minus';

function renderOverview(s) {
  const r = s.r;
  let html = `<div class="decision-head"><div><strong>${escapeHTML(r.view.title)}</strong><span>${escapeHTML(r.familiar)} · ${escapeHTML(r.evidence.revision)}</span></div><p>${escapeHTML(r.intent)}</p></div>`;
  html += `<div class="field-grid">${r.view.fields.map(field => `<div><span>${escapeHTML(field.label)}</span><strong>${escapeHTML(field.value)}</strong></div>`).join('')}</div>`;
  html += sectionLabel('Derived beliefs');
  html += r.beliefs.length ? r.beliefs.map(belief => `<div class="rule-row ${belief.value ? '' : 'off'}">${icon(belief.value ? 'check' : 'minus')}<span class="rule-name">${escapeHTML(belief.name)}</span><code>${escapeHTML(belief.rule)}</code><span class="rule-result">${escapeHTML(belief.value)}</span></div>`).join('') : '<p class="muted-small">This program derives no beliefs.</p>';
  html += sectionLabel('Declared checks');
  html += s.checks.map(check => `<div class="rule-row ${check.result === 'passed' ? '' : check.result === 'failed' || check.result === 'unknown' ? 'bad' : 'off'}">${icon(resultIcon(check.result))}<span class="rule-name">${escapeHTML(check.label)}</span><code>${escapeHTML(check.rule)}</code><span class="rule-result">${escapeHTML(check.result)}</span></div>`).join('');
  if (s.saved) html += `<div class="console-complete ${s.status === 'passed' ? '' : s.status === 'failed' || s.status === 'unknown' ? 'failure' : 'quiet'}">${icon(s.status === 'passed' ? 'check' : s.status === 'failed' || s.status === 'unknown' ? 'x' : 'minus')}${escapeHTML(s.reason)}</div>`;
  else html += `<div class="console-complete quiet">${icon('info')}${r.guard.value ? 'A preview runs no check. Allow & run to assess, or record a denial.' : 'The program condition is false, so this would be recorded as skipped.'}</div>`;
  return html;
}

function renderTrace(s) {
  const r = s.r;
  let html = sectionLabel('Decision path') + decisionPath(s).map((step, i) => `<div class="path-row ${step.tone}"><span class="path-step">${i + 1}</span><span class="path-name">${escapeHTML(step.name)}</span><span class="path-value">${escapeHTML(step.value)}</span><span class="path-detail">${escapeHTML(step.detail)}</span></div>`).join('');
  if (s.saved) {
    const v = bundle.validation;
    const verdict = v.verified ? 'matched' : s.status === 'unknown' && !v.error ? 'unresolved' : 'mismatch';
    html += sectionLabel('Consistency check') + `<div class="path-row ${v.verified ? 'ok' : 'bad'}"><span class="path-step">${icon(v.verified ? 'check' : 'x')}</span><span class="path-name">Replay</span><span class="path-value">${verdict}</span><span class="path-detail">${escapeHTML(v.error || (v.verified ? 'digests, plan, module and checks agree with the record' : 'no dependable receipt exists for this attempt'))}</span></div>`;
  }
  const hashes = [['Program', r.sourceHash], ['Evidence', r.evidenceHash], ['Module', r.sandbox?.moduleHash], ['Attempt', r.attemptHash], ['Receipt', r.receiptHash]].filter(([, value]) => value);
  html += sectionLabel('Provenance · SHA-256') + hashes.map(([name, value]) => `<div class="hash-row"><span>${name}</span><code>${escapeHTML(value)}</code></div>`).join('');
  if (s.saved) html += `<details class="receipt-json"><summary>Receipt JSON</summary><pre>${escapeHTML(pretty(r.receipt))}</pre></details>`;
  return html;
}

function renderChanges() {
  const record = bundle.record;
  const others = ledgerRows.filter(row => row.id !== record.id);
  const chosen = comparison ? comparison.with : record.parent;
  const picker = others.length ? `<label class="compare-with"><span>Compared with</span><select id="compare-select"><option value="">${record.parent ? `Parent · ${escapeHTML(short(record.parent))}` : 'Choose a decision…'}</option>${others.filter(row => row.id !== record.parent).map(row => `<option value="${escapeHTML(row.id)}" ${row.id === chosen ? 'selected' : ''}>${escapeHTML(short(row.id))} · ${escapeHTML(row.revision)} · ${escapeHTML(row.status)}</option>`).join('')}</select></label>` : '';
  const diff = activeDiff();
  if (!diff) return `${picker}<div class="empty-output">${icon('fork')}Fork this decision, or choose another one, to see what changed.</div>`;
  const cell = value => value === null || value === undefined ? 'no result' : value === true ? 'true' : value === false ? 'false' : String(value);
  const checkCell = value => value === null || value === undefined ? 'no result' : value ? 'pass' : 'fail';
  const row = (kind, name, from, to, always = false) => `<div class="diff-row ${from !== to ? 'changed' : ''}"><span class="diff-kind">${kind}</span><span class="diff-name">${escapeHTML(name)}</span><span>${escapeHTML(from)}</span><span class="diff-arrow">${from !== to ? icon('arrow') : always ? '' : ''}</span><span>${escapeHTML(to)}</span></div>`;
  let rows = diff.facts.map(item => row('fact', item.name, cell(item.from), cell(item.to))).join('');
  rows += diff.beliefs.map(item => row('belief', item.name, cell(item.from), cell(item.to))).join('');
  rows += ['revision', 'planner', 'proposal', 'grant', 'status'].map(key => row('record', key, cell(diff[key][0]), cell(diff[key][1]), true)).join('');
  rows += diff.checks.map(item => row('check', item.name, checkCell(item.from), checkCell(item.to))).join('');
  const summary = `${diff.facts.length} input ${diff.facts.length === 1 ? 'change' : 'changes'} · ${diff.beliefs.length} belief ${diff.beliefs.length === 1 ? 'change' : 'changes'} · ${diff.checks.length} changed ${diff.checks.length === 1 ? 'check' : 'checks'}`;
  return `${picker}<div class="diff-head"><span></span><span></span><span>${comparison ? 'Other' : 'Parent'}</span><span></span><span>This decision</span></div>${rows}<div class="console-complete quiet">${icon('fork')}${summary}</div>`;
}

function renderOutput() {
  const container = $('#output-content');
  const s = subject();
  let banner = '';
  if (mode === 'record' && bundle) {
    const record = bundle.record;
    banner = `<div class="review-banner"><span>Saved decision ${escapeHTML(short(record.id))}${record.parent ? ` · fork of ${escapeHTML(short(record.parent))}` : ''}</span><span><button id="banner-fork"${busy ? ' disabled' : ''}>Fork evidence</button><button id="banner-open"${busy ? ' disabled' : ''}>Open in editor</button></span></div>`;
  } else if (state.fork) {
    banner = `<div class="review-banner"><span>Forking ${escapeHTML(short(state.fork.parent))} · edit ${FORK_EVIDENCE}, then decide the grant</span><span><button id="banner-leave"${busy ? ' disabled' : ''}>Leave the fork</button></span></div>`;
  }
  let content;
  if (!invoke) content = `<div class="diagnostic-card"><strong>Host not connected</strong><p>This interface is the Noesis Editor's window content. Start it with <code>cargo tauri dev</code> from <code>apps/editor</code>.</p></div>`;
  else if (!s) {
    const where = diagnosticFile();
    content = diagnostic
      ? `<div class="diagnostic-card"><strong>${escapeHTML(phaseLabel(diagnostic.phase))}${where ? ` · ${escapeHTML(where)}` : ''}</strong><p>${escapeHTML(diagnostic.message)}</p>${where ? `<button class="text-button" id="goto-diagnostic">${icon('arrow')}${diagnostic.line ? `Go to line ${diagnostic.line}` : `Open ${escapeHTML(where)}`}</button>` : ''}</div>`
      : `<div class="empty-output">${icon('test')}Preparing the preview…</div>`;
  } else if (outputTab === 'overview') content = renderOverview(s);
  else if (outputTab === 'trace') content = renderTrace(s);
  else content = s.saved ? renderChanges() : `<div class="empty-output">${icon('fork')}${state.fork ? 'Record this fork to compare it with its parent.' : 'Changes compares a saved fork with its parent.'}</div>`;
  container.innerHTML = banner + content;
  if ($('#banner-fork')) $('#banner-fork').onclick = startFork;
  if ($('#banner-open')) $('#banner-open').onclick = openRecordInEditor;
  if ($('#banner-leave')) $('#banner-leave').onclick = leaveFork;
  if ($('#goto-diagnostic')) $('#goto-diagnostic').onclick = goToDiagnostic;
  if ($('#compare-select')) $('#compare-select').onchange = event => compareWith(event.target.value);
}

function goToDiagnostic() {
  const file = diagnosticFile();
  if (!file || !Object.hasOwn(state.files, file)) return;
  const target = diagnostic;
  if (state.activeFile !== file) openFile(file, { keepDecision: true, pair: false });
  if (!target.line) return;
  const editor = $('#code-editor');
  const lines = editor.value.split('\n');
  const offset = lines.slice(0, target.line - 1).reduce((sum, text) => sum + text.length + 1, 0) + Math.max(0, (target.column || 1) - 1);
  editor.focus();
  editor.setSelectionRange(offset, offset);
  editor.scrollTop = Math.max(0, (target.line - 4) * parseFloat(getComputedStyle(editor).lineHeight));
  syncScroll(); cursorPosition();
}

/* Record the draft. The grant is the only thing this interface decides. */
async function record(granted) {
  if (busy) return;
  const d = draft();
  if (!(state.fork || Object.hasOwn(state.files, d.programFile)) || !Object.hasOwn(state.files, d.evidenceFile)) { toast('There is no draft to record.'); return; }
  busy = true; renderDecision();
  try {
    // Preview exactly what is about to be sent, so a decision is never made from a stale plan.
    try { await call('preview', { source: d.source, evidence: d.evidence }); }
    catch (error) { toast(`Fix the draft first: ${error?.message || 'the draft has a mistake.'}`); refreshPreview(); return; }
    const result = await call('run', { source: d.source, evidence: d.evidence, granted, parent: d.parent });
    showRecord(result);
    if (state.fork) { state.fork = null; renderDraftBar(); renderEditor(); }
    setOutput(result.diff ? 'changes' : 'overview');
    toast(`${title(result.record.receipt.status)} · ${result.record.receipt.reason}`);
    loadHistory();
  } catch (error) { report(error); }
  finally { busy = false; saveNow(); renderDecision(); }
}

function showRecord(result) {
  bundle = result; comparison = null; mode = 'record';
  state.lastRecord = result.record.id;
  renderDecision();
}

async function openRecord(id) {
  const seq = ++openSeq;
  try {
    const result = await call('open', { id });
    if (seq !== openSeq) return;
    showRecord(result);
    switchView('editor');
    setOutput(bundle.diff ? 'changes' : 'overview');
    saveSoon();
  } catch (error) { report(error); }
}

async function compareWith(id) {
  if (!bundle) return;
  if (!id) { comparison = null; renderDecision(); return; }
  const open = bundle.record.id;
  try {
    const diff = await call('compare', { a: id, b: open });
    if (bundle?.record.id !== open) return;
    comparison = { with: id, diff };
  } catch (error) {
    if (bundle?.record.id !== open) return;
    comparison = null; report(error);
  }
  renderDecision();
}

/* A fork keeps the parent's program and starts with no grant. */
function startFork() {
  if (busy) return;
  if (!bundle) { toast('Open a saved decision to fork it.'); return; }
  const parent = bundle.record;
  if (parent.receipt.status === 'unknown') { toast('Resolve the missing receipt before forking this attempt.'); return; }
  state.files[FORK_PROGRAM] = parent.source;
  state.files[FORK_EVIDENCE] = `${pretty({ revision: parent.evidence.revision, facts: parent.evidence.facts })}\n`;
  state.fork = { parent: parent.id, source: parent.source };
  state.program = FORK_PROGRAM; state.evidence = FORK_EVIDENCE;
  mode = 'draft';
  openFile(FORK_EVIDENCE);
  setOutput('overview');
  toast(`Forking ${short(parent.id)}. Change the evidence, then decide the grant.`);
}

function leaveFork() {
  if (busy || !state.fork) return;
  state.fork = null;
  renderDraftBar(); renderEditor(); saveSoon(); refreshPreview();
  toast('Left the fork. The files stay in your workspace.');
}

function openRecordInEditor() {
  if (!bundle) return;
  const r = bundle.record;
  if (busy) return;
  const stem = `run-${String(r.id).replace(/[^A-Za-z0-9_-]/g, '-').slice(0, 8)}`;
  const evidence = `${pretty({ revision: r.evidence.revision, facts: r.evidence.facts })}\n`;
  try {
    const base = loadPair(stem, r.source, evidence);
    toast(`Loaded this decision's program and evidence as ${base}.noe and ${base}.json.`);
  } catch (error) { report(error); }
}

const projects = createProjects(call);
const openProjects = () => projects.open(draft().source);
$('#projects-button').onclick = openProjects;
const analyze = createAnalysis(request => call('analyze', request),projects.capture);
function analyzeDraft() {
  if (busy) { toast('Wait for the current decision to finish.'); return; }
  analyze(draft().source, (source, evidence) => {
    const base = loadPair('witness', source, pretty(evidence) + '\n');
    openFile(`${base}.json`);
    toast('Synthetic evidence loaded. Your original files are unchanged.');
  });
}
$('#analyze-button').onclick = analyzeDraft;

function loadPair(stem, source, evidence) {
  // Reuse the pair when it still holds this record's text. Otherwise take a free name.
  const fits = name => [[`${name}.noe`, source], [`${name}.json`, evidence]].every(([file, contents]) => !Object.hasOwn(state.files, file) || state.files[file] === contents);
  let base = stem;
  for (let n = 2; !fits(base); n++) base = `${stem}-${n}`;
  if (Object.keys({ ...state.files, [`${base}.noe`]: 0, [`${base}.json`]: 0 }).length > 40) throw new Error('This workspace holds up to 40 files. Export a copy first.');
  state.fork = null;
  state.files[`${base}.noe`] = source;
  state.files[`${base}.json`] = evidence;
  state.program = `${base}.noe`; state.evidence = `${base}.json`;
  mode = 'draft';
  openFile(`${base}.noe`);
  return base;
}

async function loadHistory() {
  try { ledgerRows = await call('history'); ledgerError = null; }
  catch (error) { ledgerRows = []; ledgerError = error?.message || 'The ledger did not answer.'; if (view === 'history') report(error); }
  $('#history-count').textContent = ledgerError ? 'unread' : ledgerRows.length >= 50 ? '50+' : ledgerRows.length;
  $('#status-decisions').classList.toggle('bad', Boolean(ledgerError));
  renderHistory();
  if (mode === 'record' && outputTab === 'changes') renderOutput();
}

function renderHistory() {
  if (ledgerError) {
    $('#history-table').innerHTML = `<div class="history-empty">${icon('history')}Run history could not be read.<p>${escapeHTML(ledgerError)}</p><p>Saved decisions are not listed until the ledger can be read. This is not an empty ledger.</p></div>`;
    return;
  }
  const query = $('#history-search').value.toLowerCase().trim();
  const filter = $('#history-filter').value;
  const entries = ledgerRows.filter(row => (!query || `${row.title} ${row.familiar} ${row.id} ${row.revision} ${row.status}`.toLowerCase().includes(query)) && (filter === 'all' || row.status === filter || filter === 'forks' && row.parent));
  $('#history-table').innerHTML = entries.length ? `<div class="history-table-header"><span>Decision</span><span>Status</span><span>Revision</span><span>When</span><span></span></div>` + entries.map(row => `<button class="history-row" data-run="${escapeHTML(row.id)}"><div><span class="history-row-icon">${icon(row.parent ? 'fork' : 'receipt')}</span><div><strong>${escapeHTML(row.title)}</strong><small>${escapeHTML(row.familiar)} · ${escapeHTML(short(row.id))}${row.parent ? ` · fork of ${escapeHTML(short(row.parent))}` : ''}</small></div></div><span><span class="status-pill ${statusTone(row.status)}">${escapeHTML(title(row.status))}</span></span><span class="mono">${escapeHTML(row.revision)}</span><span>${new Date(row.createdAt).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' })}</span>${icon('chevron')}</button>`).join('') : `<div class="history-empty">${icon('history')}${ledgerRows.length ? 'No decisions match this view.' : 'No decisions recorded yet.'}<p>${ledgerRows.length ? 'Try another search or filter.' : 'Allow an assessment or record a denial. Each attempt appears here with its receipt.'}</p></div>`;
  $$('[data-run]').forEach(button => button.onclick = () => openRecord(button.dataset.run));
}

/* The same three decisions as `noesis demo`: a pass, a failed fork, and a denial. */
function demoDialog() {
  showDialog('Record the demo decisions?', '<p>This records three decisions from the shipped patch example: a pass, a failed fork of it, and a denial.</p><p>The ledger is append-only, so they stay in your run history.</p><div class="dialog-actions"><button class="button" data-close>Cancel</button><button class="button primary" id="confirm-demo">Record three decisions</button></div>');
  $('#confirm-demo').onclick = async () => {
    closeDialog();
    if (busy) return;
    busy = true; renderDecision();
    try {
      const { files } = await call('examples');
      const base = await call('run', { source: files['patch.noe'], evidence: files['patch.json'], granted: true });
      const fork = await call('run', { source: files['patch.noe'], evidence: files['regression.json'], granted: true, parent: base.record.id });
      await call('run', { source: files['patch.noe'], evidence: files['patch.json'], granted: false });
      await loadHistory();
      showRecord(fork);
      switchView('editor'); setOutput('changes');
      toast('Recorded a pass, a failed fork and a denial. The fork is open.');
    } catch (error) { report(error); }
    finally { busy = false; saveNow(); renderDecision(); }
  };
}

function verifyFileResult(name, result) {
  const ok = result.verified === true;
  showDialog(ok ? 'This record is consistent.' : 'This record did not verify.', `<div class="dialog-kicker">${escapeHTML(name)}</div><p>${ok ? `The digests match, and the recorded plan, module and checks are what this program and report produce. Recorded status: <strong>${escapeHTML(result.status)}</strong>.` : result.error ? escapeHTML(result.error) : 'The attempt has no dependable receipt, so its outcome is unknown.'}</p><div class="runtime-detail">Verification checks internal consistency by replaying the record. It is not a signature and says nothing about where the report came from.</div><div class="dialog-actions"><button class="button primary" data-close>Done</button></div>`);
}

function showDialog(heading, body) {
  $('#dialog-content').innerHTML = `<div class="dialog-head"><h2>${escapeHTML(heading)}</h2><button class="icon-button" data-close aria-label="Close dialog">${icon('x')}</button></div><div class="dialog-body">${body}</div>`;
  $$('[data-close]', $('#app-dialog')).forEach(button => button.onclick = closeDialog);
  if (!$('#app-dialog').open) $('#app-dialog').showModal();
}
function closeDialog() { $('#app-dialog').close(); }

function addFile(name, contents) {
  state.files[name] = contents;
  closeDialog(); openFile(name);
}

function newFileDialog() {
  showDialog('Start something new.', '<p>A program, a report, or a note. A new program comes with a matching report.</p><label class="field-label" for="new-file-name">File name</label><input id="new-file-name" value="rule.noe" maxlength="60" autocomplete="off"><div class="dialog-actions"><button class="button" data-close>Cancel</button><button class="button primary" id="create-file">Create file</button></div>');
  const submit = () => {
    const name = $('#new-file-name').value.trim();
    if (!/^[\w-][\w. -]{0,55}\.(noe|json|md|txt)$/.test(name)) { toast('Choose a file name ending in .noe, .json, .md, or .txt.'); return; }
    if (forkFile(name)) { toast(RESERVED); return; }
    if (Object.hasOwn(state.files, name)) { toast('A file with that name already exists.'); return; }
    if (Object.keys(state.files).length >= 40) { toast('This workspace holds up to 40 files. Export a copy from Settings.'); return; }
    if (isProgram(name)) {
      const pair = name.replace(/\.noe$/, '.json');
      if (!Object.hasOwn(state.files, pair)) state.files[pair] = NEW_REPORT;
      addFile(name, NEW_PROGRAM);
    } else addFile(name, isReport(name) ? NEW_REPORT : '# A new note\n');
    toast('Your new file is ready.');
  };
  $('#create-file').onclick = submit;
  $('#new-file-name').onkeydown = event => { if (event.key === 'Enter') submit(); };
  $('#new-file-name').focus(); $('#new-file-name').setSelectionRange(0, 4);
}

/* Build a report with one zero value per declared input, so it binds on the first try. */
async function newReportFromProgram() {
  const d = draft();
  try {
    const checked = await call('check', { source: d.source });
    const base = (state.fork ? 'fork' : d.programFile.replace(/\.noe$/, '')) + '-report';
    let name = `${base}.json`;
    for (let n = 2; Object.hasOwn(state.files, name); n++) name = `${base}-${n}.json`;
    state.files[name] = `${pretty(checked.template)}\n`;
    openFile(name);
    toast(`${name} has one value for each of ${checked.familiar}'s ${checked.inputs.length} inputs.`);
  } catch (error) { toast(`Fix the program first: ${error.message}`); }
}

function settingsDialog() {
  showDialog('Settings', `<div class="dialog-setting"><div><strong>Workspace name</strong><span>${escapeHTML(state.projectName)}</span></div><button class="button" id="rename-workspace">Rename</button></div><div class="dialog-setting"><div><strong>Editor type size</strong><span id="font-size-label">${state.settings.fontSize}px</span></div><input id="font-size" aria-label="Editor type size" type="range" min="12" max="16" value="${state.settings.fontSize}"></div><div class="dialog-setting"><div><strong>Keep a copy</strong><span>Files and settings, saved to your downloads folder.</span></div><button class="button" id="export-workspace">${icon('download')}Export</button></div><div class="dialog-setting"><div><strong>Restore the examples</strong><span>Adds the shipped programs and reports again.</span></div><button class="button" id="restore-examples">${icon('reset')}Restore</button></div><div class="dialog-actions"><button class="button primary" data-close>Done</button></div>`);
  $('#rename-workspace').onclick = renameDialog;
  $('#font-size').oninput = event => { state.settings.fontSize = Number(event.target.value); $('#font-size-label').textContent = `${event.target.value}px`; applySettings(); syncScroll(); saveSoon(); };
  $('#export-workspace').onclick = () => { saveNow(); exportFile(`${projectSlug()}-workspace.json`, { format: 'noesis-editor-workspace', version: 1, exportedAt: new Date().toISOString(), projectName: state.projectName, files: state.files, settings: state.settings }); };
  $('#restore-examples').onclick = async () => {
    try {
      const { files } = await call('examples');
      const restore = () => { Object.assign(state.files, files); closeDialog(); openFile('patch.noe'); toast('The shipped examples are back in your workspace.'); };
      const edited = Object.keys(files).filter(name => Object.hasOwn(state.files, name) && state.files[name] !== files[name]);
      if (Object.keys({ ...state.files, ...files }).length > 40) { toast('This workspace holds up to 40 files. Remove or export some first.'); return; }
      if (!edited.length) { restore(); return; }
      showDialog('Replace your edits?', `<p>Restoring the examples replaces ${edited.length === 1 ? 'this file' : 'these files'}, which you have changed:</p><p><strong>${edited.map(escapeHTML).join(', ')}</strong></p><div class="dialog-actions"><button class="button" data-close>Keep my edits</button><button class="button primary" id="confirm-restore">Replace and restore</button></div>`);
      $('#confirm-restore').onclick = restore;
    } catch (error) { report(error); }
  };
}

function renameDialog() {
  showDialog('Name your workspace', `<p>A name for the decisions you are working on.</p><input id="rename-input" aria-label="Workspace name" value="${escapeHTML(state.projectName)}" maxlength="40"><div class="dialog-actions"><button class="button" data-close>Cancel</button><button class="button primary" id="rename-confirm">Save name</button></div>`);
  const rename = () => { const name = $('#rename-input').value.trim(); if (!name) return; state.projectName = name; renderProject(); renderEditor(); saveNow(); closeDialog(); };
  $('#rename-confirm').onclick = rename;
  $('#rename-input').onkeydown = event => { if (event.key === 'Enter') rename(); };
  $('#rename-input').select();
}

function aboutDialog() {
  showDialog('Noesis Projects', `<div class="dialog-kicker">VERSION ${escapeHTML(about?.version || '0.3.0')}</div><p><strong>Projects</strong> runs hypothetical regression tests and checks policies against your rules. These checks never grant permission or create receipts.</p><p><strong>Standalone decisions</strong> use the Rust core and a local ledger. A granted assessment runs the declared checks in WebAssembly. A pass describes supplied facts and cannot establish that an external test ran.</p><p><strong>Storage</strong> · Save project writes a project file. Standalone drafts and recovery copies stay in this window’s data store.</p><div class="runtime-detail">Engine <code>${escapeHTML(about?.engine || 'noesis/0.1')}</code> · Ledger <code>${escapeHTML(about?.ledger || 'not connected')}</code></div><div class="dialog-actions"><button class="button primary" data-close>Back to the draft</button></div>`);
}

function shortcutsDialog() {
  showDialog('A few useful shortcuts.', [['Allow & run', '⌘ / Ctrl + Enter'], ['Record denial', '⌘ / Ctrl + Shift + Enter'], ['Quick actions', '⌘ / Ctrl + K'], ['Toggle the sidebar', '⌘ / Ctrl + B'], ['Settings', '⌘ / Ctrl + ,'], ['Save workspace', '⌘ / Ctrl + S'], ['Editor', 'Alt + 1'], ['Run history', 'Alt + 2'], ['Indent in editor', 'Tab'], ['Close a dialog', 'Escape']].map(([name, key]) => `<div class="shortcut-row"><span>${name}</span><kbd>${key}</kbd></div>`).join(''));
}

const commands = [
  { name: 'Projects', icon: 'folder', key: '', action: openProjects },
  { name: 'Analyze draft program', icon: 'shield', key: '', action: analyzeDraft },
  { name: 'Allow & run the draft', icon: 'play', key: '⌘ ↵', action: () => record(true) },
  { name: 'Record a denial', icon: 'minus', key: '⌘ ⇧ ↵', action: () => record(false) },
  { name: 'Fork the open decision', icon: 'fork', key: '', action: startFork },
  { name: 'Record the three demo decisions', icon: 'spark', key: '', action: demoDialog },
  { name: 'Export the open file', icon: 'download', key: '', action: () => exportFile(state.activeFile.replace(/[^A-Za-z0-9._-]/g, '-'), state.files[state.activeFile] ?? '') },
  { name: 'New report from this program', icon: 'braces', key: '', action: newReportFromProgram },
  { name: 'Create a new file', icon: 'plus', key: '', action: newFileDialog },
  { name: 'Verify a record file', icon: 'shield', key: '', action: () => $('#record-input').click() },
  { name: 'Export the open record', icon: 'download', key: '', action: () => $('#export-run').click() },
  { name: 'Inspect the trace', icon: 'trace', key: '', action: () => { switchView('editor'); setOutput('trace'); } },
  { name: 'Go to the editor', icon: 'code', key: 'Alt 1', action: () => switchView('editor') },
  { name: 'Browse run history', icon: 'history', key: 'Alt 2', action: () => switchView('history') },
  { name: 'Toggle the sidebar', icon: 'panel', key: '⌘ B', action: toggleSidebar },
  { name: 'Rename the workspace', icon: 'folder', key: '', action: renameDialog },
  { name: 'Open settings', icon: 'settings', key: '⌘ ,', action: settingsDialog },
  { name: 'Keyboard shortcuts', icon: 'command', key: '?', action: shortcutsDialog },
  { name: 'About the editor', icon: 'info', key: '', action: aboutDialog }
];
function renderCommands() {
  const query = $('#command-search').value.toLowerCase();
  matchingCommands = commands.filter(command => command.name.toLowerCase().includes(query));
  commandIndex = Math.min(commandIndex, Math.max(matchingCommands.length - 1, 0));
  $('#command-results').innerHTML = matchingCommands.length ? matchingCommands.map((command, i) => `<button class="command-result ${i === commandIndex ? 'active' : ''}" data-command="${i}">${icon(command.icon)}${command.name}<kbd>${command.key}</kbd></button>`).join('') : '<div class="empty-output">No matching actions.</div>';
  $$('[data-command]').forEach(button => button.onclick = () => { $('#command-dialog').close(); matchingCommands[Number(button.dataset.command)].action(); });
}
function toggleSidebar() { setSidebar(state.settings.sidebar === 'collapsed'); saveSoon(); }
function openCommands() { $('#command-search').value = ''; commandIndex = 0; renderCommands(); $('#command-dialog').showModal(); $('#command-search').focus(); }

/* Event wiring. */
$$('[data-view]').forEach(button => button.onclick = () => switchView(button.dataset.view));
$$('[data-output]').forEach(button => button.onclick = () => setOutput(button.dataset.output));
$('#run-button').onclick = () => record(true);
$('#deny-button').onclick = () => record(false);
$('#fork-button').onclick = startFork;
$('#cancel-fork').onclick = leaveFork;
$('#view-full-trace').onclick = () => { setOutput('trace'); $('#output-content').scrollIntoView({ behavior: 'smooth', block: 'nearest' }); };
$('#diagnostic-line').onclick = goToDiagnostic;
$('#new-file').onclick = newFileDialog;
$('#settings-button').onclick = settingsDialog;
$('#about-button').onclick = aboutDialog;
$('#shortcuts-button').onclick = shortcutsDialog;
$('#command-button').onclick = openCommands;
$('#history-search').oninput = renderHistory;
$('#history-filter').onchange = renderHistory;
$('#refresh-history').onclick = async () => { await loadHistory(); toast(ledgerError ? `Run history could not be read: ${ledgerError}` : `${ledgerRows.length} ${ledgerRows.length === 1 ? 'decision' : 'decisions'} listed.`); };
$('#verify-file').onclick = () => $('#record-input').click();
$('#sidebar-toggle').onclick = toggleSidebar;
$('#status-engine').onclick = aboutDialog;
$('#status-ledger-button').onclick = aboutDialog;
$('#status-decisions').onclick = () => switchView('history');
// Drag the sidebar's edge to resize it, within the same bounds as the shell this follows.
$('#sidebar-resize').addEventListener('pointerdown', event => {
  const handle = event.currentTarget;
  handle.setPointerCapture(event.pointerId);
  handle.classList.add('dragging');
  const move = moved => { state.settings.sidebarWidth = clamp(moved.clientX, 220, 420, 276); document.documentElement.style.setProperty('--sidebar-w', `${state.settings.sidebarWidth}px`); };
  const stop = () => { handle.classList.remove('dragging'); handle.removeEventListener('pointermove', move); saveSoon(); };
  handle.addEventListener('pointermove', move);
  handle.addEventListener('pointerup', stop, { once: true });
  handle.addEventListener('pointercancel', stop, { once: true });
});
$('#toggle-files').onclick = () => { const hidden = $('#file-tree').hidden = !$('#file-tree').hidden; $('#toggle-files').setAttribute('aria-expanded', String(!hidden)); };
$('#program-select').onchange = event => { if (!state.fork && event.target.value) openFile(event.target.value); };
$('#evidence-select').onchange = event => {
  if (!event.target.value) return;
  state.evidence = event.target.value; mode = 'draft';
  if (isReport(state.activeFile)) openFile(state.evidence); else { saveSoon(); refreshPreview(); }
};
$('#code-editor').addEventListener('input', () => {
  if (forkLocked(state.activeFile)) return;
  state.files[state.activeFile] = $('#code-editor').value;
  updateHighlight(); syncScroll(); cursorPosition();
  if (state.activeFile === state.program || state.activeFile === state.evidence) {
    if (mode === 'record') { mode = 'draft'; renderDecision(); }
    schedulePreview();
  }
  saveSoon();
});
$('#code-editor').addEventListener('scroll', syncScroll);
$('#code-editor').addEventListener('click', cursorPosition);
$('#code-editor').addEventListener('keyup', cursorPosition);
$('#code-editor').addEventListener('keydown', event => {
  if (event.target.readOnly) return;
  if (event.key === 'Tab') {
    event.preventDefault(); const editor = event.target;
    editor.setRangeText('  ', editor.selectionStart, editor.selectionEnd, 'end'); editor.dispatchEvent(new Event('input')); return;
  }
  if (event.key === 'Enter' && !event.metaKey && !event.ctrlKey) {
    event.preventDefault(); const editor = event.target; const start = editor.selectionStart;
    const before = editor.value.slice(0, start).split('\n').at(-1); const indent = before.match(/^\s*/)[0] + (/[{[(]\s*$/.test(before) ? '  ' : '');
    editor.setRangeText(`\n${indent}`, start, editor.selectionEnd, 'end'); editor.dispatchEvent(new Event('input'));
  }
});
$('#format-code').onclick = () => {
  if (forkLocked(state.activeFile)) { toast('The program is locked while you fork.'); return; }
  try {
    state.files[state.activeFile] = isReport(state.activeFile) ? `${pretty(JSON.parse($('#code-editor').value))}\n` : $('#code-editor').value.split('\n').map(line => line.trimEnd()).join('\n');
    renderEditor(); saveNow(); schedulePreview(); toast(isReport(state.activeFile) ? 'JSON formatted.' : 'Trailing whitespace cleaned.');
  } catch (error) { toast(`JSON needs a small fix: ${error.message}`); }
};
$('#clear-output').onclick = () => { mode = 'draft'; comparison = null; renderDecision(); };
$('#export-run').onclick = () => {
  if (!(mode === 'record' && bundle)) { toast('Open a saved decision to export its record.'); return; }
  exportFile(`noesis-${String(bundle.record.id).replace(/[^A-Za-z0-9_-]/g, '-').slice(0, 40)}.json`, bundle.record);
};
$('#import-file').onclick = () => $('#file-input').click();
$('#file-input').onchange = async event => {
  const file = event.target.files[0]; event.target.value = ''; if (!file) return;
  if (file.size > 200000) { toast('Keep files under 200 KB for this workspace.'); return; }
  const name = file.name.replace(/[^\w. -]/g, '-');
  if (!/\.(noe|json|md|txt)$/.test(name)) { toast('Choose a Noesis program, a JSON report, or a text file.'); return; }
  if (forkFile(name)) { toast(RESERVED); return; }
  const contents = await file.text();
  if (Object.hasOwn(state.files, name)) {
    showDialog('Replace this file?', `<p><strong>${escapeHTML(name)}</strong> already exists in this workspace.</p><div class="dialog-actions"><button class="button" data-close>Cancel</button><button class="button primary" id="confirm-replace-file">Replace file</button></div>`);
    $('#confirm-replace-file').onclick = () => { addFile(name, contents); toast(`${name} imported.`); };
  } else if (Object.keys(state.files).length >= 40) toast('This workspace holds up to 40 files.');
  else { addFile(name, contents); toast(`${name} imported.`); }
};
$('#record-input').onchange = async event => {
  const file = event.target.files[0]; event.target.value = ''; if (!file) return;
  if (file.size > 1000000) { toast('Choose a record file under 1 MB.'); return; }
  try { verifyFileResult(file.name, await call('verify', { record: await file.text() })); }
  catch (error) { report(error); }
};
$('#command-search').oninput = () => { commandIndex = 0; renderCommands(); };
$('#command-search').onkeydown = event => {
  if (event.key === 'ArrowDown' || event.key === 'ArrowUp') { event.preventDefault(); commandIndex = (commandIndex + (event.key === 'ArrowDown' ? 1 : -1) + matchingCommands.length) % (matchingCommands.length || 1); renderCommands(); $$('.command-result')[commandIndex]?.scrollIntoView({ block: 'nearest' }); }
  if (event.key === 'Enter' && matchingCommands[commandIndex]) { event.preventDefault(); $('#command-dialog').close(); matchingCommands[commandIndex].action(); }
};
document.addEventListener('keydown', event => {
  if ($('dialog.analysis[open],dialog.projects[open]')) return;
  const command = event.metaKey || event.ctrlKey;
  if (command && event.key.toLowerCase() === 'k') { event.preventDefault(); if ($('#command-dialog').open) $('#command-dialog').close(); else if (!$('#app-dialog').open) openCommands(); return; }
  if (command && event.key.toLowerCase() === 'b') { event.preventDefault(); toggleSidebar(); return; }
  if (command && event.key === ',') { event.preventDefault(); if (!$('#app-dialog').open && !$('#command-dialog').open) settingsDialog(); return; }
  if (command && event.key.toLowerCase() === 's') { event.preventDefault(); saveNow(); toast(storageAvailable ? 'Workspace saved on this device.' : 'Use Settings to export a copy.'); return; }
  if ($('#app-dialog').open || $('#command-dialog').open) return;
  if (command && event.key === 'Enter') { event.preventDefault(); if (!event.repeat && view === 'editor') record(!event.shiftKey); }
  if (event.altKey && ['1', '2'].includes(event.key)) { event.preventDefault(); switchView(['editor', 'history'][Number(event.key) - 1]); }
  if (event.key === '?' && !/INPUT|TEXTAREA|SELECT/.test(document.activeElement.tagName)) shortcutsDialog();
});
[$('#app-dialog'), $('#command-dialog')].forEach(dialog => dialog.addEventListener('click', event => { if (event.target === dialog) { const box = dialog.getBoundingClientRect(); if (event.clientX < box.left || event.clientX > box.right || event.clientY < box.top || event.clientY > box.bottom) dialog.close(); } }));
window.addEventListener('beforeunload', saveNow);
window.addEventListener('hashchange', () => switchView(location.hash.slice(1)));

/* Start: connect to the host, seed a first workspace from the shipped examples,
   then show the live preview. Nothing is recorded on startup. */
async function start() {
  applySettings();
  try {
    about = await call('about');
    const ledgerName = about.ledger.split(/[\\/]/).pop() || about.ledger;
    $('#engine-chip').textContent = about.engine;
    $('#status-indicator').dataset.state = 'connected';
    $('#env-engine').textContent = `Rust core · ${about.engine}`;
    $('#version-label').textContent = `v${about.version}`;
    $('#env-ledger').textContent = ledgerName;
    $('#env-ledger').title = about.ledger;
    $('#status-ledger').textContent = ledgerName;
    $('#status-ledger-button').title = about.ledger;
  } catch (_) {
    // The output pane explains a missing host.
    $('#engine-chip').textContent = 'not connected';
    $('#status-indicator').dataset.state = 'disconnected';
  }
  if (!Object.keys(state.files).length) {
    try { state.files = { ...(await call('examples')).files, 'README.md': DEFAULT_README }; }
    catch (_) { state.files = { 'README.md': DEFAULT_README }; }
  }
  const names = Object.keys(state.files);
  state.openTabs = state.openTabs.filter(name => Object.hasOwn(state.files, name));
  if (state.fork && !(Object.hasOwn(state.files, FORK_PROGRAM) && Object.hasOwn(state.files, FORK_EVIDENCE))) state.fork = null;
  if (!Object.hasOwn(state.files, state.program)) state.program = filesOf('.noe')[0] || '';
  if (!Object.hasOwn(state.files, state.evidence)) state.evidence = filesOf('.json')[0] || '';
  if (!Object.hasOwn(state.files, state.activeFile)) state.activeFile = state.program || names[0];
  if (!state.openTabs.includes(state.activeFile)) state.openTabs.push(state.activeFile);
  renderProject(); renderTabs(); renderDraftBar(); renderEditor(); renderDecision();
  switchView(location.hash.slice(1) || 'editor');
  saveNow();
  await Promise.all([refreshPreview(), loadHistory()]);
}
start();
