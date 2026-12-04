import { strict as assert } from 'node:assert';
import { comparePositions, spanToRange, toUtf16Offset } from '../../columns';
import type { ColumnUnit, Span } from '../../report';

const UNITS: ColumnUnit[] = ['unicode_scalar_values', 'utf8_bytes', 'utf16_code_units'];

describe('toUtf16Offset', () => {
  it('is the column minus one on ASCII text, in every unit', () => {
    for (const unit of UNITS) {
      for (let col = 1; col <= 9; col++) {
        assert.equal(toUtf16Offset('let x = 1;', col, unit), col - 1, `${unit} col ${col}`);
      }
    }
  });

  it('converts past é (one scalar value, two UTF-8 bytes, one UTF-16 unit)', () => {
    const line = 'let é = 1;';
    // The space after é is at UTF-16 offset 5.
    assert.equal(toUtf16Offset(line, 6, 'unicode_scalar_values'), 5);
    assert.equal(toUtf16Offset(line, 7, 'utf8_bytes'), 5);
    assert.equal(toUtf16Offset(line, 6, 'utf16_code_units'), 5);
    // é itself starts at offset 4 in every unit.
    for (const unit of UNITS) {
      assert.equal(toUtf16Offset(line, 5, unit), 4);
    }
  });

  it('converts past a character outside the Basic Multilingual Plane (two UTF-16 units)', () => {
    const line = 'a😀b';
    // b is at UTF-16 offset 3.
    assert.equal(toUtf16Offset(line, 3, 'unicode_scalar_values'), 3);
    assert.equal(toUtf16Offset(line, 6, 'utf8_bytes'), 3);
    assert.equal(toUtf16Offset(line, 4, 'utf16_code_units'), 3);
  });

  it('counts a tab as one unit in every unit', () => {
    for (const unit of UNITS) {
      assert.equal(toUtf16Offset('\t\tx', 3, unit), 2, unit);
    }
  });

  it('clamps a column past the end of the line to the end (Requirement 23.10)', () => {
    for (const unit of UNITS) {
      assert.equal(toUtf16Offset('abc', 4, unit), 3);
      assert.equal(toUtf16Offset('abc', 40, unit), 3);
      assert.equal(toUtf16Offset('é😀', 99, unit), 3);
      assert.equal(toUtf16Offset('', 5, unit), 0);
    }
  });

  it('gives the start of a character for a UTF-8 column inside it', () => {
    // é takes bytes 2 and 3 (columns 2, 3); column 3 is inside it.
    assert.equal(toUtf16Offset('xéy', 3, 'utf8_bytes'), 1);
    assert.equal(toUtf16Offset('xéy', 4, 'utf8_bytes'), 2);
  });
});

describe('spanToRange', () => {
  const lines = ['fn f() {', '\tlet é = 1;', '}'];
  const text = (n: number): string => lines[n] ?? '';
  const sp = (sl: number, sc: number, el: number, ec: number): Span => ({
    file: 'lib.rs',
    startLine: sl,
    startCol: sc,
    endLine: el,
    endCol: ec,
  });

  it('converts both ends, on one line and across lines', () => {
    assert.deepEqual(spanToRange(sp(2, 2, 2, 12), 'unicode_scalar_values', 3, text), {
      kind: 'range',
      range: { start: { line: 1, character: 1 }, end: { line: 1, character: 11 } },
    });
    assert.deepEqual(spanToRange(sp(2, 2, 2, 13), 'utf8_bytes', 3, text), {
      kind: 'range',
      range: { start: { line: 1, character: 1 }, end: { line: 1, character: 11 } },
    });
    assert.deepEqual(spanToRange(sp(1, 8, 3, 2), 'unicode_scalar_values', 3, text), {
      kind: 'range',
      range: { start: { line: 0, character: 7 }, end: { line: 2, character: 1 } },
    });
  });

  it('is out of range when either line is past the end of the document (Requirement 23.11)', () => {
    assert.deepEqual(spanToRange(sp(4, 1, 4, 2), 'unicode_scalar_values', 3, text), {
      kind: 'out_of_range',
    });
    assert.deepEqual(spanToRange(sp(2, 1, 4, 2), 'unicode_scalar_values', 3, text), {
      kind: 'out_of_range',
    });
    assert.equal(spanToRange(sp(3, 1, 3, 2), 'unicode_scalar_values', 3, text).kind, 'range');
  });

  it('clamps an end that clamping puts before the start to the start', () => {
    // Line 3 is "}": a start at column 5 clamps to offset 1, past an end at column 1.
    assert.deepEqual(spanToRange(sp(3, 5, 3, 1), 'unicode_scalar_values', 3, text), {
      kind: 'range',
      range: { start: { line: 2, character: 1 }, end: { line: 2, character: 1 } },
    });
  });
});

describe('comparePositions', () => {
  it('orders by line, then character', () => {
    assert.ok(comparePositions({ line: 1, character: 9 }, { line: 2, character: 0 }) < 0);
    assert.ok(comparePositions({ line: 2, character: 3 }, { line: 2, character: 1 }) > 0);
    assert.equal(comparePositions({ line: 2, character: 3 }, { line: 2, character: 3 }), 0);
  });
});
