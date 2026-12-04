import { strict as assert } from 'node:assert';
import { colourOf, lineMarks, mostSevere, segments, type Colour, type Placed, type Segment } from '../../classify';
import type { Range } from '../../columns';
import { ELEMENT_KINDS, ELEMENT_STATUSES, type ElementStatus } from '../../report';

const SHOW = { showUnusedProof: true };
const HIDE = { showUnusedProof: false };

describe('colourOf (Requirement 23.3)', () => {
  // The whole table: every kind of schema 2.1.0 and every Element_Status.
  const expected: Record<ElementStatus, (kind: string) => Colour | null> = {
    necessary: () => null,
    assumed_necessary: () => null,
    redundant: (k) => (k === 'exec_statement' ? 'red' : 'grey'),
    unused: (k) => (k === 'exec_statement' ? 'red' : 'grey'),
    trusted: () => 'orange',
    not_verified: () => 'red',
  };

  it('follows the table for every kind and status', () => {
    for (const kind of ELEMENT_KINDS) {
      for (const status of ELEMENT_STATUSES) {
        assert.equal(colourOf(kind, status, SHOW), expected[status](kind), `${kind} ${status}`);
      }
    }
  });

  it('shows no grey when grey is turned off, and leaves red and orange (Requirement 23.5)', () => {
    for (const kind of ELEMENT_KINDS) {
      for (const status of ELEMENT_STATUSES) {
        const shown = expected[status](kind);
        assert.equal(colourOf(kind, status, HIDE), shown === 'grey' ? null : shown, `${kind} ${status}`);
      }
    }
  });

  it('treats a kind from a later schema as proof text, and no status as no highlight', () => {
    assert.equal(colourOf('ghost_clause', 'unused', SHOW), 'grey');
    assert.equal(colourOf('ghost_clause', 'not_verified', SHOW), 'red');
    assert.equal(colourOf('exec_statement', undefined, SHOW), null);
  });
});

describe('mostSevere (Requirement 23.7)', () => {
  it('orders red, orange, grey and skips null', () => {
    assert.equal(mostSevere(['grey', 'orange']), 'orange');
    assert.equal(mostSevere(['grey', null, 'red', 'orange']), 'red');
    assert.equal(mostSevere([null, 'grey']), 'grey');
    assert.equal(mostSevere([null]), null);
    assert.equal(mostSevere([]), null);
  });
});

function r(sl: number, sc: number, el: number, ec: number): Range {
  return { start: { line: sl, character: sc }, end: { line: el, character: ec } };
}

function p(range: Range, colour: Colour | null, element: string): Placed<string> {
  return { range, colour, element };
}

function show(segs: Segment<string>[]): string[] {
  return segs.map(
    (s) =>
      `${s.range.start.line}:${s.range.start.character}-${s.range.end.line}:${s.range.end.character} ${s.colour} [${s.elements.join(',')}]`,
  );
}

describe('segments', () => {
  it('highlights an element over its own range only (Requirement 23.2)', () => {
    assert.deepEqual(show(segments([p(r(0, 4, 0, 10), 'red', 'a')])), ['0:4-0:10 red [a]']);
  });

  it('leaves no segment for covered elements or empty ranges', () => {
    assert.deepEqual(show(segments([p(r(0, 0, 0, 9), null, 'a'), p(r(1, 3, 1, 3), 'red', 'b')])), []);
  });

  it('leaves a gap for a covered element inside an uncovered one (Requirement 23.6)', () => {
    const segs = segments([p(r(0, 0, 2, 1), 'red', 'outer'), p(r(1, 4, 1, 9), null, 'inner')]);
    assert.deepEqual(show(segs), ['0:0-1:4 red [outer]', '1:9-2:1 red [outer]']);
  });

  it('highlights an uncovered element inside a covered one', () => {
    const segs = segments([p(r(0, 0, 2, 1), null, 'outer'), p(r(1, 4, 1, 9), 'grey', 'inner')]);
    assert.deepEqual(show(segs), ['1:4-1:9 grey [inner]']);
  });

  it('gives each character the innermost element’s highlight, at any depth', () => {
    const segs = segments([
      p(r(0, 0, 0, 30), 'red', 'a'),
      p(r(0, 5, 0, 25), 'orange', 'b'),
      p(r(0, 10, 0, 20), 'grey', 'c'),
      p(r(0, 12, 0, 14), null, 'd'),
    ]);
    assert.deepEqual(show(segs), [
      '0:0-0:5 red [a]',
      '0:5-0:10 orange [b]',
      '0:10-0:12 grey [c]',
      '0:14-0:20 grey [c]',
      '0:20-0:25 orange [b]',
      '0:25-0:30 red [a]',
    ]);
  });

  it('treats an element sharing a start or an end with its parent as inner', () => {
    const segs = segments([p(r(0, 0, 0, 10), 'red', 'outer'), p(r(0, 0, 0, 4), 'grey', 'head')]);
    assert.deepEqual(show(segs), ['0:0-0:4 grey [head]', '0:4-0:10 red [outer]']);
    const tail = segments([p(r(0, 0, 0, 10), 'red', 'outer'), p(r(0, 6, 0, 10), null, 'tail')]);
    assert.deepEqual(show(tail), ['0:0-0:6 red [outer]']);
  });

  it('shows the most severe highlight of equal ranges, with every element (Requirement 23.7)', () => {
    const segs = segments([
      p(r(3, 0, 3, 8), 'grey', 'a'),
      p(r(3, 0, 3, 8), 'orange', 'b'),
      p(r(3, 0, 3, 8), null, 'c'),
    ]);
    assert.deepEqual(show(segs), ['3:0-3:8 orange [a,b,c]']);
  });

  it('keeps adjacent elements apart even with the same highlight', () => {
    const segs = segments([p(r(0, 0, 0, 5), 'red', 'a'), p(r(0, 5, 0, 9), 'red', 'b')]);
    assert.deepEqual(show(segs), ['0:0-0:5 red [a]', '0:5-0:9 red [b]']);
  });

  it('gives an overlap without nesting to the element that starts last', () => {
    const segs = segments([p(r(0, 0, 0, 6), 'red', 'a'), p(r(0, 4, 0, 10), 'grey', 'b')]);
    assert.deepEqual(show(segs), ['0:0-0:4 red [a]', '0:4-0:10 grey [b]']);
  });

  it('returns segments in document order whatever the input order', () => {
    const segs = segments([
      p(r(5, 0, 5, 3), 'grey', 'late'),
      p(r(1, 0, 1, 3), 'red', 'early'),
      p(r(3, 0, 3, 3), 'orange', 'middle'),
    ]);
    assert.deepEqual(
      segs.map((s) => s.elements[0]),
      ['early', 'middle', 'late'],
    );
  });
});

describe('lineMarks (Requirement 23.8)', () => {
  it('marks every line of a segment with the most severe highlight on it', () => {
    const segs = segments([
      p(r(0, 0, 2, 3), 'grey', 'a'),
      p(r(1, 2, 1, 4), 'red', 'b'),
      p(r(4, 0, 4, 2), 'orange', 'c'),
    ]);
    assert.deepEqual(
      [...lineMarks(segs).entries()].sort((x, y) => x[0] - y[0]),
      [
        [0, 'grey'],
        [1, 'red'],
        [2, 'grey'],
        [4, 'orange'],
      ],
    );
  });

  it('does not mark the line a segment ends at the start of', () => {
    const segs = segments([p(r(0, 3, 2, 0), 'red', 'a')]);
    assert.deepEqual([...lineMarks(segs).keys()].sort(), [0, 1]);
  });
});
