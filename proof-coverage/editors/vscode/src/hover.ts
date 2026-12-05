// The hover text of a highlight (Requirement 23.14, 23.17), as Markdown.
// This module imports nothing from `vscode`.

import type { Category, CategoryStatus, ElementStatus, ReportElement } from './report';

const STALE_LINE = '$(warning) The coverage report may be older than this file.';

/** What an Element_Status means for an element of kind `kind` (from the README's status table). */
export function meaning(kind: string, status: ElementStatus): string {
  const exec = kind === 'exec_statement';
  switch (status) {
    case 'necessary':
      return 'With this removed, Z3 could not prove some goal: the proof uses it.';
    case 'assumed_necessary':
      return 'The tool could not decide, and counts it as needed.';
    case 'redundant':
      return exec
        ? 'Z3 used it first, but every goal was still proved without it: no ensures clause depends on what this statement does. A stronger ensures clause is usually the fix, not deleting it.'
        : 'Z3 used it first, but every goal was still proved without it. It may be deletable.';
    case 'unused':
      return exec
        ? 'No ensures clause depends on what this statement does: the specification does not check it. A stronger ensures clause is usually the fix, not deleting it.'
        : 'No goal of this category needed it. It may be deletable.';
    case 'trusted':
      return 'Assumed without proof (assume, admit, or the contract of an external_body function). Review it.';
    case 'not_verified':
      return 'Verus never checks this code (the body of an external_body or external function, or code the Verus arguments exclude).';
  }
}

function code(text: string): string {
  const ticks = text.includes('`') ? '``' : '`';
  return `${ticks}${text}${ticks}`;
}

function goalLine(s: CategoryStatus, category: Category): string {
  const g = s.goals;
  const parts: string[] = [];
  if (g.necessary > 0) {
    parts.push(`necessary for ${g.necessary}`);
  }
  if (g.assumed_necessary > 0) {
    parts.push(`assumed necessary for ${g.assumed_necessary}`);
  }
  if (g.redundant > 0) {
    parts.push(`redundant for ${g.redundant}`);
  }
  if (g.unused > 0) {
    parts.push(`unused for ${g.unused}`);
  }
  const n = g.necessary + g.assumed_necessary + g.redundant + g.unused;
  if (n === 0) {
    return `It took part in no ${category} goal.`;
  }
  return `Of the ${n} ${category} goal${n === 1 ? '' : 's'} it took part in: ${parts.join(', ')}.`;
}

/** The Markdown of one element. */
export function elementHover(e: ReportElement, category: Category): string {
  const lines: string[] = [];
  const where = e.owningFunction === null ? '' : ` in ${code(e.owningFunction)}`;
  lines.push(`**${e.kind.replace(/_/g, ' ')}**${where}`);
  const s = e.statuses[category];
  if (s === undefined) {
    lines.push(`No ${category} status in the report.`);
  } else {
    const reason = s.reason === null ? '' : ` (${code(s.reason)})`;
    lines.push(`${category}: **${s.status.replace(/_/g, ' ')}**${reason}`);
    lines.push(meaning(e.kind, s.status));
    lines.push(goalLine(s, category));
  }
  if (e.spanMark === 'macro_invocation_site') {
    const d = e.definitionSpan;
    lines.push(
      d === null
        ? 'From a macro; shown at the macro call.'
        : `From a macro defined at ${code(`${d.file}:${d.startLine}`)}; shown at the macro call.`,
    );
  }
  return lines.join('\n\n');
}

/** The hover of a segment: every element in it, after the out-of-date line when it applies. */
export function segmentHover(
  elements: readonly ReportElement[],
  category: Category,
  outOfDate: boolean,
): string {
  const parts: string[] = [];
  if (outOfDate) {
    parts.push(STALE_LINE);
  }
  parts.push(...elements.map((e) => elementHover(e, category)));
  return `**Verus_Cov**\n\n${parts.join('\n\n---\n\n')}`;
}
