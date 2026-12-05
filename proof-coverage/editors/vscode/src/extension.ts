// The extension's entry point: finding and watching reports, drawing every
// visible editor, the hover, the commands and the status bar
// (Requirement 23.1, 23.4, 23.13 to 23.19).

import * as fs from 'node:fs';
import * as path from 'node:path';
import * as vscode from 'vscode';
import type { Colour } from './classify';
import { Decorations, toVsRange } from './decorations';
import { segmentHover } from './hover';
import { nextSegmentStart, planFile, segmentAt, type FilePlan } from './plan';
import {
  indexByFile,
  isExcludedReportPath,
  parseReport,
  type Category,
  type FileEntry,
  type LoadedReport,
} from './report';
import { isOutOfDate } from './stale';

const SECTION = 'verusCov';
const DEFAULT_PATTERNS = ['**/verus-cov-report.json'];
const EXCLUDE = '{**/target/**,**/node_modules/**}';

/** The command the extension tests read the drawn state with; not contributed to the palette. */
export const STATE_COMMAND = 'verusCov._state';

interface Refused {
  readonly path: string;
  readonly message: string;
}

interface Drawn {
  readonly plan: FilePlan;
  readonly entry: FileEntry;
  readonly outOfDate: boolean;
}

/** A path with symbolic links resolved; the path itself when it does not exist. */
function canonical(p: string): string {
  try {
    return fs.realpathSync.native(p);
  } catch {
    return path.resolve(p);
  }
}

function mtimeOf(p: string): number | undefined {
  try {
    return fs.statSync(p).mtimeMs;
  } catch {
    return undefined;
  }
}

function config(): vscode.WorkspaceConfiguration {
  return vscode.workspace.getConfiguration(SECTION);
}

function selectedCategory(): Category {
  return config().get<string>('category') === 'safety' ? 'safety' : 'spec';
}

function displayPath(p: string): string {
  return vscode.workspace.asRelativePath(p, true);
}

class Controller implements vscode.Disposable {
  private loaded: LoadedReport[] = [];
  private refused: Refused[] = [];
  private index = new Map<string, FileEntry>();
  private readonly drawn = new Map<string, Drawn>();
  private readonly dirty = new Map<string, boolean>();
  private readonly warned = new Set<string>();
  private enabled = true;
  private loading: Promise<void> = Promise.resolve();
  private watchers: vscode.Disposable[] = [];
  private reloadTimer: ReturnType<typeof setTimeout> | undefined;
  private readonly decorations: Decorations;
  private readonly status: vscode.StatusBarItem;
  private readonly subscriptions: vscode.Disposable[] = [];

  constructor(context: vscode.ExtensionContext) {
    this.decorations = new Decorations(context.extensionUri);
    this.status = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 50);
    this.status.name = 'Verus_Cov';
    this.status.command = 'verusCov.switchCategory';
    const command = (id: string, f: (...args: never[]) => unknown): void => {
      this.subscriptions.push(vscode.commands.registerCommand(id, f));
    };
    command('verusCov.toggle', () => {
      this.enabled = !this.enabled;
      this.drawAll();
    });
    command('verusCov.switchCategory', () => this.switchCategory());
    command('verusCov.nextUncovered', () => this.goToUncovered('next'));
    command('verusCov.previousUncovered', () => this.goToUncovered('previous'));
    command('verusCov.reload', () => this.reload());
    command('verusCov.run', () => this.run());
    command(STATE_COMMAND, (uri?: vscode.Uri) => this.state(uri));
    this.subscriptions.push(
      vscode.window.onDidChangeVisibleTextEditors(() => this.drawAll()),
      vscode.window.onDidChangeActiveTextEditor(() => this.updateStatus()),
      vscode.workspace.onDidChangeTextDocument((e) => {
        // Dimming follows unsaved changes (Requirement 23.14). Between draws
        // the editor moves the highlights along with edited text.
        const key = e.document.uri.toString();
        if (this.dirty.get(key) !== e.document.isDirty) {
          this.dirty.set(key, e.document.isDirty);
          this.drawDocument(e.document);
        }
      }),
      vscode.workspace.onDidSaveTextDocument((d) => {
        this.dirty.set(d.uri.toString(), d.isDirty);
        this.drawDocument(d);
      }),
      vscode.workspace.onDidCloseTextDocument((d) => {
        this.drawn.delete(d.uri.toString());
        this.dirty.delete(d.uri.toString());
      }),
      vscode.workspace.onDidChangeConfiguration((e) => {
        if (e.affectsConfiguration(`${SECTION}.reportFiles`)) {
          this.watch();
          void this.reload();
        } else if (e.affectsConfiguration(SECTION)) {
          this.drawAll();
        }
      }),
      vscode.languages.registerHoverProvider({ scheme: 'file' }, {
        provideHover: (doc, pos) => this.hover(doc, pos),
      }),
    );
    this.watch();
  }

  /** Reads every report again; reloads run one after another. */
  reload(): Promise<void> {
    this.loading = this.loading.then(
      () => this.load(),
      () => this.load(),
    );
    return this.loading;
  }

  private scheduleReload(uri: vscode.Uri): void {
    if (isExcludedReportPath(vscode.workspace.asRelativePath(uri, false))) {
      return;
    }
    if (this.reloadTimer !== undefined) {
      clearTimeout(this.reloadTimer);
    }
    this.reloadTimer = setTimeout(() => {
      this.reloadTimer = undefined;
      void this.reload();
    }, 150);
  }

  /** File system watchers on the report patterns (Requirement 23.18). */
  private watch(): void {
    for (const w of this.watchers) {
      w.dispose();
    }
    this.watchers = [];
    for (const pattern of config().get<string[]>('reportFiles', DEFAULT_PATTERNS)) {
      const w = vscode.workspace.createFileSystemWatcher(pattern);
      const on = (uri: vscode.Uri): void => this.scheduleReload(uri);
      this.watchers.push(w, w.onDidCreate(on), w.onDidChange(on), w.onDidDelete(on));
    }
  }

  private async load(): Promise<void> {
    const uris = new Map<string, vscode.Uri>();
    for (const pattern of config().get<string[]>('reportFiles', DEFAULT_PATTERNS)) {
      for (const uri of await vscode.workspace.findFiles(pattern, EXCLUDE)) {
        uris.set(uri.fsPath, uri);
      }
    }
    const loaded: LoadedReport[] = [];
    const refused: Refused[] = [];
    for (const p of [...uris.keys()].sort()) {
      let text: string;
      let mtimeMs: number;
      try {
        text = await fs.promises.readFile(p, 'utf8');
        mtimeMs = (await fs.promises.stat(p)).mtimeMs;
      } catch (e) {
        if ((e as NodeJS.ErrnoException).code !== 'ENOENT') {
          refused.push({ path: p, message: `The file could not be read (${(e as Error).message}).` });
        }
        continue;
      }
      const r = parseReport(text);
      if (r.ok) {
        loaded.push({ path: p, mtimeMs, report: r.report });
      } else {
        refused.push({ path: p, message: r.message });
      }
    }
    this.loaded = loaded;
    this.refused = refused;
    this.index = indexByFile(loaded, canonical);
    for (const r of refused) {
      const key = `${r.path}\n${r.message}`;
      if (!this.warned.has(key)) {
        this.warned.add(key);
        void vscode.window.showWarningMessage(`Verus_Cov: ${displayPath(r.path)}: ${r.message}`);
      }
    }
    this.drawAll();
  }

  private drawAll(): void {
    const shown = new Set<string>();
    for (const editor of vscode.window.visibleTextEditors) {
      this.draw(editor);
      shown.add(editor.document.uri.toString());
    }
    for (const key of [...this.drawn.keys()]) {
      if (!shown.has(key)) {
        this.drawn.delete(key);
      }
    }
    this.updateStatus();
  }

  private drawDocument(doc: vscode.TextDocument): void {
    for (const editor of vscode.window.visibleTextEditors) {
      if (editor.document === doc) {
        this.draw(editor);
      }
    }
    this.updateStatus();
  }

  private draw(editor: vscode.TextEditor): void {
    const doc = editor.document;
    const key = doc.uri.toString();
    const entry = doc.uri.scheme === 'file' ? this.index.get(canonical(doc.uri.fsPath)) : undefined;
    if (!this.enabled || entry === undefined) {
      this.decorations.clear(editor);
      this.drawn.delete(key);
      return;
    }
    this.dirty.set(key, doc.isDirty);
    const outOfDate = isOutOfDate({
      isDirty: doc.isDirty,
      fileMtimeMs: mtimeOf(doc.uri.fsPath),
      reportMtimeMs: entry.source.mtimeMs,
      totalRunMs: entry.source.report.totalRunMs,
    });
    const plan = planFile(
      entry,
      { lineCount: doc.lineCount, lineText: (n) => doc.lineAt(n).text },
      selectedCategory(),
      { showUnusedProof: config().get<boolean>('showUnusedProof', true) },
    );
    this.decorations.apply(editor, plan, outOfDate);
    this.drawn.set(key, { plan, entry, outOfDate });
  }

  private hover(doc: vscode.TextDocument, pos: vscode.Position): vscode.Hover | undefined {
    const d = this.drawn.get(doc.uri.toString());
    const seg = d && segmentAt(d.plan.segments, { line: pos.line, character: pos.character });
    if (d === undefined || seg === undefined) {
      return undefined;
    }
    const md = new vscode.MarkdownString(segmentHover(seg.elements, selectedCategory(), d.outOfDate));
    md.supportThemeIcons = true;
    return new vscode.Hover(md, toVsRange(seg.range));
  }

  private async switchCategory(): Promise<void> {
    const next: Category = selectedCategory() === 'spec' ? 'safety' : 'spec';
    const target =
      vscode.workspace.workspaceFolders === undefined
        ? vscode.ConfigurationTarget.Global
        : vscode.ConfigurationTarget.Workspace;
    await config().update('category', next, target);
    this.drawAll();
  }

  private goToUncovered(direction: 'next' | 'previous'): void {
    const editor = vscode.window.activeTextEditor;
    const d = editor && this.drawn.get(editor.document.uri.toString());
    if (editor === undefined || d === undefined) {
      void vscode.window.showInformationMessage('Verus_Cov: this file has no coverage highlights.');
      return;
    }
    const at = editor.selection.active;
    const target = nextSegmentStart(d.plan.segments, { line: at.line, character: at.character }, 'red', direction);
    if (target === undefined) {
      void vscode.window.showInformationMessage('Verus_Cov: no uncovered code in this file.');
      return;
    }
    const p = new vscode.Position(target.line, target.character);
    editor.selection = new vscode.Selection(p, p);
    editor.revealRange(new vscode.Range(p, p), vscode.TextEditorRevealType.InCenterIfOutsideViewport);
  }

  /** Runs verus-cov in a terminal; the watchers pick up the report it writes. */
  private run(): void {
    const c = config();
    const folder = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
    const wd = c.get<string>('workingDirectory', '');
    const cwd = wd === '' ? folder : path.isAbsolute(wd) || folder === undefined ? wd : path.join(folder, wd);
    const options: vscode.TerminalOptions = {
      name: 'verus-cov',
      shellPath: c.get<string>('command', 'verus-cov'),
      shellArgs: c.get<string[]>('arguments', []),
    };
    if (cwd !== undefined) {
      options.cwd = cwd;
    }
    vscode.window.createTerminal(options).show();
  }

  private updateStatus(): void {
    if (this.loaded.length === 0 && this.refused.length === 0) {
      this.status.hide();
      return;
    }
    const category = selectedCategory();
    const editor = vscode.window.activeTextEditor;
    const d = editor && this.drawn.get(editor.document.uri.toString());
    const tip: string[] = [];
    let text: string;
    if (!this.enabled) {
      text = `$(eye-closed) Verus_Cov ${category}: hidden`;
    } else if (d !== undefined && d.entry.source.report.result === 'verification_failed') {
      text = '$(error) Verus_Cov: verification failed';
      tip.push('The last run of this file’s report failed verification, so it has no coverage.');
    } else if (d !== undefined) {
      text = `$(shield) Verus_Cov ${category}: ${d.plan.counts.red} uncovered`;
      if (d.outOfDate) {
        text += ' (may be out of date)';
      }
    } else if (this.loaded.length === 0) {
      text = '$(warning) Verus_Cov';
    } else {
      text = `$(shield) Verus_Cov ${category}`;
    }
    if (d !== undefined) {
      const counts = d.plan.counts;
      const names: Record<Colour, string> = { red: 'uncovered', orange: 'trusted', grey: 'unused proof' };
      tip.push(`Report: ${displayPath(d.entry.source.path)}`);
      tip.push(
        `In this file: ${(Object.keys(names) as Colour[]).map((c) => `${counts[c]} ${names[c]}`).join(', ')}`,
      );
      tip.push(`Out of range in this file: ${d.plan.outOfRange}`);
      tip.push(`Unmapped elements in the report: ${d.entry.source.report.unmapped}`);
      if (d.outOfDate) {
        tip.push('The file may be newer than the report: run verus-cov again.');
      }
    }
    for (const r of this.refused) {
      tip.push(`Not read: ${displayPath(r.path)}: ${r.message}`);
    }
    tip.push('Click to switch between spec and safety.');
    this.status.text = text;
    this.status.tooltip = new vscode.MarkdownString(tip.join('\n\n'));
    this.status.show();
  }

  /** The drawn state of a document, for the extension tests. */
  private async state(uri?: vscode.Uri): Promise<unknown> {
    await this.loading;
    const key = (uri ?? vscode.window.activeTextEditor?.document.uri)?.toString();
    const d = key === undefined ? undefined : this.drawn.get(key);
    return {
      enabled: this.enabled,
      category: selectedCategory(),
      reports: this.loaded.map((r) => r.path),
      refused: this.refused,
      statusText: this.status.text,
      drawn:
        d === undefined
          ? null
          : {
              result: d.entry.source.report.result,
              outOfDate: d.outOfDate,
              counts: d.plan.counts,
              outOfRange: d.plan.outOfRange,
              segments: d.plan.segments.map((s) => ({
                range: [s.range.start.line, s.range.start.character, s.range.end.line, s.range.end.character],
                colour: s.colour,
                elements: s.elements.map((e) => e.id),
              })),
              lineMarks: [...d.plan.lineMarks.entries()],
            },
    };
  }

  dispose(): void {
    if (this.reloadTimer !== undefined) {
      clearTimeout(this.reloadTimer);
    }
    for (const d of [...this.subscriptions, ...this.watchers, this.decorations, this.status]) {
      d.dispose();
    }
  }
}

export function activate(context: vscode.ExtensionContext): void {
  const controller = new Controller(context);
  context.subscriptions.push(controller);
  void controller.reload();
}

export function deactivate(): void {}
