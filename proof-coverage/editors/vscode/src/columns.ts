// From report columns to editor positions (Requirement 23.9 to 23.11).
//
// The report counts columns in its column_unit; the editor counts UTF-16 code
// units. Converting needs the text of the line. A tab is one unit in every
// unit. This module imports nothing from `vscode`.

import type { ColumnUnit, Span } from './report';

/** An editor position: 0-based line, 0-based UTF-16 offset in the line. */
export interface Position {
  readonly line: number;
  readonly character: number;
}

/** An editor range; the end is exclusive. */
export interface Range {
  readonly start: Position;
  readonly end: Position;
}

export function comparePositions(a: Position, b: Position): number {
  return a.line !== b.line ? a.line - b.line : a.character - b.character;
}

function utf8Length(codePoint: number): number {
  if (codePoint < 0x80) {
    return 1;
  }
  if (codePoint < 0x800) {
    return 2;
  }
  if (codePoint < 0x10000) {
    return 3;
  }
  return 4;
}

/**
 * The UTF-16 offset in `lineText` of the 1-based report column `column`.
 * A column past the end of the line gives the end of the line
 * (Requirement 23.10). A utf8_bytes column inside a multi-byte character
 * gives the start of that character (a well-formed report has none).
 */
export function toUtf16Offset(lineText: string, column: number, unit: ColumnUnit): number {
  const wanted = Math.max(0, column - 1);
  if (unit === 'utf16_code_units') {
    return Math.min(wanted, lineText.length);
  }
  let offset = 0;
  let counted = 0;
  while (offset < lineText.length) {
    const cp = lineText.codePointAt(offset) as number;
    const width = unit === 'utf8_bytes' ? utf8Length(cp) : 1;
    if (counted + width > wanted) {
      break;
    }
    counted += width;
    offset += cp > 0xffff ? 2 : 1;
  }
  return offset;
}

export type RangeResult =
  | { readonly kind: 'range'; readonly range: Range }
  | { readonly kind: 'out_of_range' };

/**
 * The editor range of a span in a document of `lineCount` lines whose line
 * `n` (0-based) is `lineText(n)`, without its line break. A span that starts
 * or ends on a line past the end of the document is out of range
 * (Requirement 23.11). If clamping puts the end before the start, the range
 * is empty at the start.
 */
export function spanToRange(
  span: Span,
  unit: ColumnUnit,
  lineCount: number,
  lineText: (line: number) => string,
): RangeResult {
  if (span.startLine > lineCount || span.endLine > lineCount) {
    return { kind: 'out_of_range' };
  }
  const start: Position = {
    line: span.startLine - 1,
    character: toUtf16Offset(lineText(span.startLine - 1), span.startCol, unit),
  };
  let end: Position = {
    line: span.endLine - 1,
    character: toUtf16Offset(lineText(span.endLine - 1), span.endCol, unit),
  };
  if (comparePositions(end, start) < 0) {
    end = start;
  }
  return { kind: 'range', range: { start, end } };
}
