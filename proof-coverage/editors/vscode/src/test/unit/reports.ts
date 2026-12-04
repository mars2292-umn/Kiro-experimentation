// Builders for small synthetic Coverage_Reports. They hold only the fields
// the extension reads; the real reports of task 28.8 are checked against the
// published schema.

export interface ElementSpec {
  id: string;
  kind?: string;
  owner?: string | null;
  span?: SpanSpec | null;
  spanMark?: string;
  definitionSpan?: SpanSpec | null;
  /** category -> [status, reason] */
  statuses?: Record<string, [string, string | null]>;
}

export interface SpanSpec {
  file: string;
  start_line: number;
  start_col: number;
  end_line: number;
  end_col: number;
}

export function span(file: string, sl: number, sc: number, el: number, ec: number): SpanSpec {
  return { file, start_line: sl, start_col: sc, end_line: el, end_col: ec };
}

export interface ReportSpec {
  schemaVersion?: string;
  result?: string;
  columnUnit?: string;
  crateRoot?: string;
  totalRunMs?: number;
  functions?: { id: string; rust_path: string }[];
  elements?: ElementSpec[];
  obligations?: { id: string; category: string }[];
  obligationStatuses?: { obligation: string; element: string; status: string }[];
  extra?: Record<string, unknown>;
}

export function reportObject(spec: ReportSpec = {}): Record<string, unknown> {
  const result = spec.result ?? 'verified';
  const elements = spec.elements ?? [];
  const out: Record<string, unknown> = {
    schema_version: spec.schemaVersion ?? '2.1.0',
    result_status: result,
    column_unit: spec.columnUnit ?? 'unicode_scalar_values',
    target_crate_root: spec.crateRoot ?? '/work/crate/src',
    over_approximation_notes: {},
    run_metadata: { total_run_ms: spec.totalRunMs ?? 1500 },
    diagnostics: [],
    trusted_base: {},
    functions: spec.functions ?? [],
    source_elements: elements.map((e) => ({
      id: e.id,
      kind: e.kind ?? 'exec_statement',
      owning_function: e.owner === undefined ? null : e.owner,
      span: e.span === undefined ? span('lib.rs', 1, 1, 1, 2) : e.span,
      span_mark: e.spanMark ?? 'direct',
      trust: 'checked',
      definition_span: e.definitionSpan ?? null,
    })),
  };
  if (result === 'verified') {
    out['element_statuses'] = elements.flatMap((e) =>
      Object.entries(e.statuses ?? {}).map(([category, [status, reason]]) => ({
        element: e.id,
        category,
        status,
        reason,
      })),
    );
    out['obligations'] = spec.obligations ?? [];
    out['obligation_statuses'] = (spec.obligationStatuses ?? []).map((s) => ({
      ...s,
      reason: null,
      supporting_check: null,
    }));
  }
  return { ...out, ...(spec.extra ?? {}) };
}

export function reportText(spec: ReportSpec = {}): string {
  return JSON.stringify(reportObject(spec));
}
