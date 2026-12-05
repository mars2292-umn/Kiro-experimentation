// Reading a Verus_Cov Coverage_Report (Requirement 23.1, 23.12, 23.15, 23.16).
//
// Reads schema major version 2 and ignores fields it does not know, so later
// 2.x reports stay readable. This module imports nothing from `vscode`; the
// extension gives it file contents, modification times, and a function that
// turns a path into its canonical form.

/** The schema major version this extension reads. */
export const SUPPORTED_MAJOR = 2;

export type Category = 'spec' | 'safety' | 'unclassified';
export const CATEGORIES: readonly Category[] = ['spec', 'safety', 'unclassified'];

export type ElementStatus =
  | 'necessary'
  | 'redundant'
  | 'assumed_necessary'
  | 'unused'
  | 'trusted'
  | 'not_verified';
export const ELEMENT_STATUSES: readonly ElementStatus[] = [
  'necessary',
  'redundant',
  'assumed_necessary',
  'unused',
  'trusted',
  'not_verified',
];

/** The element kinds of schema 2.1.0. A later 2.x report may add kinds, so a kind is kept as a string. */
export const ELEMENT_KINDS = [
  'exec_statement',
  'proof_statement',
  'requires_clause',
  'ensures_clause',
  'loop_invariant_clause',
  'decreases_clause',
] as const;

export type ColumnUnit = 'utf8_bytes' | 'utf16_code_units' | 'unicode_scalar_values';
export const COLUMN_UNITS: readonly ColumnUnit[] = [
  'utf8_bytes',
  'utf16_code_units',
  'unicode_scalar_values',
];

/** A Source_Span as the report gives it: 1-based lines and columns, exclusive end. */
export interface Span {
  readonly file: string;
  readonly startLine: number;
  readonly startCol: number;
  readonly endLine: number;
  readonly endCol: number;
}

/** For one element and one category: on how many goals it had each Obligation_Status. */
export interface GoalCounts {
  necessary: number;
  assumed_necessary: number;
  redundant: number;
  unused: number;
}

export interface CategoryStatus {
  readonly status: ElementStatus;
  readonly reason: string | null;
  readonly goals: GoalCounts;
}

export interface ReportElement {
  readonly id: string;
  readonly kind: string;
  /** The owning function's Rust path, or its identifier when the report has no path for it. */
  readonly owningFunction: string | null;
  readonly span: Span | null;
  readonly spanMark: string;
  readonly definitionSpan: Span | null;
  /** Empty for a verification_failed report. */
  readonly statuses: Partial<Record<Category, CategoryStatus>>;
}

export interface Report {
  readonly result: 'verified' | 'verification_failed';
  readonly schemaVersion: string;
  readonly columnUnit: ColumnUnit;
  /** The absolute Target_Crate_Root, with '/' separators. */
  readonly crateRoot: string;
  /** run_metadata.total_run_ms: from CLI start until the report was written. */
  readonly totalRunMs: number;
  readonly elements: readonly ReportElement[];
  /** Elements whose span is null (Requirement 23.12). */
  readonly unmapped: number;
}

export type ParseResult =
  | { readonly ok: true; readonly report: Report }
  | { readonly ok: false; readonly message: string };

class Refusal extends Error {}

type Json = Record<string, unknown>;

function isObject(v: unknown): v is Json {
  return typeof v === 'object' && v !== null && !Array.isArray(v);
}

function field(obj: Json, name: string, at: string): unknown {
  if (!(name in obj)) {
    throw new Refusal(`${at}: the field ${name} is missing`);
  }
  return obj[name];
}

function stringField(obj: Json, name: string, at: string): string {
  const v = field(obj, name, at);
  if (typeof v !== 'string') {
    throw new Refusal(`${at}.${name} is not a string`);
  }
  return v;
}

function nullableString(obj: Json, name: string, at: string): string | null {
  const v = obj[name];
  if (v === undefined || v === null) {
    return null;
  }
  if (typeof v !== 'string') {
    throw new Refusal(`${at}.${name} is not a string or null`);
  }
  return v;
}

function arrayField(obj: Json, name: string, at: string): unknown[] {
  const v = field(obj, name, at);
  if (!Array.isArray(v)) {
    throw new Refusal(`${at}.${name} is not an array`);
  }
  return v;
}

function objectAt(v: unknown, at: string): Json {
  if (!isObject(v)) {
    throw new Refusal(`${at} is not an object`);
  }
  return v;
}

function positiveInteger(obj: Json, name: string, at: string): number {
  const v = field(obj, name, at);
  if (typeof v !== 'number' || !Number.isInteger(v) || v < 1) {
    throw new Refusal(`${at}.${name} is not a positive integer`);
  }
  return v;
}

function parseSpan(v: unknown, at: string): Span | null {
  if (v === null || v === undefined) {
    return null;
  }
  const o = objectAt(v, at);
  return {
    file: stringField(o, 'file', at),
    startLine: positiveInteger(o, 'start_line', at),
    startCol: positiveInteger(o, 'start_col', at),
    endLine: positiveInteger(o, 'end_line', at),
    endCol: positiveInteger(o, 'end_col', at),
  };
}

function isElementStatus(s: unknown): s is ElementStatus {
  return typeof s === 'string' && (ELEMENT_STATUSES as readonly string[]).includes(s);
}

function isCategory(s: unknown): s is Category {
  return typeof s === 'string' && (CATEGORIES as readonly string[]).includes(s);
}

/** The major version of a `MAJOR.MINOR.PATCH` Schema_Version, or null if it has another form. */
export function schemaMajor(version: string): number | null {
  const m = /^(\d+)\.(\d+)\.(\d+)$/.exec(version);
  return m ? Number(m[1]) : null;
}

/**
 * Reads the text of a Coverage_Report. A report this extension cannot use is
 * refused with one message naming the reason: it is not JSON, it is not a
 * Verus_Cov report, its Schema_Version is not 2.x (Requirement 23.15), or a
 * field it needs is malformed.
 */
export function parseReport(text: string): ParseResult {
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch (e) {
    return { ok: false, message: `The file is not JSON (${(e as Error).message}).` };
  }
  try {
    return { ok: true, report: readReport(value) };
  } catch (e) {
    if (e instanceof Refusal) {
      return { ok: false, message: e.message };
    }
    throw e;
  }
}

function readReport(value: unknown): Report {
  if (!isObject(value) || typeof value['schema_version'] !== 'string') {
    throw new Refusal('The file is not a Verus_Cov coverage report (it has no schema_version).');
  }
  const schemaVersion = value['schema_version'];
  if (schemaMajor(schemaVersion) !== SUPPORTED_MAJOR) {
    throw new Refusal(
      `The coverage report has schema version ${schemaVersion}; this extension reads version ${SUPPORTED_MAJOR}.x.`,
    );
  }
  const at = 'report';
  const resultText = stringField(value, 'result_status', at);
  if (resultText !== 'verified' && resultText !== 'verification_failed') {
    throw new Refusal(`report.result_status has the unknown value ${resultText}`);
  }
  const unit = stringField(value, 'column_unit', at);
  if (!(COLUMN_UNITS as readonly string[]).includes(unit)) {
    throw new Refusal(`report.column_unit has the unknown value ${unit}`);
  }
  const crateRoot = stringField(value, 'target_crate_root', at);
  const metadata = objectAt(field(value, 'run_metadata', at), 'report.run_metadata');
  const run = metadata['total_run_ms'];
  const totalRunMs = typeof run === 'number' && run >= 0 ? run : 0;

  const functionPaths = new Map<string, string>();
  for (const [i, f] of arrayField(value, 'functions', at).entries()) {
    const o = objectAt(f, `report.functions[${i}]`);
    const id = o['id'];
    const path = o['rust_path'];
    if (typeof id === 'string' && typeof path === 'string') {
      functionPaths.set(id, path);
    }
  }

  const statuses = new Map<string, Partial<Record<Category, CategoryStatus>>>();
  const elements: ReportElement[] = [];
  let unmapped = 0;
  for (const [i, e] of arrayField(value, 'source_elements', at).entries()) {
    const eat = `report.source_elements[${i}]`;
    const o = objectAt(e, eat);
    const id = stringField(o, 'id', eat);
    const owner = nullableString(o, 'owning_function', eat);
    const span = parseSpan(o['span'], `${eat}.span`);
    if (span === null) {
      unmapped += 1;
    }
    const own: Partial<Record<Category, CategoryStatus>> = {};
    statuses.set(id, own);
    elements.push({
      id,
      kind: stringField(o, 'kind', eat),
      owningFunction: owner === null ? null : (functionPaths.get(owner) ?? owner),
      span,
      spanMark: stringField(o, 'span_mark', eat),
      definitionSpan: parseSpan(o['definition_span'], `${eat}.definition_span`),
      statuses: own,
    });
  }

  if (resultText === 'verified') {
    for (const [i, s] of arrayField(value, 'element_statuses', at).entries()) {
      const o = objectAt(s, `report.element_statuses[${i}]`);
      const own = statuses.get(String(o['element']));
      const category = o['category'];
      const status = o['status'];
      // A status or category value from a later 2.x schema is skipped: the
      // element then has no highlight in that category.
      if (own === undefined || !isCategory(category) || !isElementStatus(status)) {
        continue;
      }
      const reason = o['reason'];
      own[category] = {
        status,
        reason: typeof reason === 'string' ? reason : null,
        goals: { necessary: 0, assumed_necessary: 0, redundant: 0, unused: 0 },
      };
    }
    countGoals(value, statuses);
  }

  return {
    result: resultText,
    schemaVersion,
    columnUnit: unit as ColumnUnit,
    crateRoot,
    totalRunMs,
    elements,
    unmapped,
  };
}

/** Adds each Obligation_Status to its element's goal counts, in its obligation's category. */
function countGoals(
  value: Json,
  statuses: Map<string, Partial<Record<Category, CategoryStatus>>>,
): void {
  const categoryOf = new Map<string, Category>();
  const obligations = value['obligations'];
  const entries = value['obligation_statuses'];
  if (!Array.isArray(obligations) || !Array.isArray(entries)) {
    return;
  }
  for (const o of obligations) {
    if (isObject(o) && typeof o['id'] === 'string' && isCategory(o['category'])) {
      categoryOf.set(o['id'], o['category']);
    }
  }
  for (const s of entries) {
    if (!isObject(s)) {
      continue;
    }
    const category = categoryOf.get(String(s['obligation']));
    const own = statuses.get(String(s['element']));
    const status = s['status'];
    if (category === undefined || own === undefined) {
      continue;
    }
    const goals = own[category]?.goals;
    if (
      goals !== undefined &&
      (status === 'necessary' ||
        status === 'assumed_necessary' ||
        status === 'redundant' ||
        status === 'unused')
    ) {
      goals[status] += 1;
    }
  }
}

/**
 * Whether a report found at `relativePath` (relative to its workspace folder)
 * lies under a `target` or `node_modules` directory, which are never read.
 * Only the part inside the workspace counts: a workspace that itself lies
 * under a directory named `target` is read as usual.
 */
export function isExcludedReportPath(relativePath: string): boolean {
  return relativePath.split(/[\\/]/).slice(0, -1).some((part) => part === 'target' || part === 'node_modules');
}

/** Whether a report path is absolute: `/…` or a Windows drive such as `C:/…`. */
export function isAbsolutePath(p: string): boolean {
  return p.startsWith('/') || /^[A-Za-z]:[/\\]/.test(p);
}

/**
 * The absolute path of a span's file: relative paths are relative to the
 * Target_Crate_Root (Requirement 17.2), absolute ones are kept.
 */
export function resolveFile(crateRoot: string, file: string): string {
  if (isAbsolutePath(file)) {
    return file;
  }
  return `${crateRoot.replace(/\/+$/, '')}/${file}`;
}

/** A report as the extension found it on disk. */
export interface LoadedReport {
  readonly path: string;
  readonly mtimeMs: number;
  readonly report: Report;
}

/** The elements of one Source_File and the report they come from. */
export interface FileEntry {
  readonly source: LoadedReport;
  readonly elements: readonly ReportElement[];
}

function newer(a: LoadedReport, b: LoadedReport): boolean {
  return a.mtimeMs > b.mtimeMs || (a.mtimeMs === b.mtimeMs && a.path < b.path);
}

/**
 * Indexes the elements of every report by the canonical path of their file
 * (`canonical` resolves symbolic links). Elements with no span are left out.
 * When two reports cover one file, the newer report file is used for it, and
 * at equal times the report whose path sorts first. A verification_failed
 * report covers its files too, with elements that have no statuses, so a
 * newer failed run hides an older run's highlights.
 */
export function indexByFile(
  reports: readonly LoadedReport[],
  canonical: (path: string) => string,
): Map<string, FileEntry> {
  const index = new Map<string, FileEntry>();
  for (const loaded of reports) {
    const byFile = new Map<string, ReportElement[]>();
    for (const e of loaded.report.elements) {
      if (e.span === null) {
        continue;
      }
      const key = canonical(resolveFile(loaded.report.crateRoot, e.span.file));
      const list = byFile.get(key);
      if (list === undefined) {
        byFile.set(key, [e]);
      } else {
        list.push(e);
      }
    }
    for (const [key, elements] of byFile) {
      const current = index.get(key);
      if (current === undefined || newer(loaded, current.source)) {
        index.set(key, { source: loaded, elements });
      }
    }
  }
  return index;
}
