import { strict as assert } from 'node:assert';
import {
  indexByFile,
  isAbsolutePath,
  isExcludedReportPath,
  parseReport,
  resolveFile,
  schemaMajor,
  type LoadedReport,
  type Report,
} from '../../report';
import { reportObject, reportText, span, type ReportSpec } from './reports';

function parsed(spec: ReportSpec): Report {
  const r = parseReport(reportText(spec));
  if (!r.ok) {
    assert.fail(`refused: ${r.message}`);
  }
  return r.report;
}

function refusal(text: string): string {
  const r = parseReport(text);
  assert.equal(r.ok, false);
  return (r as { message: string }).message;
}

describe('parseReport', () => {
  it('reads elements, statuses, reasons, owners and spans of a verified report', () => {
    const r = parsed({
      columnUnit: 'utf8_bytes',
      crateRoot: '/work/crate/src',
      totalRunMs: 2500,
      functions: [{ id: 'f1', rust_path: 'crate::m::f' }],
      elements: [
        {
          id: 'e1',
          kind: 'proof_statement',
          owner: 'f1',
          span: span('lib.rs', 3, 5, 3, 20),
          spanMark: 'macro_invocation_site',
          definitionSpan: span('macros.rs', 10, 1, 10, 9),
          statuses: {
            spec: ['unused', 'no_hypothesis_occurrence'],
            safety: ['assumed_necessary', 'budget_exhausted'],
            unclassified: ['unused', null],
          },
        },
      ],
    });
    assert.equal(r.result, 'verified');
    assert.equal(r.schemaVersion, '2.1.0');
    assert.equal(r.columnUnit, 'utf8_bytes');
    assert.equal(r.crateRoot, '/work/crate/src');
    assert.equal(r.totalRunMs, 2500);
    assert.equal(r.unmapped, 0);
    const e = r.elements[0];
    assert.ok(e);
    assert.equal(e.kind, 'proof_statement');
    assert.equal(e.owningFunction, 'crate::m::f');
    assert.deepEqual(e.span, { file: 'lib.rs', startLine: 3, startCol: 5, endLine: 3, endCol: 20 });
    assert.equal(e.spanMark, 'macro_invocation_site');
    assert.deepEqual(e.definitionSpan, {
      file: 'macros.rs',
      startLine: 10,
      startCol: 1,
      endLine: 10,
      endCol: 9,
    });
    assert.equal(e.statuses.spec?.status, 'unused');
    assert.equal(e.statuses.spec?.reason, 'no_hypothesis_occurrence');
    assert.equal(e.statuses.safety?.status, 'assumed_necessary');
    assert.equal(e.statuses.safety?.reason, 'budget_exhausted');
    assert.equal(e.statuses.unclassified?.reason, null);
  });

  it('keeps the function identifier when the report has no path for it, and null owners', () => {
    const r = parsed({
      elements: [
        { id: 'e1', owner: 'f9' },
        { id: 'e2', owner: null },
      ],
    });
    assert.equal(r.elements[0]?.owningFunction, 'f9');
    assert.equal(r.elements[1]?.owningFunction, null);
  });

  it('counts each element’s goals per status in the obligation’s category', () => {
    const r = parsed({
      elements: [{ id: 'e1', statuses: { spec: ['necessary', null], safety: ['unused', null] } }],
      obligations: [
        { id: 'o1', category: 'spec' },
        { id: 'o2', category: 'spec' },
        { id: 'o3', category: 'spec' },
        { id: 'o4', category: 'safety' },
      ],
      obligationStatuses: [
        { obligation: 'o1', element: 'e1', status: 'necessary' },
        { obligation: 'o2', element: 'e1', status: 'unused' },
        { obligation: 'o3', element: 'e1', status: 'necessary' },
        { obligation: 'o4', element: 'e1', status: 'redundant' },
      ],
    });
    const e = r.elements[0];
    assert.deepEqual(e?.statuses.spec?.goals, {
      necessary: 2,
      assumed_necessary: 0,
      redundant: 0,
      unused: 1,
    });
    assert.deepEqual(e?.statuses.safety?.goals, {
      necessary: 0,
      assumed_necessary: 0,
      redundant: 1,
      unused: 0,
    });
  });

  it('counts elements with no span as unmapped (Requirement 23.12)', () => {
    const r = parsed({
      elements: [{ id: 'e1', span: null }, { id: 'e2' }, { id: 'e3', span: null }],
    });
    assert.equal(r.unmapped, 2);
    assert.equal(r.elements[0]?.span, null);
  });

  it('reads a verification_failed report: its elements and no statuses (Requirement 23.16)', () => {
    const r = parsed({
      result: 'verification_failed',
      elements: [{ id: 'e1', statuses: { spec: ['unused', null] } }],
    });
    assert.equal(r.result, 'verification_failed');
    assert.equal(r.elements.length, 1);
    assert.deepEqual(r.elements[0]?.statuses, {});
  });

  it('reads a later 2.x report, ignoring unknown fields and skipping unknown status values', () => {
    const r = parsed({
      schemaVersion: '2.9.0',
      elements: [
        { id: 'e1', statuses: { spec: ['partly_used', null], safety: ['unused', null] } },
        { id: 'e2', kind: 'ghost_clause', statuses: { spec: ['unused', null] } },
      ],
      extra: { a_field_from_later: { x: 1 } },
    });
    assert.equal(r.elements[0]?.statuses.spec, undefined);
    assert.equal(r.elements[0]?.statuses.safety?.status, 'unused');
    assert.equal(r.elements[1]?.kind, 'ghost_clause');
  });

  it('refuses other schema major versions, naming the version (Requirement 23.15)', () => {
    for (const v of ['1.0.0', '3.0.0', '20.1.0']) {
      const m = refusal(reportText({ schemaVersion: v }));
      assert.match(m, new RegExp(`schema version ${v.replace(/\./g, '\\.')}`));
      assert.match(m, /version 2\.x/);
    }
    assert.match(refusal(reportText({ schemaVersion: 'two' })), /schema version two/);
  });

  it('refuses text that is not JSON or not a report', () => {
    assert.match(refusal('{ not json'), /not JSON/);
    assert.match(refusal('[1, 2]'), /not a Verus_Cov coverage report/);
    assert.match(refusal('{"name": "x"}'), /not a Verus_Cov coverage report/);
  });

  it('refuses a malformed field, naming it', () => {
    const bad = reportObject({ elements: [{ id: 'e1', span: span('lib.rs', 0, 1, 1, 1) }] });
    assert.match(refusal(JSON.stringify(bad)), /source_elements\[0\]\.span\.start_line is not a positive integer/);

    const noUnit = reportObject();
    delete noUnit['column_unit'];
    assert.match(refusal(JSON.stringify(noUnit)), /column_unit is missing/);

    assert.match(refusal(reportText({ columnUnit: 'utf32' })), /column_unit has the unknown value utf32/);
    assert.match(refusal(reportText({ result: 'maybe' })), /result_status has the unknown value maybe/);

    const elementsNotArray = { ...reportObject(), source_elements: {} };
    assert.match(refusal(JSON.stringify(elementsNotArray)), /source_elements is not an array/);
  });

  it('reads a missing or negative total_run_ms as 0', () => {
    const o = reportObject();
    o['run_metadata'] = {};
    const r = parseReport(JSON.stringify(o));
    assert.ok(r.ok);
    assert.equal(r.report.totalRunMs, 0);
  });
});

describe('schemaMajor', () => {
  it('reads MAJOR.MINOR.PATCH only', () => {
    assert.equal(schemaMajor('2.1.0'), 2);
    assert.equal(schemaMajor('10.0.3'), 10);
    assert.equal(schemaMajor('2.1'), null);
    assert.equal(schemaMajor('v2.1.0'), null);
  });
});

describe('resolveFile', () => {
  it('joins relative paths to the crate root and keeps absolute ones', () => {
    assert.equal(resolveFile('/work/crate/src', 'lib.rs'), '/work/crate/src/lib.rs');
    assert.equal(resolveFile('/work/crate/src/', 'm/a.rs'), '/work/crate/src/m/a.rs');
    assert.equal(resolveFile('/work/crate/src', '/opt/other/b.rs'), '/opt/other/b.rs');
    assert.equal(resolveFile('C:/work/src', 'lib.rs'), 'C:/work/src/lib.rs');
    assert.equal(resolveFile('C:/work/src', 'D:/x/lib.rs'), 'D:/x/lib.rs');
  });

  it('recognises absolute paths', () => {
    assert.ok(isAbsolutePath('/a'));
    assert.ok(isAbsolutePath('C:/a'));
    assert.ok(isAbsolutePath('c:\\a'));
    assert.ok(!isAbsolutePath('a/b'));
    assert.ok(!isAbsolutePath('C:a'));
  });
});

describe('indexByFile', () => {
  const identity = (p: string): string => p;

  function loaded(path: string, mtimeMs: number, spec: ReportSpec): LoadedReport {
    return { path, mtimeMs, report: parsed(spec) };
  }

  it('groups elements by resolved file and leaves out unmapped ones', () => {
    const r = loaded('/work/crate/verus-cov-report.json', 1000, {
      elements: [
        { id: 'a', span: span('lib.rs', 1, 1, 1, 2) },
        { id: 'b', span: span('m/x.rs', 1, 1, 1, 2) },
        { id: 'c', span: span('lib.rs', 2, 1, 2, 2) },
        { id: 'd', span: null },
      ],
    });
    const index = indexByFile([r], identity);
    assert.deepEqual([...index.keys()].sort(), ['/work/crate/src/lib.rs', '/work/crate/src/m/x.rs']);
    assert.deepEqual(
      index.get('/work/crate/src/lib.rs')?.elements.map((e) => e.id),
      ['a', 'c'],
    );
    assert.equal(index.get('/work/crate/src/lib.rs')?.source, r);
  });

  it('uses the newer report for a file two reports cover, whatever the order', () => {
    const older = loaded('/w/a/verus-cov-report.json', 1000, { elements: [{ id: 'old' }] });
    const newer = loaded('/w/b/verus-cov-report.json', 2000, { elements: [{ id: 'new' }] });
    for (const order of [
      [older, newer],
      [newer, older],
    ]) {
      const entry = indexByFile(order, identity).get('/work/crate/src/lib.rs');
      assert.deepEqual(entry?.elements.map((e) => e.id), ['new']);
    }
  });

  it('breaks a tie in time by report path', () => {
    const a = loaded('/w/a/verus-cov-report.json', 1000, { elements: [{ id: 'a' }] });
    const b = loaded('/w/b/verus-cov-report.json', 1000, { elements: [{ id: 'b' }] });
    for (const order of [
      [a, b],
      [b, a],
    ]) {
      assert.deepEqual(
        indexByFile(order, identity)
          .get('/work/crate/src/lib.rs')
          ?.elements.map((e) => e.id),
        ['a'],
      );
    }
  });

  it('compares canonical paths, so a symbolic link and its target are one file', () => {
    const links: Record<string, string> = { '/link/src/lib.rs': '/work/crate/src/lib.rs' };
    const canonical = (p: string): string => links[p] ?? p;
    const viaLink = loaded('/link/verus-cov-report.json', 2000, {
      crateRoot: '/link/src',
      elements: [{ id: 'link' }],
    });
    const direct = loaded('/work/crate/verus-cov-report.json', 1000, { elements: [{ id: 'direct' }] });
    const index = indexByFile([direct, viaLink], canonical);
    assert.equal(index.size, 1);
    assert.deepEqual(index.get('/work/crate/src/lib.rs')?.elements.map((e) => e.id), ['link']);
  });

  it('lets a newer verification_failed report hide an older verified one', () => {
    const verified = loaded('/w/r.json', 1000, {
      elements: [{ id: 'e', statuses: { spec: ['unused', null] } }],
    });
    const failed = loaded('/w/r2.json', 2000, { result: 'verification_failed', elements: [{ id: 'e' }] });
    const entry = indexByFile([verified, failed], identity).get('/work/crate/src/lib.rs');
    assert.equal(entry?.source.report.result, 'verification_failed');
    assert.deepEqual(entry?.elements[0]?.statuses, {});
  });
});

describe('isExcludedReportPath', () => {
  it('excludes reports under target or node_modules inside the workspace', () => {
    assert.ok(isExcludedReportPath('target/verus-cov-report.json'));
    assert.ok(isExcludedReportPath('crate/target/debug/verus-cov-report.json'));
    assert.ok(isExcludedReportPath('editors/node_modules/x/verus-cov-report.json'));
    assert.ok(isExcludedReportPath('a\\target\\verus-cov-report.json'));
  });

  it('reads the rest, whatever the directories outside the workspace are called', () => {
    assert.ok(!isExcludedReportPath('verus-cov-report.json'));
    assert.ok(!isExcludedReportPath('crate/verus-cov-report.json'));
    assert.ok(!isExcludedReportPath('targets/verus-cov-report.json'));
    assert.ok(!isExcludedReportPath('my-target/verus-cov-report.json'));
    // Only directories count: a file named target is read.
    assert.ok(!isExcludedReportPath('target'));
  });
});
