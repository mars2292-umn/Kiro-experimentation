#!/usr/bin/env python3
"""timeit.py FILE: median wall-clock of 5 Verus runs per configuration (VERUS from env.sh)."""
import subprocess, sys, time, os, statistics
verus = os.environ["VERUS"]
f = sys.argv[1]
cfgs = {"default": [], "t1": ["--num-threads", "1"], "spinall": ["-V", "spinoff-all"], "t1+spinall": ["--num-threads", "1", "-V", "spinoff-all"]}
res = {k: [] for k in cfgs}
for rep in range(5):
    for k, a in cfgs.items():
        t = time.time()
        p = subprocess.run([verus, f, "--crate-type=lib"] + a, capture_output=True)
        assert p.returncode == 0, p.stderr[-500:]
        res[k].append(time.time() - t)
print(f, " ".join(f"{k}={statistics.median(v):.2f}s" for k, v in res.items()))
