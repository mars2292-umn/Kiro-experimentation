import { strict as assert } from 'node:assert';
import { estimatedRunStartMs, isOutOfDate } from '../../stale';

describe('the out-of-date rule (Requirement 23.14)', () => {
  // The report was written at 10,000 ms after a 4,000 ms run: the run started at 6,000.
  const base = { isDirty: false, reportMtimeMs: 10_000, totalRunMs: 4_000 };

  it('estimates the run start as the report time minus the run time', () => {
    assert.equal(estimatedRunStartMs(10_000, 4_000), 6_000);
  });

  it('is current for a file saved just before or exactly at the run start', () => {
    assert.equal(isOutOfDate({ ...base, fileMtimeMs: 5_999 }), false);
    assert.equal(isOutOfDate({ ...base, fileMtimeMs: 6_000 }), false);
  });

  it('is out of date for a file saved just after the run start, during the run, or after it', () => {
    assert.equal(isOutOfDate({ ...base, fileMtimeMs: 6_001 }), true);
    assert.equal(isOutOfDate({ ...base, fileMtimeMs: 9_000 }), true);
    assert.equal(isOutOfDate({ ...base, fileMtimeMs: 20_000 }), true);
  });

  it('is out of date for unsaved changes alone', () => {
    assert.equal(isOutOfDate({ ...base, isDirty: true, fileMtimeMs: 1_000 }), true);
    assert.equal(isOutOfDate({ ...base, isDirty: true, fileMtimeMs: undefined }), true);
  });

  it('is current for a file with no modification time and no unsaved changes', () => {
    assert.equal(isOutOfDate({ ...base, fileMtimeMs: undefined }), false);
  });
});
