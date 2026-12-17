import json, array, math, itertools, sys

def load(json_path, ref_path):
    frames = [json.loads(l) for l in open(json_path)]
    ref = array.array('f'); ref.frombytes(open(ref_path, 'rb').read())
    return frames, list(ref)

def expand(lpc, f):
    return [a * f ** (i + 1) for i, a in enumerate(lpc)]

def run(frames, P, count=None):
    beta = P.get('beta', 0.9883)
    s = P.get('s', 0.625); p = P.get('p', 0.775); tilt = P.get('tilt', 0.3)
    alpha = P.get('alpha', 0.9375); init = P.get('init', 0.0)
    scale_out = P.get('out', 1 / 8192)
    post_beta = P.get('post_beta', True)
    tilt_mode = P.get('tilt_mode', 'iir')
    gain_mode = P.get('gain_mode', 'sample')
    form = [0.0] * 10; fir = [0.0] * 10; iir = [0.0] * 10; tmem = 0.0; g = init
    out = []
    for fr in frames[:count]:
        pre = fr['pre']
        for sub in range(4):
            lpc = fr['lpc'][sub]
            a = expand(lpc, beta)
            pa = expand(fr['post_lpc'][sub], beta) if 'post_lpc' in fr else (a if post_beta else lpc)
            z = expand(pa, s); q = expand(pa, p)
            ys = []; fs = []
            for n in range(sub * 40, sub * 40 + 40):
                y = pre[n] + sum(a[i] * form[i] for i in range(10))
                form = [y] + form[:9]
                e = y - sum(z[i] * fir[i] for i in range(10))
                fir = [y] + fir[:9]
                f = e + sum(q[i] * iir[i] for i in range(10))
                iir = [f] + iir[:9]
                if tilt_mode == 'iir':
                    t = f - tilt * tmem; tmem = t
                elif tilt_mode == 'fir_minus':
                    t = f - tilt * tmem; tmem = f
                else:
                    t = f + tilt * tmem; tmem = f
                ys.append(y); fs.append(t)
            ein = sum(v * v for v in ys); eout = sum(v * v for v in fs)
            tmp = math.sqrt(ein / eout) if eout > 0 else 1.0
            if gain_mode == 'sample':
                for v in fs:
                    g = alpha * g + (1 - alpha) * tmp
                    out.append(v * g * scale_out)
            elif gain_mode == 'none':
                out.extend(v * scale_out for v in fs)
            else:
                g = alpha * g + (1 - alpha) * tmp
                out.extend(v * g * scale_out for v in fs)
    return out

def err(out, ref, start=0):
    n = min(len(out), len(ref))
    num = sum(ref[i] ** 2 for i in range(start, n)); den = sum((out[i] - ref[i]) ** 2 for i in range(start, n))
    return 10 * math.log10(num / den) if den > 0 else 999.0

def lsp2lpc(lsp):
    p = [1.0, 1.0] + [0.0] * 10
    q = [1.0, -1.0] + [0.0] * 10
    order = 1
    for j in range(5):
        cp = -2 * math.cos(math.pi * lsp[2 * j]); cq = -2 * math.cos(math.pi * lsp[2 * j + 1])
        order += 2
        for k in range(order, -1, -1):
            p[k] += cp * (p[k - 1] if k >= 1 else 0) + (p[k - 2] if k >= 2 else 0)
            q[k] += cq * (q[k - 1] if k >= 1 else 0) + (q[k - 2] if k >= 2 else 0)
    return [-(p[i + 1] + q[i + 1]) / 2 for i in range(10)]

BIAS = [(i + 1) / 11 for i in range(10)]

import re as _re
_src = open(__file__.rsplit('/', 1)[0] + '/../proto/src/lsp_tables.rs').read()
BOOKS = [[tuple(float(x) for x in _re.findall(r'[\d.]+', l)) for l in b.split('\n')] for b in _re.findall(r'= \[\n(.*?)\n\];', _src, _re.S)]

def vq(codes, rnd=False):
    lsp = []; last = 0.0
    for b, c in zip(BOOKS, codes):
        x, y = b[c]
        if rnd: x = round(x * 16384) / 16384; y = round(y * 16384) / 16384
        a = last + x; bb = a + y; lsp += [a, bb]; last = bb
    return lsp

def interp_frames(frames, curs, prev0, weights=(0.25, .5, .75, 1)):
    out = []; prev = prev0
    for f, cur in zip(frames, curs):
        g = dict(f); g['lpc'] = [lsp2lpc([(1-w)*prev[i] + w*cur[i] for i in range(10)]) for w in weights]
        out.append(g); prev = cur
    return out
