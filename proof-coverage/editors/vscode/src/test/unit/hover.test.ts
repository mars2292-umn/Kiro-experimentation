import { strict as assert } from 'node:assert';
import { elementHover, meaning, segmentHover } from '../../hover';
import { ELEMENT_KINDS, ELEMENT_STATUSES, parseReport, type ReportElement } from '../../report';
import { reportText, span } from './reports';

function element(): ReportElement {
  const r = parseReport(
    reportText({
      functions: [{ id: 'f1', rust_path: 'crate::m::f' }],
      elements: [
        {
          id: 'e1',
          kind: 'proof_statement',
          owner: 'f1',
          span: span('lib.rs', 3, 5, 3, 20),
          spanMark: 'macro_invocation_site',
          definitionSpan: span('lib.rs', 10, 1, 10, 9),
          statuses: { spec: ['unused', 'no_hypothesis_occurrence'], safety: ['necessary', null] },
        },
      ],
      obligations: [
        { id: 'o1', category: 'safety' },
        { id: 'o2', category: 'safety' },
        { id: 'o3', category: 'safety' },
      ],
      obligationStatuses: [
        { obligation: 'o1', element: 'e1', status: 'necessary' },
        { obligation: 'o2', element: 'e1', status: 'unused' },
        { obligation: 'o3', element: 'e1', status: 'unused' },
      ],
    }),
  );
  assert.ok(r.ok);
  return r.report.elements[0] as ReportElement;
}

describe('hover text (Requirement 23.17)', () => {
  it('names the kind, owning function, status, reason and meaning', () => {
    const md = elementHover(element(), 'spec');
    assert.match(md, /\*\*proof statement\*\* in `crate::m::f`/);
    assert.match(md, /spec: \*\*unused\*\* \(`no_hypothesis_occurrence`\)/);
    assert.match(md, /No goal of this category needed it\. It may be deletable\./);
    assert.match(md, /It took part in no spec goal\./);
  });

  it('counts the goals of the category', () => {
    const md = elementHover(element(), 'safety');
    assert.match(md, /safety: \*\*necessary\*\*/);
    assert.match(md, /Of the 3 safety goals it took part in: necessary for 1, unused for 2\./);
  });

  it('gives the macro definition of an element shown at a macro call', () => {
    assert.match(elementHover(element(), 'spec'), /From a macro defined at `lib\.rs:10`; shown at the macro call\./);
  });

  it('starts with the out-of-date line only when the file may be newer (Requirement 23.14)', () => {
    const stale = segmentHover([element()], 'spec', true);
    const fresh = segmentHover([element()], 'spec', false);
    assert.match(stale, /^\*\*Verus_Cov\*\*\n\n\$\(warning\) The coverage report may be older than this file\./);
    assert.doesNotMatch(fresh, /may be older/);
  });

  it('lists every element of a segment', () => {
    const md = segmentHover([element(), element()], 'spec', false);
    assert.equal(md.split('---').length, 2);
  });

  it('has a meaning for every kind and status, separating exec code from proof text', () => {
    for (const kind of ELEMENT_KINDS) {
      for (const status of ELEMENT_STATUSES) {
        assert.ok(meaning(kind, status).length > 0);
      }
    }
    assert.match(meaning('exec_statement', 'unused'), /stronger ensures clause/);
    assert.match(meaning('ensures_clause', 'unused'), /deletable/);
    assert.match(meaning('exec_statement', 'redundant'), /stronger ensures clause/);
    assert.match(meaning('requires_clause', 'redundant'), /deletable/);
  });
});
