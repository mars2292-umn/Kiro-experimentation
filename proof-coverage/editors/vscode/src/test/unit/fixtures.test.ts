import { strict as assert } from 'node:assert';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import Ajv2020 from 'ajv/dist/2020';
import { parseReport } from '../../report';

// The fixture reports come from real verus-cov runs (task 28.8). They must
// stay valid against the published schema, so they cannot drift from it.
const ROOT = join(__dirname, '..', '..', '..');
const SCHEMA = join(ROOT, '..', '..', 'crates', 'verus-cov-report', 'schema', 'coverage-report-2.1.0.schema.json');
export const FIXTURES = ['tutorial', 'macro_spans'];
export const FIXTURE_DIR_PLACEHOLDER = '@FIXTURE_DIR@';

function fixtureText(name: string): string {
  return readFileSync(join(ROOT, 'test', 'fixtures', name, 'verus-cov-report.json'), 'utf8');
}

describe('fixture reports', () => {
  // Strict mode adds Ajv's own style rules, which the schema need not follow.
  const ajv = new Ajv2020({ allErrors: true, strict: false });
  ajv.addVocabulary(['x-sort-key', 'x-timing-field']);
  const validate = ajv.compile(JSON.parse(readFileSync(SCHEMA, 'utf8')));

  for (const name of FIXTURES) {
    it(`${name} is valid against schema 2.1.0`, () => {
      const ok = validate(JSON.parse(fixtureText(name)));
      assert.ok(ok, JSON.stringify(validate.errors, null, 2));
    });

    it(`${name} reads, and holds no absolute path but the placeholder root`, () => {
      const text = fixtureText(name);
      const r = parseReport(text);
      assert.ok(r.ok);
      assert.equal(r.report.result, 'verified');
      assert.equal(r.report.crateRoot, `${FIXTURE_DIR_PLACEHOLDER}/src`);
      assert.doesNotMatch(text, /"\/(Users|home|private|var|tmp)\//);
    });
  }

  it('the schema validator refuses a broken report', () => {
    const bad = JSON.parse(fixtureText('tutorial'));
    bad.source_elements[0].kind = 'not_a_kind';
    assert.equal(validate(bad), false);
  });
});
