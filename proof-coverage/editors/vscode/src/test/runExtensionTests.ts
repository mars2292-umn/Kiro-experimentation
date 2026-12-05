// Runs the extension tests in VS Code (task 28.8).
//
// The fixtures are copied into a fresh temporary directory with their
// placeholder root filled in with that directory's real path, the sources
// dated an hour before the reports, and VS Code opened on it through a
// symbolic link, so the extension must resolve links to match the two paths. VERUS_COV_CODE names a local VS Code executable to
// use; without it, @vscode/test-electron downloads one into .vscode-test/.
// That VS Code must not be running while the tests run.

import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import { runTests } from '@vscode/test-electron';

const FIXTURES = ['tutorial', 'macro_spans'];
const PLACEHOLDER = '@FIXTURE_DIR@';

/** The real workspace directory, and the symbolic link VS Code opens it through. */
function makeWorkspace(): { real: string; link: string } {
  const workspace = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), 'verus-cov-ext-')));
  const source = path.resolve(__dirname, '..', '..', 'test', 'fixtures');
  const hourAgo = new Date(Date.now() - 3600_000);
  const now = new Date();
  for (const name of FIXTURES) {
    const dir = path.join(workspace, name);
    fs.cpSync(path.join(source, name), dir, { recursive: true });
    const lib = path.join(dir, 'src', 'lib.rs');
    fs.utimesSync(lib, hourAgo, hourAgo);
    const report = path.join(dir, 'verus-cov-report.json');
    const root = dir.split(path.sep).join('/');
    fs.writeFileSync(report, fs.readFileSync(report, 'utf8').split(PLACEHOLDER).join(root));
    fs.utimesSync(report, now, now);
  }
  const link = `${workspace}-link`;
  fs.symlinkSync(workspace, link, 'dir');
  return { real: workspace, link };
}

async function main(): Promise<void> {
  const { real, link: workspace } = makeWorkspace();
  // User data and extensions live apart from the workspace, so that the
  // extension's report search sees only the fixtures.
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'verus-cov-ext-profile-'));
  const extensionDevelopmentPath = path.resolve(__dirname, '..', '..');
  try {
    const options: Parameters<typeof runTests>[0] = {
      extensionDevelopmentPath,
      extensionTestsPath: path.resolve(__dirname, 'suite', 'index'),
      launchArgs: [
        workspace,
        '--disable-extensions',
        '--disable-workspace-trust',
        '--skip-welcome',
        '--skip-release-notes',
        `--user-data-dir=${path.join(profile, 'user-data')}`,
        `--extensions-dir=${path.join(profile, 'extensions')}`,
      ],
      extensionTestsEnv: { VERUS_COV_TEST_WORKSPACE: workspace },
    };
    const code = process.env['VERUS_COV_CODE'];
    if (code !== undefined && code !== '') {
      options.vscodeExecutablePath = code;
    }
    await runTests(options);
  } finally {
    fs.rmSync(workspace, { force: true });
    fs.rmSync(real, { recursive: true, force: true });
    fs.rmSync(profile, { recursive: true, force: true });
  }
}

main().catch((e: unknown) => {
  console.error(e);
  process.exit(1);
});
