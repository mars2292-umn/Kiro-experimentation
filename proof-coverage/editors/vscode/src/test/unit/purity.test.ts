import { strict as assert } from 'node:assert';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

// The modules the unit tests run under plain Node must not load `vscode`
// (design: Location and stack). Compiled output is in out/, sources in src/.
const PURE = ['report', 'columns', 'classify', 'stale', 'plan', 'hover'];

describe('pure modules', () => {
  for (const name of PURE) {
    it(`${name}.ts imports nothing from vscode`, () => {
      const source = readFileSync(join(__dirname, '..', '..', '..', 'src', `${name}.ts`), 'utf8');
      assert.doesNotMatch(source, /from\s+['"]vscode['"]|require\(\s*['"]vscode['"]\s*\)/);
    });
  }
});
