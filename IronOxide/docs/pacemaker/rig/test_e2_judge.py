#!/usr/bin/env python3
"""Tests of the Python judge of stages E2 onward (`e2_runs.judge`,
`e2_runs.stuck`), on synthetic captures (2026-11-29; until then the judge
had no test of its own: it decides the verdict of every rig run from E2 on,
and of E4's runs through `e4_runs`).

Run: python3 -m unittest docs/pacemaker/rig/test_e2_judge.py

The captures are bytes at 1 MHz, as the analyzer's: bit 0 the atrial pace
pin, bit 1 the ventricular, bits 6 and 7 the sense lines' mirrors.
"""
import os
import sys
import unittest

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import e2_runs as e2  # noqa: E402

RATE = 1_000_000
AP, VP, AS, VS = 0, 1, 6, 7


def capture(seconds, pulses):
    """`pulses`: (bit, start in µs, width in µs)."""
    d = np.zeros(seconds * RATE, dtype=np.uint8)
    for bit, at, width in pulses:
        d[at:at + width] |= 1 << bit
    return d


def paced(seconds, first=500_000, interval=1_000_000, width=400, bit=VP):
    return [(bit, t, width) for t in range(first, seconds * RATE - width, interval)]


def judged(data, mode="VVI", sets=None, skip_us=3_000_000):
    return e2.judge(data, RATE, mode, sets or {}, skip_us=skip_us)


class Stuck(unittest.TestCase):
    def test_the_stretches_without_a_rise_or_a_fall(self):
        line = lambda bits: np.array(bits, dtype=np.uint8)
        self.assertEqual(e2.stuck(line([0, 1, 0]), 0, RATE), [])
        self.assertEqual(e2.stuck(line([1, 1, 0, 0]), 0, RATE), [(2.0, 2.0, "from the capture's beginning")])
        self.assertEqual(e2.stuck(line([0, 0, 1]), 0, RATE), [(3.0, 1.0, "to the capture's end")])
        self.assertEqual(e2.stuck(line([1, 1, 1]), 0, RATE), [(3.0, 3.0, "from the capture's beginning")])
        self.assertEqual(e2.stuck(line([1, 0, 1]), 0, RATE), [(1.0, 1.0, "from the capture's beginning"), (3.0, 1.0, "to the capture's end")])
        self.assertEqual(e2.stuck(line([]), 0, RATE), [])
        # The other bits of the byte are not the line's.
        self.assertEqual(e2.stuck(line([2, 2, 2]), 0, RATE), [])


class Vvi(unittest.TestCase):
    def test_pacing_at_the_lower_rate_passes(self):
        r = judged(capture(10, paced(10)))
        self.assertEqual(r["violations"], [])
        self.assertEqual(r["paces"]["ventricular"], 10)
        self.assertEqual(r["pulse_widths"]["ventricular"]["max_us"], 400)

    def test_a_pulse_of_another_width_fails(self):
        pulses = paced(10)
        pulses[5] = (VP, pulses[5][1], 900)
        r = judged(capture(10, pulses))
        self.assertTrue(any("pulse is not 400" in v for v in r["violations"]), r["violations"])

    def test_a_missing_pace_fails(self):
        pulses = paced(10)
        del pulses[6]
        self.assertNotEqual(judged(capture(10, pulses))["violations"], [])

    def test_a_pace_before_the_escape_interval_fails(self):
        pulses = paced(10)
        pulses[6] = (VP, pulses[6][1] - 300_000, 400)
        self.assertNotEqual(judged(capture(10, pulses))["violations"], [])

    def test_a_pace_in_the_chamber_the_mode_does_not_pace_fails(self):
        r = judged(capture(10, paced(10) + [(AP, 5_200_000, 400)]))
        self.assertNotEqual(r["violations"], [])

    def test_a_pace_line_stuck_high_fails(self):
        # The ventricular line high from 5 s to the end; the atrial throughout.
        r = judged(capture(10, paced(5) + [(VP, 5_000_000, 5_000_000)]))
        self.assertTrue(any("ventricular pace line is high" in v and "to the capture's end" in v for v in r["violations"]), r["violations"])
        r = judged(capture(10, paced(10) + [(AP, 0, 10_000_000)]))
        self.assertTrue(any("atrial pace line is high" in v and "does not pace" in v for v in r["violations"]), r["violations"])

    def test_what_ends_inside_the_skipped_start_is_not_judged(self):
        r = judged(capture(10, paced(10) + [(VP, 0, 2_000)]))
        self.assertEqual([v for v in r["violations"] if "pace line" in v], [])

    def test_a_pulse_cut_by_the_end_within_its_width_passes(self):
        r = judged(capture(10, paced(10) + [(VP, 10 * RATE - 100, 100)]))
        self.assertEqual([v for v in r["violations"] if "pace line" in v], [])


if __name__ == "__main__":
    unittest.main()
