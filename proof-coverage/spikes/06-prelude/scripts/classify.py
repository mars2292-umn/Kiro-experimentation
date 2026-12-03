"""Classify every assertion of every body query in a Verus `--log smt` file.

usage: classify.py CRATE OUT_FAMILIES_TSV OUT_QUERIES_TSV LOG.smt2 [LOG.smt2 ...]

CRATE is the Target_Crate's SMT name prefix (`lib` for crate/lib.rs).
The rules use only markers present in the SMT text: the `;; <section>` comments
that rust_verify writes before each command batch, the function or fuel names
in those sections (`fuel%<crate>!...`, `lib::...`), `:qid` attributes, and the
position of each assert inside the query.  See FINDINGS.md for the table.
"""
import collections
import re
import sys

from smtlog import queries, read_commands, split_local

# class codes (FINDINGS.md, table "Assertion families")
PRELUDE_FIXED = "prelude-fixed"          # vir/src/prelude.rs + AIR prelude, fuel switch
PRELUDE_DEP = "prelude-dependency"       # generated from vstd/core/alloc items
GEN_CRATE = "generated-crate-item"       # from Target_Crate items that are not Source_Elements
SPEC_DEF = "spec-fn-definition"          # Target_Crate spec fn bodies (OQ-3)
ENS_DEF = "hyp-callee-ensures"           # ens% definition of a Target_Crate fn
BROADCAST = "hyp-broadcast-ensures"      # broadcast axiom of a Target_Crate lemma/axiom
REQ_DEF = "goal-callee-requires"         # req% definition of a Target_Crate fn (goal side)
TYPE_C = "local-type-constraint"         # parameter / type-parameter constraints
REQUIRES = "local-requires"              # the function's requires clauses
GOAL = "negated-goal"                    # (assert (not wp)) incl. body hypotheses
UNKNOWN = "unknown"


def dep_or_crate(name, crate):
    return "crate" if name.startswith(crate + "::") or name.startswith(crate + "!") else "dep"


def qid_of(text):
    m = re.search(r":qid (\S+)", text)
    return m.group(1) if m else ""


def qid_owner(qid, crate):
    """Datatype/trait qids are internal_<path>_..., path with __ or ! separators."""
    q = qid[len("internal_"):] if qid.startswith("internal_") else qid
    if q.startswith(crate + "__") or q.startswith(crate + "!"):
        return "crate"
    if q.startswith("proj__"):  # assoc-type impls name the trait first; look for the impl path
        return "crate" if ("_" + crate + "__") in q else "dep"
    return "dep"


def classify_context(cmd, crate):
    """(class, family, owner) for a top-level assert of the module context."""
    sec = cmd.section or ""
    body = cmd.body()
    qid = qid_of(cmd.text)
    if sec in ("Prelude", "AIR prelude"):
        return PRELUDE_FIXED, "prelude", "verus"
    if sec == "Fuel":
        if body.startswith("(distinct"):
            return PRELUDE_DEP, "fuel-distinct", "verus"
        m = re.match(r"\(=>\s*\(fuel_bool_default fuel%(\S+?)\)", body)
        if m:
            own = dep_or_crate(m.group(1), crate)
            return (GEN_CRATE if own == "crate" else PRELUDE_DEP), "broadcast-group-members", own
        names = re.findall(r"fuel_bool_default fuel%(\S+?)\)", body)
        if names and body.startswith(("(fuel_bool_default", "(and")):
            owns = {dep_or_crate(n, crate) for n in names}
            own = "crate" if owns == {"crate"} else ("dep" if owns == {"dep"} else "mixed")
            if own == "dep":
                return PRELUDE_DEP, "default-broadcast-group-use", own
            return GEN_CRATE, "module-broadcast-use", own
        return UNKNOWN, "fuel-other", "?"
    if sec == "Datatypes":
        own = qid_owner(qid, crate)
        return (GEN_CRATE if own == "crate" else PRELUDE_DEP), "datatype-axiom", own
    if sec in ("Trait-Bounds", "Associated-Type-Impls", "Associated-Type-Decls",
               "Opaque-Type-Constructors", "Trait-Decls"):
        own = qid_owner(qid, crate)
        return (GEN_CRATE if own == "crate" else PRELUDE_DEP), "trait-or-assoc-type-axiom", own
    if sec == "Trait-Impl-Axiom":
        own = "crate" if re.search(r"TYPE%" + re.escape(crate) + r"!|tr_bound%" + re.escape(crate) + r"!", body) \
            or qid_owner(qid, crate) == "crate" else "dep"
        return (GEN_CRATE if own == "crate" else PRELUDE_DEP), "trait-impl-axiom", own
    m = re.match(r"(Function-Axioms|Function-Specs|Broadcast) (\S+)", sec)
    if m:
        kind, fn = m.groups()
        own = dep_or_crate(fn, crate)
        if own == "crate" and re.search(r"::arrow_\w+$", fn):
            # spec fns that builtin_macros/src/enum_synthesize.rs adds for `e->field`
            return GEN_CRATE, "enum-arrow-fn-" + kind, own
        if kind == "Function-Axioms":
            if body.startswith("(fuel_bool_default"):
                fam = "spec-fn-reveal-switch"
            elif qid.endswith("_pre_post_definition"):
                fam = "spec-fn-result-type"
                return (GEN_CRATE if own == "crate" else PRELUDE_DEP), fam, own
            else:
                fam = "spec-fn-definition"
            return (SPEC_DEF if own == "crate" else PRELUDE_DEP), fam, own
        if kind == "Function-Specs":
            if "(= (req%" in body:
                return (REQ_DEF if own == "crate" else PRELUDE_DEP), "req%-definition", own
            if "(= (ens%" in body:
                return (ENS_DEF if own == "crate" else PRELUDE_DEP), "ens%-definition", own
            return UNKNOWN, "function-specs-other", own
        return (BROADCAST if own == "crate" else PRELUDE_DEP), "broadcast-axiom", own
    return UNKNOWN, "section:" + sec, "?"


def sexp_after(text, pos):
    """The balanced S-expression or atom starting at the first non-space at pos."""
    while text[pos].isspace():
        pos += 1
    if text[pos] != "(":
        m = re.match(r"[^\s()]+", text[pos:])
        return m.group(0)
    d = 0
    for i in range(pos, len(text)):
        d += {"(": 1, ")": -1}.get(text[i], 0)
        if d == 0:
            return text[pos:i + 1]


def norm(t):
    """Whitespace-insensitive text, ignoring quantifier ids (numbered per function)
    and the SSA suffix of mutable parameters (v!@0 in the body, v! in req%)."""
    t = re.sub(r":(qid|skolemid) \S+", "", t)
    t = re.sub(r"!@\d+", "!", t)
    return " ".join(t.replace("(", " ( ").replace(")", " ) ").split())


def req_conjuncts(context, fn_air):
    """Requires conjuncts of req%<fn_air>, each guarded by a global location label."""
    for c in context:
        if c.head == "assert" and f"(= (req%{fn_air} " in c.text:
            return [norm(sexp_after(c.text, m.end()))
                    for m in re.finditer(r"%%global_location_label%%\d+", c.text)]
    return None


def classify_local(q, n_requires):
    """Classes of the pre-goal asserts of a body query, by position."""
    pre, goal = split_local(q)
    out = []
    k = len(pre)
    for idx, c in enumerate(pre):
        b = c.body()
        if b == "fuel_defaults" or "_nondefault_fuel" in qid_of(c.text):
            out.append((c, PRELUDE_FIXED, "fuel-switch"))
        elif idx >= k - n_requires:
            out.append((c, REQUIRES, "requires"))
        else:
            out.append((c, TYPE_C, "type-constraint"))
    if goal is not None:
        out.append((goal, GOAL, "negated-goal"))
    return out


# Requires clauses per function, written or inherited (from crate/lib.rs).
REQUIRES_COUNT = {
    "lib::Small::measure": 1, "lib::lemma_sum_to_mono": 1, "lib::contra_arith": 2, "lib::contra_spec": 3,
    "lib::contra_type": 1, "lib::contra_broadcast": 1, "lib::contra_axiom": 1,
    "lib::contra_typeinv": 1, "lib::sat_fn": 5, "lib::contra_generic": 2,
    "lib::contra_opaque": 2, "lib::contra_forall": 2, "lib::contra_mut": 2,
    "lib::sat_mut": 2, "lib::contra_nat": 2, "lib::call_measure": 1,
    "lib::m2::contra_broadcast_mod": 1, "lib::m2::sat_mod": 1, "lib::m3::contra_vec": 2, "lib::m3::sat_vec": 2,
}

# Classes counted as Unattributed_Hypotheses under each rule.
STRICT_PRELUDE = {PRELUDE_FIXED}
STRICT_ATTRIBUTABLE = {ENS_DEF, BROADCAST, REQUIRES}
REC_PRELUDE = {PRELUDE_FIXED, PRELUDE_DEP, GEN_CRATE, SPEC_DEF, TYPE_C}
REC_ATTRIBUTABLE = {ENS_DEF, BROADCAST, REQUIRES}
NEVER_HYP = {GOAL, REQ_DEF}


def main():
    crate, fam_out, q_out, logs = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4:]
    fam_rows = collections.OrderedDict()
    q_rows = []
    for log in logs:
        cmds = read_commands(log)
        mod = log.rsplit("/", 1)[-1].rsplit(".", 1)[0]
        # module-context families (each assert once)
        for c in cmds:
            if c.depth == 0 and c.head == "assert":
                cls, fam, own = classify_context(c, crate)
                key = (mod, cls, fam, own)
                if key not in fam_rows:
                    fam_rows[key] = [0, c.line, qid_of(c.text) or c.body()[:60].replace("\n", " ")]
                fam_rows[key][0] += 1
        qs = list(queries(cmds))
        titles = collections.Counter(q.title for q in qs)
        seen = collections.Counter()
        for q in qs:
            if q.kind != "Function-Def":
                continue
            seen[q.title] += 1
            main_query = seen[q.title] == titles[q.title]  # loop queries come first
            nreq = REQUIRES_COUNT.get(q.function, 0) if main_query else 0
            counts = collections.Counter()
            for c in q.context:
                if c.head == "assert":
                    counts[classify_context(c, crate)[0]] += 1
            for c, cls, _ in classify_local(q, nreq):
                counts[cls] += 1
            total = sum(counts.values())
            strict_un = sum(v for k, v in counts.items()
                            if k not in STRICT_PRELUDE | STRICT_ATTRIBUTABLE | NEVER_HYP)
            rec_un = sum(v for k, v in counts.items()
                         if k not in REC_PRELUDE | REC_ATTRIBUTABLE | NEVER_HYP)
            check = "-"
            if main_query and nreq:
                fn_air = q.function.replace("::", ".").replace(crate + ".", crate + "!", 1) + "."
                conj = req_conjuncts(q.context, fn_air)
                local_req = [norm(c.body()) for c, cls, _ in classify_local(q, nreq) if cls == REQUIRES]
                check = "no-req%" if conj is None else ("match" if conj == local_req else "MISMATCH")
            q_rows.append((mod, q.title + ("" if main_query else " [loop]"), q.push_line, total,
                           counts, strict_un, rec_un, check))
    classes = [PRELUDE_FIXED, PRELUDE_DEP, GEN_CRATE, SPEC_DEF, ENS_DEF, BROADCAST, REQ_DEF,
               TYPE_C, REQUIRES, GOAL, UNKNOWN]
    with open(fam_out, "w") as f:
        f.write("module\tclass\tfamily\towner\tcount\tfirst_line\texample_marker\n")
        for (mod, cls, fam, own), (n, line, ex) in fam_rows.items():
            f.write(f"{mod}\t{cls}\t{fam}\t{own}\t{n}\t{line}\t{ex}\n")
    with open(q_out, "w") as f:
        f.write("module\tquery\tpush_line\ttotal_asserts\t" + "\t".join(classes) +
                "\tunattributed_strict\tunattributed_recommended\trequires_vs_req%\n")
        for mod, title, line, total, counts, s, r, chk in q_rows:
            f.write(f"{mod}\t{title}\t{line}\t{total}\t" +
                    "\t".join(str(counts.get(c, 0)) for c in classes) + f"\t{s}\t{r}\t{chk}\n")


if __name__ == "__main__":
    main()
