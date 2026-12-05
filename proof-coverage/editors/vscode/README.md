# Verus_Cov for VS Code

Highlights, in the editor, the parts of a Verus crate that no proof needed,
from the report a `verus-cov` run writes (`verus-cov-report.json`). It only
reads reports; run `verus-cov` to make or refresh one. The verus-cov README
(`README.md` in the `proof-coverage` directory) explains the tool and what
its statuses mean.

It works in VS Code 1.131 and later, and in Kiro 1.4.62 and later (built on
VS Code 1.131).

## What the colours mean

| Colour | What is highlighted | What to do |
|---|---|---|
| Red | An exec statement no `ensures` clause depends on (`unused` or `redundant`), and code Verus never checks (`not_verified`: an `external_body` function's body, an `external` function). | The specification does not describe what this code does. A stronger `ensures` clause is usually the fix, not deleting the code. Unchecked code needs review. |
| Orange | Trusted elements: `assume`, `admit`, and the `requires`/`ensures` of `external_body` functions. | Assumed without proof. Review it. |
| Grey | Proof text no proof needed: asserts, lemma calls, loop invariants, `decreases`, `requires` and `ensures` clauses that are `unused` or `redundant`. | It may be deletable, or a specification may be weaker than you meant. |
| None | Elements some proof needed (`necessary` or `assumed_necessary`). | Nothing. |

Each element is highlighted over its own text. When elements nest, each
character takes the colour of the innermost element containing it. Every
highlighted line also gets a mark in the gutter and on the scrollbar, in the
most severe colour on that line (red, then orange, then grey).

The highlights are for one goal category at a time: **spec** (your
specifications) by default, or **safety** (overflow, division by zero,
bounds, termination). Click the status bar item to switch.

Hover over a highlight to see the element's kind, its function, its status
and reason, what the status means, how many goals of the category it took
part in, and for an element produced by a macro, where the macro is defined.

## Out of date

A file's highlights are dimmed, and the hover says so, when the file may be
newer than its report: it has unsaved changes, or it was saved after the
`verus-cov` run started. Run `verus-cov` again to refresh them; the new
report is picked up as soon as it is written. While you edit, the editor
moves the highlights along with the text, but they may no longer match the
code.

## Commands

| Command | What it does |
|---|---|
| Verus_Cov: Toggle Highlights | Show or hide all highlights. |
| Verus_Cov: Switch Between Spec and Safety | Change the goal category (also: click the status bar item). |
| Verus_Cov: Go to Next / Previous Uncovered Code | Move to the next or previous red highlight in the file. |
| Verus_Cov: Reload Coverage Reports | Read the reports again. |
| Verus_Cov: Run verus-cov | Run `verus-cov` in a terminal with the settings below. |

The status bar shows the category and the file's number of red elements. Its
tooltip gives the report, the counts per colour, elements whose position lies
past the end of the file, elements the report could not place in the source,
and any report that could not be read.

## Settings

| Setting | Default | Meaning |
|---|---|---|
| `verusCov.reportFiles` | `["**/verus-cov-report.json"]` | Glob patterns of the reports to read. Files under `target/` and `node_modules/` are never read. |
| `verusCov.category` | `spec` | The goal category shown: `spec` or `safety`. |
| `verusCov.showUnusedProof` | `true` | Show the grey highlights. |
| `verusCov.command` | `verus-cov` | The executable Run verus-cov starts. Give an absolute path if it is not on the editor's search path. |
| `verusCov.arguments` | `[]` | Its arguments, for example `["src/lib.rs", "--crate-type=lib"]`. |
| `verusCov.workingDirectory` | first workspace folder | Where it runs; a relative path is taken from the first workspace folder. |

A report of schema version 2.x is read. A report of another version is not
read, and a message names its version. A report of a run that failed
verification has no coverage: the status bar says that verification failed.

## Installing

The extension is not on the Marketplace. Build the package and install it:

```sh
cd editors/vscode
npm install
npm run package          # writes verus-cov-0.1.0.vsix
```

Then, in VS Code or Kiro, run **Extensions: Install from VSIX…** and pick the
file, or from a terminal:

```sh
code --install-extension verus-cov-0.1.0.vsix
```

## Development

| Command | What it runs |
|---|---|
| `npm test` | Build, then the unit tests under plain Node (the modules that do not use `vscode`, and the fixture reports against the published schema). |
| `npm run test:extension` | Build, then the extension tests inside VS Code, on copies of `test/fixtures/`. |

`npm run test:extension` uses the VS Code named by `VERUS_COV_CODE`, for
example `/Applications/Visual Studio Code.app/Contents/MacOS/Code`, or
downloads one into `.vscode-test/` when it is not set. That VS Code must not
be running during the tests; other editors, Kiro included, may stay open.

The fixture reports in `test/fixtures/` come from real `verus-cov` runs on
`examples/tutorial` and `tests/fixtures/macro_spans`, with the crate root
replaced by `@FIXTURE_DIR@`. To refresh one, run `verus-cov` on a copy of the
crate and replace the absolute crate root in the new report the same way.
