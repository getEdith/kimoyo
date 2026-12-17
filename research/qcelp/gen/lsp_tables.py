import re, sys
lines = open(sys.argv[1], encoding='utf-8').read().split('\n')
starts = {}
for i, l in enumerate(lines):
    m = re.search(r'Table 2\.4\.3\.2\.6\.3-(\d)\. LSP Vector Quantization Table', l)
    if m and i > 1600:
        starts.setdefault(int(m.group(1)), []).append(i)
end_all = next(i for i, l in enumerate(lines) if '2.4.3.2.7 Converting the LSP' in l and i > 1900)
order = sorted((s, k) for k, v in starts.items() for s in v)
bounds = [(s, k, (order[j + 1][0] if j + 1 < len(order) else end_all)) for j, (s, k) in enumerate(order)]
tables = {}
row = re.compile(r'^(\d+) (\d\.\d+) (\d+) (\d\.\d+) (\d+) (\d\.\d+) (\d+) (\d\.\d+)$')
vals = re.compile(r'^(\d\.\d+) (\d\.\d+) (\d\.\d+) (\d\.\d+)$')
for s, k, e in bounds:
    t = tables.setdefault(k, {})
    seg = lines[s:e]
    cols_seen = []
    for j, l in enumerate(seg):
        m = row.match(l.strip())
        if not m:
            continue
        v = vals.match(seg[j + 1].strip())
        assert v, (k, l, seg[j + 1])
        for c in range(4):
            idx = int(m.group(1 + 2 * c))
            x = m.group(2 + 2 * c)
            y = v.group(1 + c)
            cols_seen.append((idx, x, y))
    rows_per_col = len(cols_seen) // 4
    for n, (idx, x, y) in enumerate(cols_seen):
        r, c = divmod(n, 4)
        expected = cols_seen[c][0] + r
        if idx != expected:
            print(f"table {k}: index {idx} read as {expected}", file=sys.stderr)
            idx = expected
        assert idx not in t, (k, idx)
        t[idx] = (x, y)
for k in sorted(tables):
    t = tables[k]
    n = len(t)
    assert sorted(t) == list(range(n)), (k, n)
    print(f"const LSPVQ{k}: [[f32; 2]; {n}] = [")
    for i in range(n):
        print(f"    [{t[i][0]}, {t[i][1]}],")
    print("];")
