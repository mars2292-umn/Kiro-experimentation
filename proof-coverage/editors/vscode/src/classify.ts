// Which highlight each element gets, and where (Requirement 23.2, 23.3,
// 23.5 to 23.8). This module imports nothing from `vscode`.

import { comparePositions, type Position, type Range } from './columns';
import type { ElementStatus } from './report';

export type Colour = 'red' | 'orange' | 'grey';

/** From most to least severe (Requirement 23.7). */
export const SEVERITY_ORDER: readonly Colour[] = ['red', 'orange', 'grey'];

function severity(c: Colour): number {
  return SEVERITY_ORDER.length - SEVERITY_ORDER.indexOf(c);
}

export interface ColourOptions {
  /** Whether grey highlights are shown (`verusCov.showUnusedProof`, Requirement 23.5). */
  readonly showUnusedProof: boolean;
}

/**
 * The highlight of an element of kind `kind` with Element_Status `status` in
 * the selected category (Requirement 23.3), or null for none:
 * - red: an exec_statement that is redundant or unused, and anything not_verified;
 * - orange: trusted;
 * - grey: any other kind that is redundant or unused;
 * - none: necessary, assumed_necessary, or no status.
 */
export function colourOf(
  kind: string,
  status: ElementStatus | undefined,
  options: ColourOptions,
): Colour | null {
  switch (status) {
    case 'not_verified':
      return 'red';
    case 'trusted':
      return 'orange';
    case 'redundant':
    case 'unused':
      if (kind === 'exec_statement') {
        return 'red';
      }
      return options.showUnusedProof ? 'grey' : null;
    default:
      return null;
  }
}

/** The most severe of some highlights, or null if there are none. */
export function mostSevere(colours: Iterable<Colour | null>): Colour | null {
  let best: Colour | null = null;
  for (const c of colours) {
    if (c !== null && (best === null || severity(c) > severity(best))) {
      best = c;
    }
  }
  return best;
}

/** An element placed in the editor, with its highlight (null: none). */
export interface Placed<E> {
  readonly range: Range;
  readonly colour: Colour | null;
  readonly element: E;
}

/** A stretch of text with one highlight, and every element whose span it is. */
export interface Segment<E> {
  readonly range: Range;
  readonly colour: Colour;
  readonly elements: readonly E[];
}

interface Group<E> {
  readonly range: Range;
  readonly colour: Colour | null;
  readonly elements: E[];
}

function samePosition(a: Position, b: Position): boolean {
  return comparePositions(a, b) === 0;
}

/**
 * The highlighted segments of a file's elements.
 *
 * Elements with the same range form one group, with the most severe of their
 * highlights (Requirement 23.7). Each character belongs to the innermost group
 * whose range contains it (Requirement 23.6): a covered element inside an
 * uncovered one leaves a gap, and an uncovered element inside a covered one is
 * still highlighted. For ranges that overlap without nesting (not expected
 * from a report), the group that starts last, then ends first, is innermost.
 * Empty ranges contain no character and give no segment.
 *
 * Segments come in document order; adjacent segments of different groups stay
 * apart, so each keeps its own elements for the hover.
 */
export function segments<E>(placed: readonly Placed<E>[]): Segment<E>[] {
  const groups = new Map<string, Group<E>>();
  for (const p of placed) {
    if (samePosition(p.range.start, p.range.end)) {
      continue;
    }
    const { start, end } = p.range;
    const key = `${start.line}:${start.character}:${end.line}:${end.character}`;
    const g = groups.get(key);
    if (g === undefined) {
      groups.set(key, { range: p.range, colour: p.colour, elements: [p.element] });
    } else {
      groups.set(key, {
        range: g.range,
        colour: mostSevere([g.colour, p.colour]),
        elements: [...g.elements, p.element],
      });
    }
  }
  const all = [...groups.values()];

  const boundaries: Position[] = [];
  for (const g of all) {
    boundaries.push(g.range.start, g.range.end);
  }
  boundaries.sort(comparePositions);
  const points = boundaries.filter((p, i) => i === 0 || !samePosition(p, boundaries[i - 1] as Position));

  const out: Segment<E>[] = [];
  let open: { group: Group<E>; start: Position; end: Position } | null = null;
  const flush = (): void => {
    if (open !== null && open.group.colour !== null) {
      out.push({
        range: { start: open.start, end: open.end },
        colour: open.group.colour,
        elements: open.group.elements,
      });
    }
    open = null;
  };
  for (let i = 0; i + 1 < points.length; i++) {
    const from = points[i] as Position;
    const to = points[i + 1] as Position;
    // Every group either contains [from, to) or misses it, because every
    // group's start and end is a boundary.
    let owner: Group<E> | null = null;
    for (const g of all) {
      if (comparePositions(g.range.start, from) <= 0 && comparePositions(g.range.end, to) >= 0) {
        if (
          owner === null ||
          comparePositions(g.range.start, owner.range.start) > 0 ||
          (samePosition(g.range.start, owner.range.start) &&
            comparePositions(g.range.end, owner.range.end) < 0)
        ) {
          owner = g;
        }
      }
    }
    if (owner === null) {
      flush();
      continue;
    }
    if (open !== null && open.group === owner) {
      open.end = to;
    } else {
      flush();
      open = { group: owner, start: from, end: to };
    }
  }
  flush();
  return out;
}

/**
 * The gutter and overview-ruler mark of each line (0-based) that holds a
 * segment: the most severe highlight on that line (Requirement 23.8). A
 * segment that ends at the start of a line does not mark that line.
 */
export function lineMarks<E>(segs: readonly Segment<E>[]): Map<number, Colour> {
  const marks = new Map<number, Colour>();
  for (const s of segs) {
    const last =
      s.range.end.character === 0 && s.range.end.line > s.range.start.line
        ? s.range.end.line - 1
        : s.range.end.line;
    for (let line = s.range.start.line; line <= last; line++) {
      marks.set(line, mostSevere([marks.get(line) ?? null, s.colour]) as Colour);
    }
  }
  return marks;
}
