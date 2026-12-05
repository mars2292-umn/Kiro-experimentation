// Extension tests (task 28.8): the extension in a real VS Code, on copies of
// the tutorial and macro_spans fixtures (see runExtensionTests.ts).

import { strict as assert } from 'node:assert';
import * as fs from 'node:fs';
import * as path from 'node:path';
import * as vscode from 'vscode';

const WORKSPACE = process.env['VERUS_COV_TEST_WORKSPACE'] as string;
const TUTORIAL = path.join(WORKSPACE, 'tutorial', 'src', 'lib.rs');
const TUTORIAL_REPORT = path.join(WORKSPACE, 'tutorial', 'verus-cov-report.json');
const MACROS = path.join(WORKSPACE, 'macro_spans', 'src', 'lib.rs');

interface SegmentState {
  range: [number, number, number, number];
  colour: string;
  elements: string[];
}

interface State {
  enabled: boolean;
  category: string;
  reports: string[];
  refused: { path: string; message: string }[];
  statusText: string;
  drawn: null | {
    result: string;
    outOfDate: boolean;
    counts: Record<string, number>;
    outOfRange: number;
    segments: SegmentState[];
    lineMarks: [number, string][];
  };
}

function state(uri?: vscode.Uri): Thenable<State> {
  return vscode.commands.executeCommand<State>('verusCov._state', uri);
}

async function waitFor(what: string, ok: (s: State) => boolean, uri?: vscode.Uri): Promise<State> {
  const until = Date.now() + 15_000;
  let s = await state(uri);
  while (!ok(s)) {
    if (Date.now() > until) {
      assert.fail(`timed out waiting for ${what}; last state: ${JSON.stringify(s, null, 1).slice(0, 2000)}`);
    }
    await new Promise((r) => setTimeout(r, 50));
    s = await state(uri);
  }
  return s;
}

async function show(file: string): Promise<vscode.TextEditor> {
  const doc = await vscode.workspace.openTextDocument(file);
  return vscode.window.showTextDocument(doc);
}

function rangeOf(s: SegmentState): vscode.Range {
  return new vscode.Range(s.range[0], s.range[1], s.range[2], s.range[3]);
}

/** [1-based line, colour, highlighted text] of every segment. */
function rows(editor: vscode.TextEditor, s: State): [number, string, string][] {
  return (s.drawn?.segments ?? []).map((seg) => [
    seg.range[0] + 1,
    seg.colour,
    editor.document.getText(rangeOf(seg)),
  ]);
}

async function hoverText(uri: vscode.Uri, pos: vscode.Position): Promise<string> {
  const hovers = await vscode.commands.executeCommand<vscode.Hover[]>('vscode.executeHoverProvider', uri, pos);
  return hovers
    .flatMap((h) => h.contents)
    .map((c) => (typeof c === 'string' ? c : c.value))
    .join('\n');
}

const drawn = (s: State): boolean => s.drawn !== null && s.drawn.segments.length > 0;

// The README's tutorial listing, plus the trusted and unverified elements.
const TUTORIAL_SPEC: [number, string, string][] = [
  [21, 'grey', 'r < 100'],
  [26, 'grey', 'assert(v < 20)'],
  [32, 'grey', 'hi > 0'],
  [34, 'grey', 'r <= hi'],
  [45, 'grey', 'r == n'],
  [51, 'grey', 'i >= 0'],
  [52, 'grey', 'n - i'],
  [63, 'grey', 'x < 10'],
  [65, 'red', 'x + 1'],
  [73, 'grey', 'false'],
  [79, 'grey', 'r > x'],
  [81, 'orange', 'assume(x < 100)'],
  [88, 'orange', 'r < 1000'],
  [90, 'red', '42'],
  [94, 'red', 'let _y = x;'],
];

describe('the Verus_Cov extension', () => {
  let editor: vscode.TextEditor;

  before(async () => {
    const ext = vscode.extensions.getExtension('verus-cov.verus-cov');
    assert.ok(ext, 'the extension is installed');
    await ext.activate();
    editor = await show(TUTORIAL);
  });

  it('reads both fixture reports', async () => {
    const s = await waitFor('the reports', (x) => x.reports.length === 2);
    assert.deepEqual(s.refused, []);
  });

  it('highlights each tutorial element over its own span, in its colour (23.1 to 23.3)', async () => {
    const s = await waitFor('the tutorial highlights', drawn, editor.document.uri);
    assert.deepEqual(rows(editor, s), TUTORIAL_SPEC);
    assert.equal(s.drawn?.outOfDate, false);
    assert.equal(s.drawn?.outOfRange, 0);
    assert.deepEqual(s.drawn?.counts, { red: 3, orange: 2, grey: 10 });
    assert.equal(s.drawn?.lineMarks.length, 15);
    assert.equal(s.statusText, '$(shield) Verus_Cov spec: 3 uncovered');
  });

  it('shows a hover for a highlight (23.17)', async () => {
    const text = await hoverText(editor.document.uri, new vscode.Position(64, 6));
    assert.match(text, /exec statement/);
    assert.match(text, /spec: \*\*unused\*\*/);
    assert.match(text, /stronger ensures clause/);
    assert.doesNotMatch(text, /may be older/);
    assert.equal(await hoverText(editor.document.uri, new vscode.Position(0, 0)), '');
  });

  it('moves to the next and previous uncovered code, wrapping', async () => {
    const lines: number[] = [];
    editor.selection = new vscode.Selection(0, 0, 0, 0);
    for (let i = 0; i < 4; i++) {
      await vscode.commands.executeCommand('verusCov.nextUncovered');
      lines.push(editor.selection.active.line + 1);
    }
    assert.deepEqual(lines, [65, 90, 94, 65]);
    await vscode.commands.executeCommand('verusCov.previousUncovered');
    assert.equal(editor.selection.active.line + 1, 94);
  });

  it('switches between spec and safety (23.4)', async () => {
    await vscode.commands.executeCommand('verusCov.switchCategory');
    const safety = await waitFor('safety', (x) => x.category === 'safety', editor.document.uri);
    assert.notDeepEqual(rows(editor, safety), TUTORIAL_SPEC);
    assert.match(safety.statusText, /^\$\(shield\) Verus_Cov safety: \d+ uncovered$/);
    await vscode.commands.executeCommand('verusCov.switchCategory');
    const spec = await waitFor('spec', (x) => x.category === 'spec', editor.document.uri);
    assert.deepEqual(rows(editor, spec), TUTORIAL_SPEC);
  });

  it('turns grey off with the setting (23.5)', async () => {
    const c = vscode.workspace.getConfiguration('verusCov');
    await c.update('showUnusedProof', false, vscode.ConfigurationTarget.Workspace);
    const s = await waitFor('no grey', (x) => x.drawn?.counts['grey'] === 0, editor.document.uri);
    assert.deepEqual(
      rows(editor, s).map((r) => r[1]),
      ['red', 'orange', 'orange', 'red', 'red'],
    );
    await c.update('showUnusedProof', undefined, vscode.ConfigurationTarget.Workspace);
    await waitFor('grey back', (x) => x.drawn?.counts['grey'] === 10, editor.document.uri);
  });

  it('hides and shows the highlights', async () => {
    await vscode.commands.executeCommand('verusCov.toggle');
    const hidden = await waitFor('hidden', (x) => !x.enabled, editor.document.uri);
    assert.equal(hidden.drawn, null);
    assert.equal(hidden.statusText, '$(eye-closed) Verus_Cov spec: hidden');
    await vscode.commands.executeCommand('verusCov.toggle');
    await waitFor('shown', drawn, editor.document.uri);
  });

  it('dims after an unsaved edit and undims after undo (23.14)', async () => {
    const end = editor.document.lineAt(0).range.end;
    await editor.edit((b) => b.insert(end, ' '));
    const dim = await waitFor('dimmed', (x) => x.drawn?.outOfDate === true, editor.document.uri);
    assert.match(dim.statusText, /\(may be out of date\)$/);
    assert.match(await hoverText(editor.document.uri, new vscode.Position(64, 6)), /may be older than this file/);
    await vscode.commands.executeCommand('undo');
    const back = await waitFor('not dimmed', (x) => x.drawn?.outOfDate === false, editor.document.uri);
    assert.equal(editor.document.isDirty, false);
    assert.deepEqual(rows(editor, back), TUTORIAL_SPEC);
  });

  it('shows macro elements at the macro call, with their definition (23.17)', async () => {
    const macros = await show(MACROS);
    const s = await waitFor('the macro highlights', drawn, macros.document.uri);
    const r = rows(macros, s);
    assert.deepEqual(r.filter((x) => x[2].endsWith('!()')), [
      [40, 'grey', 'arith_fact!()'],
      [49, 'grey', 'two_facts!()'],
    ]);
    const text = await hoverText(macros.document.uri, new vscode.Position(39, 6));
    assert.match(text, /From a macro defined at `lib\.rs:12`; shown at the macro call\./);
    editor = await show(TUTORIAL);
  });

  it('reloads a changed report: refuses 3.x, shows a failed run, then the restored one (23.15, 23.16, 23.18)', async () => {
    const original = fs.readFileSync(TUTORIAL_REPORT, 'utf8');
    const uri = editor.document.uri;
    try {
      const v3 = JSON.parse(original);
      v3.schema_version = '3.0.0';
      fs.writeFileSync(TUTORIAL_REPORT, JSON.stringify(v3));
      const refused = await waitFor('the refusal', (x) => x.refused.length === 1 && x.drawn === null, uri);
      assert.match(refused.refused[0]?.message ?? '', /schema version 3\.0\.0/);

      const failed = JSON.parse(original);
      failed.result_status = 'verification_failed';
      for (const k of ['element_statuses', 'obligation_statuses', 'obligations', 'check_records', 'rollups']) {
        delete failed[k];
      }
      fs.writeFileSync(TUTORIAL_REPORT, JSON.stringify(failed));
      const f = await waitFor('the failed run', (x) => x.drawn?.result === 'verification_failed', uri);
      assert.deepEqual(f.drawn?.segments, []);
      assert.equal(f.statusText, '$(error) Verus_Cov: verification failed');
    } finally {
      fs.writeFileSync(TUTORIAL_REPORT, original);
    }
    const restored = await waitFor('the restored report', (x) => x.drawn?.result === 'verified' && drawn(x), uri);
    assert.deepEqual(restored.refused, []);
    assert.deepEqual(rows(editor, restored), TUTORIAL_SPEC);
  });

  it('dims a file saved after the run started (23.14)', async () => {
    const text = fs.readFileSync(TUTORIAL, 'utf8');
    const end = editor.document.lineAt(0).range.end;
    await editor.edit((b) => b.insert(end, ' '));
    await editor.edit((b) => b.delete(new vscode.Range(end, end.translate(0, 1))));
    await editor.document.save();
    const saved = await waitFor('dimmed after save', (x) => x.drawn?.outOfDate === true, editor.document.uri);
    assert.equal(editor.document.isDirty, false);
    assert.equal(saved.drawn?.segments.length, 15);
    // Put the file back as it was, an hour old, and redraw.
    fs.writeFileSync(TUTORIAL, text);
    const hourAgo = new Date(Date.now() - 3600_000);
    fs.utimesSync(TUTORIAL, hourAgo, hourAgo);
    await vscode.commands.executeCommand('verusCov.reload');
    await waitFor('current again', (x) => x.drawn?.outOfDate === false, editor.document.uri);
  });
});
