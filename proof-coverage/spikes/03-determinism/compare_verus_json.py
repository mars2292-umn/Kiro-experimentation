#!/usr/bin/env python3
"""Spike 3: compare Verus --output-json --time runs: per function, the rlimit
Verus reports (run phase, summed over the function's queries) and success.

Usage: compare_verus_json.py <label>=<json> [<label>=<json> ...]
The first run is the reference; prints one line per function and a verdict
per run ("identical to reference" or the number of differing functions).
"""
import json
import sys


def load(path):
    d = json.load(open(path))
    out = {}
    for m in d["times-ms"]["smt"]["smt-run-module-times"]:
        for f in m["function-breakdown"]:
            out[f["function"]] = (f["rlimit"], f["success"])
    return out


def main():
    runs = [a.split("=", 1) for a in sys.argv[1:]]
    data = [(l, load(p)) for l, p in runs]
    ref_l, ref = data[0]
    print("%-32s " % "function" + " ".join("%16s" % l for l, _ in data))
    for fn in sorted(ref):
        print("%-32s " % fn + " ".join("%16s" % (d.get(fn, ("-",))[0]) for _, d in data))
    for l, d in data[1:]:
        diff = [fn for fn in ref if ref[fn] != d.get(fn)]
        print("%s vs %s: %s" % (l, ref_l, "identical" if not diff else "%d of %d functions differ" % (len(diff), len(ref))))


if __name__ == "__main__":
    main()
