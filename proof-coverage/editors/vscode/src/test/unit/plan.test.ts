import { strict as assert } from 'node:assert';
import type { Segment } from '../../classify';
import { coloursIn, nextSegmentStart, planFile, segmentAt, type DocumentText } from '../../plan';
import { indexByFile, parseReport, type FileEntry } from '../../report';
import { reportText, span, type ReportSpec } from './reports';

function entry(spec: ReportSpec): FileEntry {
  const r = parseReport(reportText(spec));
  assert.ok(r.ok);
  const index = indexByFile([{ path: '/r.json', mtimeMs: 1, report: r.report }], (p) => p);
  const e = index.get('/work/crate/src/lib.rs');
  assert.ok(e);
  return e;
}

function doc(lines: string[]): DocumentText {
  return { lineCount: lines.length, lineText: (n) => lines[n] ?? '' };
}

const SOURCE = ['fn f(x: u8) -> u8', '    ensures r < 9,', '{', '    let y = x;', '    é + 1', '}'];

describe('planFile', () => {
  const spec: ReportSpec = {
    elements: [
      { id: 'ens', kind: 'ensures_clause', span: span('lib.rs', 2, 13, 2, 18), statuses: { spec: ['unused', null], safety: ['necessary', null] } },
      { id: 'let', kind: 'exec_statement', span: span('lib.rs', 4, 5, 4, 15), statuses: { spec: ['unused', null], safety: ['unused', null] } },
      { id: 'tail', kind: 'exec_statement', span: span('lib.rs', 5, 5, 5, 10), statuses: { spec: ['necessary', null], safety: ['trusted', null] } },
      { id: 'gone', kind: 'exec_statement', span: span('lib.rs', 40, 1, 40, 2), statuses: { spec: ['unused', null] } },
      { id: 'nospan', span: null, statuses: { spec: ['unused', null] } },
    ],
  };

  it('places, colours and counts the elements of the selected category', () => {
    const plan = planFile(entry(spec), doc(SOURCE), 'spec', { showUnusedProof: true });
    assert.deepEqual(
      plan.segments.map((s) => [s.colour, SOURCE[s.range.start.line]?.slice(s.range.start.character, s.range.end.character)]),
      [
        ['grey', 'r < 9'],
        ['red', 'let y = x;'],
      ],
    );
    assert.deepEqual(plan.counts, { red: 1, orange: 0, grey: 1 });
    assert.equal(plan.outOfRange, 1);
    assert.deepEqual([...plan.lineMarks.entries()], [
      [1, 'grey'],
      [3, 'red'],
    ]);
    assert.deepEqual(coloursIn(plan), ['red', 'grey']);
  });

  it('follows the category switch (Requirement 23.4)', () => {
    const plan = planFile(entry(spec), doc(SOURCE), 'safety', { showUnusedProof: true });
    assert.deepEqual(
      plan.segments.map((s) => [s.colour, s.elements.map((e) => e.id)]),
      [
        ['red', ['let']],
        ['orange', ['tail']],
      ],
    );
    assert.deepEqual(plan.counts, { red: 1, orange: 1, grey: 0 });
  });

  it('places a span after é at the right UTF-16 column', () => {
    const plan = planFile(entry(spec), doc(SOURCE), 'safety', { showUnusedProof: true });
    const tail = plan.segments.find((s) => s.elements[0]?.id === 'tail');
    assert.deepEqual(tail?.range, { start: { line: 4, character: 4 }, end: { line: 4, character: 9 } });
  });

  it('drops grey when it is turned off', () => {
    const plan = planFile(entry(spec), doc(SOURCE), 'spec', { showUnusedProof: false });
    assert.deepEqual(plan.segments.map((s) => s.colour), ['red']);
    assert.deepEqual(plan.counts, { red: 1, orange: 0, grey: 0 });
  });

  it('highlights nothing from a verification_failed report (Requirement 23.16)', () => {
    const plan = planFile(entry({ ...spec, result: 'verification_failed' }), doc(SOURCE), 'spec', {
      showUnusedProof: true,
    });
    assert.deepEqual(plan.segments, []);
    assert.deepEqual(plan.counts, { red: 0, orange: 0, grey: 0 });
    assert.equal(plan.outOfRange, 1);
  });
});

function seg(line: number, from: number, to: number, colour: 'red' | 'grey'): Segment<string> {
  return { range: { start: { line, character: from }, end: { line, character: to } }, colour, elements: [`${line}`] };
}

describe('segmentAt', () => {
  const segs = [seg(1, 2, 5, 'red'), seg(3, 0, 4, 'grey')];
  it('finds the segment holding a character, ends exclusive', () => {
    assert.equal(segmentAt(segs, { line: 1, character: 2 })?.elements[0], '1');
    assert.equal(segmentAt(segs, { line: 1, character: 4 })?.elements[0], '1');
    assert.equal(segmentAt(segs, { line: 1, character: 5 }), undefined);
    assert.equal(segmentAt(segs, { line: 2, character: 0 }), undefined);
    assert.equal(segmentAt(segs, { line: 3, character: 0 })?.elements[0], '3');
  });
});

describe('nextSegmentStart', () => {
  const segs = [seg(1, 2, 5, 'red'), seg(2, 0, 3, 'grey'), seg(4, 1, 2, 'red'), seg(6, 0, 1, 'red')];
  const at = (line: number, character: number) => ({ line, character });

  it('moves to the next red segment, skipping one that starts at the cursor, and wraps', () => {
    assert.deepEqual(nextSegmentStart(segs, at(0, 0), 'red', 'next'), at(1, 2));
    assert.deepEqual(nextSegmentStart(segs, at(1, 2), 'red', 'next'), at(4, 1));
    assert.deepEqual(nextSegmentStart(segs, at(1, 3), 'red', 'next'), at(4, 1));
    assert.deepEqual(nextSegmentStart(segs, at(6, 0), 'red', 'next'), at(1, 2));
  });

  it('moves to the previous red segment and wraps', () => {
    assert.deepEqual(nextSegmentStart(segs, at(4, 1), 'red', 'previous'), at(1, 2));
    assert.deepEqual(nextSegmentStart(segs, at(5, 0), 'red', 'previous'), at(4, 1));
    assert.deepEqual(nextSegmentStart(segs, at(1, 2), 'red', 'previous'), at(6, 0));
  });

  it('finds nothing when the file has no segment of that colour', () => {
    assert.equal(nextSegmentStart([seg(2, 0, 3, 'grey')], at(0, 0), 'red', 'next'), undefined);
  });
});
