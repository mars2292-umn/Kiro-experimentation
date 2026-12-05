// Drawing a file's plan in an editor (Requirement 23.2, 23.8, 23.14).
//
// Two families of decoration types, each in a normal and a dimmed form: the
// segment backgrounds, from the contributed theme colours, and the line marks
// (a gutter icon and an overview-ruler mark).

import * as vscode from 'vscode';
import { SEVERITY_ORDER, type Colour } from './classify';
import type { Range } from './columns';
import type { FilePlan } from './plan';

type Form = 'normal' | 'dimmed';
const FORMS: readonly Form[] = ['normal', 'dimmed'];

const BACKGROUND: Record<Colour, string> = {
  red: 'verusCov.uncoveredBackground',
  orange: 'verusCov.trustedBackground',
  grey: 'verusCov.unusedProofBackground',
};

const RULER: Record<Colour, string> = {
  red: 'verusCov.uncoveredRuler',
  orange: 'verusCov.trustedRuler',
  grey: 'verusCov.unusedProofRuler',
};

export function toVsRange(r: Range): vscode.Range {
  return new vscode.Range(r.start.line, r.start.character, r.end.line, r.end.character);
}

type Types = Record<Form, Record<Colour, vscode.TextEditorDecorationType>>;

export class Decorations implements vscode.Disposable {
  private readonly text: Types;
  private readonly lines: Types;

  constructor(extensionUri: vscode.Uri) {
    const make = (
      f: (colour: Colour, form: Form) => vscode.DecorationRenderOptions,
    ): Types => {
      const out = {} as Types;
      for (const form of FORMS) {
        out[form] = {} as Record<Colour, vscode.TextEditorDecorationType>;
        for (const colour of SEVERITY_ORDER) {
          out[form][colour] = vscode.window.createTextEditorDecorationType(f(colour, form));
        }
      }
      return out;
    };
    this.text = make((colour, form) => ({
      backgroundColor: new vscode.ThemeColor(
        form === 'normal' ? BACKGROUND[colour] : `${BACKGROUND[colour]}Dimmed`,
      ),
      rangeBehavior: vscode.DecorationRangeBehavior.ClosedClosed,
    }));
    this.lines = make((colour, form) => ({
      gutterIconPath: vscode.Uri.joinPath(
        extensionUri,
        'media',
        form === 'normal' ? `${colour}.svg` : `${colour}-dimmed.svg`,
      ),
      gutterIconSize: 'contain',
      overviewRulerColor: new vscode.ThemeColor(
        form === 'normal' ? RULER[colour] : `${BACKGROUND[colour]}Dimmed`,
      ),
      overviewRulerLane: vscode.OverviewRulerLane.Left,
    }));
  }

  /** Draws `plan` in `editor`, dimmed when the file may be newer than its report. */
  apply(editor: vscode.TextEditor, plan: FilePlan, dimmed: boolean): void {
    const shown: Form = dimmed ? 'dimmed' : 'normal';
    for (const form of FORMS) {
      for (const colour of SEVERITY_ORDER) {
        const on = form === shown;
        editor.setDecorations(
          this.text[form][colour],
          on ? plan.segments.filter((s) => s.colour === colour).map((s) => toVsRange(s.range)) : [],
        );
        const lines: vscode.Range[] = [];
        if (on) {
          for (const [line, c] of plan.lineMarks) {
            if (c === colour) {
              lines.push(new vscode.Range(line, 0, line, 0));
            }
          }
        }
        editor.setDecorations(this.lines[form][colour], lines);
      }
    }
  }

  clear(editor: vscode.TextEditor): void {
    for (const types of [this.text, this.lines]) {
      for (const form of FORMS) {
        for (const colour of SEVERITY_ORDER) {
          editor.setDecorations(types[form][colour], []);
        }
      }
    }
  }

  dispose(): void {
    for (const types of [this.text, this.lines]) {
      for (const form of FORMS) {
        for (const colour of SEVERITY_ORDER) {
          types[form][colour].dispose();
        }
      }
    }
  }
}
