// The highlights of one open file, computed from its report entry
// (Requirement 23.2 to 23.13). This module imports nothing from `vscode`.

import {
  colourOf,
  lineMarks,
  segments,
  SEVERITY_ORDER,
  type Colour,
  type ColourOptions,
  type Placed,
  type Segment,
} from './classify';
import { comparePositions, spanToRange, type Position } from './columns';
import type { Category, FileEntry, ReportElement } from './report';

/** What the planner needs from an editor document. */
export interface DocumentText {
  readonly lineCount: number;
  lineText(line: number): string;
}

export interface FilePlan {
  readonly segments: readonly Segment<ReportElement>[];
  /** Line (0-based) to the most severe highlight on it. */
  readonly lineMarks: ReadonlyMap<number, Colour>;
  /** How many of the file's placed elements have each highlight. */
  readonly counts: Readonly<Record<Colour, number>>;
  /** Elements whose span lies past the end of the document (Requirement 23.11). */
  readonly outOfRange: number;
}

export function emptyCounts(): Record<Colour, number> {
  return { red: 0, orange: 0, grey: 0 };
}

/**
 * Places every element of `entry` in `doc` and highlights it from its
 * Element_Status in `category`. Elements of a verification_failed report have
 * no status, so they get no highlight.
 */
export function planFile(
  entry: FileEntry,
  doc: DocumentText,
  category: Category,
  options: ColourOptions,
): FilePlan {
  const unit = entry.source.report.columnUnit;
  const placed: Placed<ReportElement>[] = [];
  const counts = emptyCounts();
  let outOfRange = 0;
  for (const element of entry.elements) {
    if (element.span === null) {
      continue;
    }
    const r = spanToRange(element.span, unit, doc.lineCount, (n) => doc.lineText(n));
    if (r.kind === 'out_of_range') {
      outOfRange += 1;
      continue;
    }
    const colour = colourOf(element.kind, element.statuses[category]?.status, options);
    if (colour !== null) {
      counts[colour] += 1;
    }
    placed.push({ range: r.range, colour, element });
  }
  const segs = segments(placed);
  return { segments: segs, lineMarks: lineMarks(segs), counts, outOfRange };
}

/** The segment holding the character at `pos`, if any (ends are exclusive). */
export function segmentAt<E>(segs: readonly Segment<E>[], pos: Position): Segment<E> | undefined {
  return segs.find(
    (s) => comparePositions(s.range.start, pos) <= 0 && comparePositions(pos, s.range.end) < 0,
  );
}

/**
 * The start of the next (or previous) segment of colour `colour` after (or
 * before) `pos`, wrapping around the file; undefined when there is none. A
 * segment that starts exactly at `pos` is skipped, so repeating the command
 * moves on.
 */
export function nextSegmentStart<E>(
  segs: readonly Segment<E>[],
  pos: Position,
  colour: Colour,
  direction: 'next' | 'previous',
): Position | undefined {
  const starts = segs.filter((s) => s.colour === colour).map((s) => s.range.start);
  if (starts.length === 0) {
    return undefined;
  }
  if (direction === 'next') {
    return starts.find((s) => comparePositions(s, pos) > 0) ?? starts[0];
  }
  for (let i = starts.length - 1; i >= 0; i--) {
    const s = starts[i] as Position;
    if (comparePositions(s, pos) < 0) {
      return s;
    }
  }
  return starts[starts.length - 1];
}

/** The colours present in a plan, most severe first. */
export function coloursIn(plan: FilePlan): Colour[] {
  return SEVERITY_ORDER.filter((c) => plan.counts[c] > 0);
}
