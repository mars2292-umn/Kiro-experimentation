// Whether a file may be newer than its coverage report (Requirement 23.14).
// This module imports nothing from `vscode`.

/**
 * The estimated start of the run that wrote a report. The report records no
 * start time, but run_metadata.total_run_ms is the time from CLI start until
 * the report was written, so the start is about the report file's
 * modification time minus that.
 */
export function estimatedRunStartMs(reportMtimeMs: number, totalRunMs: number): number {
  return reportMtimeMs - totalRunMs;
}

export interface StalenessInput {
  /** The editor holds changes to the file that are not saved. */
  readonly isDirty: boolean;
  /** The file's modification time, or undefined if it is not on disk. */
  readonly fileMtimeMs: number | undefined;
  readonly reportMtimeMs: number;
  readonly totalRunMs: number;
}

/**
 * True when the file's highlights are to be dimmed: it has unsaved changes,
 * or it was saved after the run started. Verus reads the sources at the start
 * of the run, so a file saved during the run counts as changed. A file saved
 * exactly at the estimated start does not.
 */
export function isOutOfDate(input: StalenessInput): boolean {
  if (input.isDirty) {
    return true;
  }
  return (
    input.fileMtimeMs !== undefined &&
    input.fileMtimeMs > estimatedRunStartMs(input.reportMtimeMs, input.totalRunMs)
  );
}
