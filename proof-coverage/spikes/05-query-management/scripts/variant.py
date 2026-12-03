#!/usr/bin/env python3
"""Write a variant of src/qm.rs: variant.py TEMPLATE OUT TAG...  (see the header of qm.rs)."""
import re, sys

src, out, tags = sys.argv[1], sys.argv[2], set(sys.argv[3:])
mark = re.compile(r"//\s*\[(!?)(\w+)\]\s*$")
lines = []
for line in open(src):
    m = mark.search(line)
    if m:
        neg, tag = m.group(1) == "!", m.group(2)
        if (tag in tags) == neg:
            continue
        line = line[: m.start()].rstrip() + "\n"
    lines.append(line)
open(out, "w").writelines(lines)
